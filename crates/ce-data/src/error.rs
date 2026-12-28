use crate::rnc::RncError;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum DataError {
    #[error("{what}: {len} bytes is not a whole number of {record}-byte records")]
    PartialRecord { what: &'static str, len: usize, record: usize },
    #[error("level file is truncated or malformed")]
    BadLevel,
    #[error("there is no level {0:?}")]
    NoSuchLevel(char),
    #[error("data folder {}: cannot find or read {name}", dir.display())]
    Missing { dir: PathBuf, name: String },
    #[error("{name}: {source}")]
    File { name: String, source: Box<DataError> },
    #[error(transparent)]
    Rnc(#[from] RncError),
}
