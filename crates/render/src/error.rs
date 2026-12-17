use std::path::PathBuf;
use thiserror::Error;

/// Errors produced by rendering, encoding, and export operations.
#[derive(Debug, Error)]
pub enum RenderError {
    /// Failed to read or load a font file.
    #[error("failed to load font '{path}': {source}")]
    Font {
        /// Font path that was requested.
        path: PathBuf,
        /// Underlying IO error.
        #[source]
        source: std::io::Error,
    },

    /// The font file was read but no usable font face was found.
    #[error("no font face loaded from '{path}'")]
    FontFaceMissing {
        /// Font path that was requested.
        path: PathBuf,
    },

    /// Image encoding failed.
    #[error("image encode error: {0}")]
    Image(#[from] image::ImageError),

    /// IO failure.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    /// Zip export failure.
    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),

    /// Invalid render input.
    #[error("invalid input: {0}")]
    InvalidInput(String),
}

/// Convenience result type for the render crate.
pub type Result<T> = std::result::Result<T, RenderError>;
