use crate::error::{Error, Result};
use crate::hash::{ObjectId, hash};
use crate::object::Commit;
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
        Ok(hash(message.as_bytes()))
    }

    pub fn get(&self, key: &str) -> Result<Option<Vec<u8>>> {
        println!("key = {}", &key);
        todo!();
    }

    pub fn log(&self) -> Result<Vec<(ObjectId, Commit)>> {
        todo!();
    }
}
