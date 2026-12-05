use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum UserError {
    #[error("invalid project at {0}: {1}")]
    InvalidProject(PathBuf, String),
    #[error("invalid file at {0}: {1}")]
    InvalidFile(PathBuf, String),
    #[error("invalid argument: {0}")]
    InvalidArgument(String)
}

#[derive(Debug, Error)]
pub enum AppError {
    #[error(transparent)]
    User(#[from] UserError),
    #[error(transparent)]
    Internal(#[from] anyhow::Error)
}