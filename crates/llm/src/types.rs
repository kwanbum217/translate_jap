//! Public data types shared by the Ollama client, prompt builder and translator.

use serde::{Deserialize, Serialize};

/// Prompt/cache version included in translation cache keys.
pub const PROMPT_VERSION: &str = "v1";

/// Configuration for [`crate::OllamaClient`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmConfig {
    /// Ollama base URL (for example `http://localhost:11434`).
    pub base_url: String,
    /// Ollama model name.
    pub model: String,
    /// Fixed context length sent on every request.
    pub num_ctx: u32,
    /// Default sampling temperature.
    pub temperature: f32,
    /// Default maximum number of generated tokens.
    pub num_predict: u32,
    /// HTTP request timeout in seconds.
    pub timeout_secs: u64,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            base_url: translate_jap_core::config::DEFAULT_OLLAMA_HOST.to_string(),
            model: translate_jap_core::config::DEFAULT_OLLAMA_MODEL.to_string(),
            num_ctx: translate_jap_core::config::DEFAULT_NUM_CTX,
            temperature: 0.2,
            num_predict: 1024,
            timeout_secs: 180,
        }
    }
}

/// A single chat message in Ollama's `messages` array.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    /// Message role: `system`, `user` or `assistant`.
    pub role: String,
    /// Message text content.
    pub content: String,
}

impl ChatMessage {
    /// Create a `system` message.
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".to_string(),
            content: content.into(),
        }
    }

    /// Create a `user` message.
    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".to_string(),
            content: content.into(),
        }
    }

    /// Create an `assistant` message.
    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant".to_string(),
            content: content.into(),
        }
    }
}

/// Per-request generation options.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChatOptions {
    /// Sampling temperature.
    pub temperature: f32,
    /// Maximum generated tokens.
    pub num_predict: u32,
}

impl Default for ChatOptions {
    fn default() -> Self {
        Self {
            temperature: 0.2,
            num_predict: 1024,
        }
    }
}

/// Result of a single Ollama chat completion, including timing metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ChatResult {
    /// Assistant message content.
    pub content: String,
    /// Prompt token count reported by Ollama.
    pub prompt_eval_count: Option<u64>,
    /// Generated token count reported by Ollama.
    pub eval_count: Option<u64>,
    /// Total request duration in nanoseconds.
    pub total_duration_ns: Option<u64>,
    /// Model load duration in nanoseconds.
    pub load_duration_ns: Option<u64>,
    /// Prompt evaluation duration in nanoseconds.
    pub prompt_eval_duration_ns: Option<u64>,
    /// Generation duration in nanoseconds.
    pub eval_duration_ns: Option<u64>,
}

/// Health snapshot for an Ollama server and the configured model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlmHealth {
    /// True when the Ollama endpoints could be queried successfully.
    pub ok: bool,
    /// Human readable error when `ok` is false (or when an endpoint failed).
    pub error: Option<String>,
    /// Configured Ollama base URL.
    pub base_url: String,
    /// Configured model name.
    pub model: String,
    /// Ollama server version, when available.
    pub ollama_version: Option<String>,
    /// True when the configured model appears in `/api/ps`.
    pub model_loaded: bool,
    /// Processor description (for example `100% GPU`).
    pub processor: Option<String>,
    /// GPU/VRAM bytes used by the loaded model.
    pub size_vram: Option<u64>,
    /// Total bytes occupied by the loaded model.
    pub size_total: Option<u64>,
    /// Context length of the loaded model.
    pub context_length: Option<u32>,
}

/// One glossary mapping from Japanese source to Korean destination.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlossaryItem {
    /// Japanese source term.
    pub src: String,
    /// Korean translation to prefer.
    pub dst: String,
}

/// One text region to translate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionInput {
    /// Region index (`region.idx`, used as JSON `id`).
    pub id: i64,
    /// Japanese source text.
    pub jp: String,
    /// Region class: `speech`, `narration`, `sfx` or `other`.
    pub class: String,
}

/// Input for translating a single page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PageInput {
    /// Regions to translate on the current page.
    pub regions: Vec<RegionInput>,
    /// Candidate glossary entries; only matched entries are used.
    pub glossary: Vec<GlossaryItem>,
    /// Previous page's last lines, used as context.
    pub previous: Vec<String>,
}

/// A translated region.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Translation {
    /// Region id matching [`RegionInput::id`].
    pub id: i64,
    /// Korean translation.
    pub ko: String,
}

/// Outcome of a page translation attempt (including retries).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TranslateOutcome {
    /// Validated translations ordered like the expected ids.
    pub translations: Vec<Translation>,
    /// Number of LLM attempts used (1 or 2).
    pub attempts: u32,
    /// Raw content of the successful response.
    pub raw: String,
    /// Token/timing usage of the successful response.
    pub usage: Option<ChatResult>,
}

/// A validation problem detected in an LLM response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValidationIssue {
    /// Response was not parseable as the expected JSON shape.
    InvalidJson(String),
    /// An expected id was absent from the response.
    MissingId(i64),
    /// A response id was not in the expected id set.
    UnexpectedId(i64),
    /// An id appeared more than once.
    DuplicateId(i64),
    /// A translation was empty or whitespace only.
    EmptyTranslation(i64),
    /// Japanese kana remained in the translation.
    JapaneseRemains {
        /// Offending region id.
        id: i64,
        /// Offending text.
        text: String,
    },
    /// Hanja/Chinese characters were mixed into the Korean translation.
    ChineseMix {
        /// Offending region id.
        id: i64,
        /// Offending text.
        text: String,
    },
    /// Translation exceeded `max(80, jp_chars * 6)` characters.
    TooLong {
        /// Offending region id.
        id: i64,
        /// Character length of the translation.
        len: usize,
    },
    /// Response contained a refusal or explanatory sentence.
    RefusalOrExplanation {
        /// Offending region id.
        id: i64,
        /// Offending text.
        text: String,
    },
}

impl std::fmt::Display for ValidationIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ValidationIssue::InvalidJson(msg) => write!(f, "InvalidJson: {msg}"),
            ValidationIssue::MissingId(id) => write!(f, "MissingId({id})"),
            ValidationIssue::UnexpectedId(id) => write!(f, "UnexpectedId({id})"),
            ValidationIssue::DuplicateId(id) => write!(f, "DuplicateId({id})"),
            ValidationIssue::EmptyTranslation(id) => write!(f, "EmptyTranslation({id})"),
            ValidationIssue::JapaneseRemains { id, .. } => {
                write!(f, "JapaneseRemains(id={id})")
            }
            ValidationIssue::ChineseMix { id, .. } => write!(f, "ChineseMix(id={id})"),
            ValidationIssue::TooLong { id, len } => {
                write!(f, "TooLong(id={id}, len={len})")
            }
            ValidationIssue::RefusalOrExplanation { id, .. } => {
                write!(f, "RefusalOrExplanation(id={id})")
            }
        }
    }
}
