pub struct Database {/* path, staged changes */}

impl Database {
    pub fn init(path: &Path) -> Result<Self>;
    pub fn open(path: &Path) -> Result<Self>;
    pub fn put(&mut self, key: &str, value: &[u8]);
    pub fn delete(&mut self, key: &str);
    pub fn commit(&mut self, message: &str) -> Result<ObjectId>;
    pub fn get(&self, key: &str) -> Result<Option<Vec<u8>>>;
    pub fn log(&self) -> Result<Vec<(ObjectId, Commit)>>;
}
