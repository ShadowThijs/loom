use crate::error::{Error, Result};
use crate::hash::{ObjectId, hash};
use crate::object::{Change, Commit};
use crate::refs::Refs;
use crate::store::Store;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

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

impl Database {
    pub fn init(path: &Path) -> Result<Self> {
        fs::create_dir_all(path.join("objects"))?;
        fs::create_dir_all(path.join("refs/heads"))?;
        let store = Store::new(path);
        let refs = Refs::new(path);
        match refs.head() {
            Ok(_) => {}
            Err(Error::Corrupt(_)) => {}
            Err(Error::NotFound(_)) => refs.set_head("refs/heads/main")?,
            Err(e) => return Err(e),
        };

        Ok(Database {
            root: path.to_path_buf(),
            store,
            refs,
            staged: HashMap::new(),
        })
    }

    pub fn open(path: &Path) -> Result<Self> {
        let refs = Refs::new(path);
        refs.head()?;
        let store = Store::new(path);
        Ok(Database {
            root: path.to_path_buf(),
            store,
            refs,
            staged: HashMap::new(),
        })
    }

    pub fn put(&mut self, key: &str, value: &[u8]) -> Result<()> {
        let id = self.store.write(value)?;
        self.staged.insert(key.to_string(), Stage::Value(id));
        Ok(())
    }

    pub fn delete(&mut self, key: &str) -> Result<()> {
        self.staged.insert(key.to_string(), Stage::Delete);
        Ok(())
    }

    pub fn commit(&mut self, message: &str) -> Result<ObjectId> {
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| Error::Clock(String::from("system clock is set before 1970")))?
            .as_secs();
        let version = 1;
        let parent = self.refs.head()?.map(|id| id.to_string());
        let changes: Vec<Change> = self
            .staged
            .iter()
            .map(|(key, stage)| match stage {
                Stage::Value(id) => Change::Set {
                    key: key.clone(),
                    blob: id.to_string(),
                },
                Stage::Delete => Change::Delete { key: key.clone() },
            })
            .collect();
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
        Ok(id)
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
