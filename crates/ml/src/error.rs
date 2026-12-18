use std::path::PathBuf;

/// Errors produced by the ML crate.
#[derive(Debug, thiserror::Error)]
pub enum MlError {
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("image error: {0}")]
    Image(#[from] image::ImageError),

    #[error("onnx runtime error: {0}")]
    Ort(String),

    #[error("ndarray shape error: {0}")]
    Shape(#[from] ndarray::ShapeError),

    #[error("invalid model: {0}")]
    InvalidModel(String),

    #[error("missing model file: {0}")]
    MissingModel(PathBuf),

    #[error("missing model files: {0}")]
    MissingModels(String),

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


impl<T> From<ort::Error<T>> for MlError {
    fn from(e: ort::Error<T>) -> Self {
        MlError::Ort(e.to_string())
    }
}
