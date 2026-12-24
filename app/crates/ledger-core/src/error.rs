use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("Could not read file: {0}")]
    Io(#[from] std::io::Error),
    #[error("database error: {0}")]
    Db(#[from] duckdb::Error),
    #[error("unsupported file type: {0}")]
    UnsupportedFile(String),
    #[error("no dataset named {0:?}")]
    UnknownDataset(String),
    #[error("file not found: {0}")]
    FileNotFound(String),
}

pub type Result<T> = std::result::Result<T, Error>;
