use crate::error::{Error, Result};
use crate::hash::ObjectId;
use crate::object::{Change, Commit};
use crate::refs::Refs;
use crate::store::Store;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const INDEX_FILE: &str = "index";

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

impl Database {
    pub fn init(path: &Path) -> Result<(Self, InitOutcome)> {
        if path.is_file() {
            return Err(Error::NotADirectory(path.to_path_buf()));
        }
        fs::create_dir_all(path.join("objects"))?;
        fs::create_dir_all(path.join("refs/heads"))?;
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
        let version = 1;
        let parent = self.refs.head()?.map(|id| id.to_string());
        let changes = self.staged_changes();
        let commit = Commit {
            time,
            version,
            parent,
            changes,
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

    pub fn get(&self, key: &str) -> Result<Option<Vec<u8>>> {
        for (_, commit) in self.history()? {
            if let Some(change) = commit.changes.iter().find(|c| c.key() == key) {
                return match change {
                    Change::Set { blob, .. } => {
                        Ok(Some(self.store.read(&blob.parse::<ObjectId>()?)?))
                    }
                    Change::Delete { .. } => Ok(None),
                };
            }
        }
        Ok(None)
    }

    pub fn log(&self) -> Result<Vec<(ObjectId, Commit)>> {
        self.history()
    }
}
