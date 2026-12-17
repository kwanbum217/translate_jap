//! Error types for the ML inference crate.

use std::path::PathBuf;

/// Errors produced by model loading or inference.
#[derive(Debug, thiserror::Error)]
pub enum MlError {
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("model file not found: {0}")]
    MissingModel(PathBuf),

    #[error("invalid model: {0}")]
    InvalidModel(String),

    #[error("onnx runtime error: {0}")]
    Ort(#[from] ort::Error),

    #[error("tensor shape error: {0}")]
    Shape(#[from] ndarray::ShapeError),

    #[error("image error: {0}")]
    Image(String),

    #[error("inference error: {0}")]
    Inference(String),
}

pub type Result<T> = std::result::Result<T, MlError>;

impl MlError {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}
