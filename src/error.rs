#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("object not found: {0}")]
    NotFound(String),
    #[error("invalid object id: {0}")]
    InvalidId(String),
    #[error("corrupt input: {0}")]
    Corrupt(String),
    #[error("invalid system time: {0}")]
    Clock(String),
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
    #[error("{} exists but is not a directory", .0.display())]
    NotADirectory(std::path::PathBuf),
}
pub type Result<T> = std::result::Result<T, Error>;
