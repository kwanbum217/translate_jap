use serde::Deserialize;

use crate::Translation;

/// Validation failures for a model translation response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationIssue {
    InvalidJson(String),
    MissingId(i64),
    UnexpectedId(i64),
    DuplicateId(i64),
    EmptyTranslation(i64),
    JapaneseRemains { id: i64, text: String },
    ChineseMix { id: i64, text: String },
    TooLong { id: i64, len: usize },
    RefusalOrExplanation { id: i64, text: String },
}

impl std::fmt::Display for ValidationIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ValidationIssue::InvalidJson(msg) => write!(f, "invalid json: {msg}"),
            ValidationIssue::MissingId(id) => write!(f, "missing id: {id}"),
            ValidationIssue::UnexpectedId(id) => write!(f, "unexpected id: {id}"),
            ValidationIssue::DuplicateId(id) => write!(f, "duplicate id: {id}"),
            ValidationIssue::EmptyTranslation(id) => write!(f, "empty translation for id: {id}"),
            ValidationIssue::JapaneseRemains { id, text } => {
                write!(f, "japanese remains in id {id}: {text}")
            }
            ValidationIssue::ChineseMix { id, text } => {
                write!(f, "chinese/hanja mix in id {id}: {text}")
            }
            ValidationIssue::TooLong { id, len } => {
                write!(f, "translation too long for id {id}: {len} chars")
            }
            ValidationIssue::RefusalOrExplanation { id, text } => {
                write!(f, "refusal/explanation for id {id}: {text}")
            }
        }
    }
}

#[derive(Debug, Deserialize)]
struct TranslationResponse {
    translations: Vec<Translation>,
}

/// Parse and validate a model response against the expected region ids.
///
/// On success returns translations sorted in `expected_ids` order.
/// Length rule uses the contract floor (`> 80 chars`) when JP length is unknown.
/// For JP-aware length checks use [`validate_response_for_input`].
pub fn validate_response(
    content: &str,
    expected_ids: &[i64],
) -> Result<Vec<Translation>, Vec<ValidationIssue>> {
    let empty: std::collections::BTreeMap<i64, String> = std::collections::BTreeMap::new();
    validate_response_inner(content, expected_ids, &empty, false)
}

/// Parse and validate a model response using per-region JP text for length checks.
pub fn validate_response_for_input(
    content: &str,
    input: &crate::PageInput,
) -> Result<Vec<Translation>, Vec<ValidationIssue>> {
    let mut jp_by_id: std::collections::BTreeMap<i64, String> = std::collections::BTreeMap::new();
    for r in &input.regions {
        jp_by_id.insert(r.id, r.jp.clone());
    }
    let expected: Vec<i64> = input.regions.iter().map(|r| r.id).collect();
    validate_response_inner(content, &expected, &jp_by_id, true)
}

fn validate_response_inner(
    content: &str,
    expected_ids: &[i64],
    jp_by_id: &std::collections::BTreeMap<i64, String>,
    jp_aware: bool,
) -> Result<Vec<Translation>, Vec<ValidationIssue>> {
    let json_str = extract_json(content).ok_or_else(|| {
        vec![ValidationIssue::InvalidJson(
            "response is not JSON (explanation or non-fenced text present)".to_string(),
        )]
    })?;

    let parsed: TranslationResponse = serde_json::from_str(json_str)
        .map_err(|e| vec![ValidationIssue::InvalidJson(e.to_string())])?;

    let mut issues: Vec<ValidationIssue> = Vec::new();
    let mut seen: std::collections::BTreeSet<i64> = std::collections::BTreeSet::new();
    let mut by_id: std::collections::BTreeMap<i64, String> = std::collections::BTreeMap::new();

    for item in &parsed.translations {
        if seen.contains(&item.id) {
            issues.push(ValidationIssue::DuplicateId(item.id));
            continue;
        }
        seen.insert(item.id);
        by_id.insert(item.id, item.ko.clone());
    }

    let expected_set: std::collections::BTreeSet<i64> = expected_ids.iter().copied().collect();
    for id in expected_ids {
        if !by_id.contains_key(id) {
            issues.push(ValidationIssue::MissingId(*id));
        }
    }
    for id in by_id.keys() {
        if !expected_set.contains(id) {
            issues.push(ValidationIssue::UnexpectedId(*id));
        }
    }

    for id in expected_ids {
        if let Some(ko_raw) = by_id.get(id) {
            let ko = ko_raw.trim().to_string();
            if ko.is_empty() {
                issues.push(ValidationIssue::EmptyTranslation(*id));
                continue;
            }
            if has_japanese_kana(&ko) {
                issues.push(ValidationIssue::JapaneseRemains {
                    id: *id,
                    text: ko.clone(),
                });
            }
            if has_chinese_mix(&ko) {
                issues.push(ValidationIssue::ChineseMix {
                    id: *id,
                    text: ko.clone(),
                });
            }
            let jp_for_limit = if jp_aware {
                jp_by_id.get(id).map(String::as_str).unwrap_or(" ")
            } else {
                " " // 1 char => floor limit 80
            };
            if let Some(issue) = validate_length(*id, &ko, jp_for_limit) {
                issues.push(issue);
            }
            if is_refusal_or_explanation(&ko) {
                issues.push(ValidationIssue::RefusalOrExplanation {
                    id: *id,
                    text: ko.clone(),
                });
            }
        }
    }

    if !issues.is_empty() {
        let mut uniq: Vec<ValidationIssue> = Vec::new();
        for issue in issues {
            if !uniq.contains(&issue) {
                uniq.push(issue);
            }
        }
        return Err(uniq);
    }

    let mut out: Vec<Translation> = Vec::with_capacity(expected_ids.len());
    for id in expected_ids {
        if let Some(ko_raw) = by_id.get(id) {
            out.push(Translation {
                id: *id,
                ko: ko_raw.trim().to_string(),
            });
        }
    }
    Ok(out)
}

/// JP-aware length validation used by `translate_page`.
pub fn validate_length(id: i64, ko: &str, jp: &str) -> Option<ValidationIssue> {
    let ko_len = ko.chars().count();
    let jp_len = jp.chars().count().max(1);
    let limit = 80usize.max(jp_len.saturating_mul(6));
    if ko_len > limit {
        Some(ValidationIssue::TooLong { id, len: ko_len })
    } else {
        None
    }
}

/// Extract JSON payload from model content.
/// Accepts surrounding whitespace and an optional ```json ... ``` fence.
/// Returns None if there is non-whitespace/non-fence explanatory text outside JSON.
fn extract_json(content: &str) -> Option<&str> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return None;
    }
    // fenced code block
    if let Some(rest) = trimmed.strip_prefix("```") {
        // allow ```json or ```JSON or ```
        let rest = rest.trim_start_matches(|c: char| c != '\n' && c != '\r');
        let rest = rest
            .strip_prefix("\r\n")
            .or_else(|| rest.strip_prefix('\n'))
            .unwrap_or(rest);
        // find closing fence
        if let Some(end) = rest.rfind("```") {
            let inner = rest[..end].trim();
            if inner.is_empty() {
                return None;
            }
            // ensure nothing meaningful after closing fence
            let after = rest[end + 3..].trim();
            if !after.is_empty() {
                return None;
            }
            return Some(inner);
        }
        return None;
    }

    // no fence: content must start with '{' or '[' and be JSON only
    let first = trimmed.chars().next()?;
    if first != '{' && first != '[' {
        return None;
    }
    // find the matching end by scanning for last } or ]
    let (open, close) = if first == '{' { ('{', '}') } else { ('[', ']') };
    let _ = open;
    let last_pos = trimmed.rfind(close)?;
    let candidate = &trimmed[..=last_pos];
    let after = trimmed[last_pos + close.len_utf8()..].trim();
    if !after.is_empty() {
        return None;
    }
    Some(candidate)
}

fn has_japanese_kana(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c,
            '\u{3040}'..='\u{309F}' | // Hiragana
            '\u{30A0}'..='\u{30FF}' | // Katakana
            '\u{31F0}'..='\u{31FF}' | // Katakana Phonetic Extensions
            '\u{FF65}'..='\u{FF9F}'   // Halfwidth Katakana
        )
    })
}

fn is_cjk_unified(c: char) -> bool {
    matches!(c,
        '\u{3400}'..='\u{4DBF}' |   // CJK Unified Ideographs Extension A
        '\u{4E00}'..='\u{9FFF}' |   // CJK Unified Ideographs
        '\u{F900}'..='\u{FAFF}' |   // CJK Compatibility Ideographs
        '\u{20000}'..='\u{2A6DF}' | // CJK Unified Ideographs Extension B
        '\u{2A700}'..='\u{2B73F}' | // Extension C
        '\u{2B740}'..='\u{2B81F}' | // Extension D
        '\u{2B820}'..='\u{2CEAF}' | // Extension E
        '\u{2CEB0}'..='\u{2EBEF}'   // Extension F
    )
}

fn is_hangul_syllable(c: char) -> bool {
    matches!(c, '\u{AC00}'..='\u{D7A3}')
}

fn has_chinese_mix(s: &str) -> bool {
    let mut hanja = 0usize;
    let mut hangul = 0usize;
    for c in s.chars() {
        if is_hangul_syllable(c) {
            hangul += 1;
        } else if is_cjk_unified(c) {
            hanja += 1;
        }
    }
    if hanja == 0 {
        return false;
    }
    if hangul == 0 {
        return true;
    }
    // Contract: hanja count > 0 and hanja count >= 25% of hangul count.
    hanja * 100 >= hangul * 25
}

fn is_refusal_or_explanation(s: &str) -> bool {
    let trimmed = s.trim();
    if is_explanation_start(trimmed) {
        return true;
    }
    // A newline alone does not make a translation an explanation.
    // Only lines that look like explanations do.
    for line in trimmed.split('\n') {
        if is_explanation_start(line.trim()) {
            return true;
        }
    }
    false
}

fn is_explanation_start(t: &str) -> bool {
    let lower = t.to_lowercase();
    let prefixes = [
        "번역:",
        "번역 :",
        "translation:",
        "translation :",
        "해설:",
        "해설 :",
        "다음은",
        "here is",
        "here's",
        "sure",
        "i can",
        "i'll",
    ];
    if prefixes.iter().any(|p| lower.starts_with(p)) {
        return true;
    }
    // Korean explanation sentences such as "설명입니다".
    t.starts_with("설명") || t.starts_with("설명은")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_plain_json() {
        let c = r#"{"translations":[{"id":0,"ko":"안녕"}]}"#;
        assert!(extract_json(c).is_some());
    }

    #[test]
    fn extract_fenced_json() {
        let c = "```json\n{\"translations\":[{\"id\":0,\"ko\":\"안녕\"}]}\n```";
        assert_eq!(
            extract_json(c),
            Some("{\"translations\":[{\"id\":0,\"ko\":\"안녕\"}]}")
        );
    }

    #[test]
    fn reject_prefixed_text() {
        let c = "Here is the translation:\n{\"translations\":[]}";
        assert!(extract_json(c).is_none());
    }

    #[test]
    fn detect_kana() {
        assert!(has_japanese_kana("안녕 こんにちは"));
        assert!(has_japanese_kana("カタカナ"));
        assert!(!has_japanese_kana("안녕하세요!"));
    }

    #[test]
    fn detect_chinese_mix() {
        // pure hanja, no hangul -> mix
        assert!(has_chinese_mix("你好世界"));
        // 1 hanja vs 4 hangul = exactly 25% -> contract "25% 이상" -> mix
        assert!(has_chinese_mix("안녕하세你"));
        // 2 hanja vs 4 hangul = 50% -> mix
        assert!(has_chinese_mix("안녕하세你好"));
        // all hangul
        assert!(!has_chinese_mix("안녕하세요"));
    }

    #[test]
    fn detect_chinese_mix_below_25_percent_is_not_mix() {
        // 1 hanja vs 5 hangul = 20% < 25%
        assert!(!has_chinese_mix("안녕하세요你"));
    }

    #[test]
    fn is_refusal_or_explanation_allows_legit_multiline() {
        // A newline alone does not make a translation an explanation.
        assert!(!is_refusal_or_explanation("안녕.\n좋은 아침이야."));
        assert!(!is_refusal_or_explanation("안녕하세요"));
    }

    #[test]
    fn is_refusal_or_explanation_rejects_multiline_explanation() {
        assert!(is_refusal_or_explanation("도망쳐\n설명입니다"));
        assert!(is_refusal_or_explanation("도망쳐\n설명: 이전 응답은 설명입니다"));
    }

    #[test]
    fn validate_accepts_multiline_translation_without_explanation() {
        let content = r#"{"translations":[{"id":0,"ko":"안녕.\n좋은 아침이야."}]}"#;
        let got = validate_response(content, &[0]);
        assert!(got.is_ok(), "multiline translation without explanation should pass: {:?}", got.err());
    }

    #[test]
    fn validate_response_for_input_accepts_multiline_translation_without_explanation() {
        let input = crate::PageInput {
            regions: vec![crate::RegionInput {
                id: 0,
                jp: "こんにちは".to_string(),
                class: "speech".to_string(),
            }],
            glossary: Vec::new(),
            previous: Vec::new(),
        };
        let content = r#"{"translations":[{"id":0,"ko":"안녕.\n좋은 아침이야."}]}"#;
        let got = validate_response_for_input(content, &input);
        assert!(
            got.is_ok(),
            "multiline translation without explanation should pass: {:?}",
            got.err()
        );
    }

    #[test]
    fn validate_rejects_multiline_explanatory_translation() {
        let content = r#"{"translations":[{"id":0,"ko":"도망쳐\n설명입니다"}]}"#;
        let err = validate_response(content, &[0]).unwrap_err();
        assert!(err
            .iter()
            .any(|e| matches!(e, ValidationIssue::RefusalOrExplanation { .. })));
    }

    #[test]
    fn validate_flags_exact_threshold_chinese_mix() {
        // 1 hanja vs 4 hangul = exactly 25% -> contract "25% 이상" -> ChineseMix
        let content = r#"{"translations":[{"id":0,"ko":"안녕하세你"}]}"#;
        let err = validate_response(content, &[0]).unwrap_err();
        assert!(err
            .iter()
            .any(|e| matches!(e, ValidationIssue::ChineseMix { .. })));
    }
}
