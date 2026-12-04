use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Change {
    Set { key: String, blob: String },
    Delete { key: String },
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Commit {
    pub version: u32,
    pub parent: Option<String>,
    pub time: u64,
    pub message: String,
    pub changes: Vec<Change>,
}
