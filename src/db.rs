use crate::error::Result;
use crate::hash::{ObjectId, hash};
use crate::object::Commit;
use std::path::Path;

pub struct Database {/* path, staged changes */}

impl Database {
    pub fn init(path: &Path) -> Result<Self> {
        println!("path = {:?}", &path);
        Ok(Database {})
    }
    pub fn open(path: &Path) -> Result<Self> {
        println!("path = {:?}", &path);
        Ok(Database {})
    }
    pub fn put(&mut self, key: &str, value: &[u8]) {
        println!("key = {key}, value = {:?}", &value);
        todo!("Yet to implement!");
    }
    pub fn delete(&mut self, key: &str) {
        println!("key = {key}");
        todo!("Yet to implement!");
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
