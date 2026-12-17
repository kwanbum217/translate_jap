//! Server library: SQLite store, ingest, page pipeline, jobs and HTTP API.
//!
//! The binary (`translate-jap`) is a thin CLI wrapper around these modules.

pub mod api;
pub mod ingest;
pub mod jobs;
pub mod pipeline;
pub mod store;

/// Errors raised by the server crate.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// IO failure.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    /// SQLite failure.
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    /// Referenced entity does not exist.
    #[error("not found: {0}")]
    NotFound(String),

    /// Caller supplied invalid input.
    #[error("invalid input: {0}")]
    InvalidInput(String),

    /// Translation LLM failure.
    #[error("llm error: {0}")]
    Llm(#[from] translate_jap_llm::LlmError),

    /// ML (ONNX detector / OCR / inpainting) failure.
    #[error("ml error: {0}")]
    Ml(#[from] translate_jap_ml::MlError),

    /// Rendering failure.
    #[error("render error: {0}")]
    Render(#[from] translate_jap_render::RenderError),

    /// Core domain failure.
    #[error("core error: {0}")]
    Core(#[from] translate_jap_core::CoreError),

    /// Image codec failure.
    #[error("image error: {0}")]
    Image(#[from] image::ImageError),

    /// Zip (CBZ) failure.
    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),

    /// JSON serialization failure.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    /// A blocking task failed to join.
    #[error("task join error: {0}")]
    Join(#[from] tokio::task::JoinError),

    /// Operation was cancelled through its `CancellationToken`.
    #[error("cancelled")]
    Cancelled,

    /// Any other failure, described by message.
    #[error("{0}")]
    Other(String),
}

/// Convenience result type for the server crate.
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// Build an `InvalidInput` error from a message.
    pub fn invalid(message: impl Into<String>) -> Self {
        Error::InvalidInput(message.into())
    }

    /// Build a `NotFound` error from a message.
    pub fn not_found(message: impl Into<String>) -> Self {
        Error::NotFound(message.into())
    }
}
