use crate::error::{Error, Result};
use crate::hash::ObjectId;
use crate::object::{Change, Commit, Identity, Kind, Tree, TreeEntry};
use crate::refs::Refs;
use crate::store::Store;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const INDEX_FILE: &str = "index";

const CONFIG: &str = "\
[core]
\trepositoryformatversion = 0
\tbare = false
";

const DESCRIPTION: &str = "\
Unnamed repository; edit this file 'description' to name the repository.
";

const EXCLUDE: &str = "\
# loom ignore rules, one per line
";

const DEFAULT_NAME: &str = "loom";
const DEFAULT_EMAIL: &str = "loom@localhost";

#[derive(Debug)]
pub enum Stage {
    Value(ObjectId),
    Delete,
}

#[derive(Debug)]
pub struct Database {
    root: PathBuf,
    store: Store,
    refs: Refs,
    staged: HashMap<String, Stage>,
}

#[derive(Debug, PartialEq)]
pub enum InitOutcome {
    Created,
    Reinitialised,
}

fn split_key(key: &str) -> Result<(&str, &str)> {
    let (collection, name) = key.split_once('/').ok_or_else(|| {
        Error::InvalidArgument(format!(
            "key '{key}' has no collection, use collection/name"
        ))
    })?;

    if collection.is_empty() || name.is_empty() {
        return Err(Error::InvalidArgument(format!(
            "key '{key}' has an empty collection or name"
        )));
    }

    Ok((collection, name))
}

fn create_if_missing(path: &Path, contents: &str) -> Result<()> {
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(mut file) => {
            file.write_all(contents.as_bytes())?;
            file.sync_all()?;
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e.into()),
    }
}

impl Database {
    pub fn init(path: &Path) -> Result<(Self, InitOutcome)> {
        if path.is_file() {
            return Err(Error::NotADirectory(path.to_path_buf()));
        }
        fs::create_dir_all(path.join("objects"))?;
        fs::create_dir_all(path.join("refs/heads"))?;
        fs::create_dir_all(path.join("info"))?;
        fs::create_dir_all(path.join("objects/info"))?;
        fs::create_dir_all(path.join("objects/pack"))?;
        fs::create_dir_all(path.join("refs/tags"))?;

        create_if_missing(&path.join("config"), CONFIG)?;
        create_if_missing(&path.join("desciption"), DESCRIPTION)?;
        create_if_missing(&path.join("info/exclude"), EXCLUDE)?;

        let store = Store::new(path);
        let refs = Refs::new(path);
        let outcome = match refs.head() {
            Ok(_) => InitOutcome::Reinitialised,
            Err(Error::NotFound(_)) => {
                refs.set_head("refs/heads/main")?;
                InitOutcome::Created
            }
            Err(e) => return Err(e),
        };

        Ok((
            Database {
                root: path.to_path_buf(),
                store,
                refs,
                staged: Self::load_index(path)?,
            },
            outcome,
        ))
    }

    pub fn open(path: &Path) -> Result<Self> {
        let refs = Refs::new(path);
        refs.head()?;
        let store = Store::new(path);
        Ok(Database {
            root: path.to_path_buf(),
            store,
            refs,
            staged: Self::load_index(path)?,
        })
    }

    pub fn put(&mut self, key: &str, value: &[u8]) -> Result<()> {
        let id = self.store.write(value)?;
        self.staged.insert(key.to_string(), Stage::Value(id));
        self.save_index()
    }

    pub fn delete(&mut self, key: &str) -> Result<()> {
        self.staged.insert(key.to_string(), Stage::Delete);
        self.save_index()
    }

    pub fn commit(&mut self, message: &str) -> Result<ObjectId> {
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| Error::Clock(String::from("system clock is set before 1970")))?
            .as_secs();

        let parent_id = self.refs.head()?;

        let mut snapshot = match parent_id {
            Some(id) => {
                let bytes = self.store.read(&id)?;
                let parent = Commit::decode(&bytes)?;
                self.load_snapshot(parent.tree.parse::<ObjectId>()?)?
            }
            None => HashMap::new(),
        };

        for (key, stage) in &self.staged {
            match stage {
                Stage::Value(blob) => {
                    snapshot.insert(key.clone(), *blob);
                }
                Stage::Delete => {
                    snapshot.remove(key);
                }
            }
        }

        let tree = self.write_snapshot(&snapshot)?;

        let identity = Identity {
            name: DEFAULT_NAME.to_string(),
            email: DEFAULT_EMAIL.to_string(),
            time,
            offset: String::from("+0000"),
        };

        let commit = Commit {
            tree: tree.to_string(),
            parent: parent_id.map(|id| id.to_string()),
            author: identity.clone(),
            committer: identity,
            message: message.into(),
        };
        let bytes = commit.encode()?;
        let id = self.store.write(&bytes)?;
        self.refs.write("refs/heads/main", &id)?;
        self.staged.clear();
        self.save_index()?;
        Ok(id)
    }

    fn index_path(&self) -> PathBuf {
        self.root.join(INDEX_FILE)
    }

    fn staged_changes(&self) -> Vec<Change> {
        self.staged
            .iter()
            .map(|(key, stage)| match stage {
                Stage::Value(id) => Change::Set {
                    key: key.clone(),
                    blob: id.to_string(),
                },
                Stage::Delete => Change::Delete { key: key.clone() },
            })
            .collect()
    }

    fn load_index(root: &Path) -> Result<HashMap<String, Stage>> {
        let bytes = match fs::read(root.join(INDEX_FILE)) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(HashMap::new()),
            Err(e) => return Err(e.into()),
        };

        let changes: Vec<Change> = serde_json::from_slice(&bytes)?;
        let mut staged = HashMap::with_capacity(changes.len());
        for change in changes {
            match change {
                Change::Set { key, blob } => {
                    staged.insert(key, Stage::Value(blob.parse::<ObjectId>()?));
                }
                Change::Delete { key } => {
                    staged.insert(key, Stage::Delete);
                }
            }
        }
        Ok(staged)
    }

    fn save_index(&self) -> Result<()> {
        let path = self.index_path();
        let bytes = serde_json::to_vec(&self.staged_changes())?;

        let parent = path
            .parent()
            .ok_or_else(|| Error::Corrupt(String::from("index path has no parent")))?;
        let tmp = parent.join(format!(".index.{}.tmp", std::process::id()));
        let mut file = fs::File::create(&tmp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }

    fn history(&self) -> Result<Vec<(ObjectId, Commit)>> {
        let mut out = Vec::new();
        let mut cursor = self.refs.head()?;

        while let Some(id) = cursor {
            let bytes = self.store.read(&id)?;
            let commit = Commit::decode(&bytes)?;
            cursor = match &commit.parent {
                Some(hex) => Some(hex.parse::<ObjectId>()?),
                None => None,
            };
            out.push((id, commit));
        }
        Ok(out)
    }

    fn load_snapshot(&self, tree_id: ObjectId) -> Result<HashMap<String, ObjectId>> {
        let mut snapshot = HashMap::new();

        let root_bytes = self.store.read(&tree_id)?;
        let root = Tree::decode(&root_bytes)?;

        for collection in root.entries() {
            if *collection.kind() != Kind::Collection {
                return Err(Error::Corrupt(format!(
                    "root tree entry '{}' is not a collection",
                    collection.name()
                )));
            }

            let collection_bytes = self.store.read(&collection.id())?;
            let collection_tree = Tree::decode(&collection_bytes)?;

            for document in collection_tree.entries() {
                if *document.kind() != Kind::Document {
                    return Err(Error::Corrupt(format!(
                        "entry '{}' in collection '{}' is not a document",
                        document.name(),
                        collection.name()
                    )));
                }
                snapshot.insert(
                    format!("{}/{}", collection.name(), document.name()),
                    document.id(),
                );
            }
        }

        Ok(snapshot)
    }

    fn write_snapshot(&self, snapshot: &HashMap<String, ObjectId>) -> Result<ObjectId> {
        let mut collections: HashMap<&str, Vec<(&str, ObjectId)>> = HashMap::new();

        for (key, blob) in snapshot {
            let (collection, name) = split_key(key)?;
            collections
                .entry(collection)
                .or_default()
                .push((name, *blob));
        }

        let mut root = Tree::new();
        for (collection, documents) in collections {
            let mut tree = Tree::new();
            for (name, blob) in documents {
                tree.push(TreeEntry::new(Kind::Document, name, blob));
            }
            let id = self.store.write(&tree.encode()?)?;
            root.push(TreeEntry::new(Kind::Collection, collection, id));
        }

        self.store.write(&root.encode()?)
    }

    pub fn get(&self, key: &str) -> Result<Option<Vec<u8>>> {
        let Some(head) = self.refs.head()? else {
            return Ok(None);
        };
        let head_bytes = self.store.read(&head)?;
        let commit = Commit::decode(&head_bytes)?;
        let snapshot = self.load_snapshot(commit.tree.parse::<ObjectId>()?)?;

        match snapshot.get(key) {
            Some(blob) => Ok(Some(self.store.read(blob)?)),
            None => Ok(None),
        }
    }

    pub fn log(&self) -> Result<Vec<(ObjectId, Commit)>> {
        self.history()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_key_splits_at_first_slash() {
        assert_eq!(split_key("users/anna").unwrap(), ("users", "anna"));
        assert_eq!(split_key("a/b/c").unwrap(), ("a", "b/c"));
    }

    #[test]
    fn split_key_rejects_malformed_keys() {
        assert!(matches!(split_key("users"), Err(Error::InvalidArgument(_))));
        assert!(matches!(split_key("/anna"), Err(Error::InvalidArgument(_))));
        assert!(matches!(
            split_key("users/"),
            Err(Error::InvalidArgument(_))
        ));
    }
}
