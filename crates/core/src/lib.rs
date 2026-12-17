//! Shared domain types, configuration, errors and hashing helpers for translate_jap.

pub mod config;
pub mod error;
pub mod hash;
pub mod types;

pub use config::AppConfig;
pub use error::{CoreError, Result};
pub use hash::{
    clean_bg_cache_key, detect_cache_key, new_id, now_unix, now_unix_ms, ocr_cache_key,
    render_cache_key, sha256_hex, sha256_hex_str, translation_cache_key,
};
pub use types::*;
