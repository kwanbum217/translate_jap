//! Hashing helpers, cache key constructors, time and id utilities.

use crate::types::BBox;
use sha2::{Digest, Sha256};

/// Lowercase hex SHA-256 of raw bytes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Lowercase hex SHA-256 of a string's UTF-8 bytes.
pub fn sha256_hex_str(s: &str) -> String {
    sha256_hex(s.as_bytes())
}

/// Detector cache key (plan: `sha256(image_bytes)`).
pub fn detect_cache_key(image_sha: &str) -> String {
    format!("detect:{image_sha}")
}

/// OCR cache key (plan: `sha256(image_bytes) + region_box`), rounded to whole pixels for stability.
pub fn ocr_cache_key(image_sha: &str, bbox: &BBox) -> String {
    format!(
        "ocr:{image_sha}:{:.0}:{:.0}:{:.0}:{:.0}",
        bbox.x1, bbox.y1, bbox.x2, bbox.y2
    )
}

/// Translation cache key.
/// Plan: `sha256(model + prompt_version + glossary_hash + context_hash + jp_text_joined)`.
pub fn translation_cache_key(
    model: &str,
    prompt_version: &str,
    glossary_hash: &str,
    context_hash: &str,
    jp_joined: &str,
) -> String {
    let material =
        format!("{model}\n{prompt_version}\n{glossary_hash}\n{context_hash}\n{jp_joined}");
    format!("translate:{}", sha256_hex_str(&material))
}

/// Render cache key.
/// Plan: `sha256(page_id + regions_version + style_version)`.
pub fn render_cache_key(page_id: &str, regions_version: &str, style_version: &str) -> String {
    let material = format!("{page_id}\n{regions_version}\n{style_version}");
    format!("render:{}", sha256_hex_str(&material))
}

/// Clean (inpainted) background cache key.
pub fn clean_bg_cache_key(image_sha: &str, mask_hash: &str) -> String {
    format!(
        "clean:{}",
        sha256_hex_str(&format!("{image_sha}\n{mask_hash}"))
    )
}

/// Current unix time in seconds.
pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Current unix time in milliseconds.
pub fn now_unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// New random identifier (UUID v4).
pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vector() {
        assert_eq!(
            sha256_hex_str("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn cache_keys_are_stable_and_distinct() {
        let b = BBox::new(1.2, 2.4, 3.6, 4.8);
        assert_eq!(
            ocr_cache_key("abc", &b),
            ocr_cache_key("abc", &BBox::new(1.2, 2.4, 3.6, 4.8))
        );
        assert_ne!(ocr_cache_key("abc", &b), ocr_cache_key("abd", &b));
        let k1 = translation_cache_key("m", "v1", "g", "c", "jp");
        let k2 = translation_cache_key("m", "v1", "g", "c", "jp2");
        assert_ne!(k1, k2);
        assert!(k1.starts_with("translate:"));
        assert!(render_cache_key("p", "r", "s").starts_with("render:"));
    }
}
