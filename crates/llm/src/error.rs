//! Error type for the LLM crate.

use crate::types::ValidationIssue;

/// Errors produced by the Ollama client, prompt validation and page translation.
#[derive(Debug, thiserror::Error)]
pub enum LlmError {
    /// HTTP transport, timeout or request encoding error.
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    /// Ollama responded with a non-success HTTP status.
    #[error("Ollama returned HTTP {status}: {body}")]
    Status {
        /// HTTP status code.
        status: u16,
        /// Truncated response body snippet.
        body: String,
    },

    /// JSON decoding failed.
    #[error("failed to decode JSON: {0}")]
    Json(#[from] serde_json::Error),

    /// Ollama returned an unexpected or incomplete response body.
    #[error("invalid Ollama response: {0}")]
    InvalidResponse(String),

    /// The model response failed validation on all attempts.
    #[error("translation validation failed after {attempts} attempt(s)")]
    Validation {
        /// Number of attempts made (normally 2).
        attempts: u32,
        /// Validation issues from the final attempt.
        issues: Vec<ValidationIssue>,
        /// Raw content of the final attempt.
        raw: String,
    },
}

/// Convenience result alias for this crate.
pub type Result<T> = std::result::Result<T, LlmError>;
