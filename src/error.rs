use std::io;

use thiserror::Error;

pub type Result<T> = std::result::Result<T, PckError>;

#[derive(Debug, Error)]
pub enum PckError {
    #[error("{0}")]
    Format(String),

    #[error("{0}")]
    InvalidInput(String),

    #[error("filename cannot be represented in {encoding}: {path}")]
    FilenameEncoding { encoding: String, path: String },

    #[error("filename bytes cannot be decoded as {encoding}: {raw}")]
    FilenameDecoding { encoding: String, raw: String },

    #[error("extraction path attempts to escape output directory: {0}")]
    UnsafePath(String),

    #[error("decompressed size mismatch for {path}: expected {expected}, got {actual}")]
    SizeMismatch {
        path: String,
        expected: u64,
        actual: u64,
    },

    #[error("compressed payload for {path} is invalid: {message}")]
    Compression { path: String, message: String },

    #[error(transparent)]
    Io(#[from] io::Error),
}

impl PckError {
    pub(crate) fn format(message: impl Into<String>) -> Self {
        Self::Format(message.into())
    }

    pub(crate) fn input(message: impl Into<String>) -> Self {
        Self::InvalidInput(message.into())
    }
}
