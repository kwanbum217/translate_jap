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
    JapaneseRemains {
        id: i64,
        text: String,
    },
    ChineseMix {
        id: i64,
        text: String,
    },
    TooLong {
        id: i64,
        len: usize,
    },
    RefusalOrExplanation {
        id: i64,
        text: String,
    },
    /// An ASCII Latin word of 4+ letters left in the Korean text (`exposed`, `kadar`).
    LatinRemains {
        id: i64,
        text: String,
    },
    NumberMismatch {
        id: i64,
        text: String,
    },
    /// Decoder garbage in the Korean text: a raw byte-fallback token (`<0xED>`) or an
    /// isolated Hangul jamo that is not laughter/crying (`ㅆ` standing in for `っ`).
    GarbledText {
        id: i64,
        text: String,
    },
    GlossaryMismatch {
        id: i64,
        term: String,
    },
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
            ValidationIssue::LatinRemains { id, text } => {
                write!(f, "latin remains in id {id}: {text}")
            }
            ValidationIssue::NumberMismatch { id, text } => {
                write!(f, "number mismatch in id {id}: {text}")
            }
            ValidationIssue::GarbledText { id, text } => {
                write!(f, "garbled text in id {id}: {text}")
            }
            ValidationIssue::GlossaryMismatch { id, term } => {
                write!(f, "glossary term missing in id {id}: {term}")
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
    validate_response_inner(content, expected_ids, &empty, &[])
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
    validate_response_inner(content, &expected, &jp_by_id, &input.glossary)
}

fn validate_response_inner(
    content: &str,
    expected_ids: &[i64],
    jp_by_id: &std::collections::BTreeMap<i64, String>,
    glossary: &[crate::GlossaryItem],
) -> Result<Vec<Translation>, Vec<ValidationIssue>> {
    let v = validate_partial(content, expected_ids, jp_by_id, glossary, true);
    if !v.issues.is_empty() {
        return Err(v.issues);
    }
    Ok(expected_ids
        .iter()
        .filter_map(|id| {
            v.accepted.get(id).map(|ko| Translation {
                id: *id,
                ko: ko.clone(),
            })
        })
        .collect())
}

/// Result of validating a response against a set of requested ids.
///
/// `accepted` holds only the ids that passed every per-id check; `issues` holds
/// every problem found, so a caller can keep the accepted translations and
/// re-translate just the rest.
pub(crate) struct PartialValidation {
    pub accepted: std::collections::BTreeMap<i64, String>,
    pub issues: Vec<ValidationIssue>,
}

fn parse_translations(content: &str) -> Result<Vec<Translation>, Vec<ValidationIssue>> {
    let json_str = extract_json(content).ok_or_else(|| {
        vec![ValidationIssue::InvalidJson(
            "response has no JSON object with a translations field".to_string(),
        )]
    })?;
    let parsed: TranslationResponse = serde_json::from_str(&json_str)
        .map_err(|e| vec![ValidationIssue::InvalidJson(e.to_string())])?;
    Ok(parsed.translations)
}

/// Best-effort `id -> ko` map from a raw model answer.
///
/// Used to show a rescue request the translation the model already produced and
/// must not repeat. Duplicates keep the first occurrence; unparseable content
/// yields an empty map (the rescue still runs with the issue hints).
pub(crate) fn translations_by_id(content: &str) -> std::collections::BTreeMap<i64, String> {
    let mut out = std::collections::BTreeMap::new();
    if let Ok(items) = parse_translations(content) {
        for item in items {
            out.entry(item.id).or_insert(item.ko);
        }
    }
    out
}

/// Validate `content` against `requested_ids` and report what can be kept.
///
/// A requested id is accepted only when it is present exactly once and passes
/// the empty/kana/hanja/length/refusal checks. `report_unexpected` controls
/// whether ids outside `requested_ids` are reported: full-page validation wants
/// that, partial retranslation responses ignore them (only requested ids are
/// merged).
pub(crate) fn validate_partial(
    content: &str,
    requested_ids: &[i64],
    jp_by_id: &std::collections::BTreeMap<i64, String>,
    glossary: &[crate::GlossaryItem],
    report_unexpected: bool,
) -> PartialValidation {
    let items = match parse_translations(content) {
        Ok(items) => items,
        Err(issues) => {
            return PartialValidation {
                accepted: std::collections::BTreeMap::new(),
                issues,
            };
        }
    };

    let mut issues: Vec<ValidationIssue> = Vec::new();
    let mut by_id: std::collections::BTreeMap<i64, String> = std::collections::BTreeMap::new();
    let mut duplicated: std::collections::BTreeSet<i64> = std::collections::BTreeSet::new();
    for item in &items {
        if by_id.contains_key(&item.id) {
            issues.push(ValidationIssue::DuplicateId(item.id));
            duplicated.insert(item.id);
            continue;
        }
        by_id.insert(item.id, item.ko.clone());
    }

    let requested_set: std::collections::BTreeSet<i64> = requested_ids.iter().copied().collect();
    for id in requested_ids {
        if !by_id.contains_key(id) {
            issues.push(ValidationIssue::MissingId(*id));
        }
    }
    if report_unexpected {
        for id in by_id.keys() {
            if !requested_set.contains(id) {
                issues.push(ValidationIssue::UnexpectedId(*id));
            }
        }
    }

    let mut accepted: std::collections::BTreeMap<i64, String> = std::collections::BTreeMap::new();
    for id in requested_ids {
        let Some(ko_raw) = by_id.get(id) else {
            continue;
        };
        let mut bad = duplicated.contains(id);
        let ko = normalize_ko_text(ko_raw.trim());
        if ko.is_empty() {
            issues.push(ValidationIssue::EmptyTranslation(*id));
            continue;
        }
        if has_japanese_kana(&ko) {
            issues.push(ValidationIssue::JapaneseRemains {
                id: *id,
                text: ko.clone(),
            });
            bad = true;
        }
        if has_chinese_mix(&ko) {
            issues.push(ValidationIssue::ChineseMix {
                id: *id,
                text: ko.clone(),
            });
            bad = true;
        }
        if has_garbled_text(&ko) {
            issues.push(ValidationIssue::GarbledText {
                id: *id,
                text: ko.clone(),
            });
            bad = true;
        }
        if has_latin_remains(&ko) {
            issues.push(ValidationIssue::LatinRemains {
                id: *id,
                text: ko.clone(),
            });
            bad = true;
        }
        if let Some(jp) = jp_by_id.get(id) {
            let source_numbers = digit_sequences(jp);
            if !source_numbers.is_empty() && !numbers_preserved(&source_numbers, &ko) {
                issues.push(ValidationIssue::NumberMismatch {
                    id: *id,
                    text: ko.clone(),
                });
                bad = true;
            }
            for item in glossary
                .iter()
                .filter(|g| !g.src.is_empty() && jp.contains(&g.src))
            {
                if !item.dst.is_empty() && !ko.contains(&item.dst) {
                    issues.push(ValidationIssue::GlossaryMismatch {
                        id: *id,
                        term: item.dst.clone(),
                    });
                    bad = true;
                }
            }
        }
        // 1 char => floor limit 80 when the JP text is unknown.
        let jp_for_limit = jp_by_id.get(id).map(String::as_str).unwrap_or(" ");
        if let Some(issue) = validate_length(*id, &ko, jp_for_limit) {
            issues.push(issue);
            bad = true;
        }
        if is_refusal_or_explanation(&ko) {
            issues.push(ValidationIssue::RefusalOrExplanation {
                id: *id,
                text: ko.clone(),
            });
            bad = true;
        }
        if !bad {
            accepted.insert(*id, ko);
        }
    }

    let mut uniq: Vec<ValidationIssue> = Vec::new();
    for issue in issues {
        if !uniq.contains(&issue) {
            uniq.push(issue);
        }
    }
    PartialValidation {
        accepted,
        issues: uniq,
    }
}

/// Normalize known Japanese typography artifacts while preserving intentional Korean
/// punctuation, ASCII ellipses, symbols, digits, Latin abbreviations, and other text.
/// Two or more Japanese middle dots become `…`; a single one becomes `·`. A prolonged
/// sound mark adjacent to Hangul and isolated Japanese small kana artifacts are removed.
/// Number validation compares digit sequences (ASCII/fullwidth digits normalized to ASCII) and
/// accepts Korean numeral words for 0..=99; Japanese small kana artifacts are stripped.
pub(crate) fn normalize_ko_text(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if is_small_japanese_kana(chars[i]) {
            i += 1;
            continue;
        }
        if chars[i] == '・' {
            let start = i;
            while i < chars.len() && chars[i] == '・' {
                i += 1;
            }
            out.push_str(if i - start >= 2 { "…" } else { "·" });
            continue;
        }
        if chars[i] == 'ー' {
            let mut before = i;
            while before > 0 && chars[before - 1] == 'ー' {
                before -= 1;
            }
            let mut after = i + 1;
            while after < chars.len() && chars[after] == 'ー' {
                after += 1;
            }
            let prev = before > 0 && is_hangul(chars[before - 1]);
            let next = after < chars.len() && is_hangul(chars[after]);
            if prev || next {
                i += 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    while out.contains("  ") {
        out = out.replace("  ", " ");
    }
    out
}

fn is_small_japanese_kana(c: char) -> bool {
    matches!(
        c,
        'っ' | 'ッ'
            | 'ぁ'
            | 'ぃ'
            | 'ぅ'
            | 'ぇ'
            | 'ぉ'
            | 'ゃ'
            | 'ゅ'
            | 'ょ'
            | 'ゎ'
            | 'ァ'
            | 'ィ'
            | 'ゥ'
            | 'ェ'
            | 'ォ'
            | 'ャ'
            | 'ュ'
            | 'ョ'
            | 'ヮ'
            | 'ヵ'
            | 'ヶ'
    )
}

fn is_hangul(c: char) -> bool {
    matches!(c, '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}' | '\u{ac00}'..='\u{d7af}')
}

fn digit_sequences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for c in text.chars() {
        let digit = match c {
            '0'..='9' => Some(c),
            '\u{ff10}'..='\u{ff19}' => char::from_u32(c as u32 - 0xff10 + '0' as u32),
            _ => None,
        };
        if let Some(d) = digit {
            current.push(d);
        } else if !current.is_empty() {
            out.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// Accept identical digit sequences, or Korean cardinal forms for values 0..=99.
/// Values above 99 require the original digit sequence; Korean numeral parsing is
/// intentionally bounded to avoid accepting ambiguous or incomplete expressions.
fn numbers_preserved(source: &[String], ko: &str) -> bool {
    let translated = digit_sequences(ko);
    if translated == source {
        return true;
    }
    if !translated.is_empty() || source.len() != 1 {
        return false;
    }
    let Ok(value) = source[0].parse::<u16>() else {
        return false;
    };
    value <= 99
        && korean_number_forms(value)
            .iter()
            .any(|form| ko.contains(form))
}

fn korean_number_forms(value: u16) -> Vec<String> {
    const SINO: [&str; 10] = ["영", "일", "이", "삼", "사", "오", "육", "칠", "팔", "구"];
    const NATIVE: [&str; 10] = [
        "", "하나", "둘", "셋", "넷", "다섯", "여섯", "일곱", "여덟", "아홉",
    ];
    const COUNTER: [&str; 10] = [
        "", "한", "두", "세", "네", "다섯", "여섯", "일곱", "여덟", "아홉",
    ];
    const TENS: [&str; 10] = [
        "", "열", "스물", "서른", "마흔", "쉰", "예순", "일흔", "여든", "아흔",
    ];
    let mut forms = Vec::new();
    let n = value as usize;
    if value == 0 {
        forms.extend(["영".to_string(), "공".to_string()]);
    } else if value < 10 {
        forms.extend([
            NATIVE[n].to_string(),
            COUNTER[n].to_string(),
            SINO[n].to_string(),
        ]);
    } else if value == 10 {
        forms.extend(["열".into(), "십".into()]);
    } else if value < 20 {
        let one = n % 10;
        forms.push(format!("열{}", COUNTER[one]));
        forms.push(format!("십{}", SINO[one]));
        if one == 2 {
            forms.push("열둘".into());
        }
        if one == 3 {
            forms.push("열셋".into());
        }
        if one == 4 {
            forms.push("열넷".into());
        }
    } else {
        let tens = n / 10;
        let ones = n % 10;
        forms.push(format!("{}{}", TENS[tens], COUNTER[ones]));
        forms.push(format!("{}{}", TENS[tens], NATIVE[ones]));
        if ones == 0 {
            forms.push(TENS[tens].into());
        }
        forms.push(format!(
            "{}십{}",
            if tens == 1 { "" } else { SINO[tens] },
            SINO[ones]
        ));
        if ones == 0 {
            forms.push(format!("{}십", if tens == 1 { "" } else { SINO[tens] }));
        }
    }
    forms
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

/// Extract the JSON payload from model content.
///
/// Every `{` in the content is tried as a possible object start, so prose before or
/// after the JSON, a ```json fence, stray quotes or unmatched braces in the explanation
/// do not prevent extraction. A candidate is a balanced object (string- and
/// escape-aware) that parses as JSON and has a top-level `"translations"` key; the
/// first such object wins. If none exists and the whole content is itself a JSON
/// object or array, it is returned unchanged so the caller reports the schema error.
/// Otherwise returns None.
fn extract_json(content: &str) -> Option<String> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return None;
    }

    for (start, _) in trimmed.match_indices('{') {
        let Some(end) = balanced_end(trimmed, start) else {
            continue;
        };
        let candidate = &trimmed[start..end];
        if let Ok(serde_json::Value::Object(map)) =
            serde_json::from_str::<serde_json::Value>(candidate)
        {
            if map.contains_key("translations") {
                return Some(candidate.to_string());
            }
        }
    }

    if (trimmed.starts_with('{') || trimmed.starts_with('['))
        && serde_json::from_str::<serde::de::IgnoredAny>(trimmed).is_ok()
    {
        return Some(trimmed.to_string());
    }
    None
}

/// Byte index just past the bracket that closes the one opened at `start`.
/// `start` must point at a `{`. Tracks `{`/`[` nesting and skips string literals
/// with backslash escapes. Returns None if the bracket never closes.
fn balanced_end(s: &str, start: usize) -> Option<usize> {
    let mut depth: usize = 0;
    let mut in_string = false;
    let mut escape = false;
    for (offset, ch) in s[start..].char_indices() {
        if in_string {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' | '[' => depth += 1,
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(start + offset + ch.len_utf8());
                }
            }
            _ => {}
        }
    }
    None
}

/// Characters in `issue.text` that triggered the issue: phonetic kana for
/// [`ValidationIssue::JapaneseRemains`], CJK ideographs for
/// [`ValidationIssue::ChineseMix`]. Each occurrence is listed in order, so a
/// repeated character appears repeatedly. Empty for issues without text.
pub(crate) fn offending_chars(issue: &ValidationIssue) -> Vec<char> {
    match issue {
        ValidationIssue::JapaneseRemains { text, .. } => {
            text.chars().filter(|c| is_japanese_kana(*c)).collect()
        }
        ValidationIssue::ChineseMix { text, .. } => {
            text.chars().filter(|c| is_cjk_unified(*c)).collect()
        }
        _ => Vec::new(),
    }
}

fn has_japanese_kana(s: &str) -> bool {
    s.chars().any(is_japanese_kana)
}

fn is_japanese_kana(c: char) -> bool {
    matches!(c,
        // Hiragana: U+3041..=U+3096 (excluding U+3040 unassigned, U+3097..U+309F archaic/iteration marks)
        '\u{3041}'..='\u{3096}' |
        // Katakana: U+30A1..=U+30FA (excluding U+30A0, U+30FB middle dot, U+30FC prolonged sound, U+30FD..U+30FF symbols)
        '\u{30A1}'..='\u{30FA}' |
        // Katakana Phonetic Extensions: U+31F0..=U+31FF
        '\u{31F0}'..='\u{31FF}' |
        // Halfwidth Katakana: U+FF66..=U+FF9D (excluding U+FF61..U+FF65 halfwidth punctuation)
        '\u{FF66}'..='\u{FF9D}'
    )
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

/// Contract: any CJK Unified ideograph (one or more) is a `ChineseMix` rejection,
/// regardless of how much Hangul surrounds it. The former 25% ratio threshold let
/// hanja words inside long Korean sentences through (review4 residuals).
fn has_chinese_mix(s: &str) -> bool {
    s.chars().any(is_cjk_unified)
}

/// Hangul jamo that are real Korean text when standing alone: laughter (`ㅋ`, `ㅎ`),
/// crying (`ㅠ`, `ㅜ`) and the stretch vowel `ㅡ`.
const ALLOWED_JAMO: [char; 5] = ['ㅋ', 'ㅎ', 'ㅠ', 'ㅜ', 'ㅡ'];

/// True for a raw byte-fallback token (`<0xED>`: `<0x`, two hex digits, `>`).
fn contains_byte_token(s: &str) -> bool {
    let b = s.as_bytes();
    b.windows(6).any(|w| {
        w[0] == b'<'
            && w[1] == b'0'
            && (w[2] == b'x' || w[2] == b'X')
            && w[3].is_ascii_hexdigit()
            && w[4].is_ascii_hexdigit()
            && w[5] == b'>'
    })
}

/// Contract: byte-fallback tokens and compatibility jamo (U+3131..=U+318E) other than
/// [`ALLOWED_JAMO`] are decoder garbage and rejected as `GarbledText`.
fn has_garbled_text(s: &str) -> bool {
    contains_byte_token(s)
        || s.chars()
            .any(|c| ('\u{3131}'..='\u{318E}').contains(&c) && !ALLOWED_JAMO.contains(&c))
}

/// Shortest ASCII letter run that counts as a Latin word left in a translation.
/// Shorter tokens (`OK`, `TV`, `A1`) are deliberate abbreviations and stay allowed.
const LATIN_WORD_MIN_LEN: usize = 4;

/// ASCII letter runs of at least [`LATIN_WORD_MIN_LEN`] letters, in order.
///
/// A word is a maximal run of ASCII letters: any other character (hangul, digit,
/// space, punctuation, `-`, `'`, `/`, `.`) ends it. So `exposed.` and `(hehe)`
/// give `exposed` and `hehe`, `well-known` gives `well` and `known`, `don't` gives
/// nothing (`don` and `t` are short), and `A1B2` gives nothing. Case does not matter.
fn latin_words(s: &str) -> Vec<&str> {
    s.split(|c: char| !c.is_ascii_alphabetic())
        .filter(|w| w.len() >= LATIN_WORD_MIN_LEN)
        .collect()
}

fn has_latin_remains(s: &str) -> bool {
    !latin_words(s).is_empty()
}

/// The Latin words that triggered a [`ValidationIssue::LatinRemains`], in order with
/// duplicates. Empty for every other issue.
pub(crate) fn offending_latin_words(issue: &ValidationIssue) -> Vec<String> {
    match issue {
        ValidationIssue::LatinRemains { text, .. } => {
            latin_words(text).into_iter().map(str::to_string).collect()
        }
        _ => Vec::new(),
    }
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
    fn korean_typography_normalization_contract_table() {
        let cases = [
            ("야・・・똥・・・", "야…똥…"),
            ("좋아ー♪", "좋아♪"),
            ("우와ーー", "우와"),
            ("어…", "어…"),
            ("♪♡…", "♪♡…"),
            ("......", "......"),
            ("숫자 33, ２ OK A1", "숫자 33, ２ OK A1"),
            ("・", "·"),
            ("", ""),
        ];
        for (source, expected) in cases {
            assert_eq!(normalize_ko_text(source), expected, "source={source:?}");
        }
        for (source, _) in cases {
            assert_eq!(
                normalize_ko_text(&normalize_ko_text(source)),
                normalize_ko_text(source)
            );
        }
    }

    #[test]
    fn removes_small_tsu_and_small_a_from_korean_translation_artifacts() {
        let cases = [
            (
                "둘 다... 함께... 있잖아... っ♡",
                "둘 다... 함께... 있잖아... ♡",
            ),
            (
                "정말... 건강하고... っ대단한... 거... ♡",
                "정말... 건강하고... 대단한... 거... ♡",
            ),
            ("모우... っ 안 돼요 っ♡", "모우... 안 돼요 ♡"),
            ("도…ッ 어떻게…했ッ…!?", "도… 어떻게…했…!?"),
            ("하ぁ", "하"),
        ];
        for (source, expected) in cases {
            let normalized = normalize_ko_text(source);
            assert_eq!(normalized, expected, "source={source:?}");
            assert!(!has_japanese_kana(&normalized), "source={source:?}");
            let json = format!(
                r#"{{"translations":[{{"id":0,"ko":{}}}]}}"#,
                serde_json::to_string(source).unwrap()
            );
            assert!(validate_response(&json, &[0]).is_ok(), "source={source:?}");
            assert_eq!(normalize_ko_text(&normalized), normalized);
        }
    }

    fn garbled_issue(source: &str) -> bool {
        let json = format!(
            r#"{{"translations":[{{"id":0,"ko":{}}}]}}"#,
            serde_json::to_string(source).unwrap()
        );
        matches!(validate_response(&json, &[0]), Err(issues) if issues.iter().any(|i| matches!(i, ValidationIssue::GarbledText { id: 0, .. })))
    }

    #[test]
    fn rejects_byte_fallback_tokens_as_garbled_text() {
        for source in [
            "암<0xED><0x87><0x98>지가 효과가 좋았나♪",
            "<0xE3>",
            "발정기 암<0xed><0x87><0x98>지잖아♪",
        ] {
            assert!(garbled_issue(source), "source={source:?}");
        }
    }

    #[test]
    fn rejects_isolated_hangul_jamo_other_than_laughter_and_crying() {
        for source in ["이...거...ㅆ...", "야...ㅆ...다...ㅆ...", "어ㅏ", "ㄱ"] {
            assert!(garbled_issue(source), "source={source:?}");
        }
    }

    #[test]
    fn allows_laughter_crying_jamo_and_plain_hangul() {
        for source in [
            "ㅋㅋㅋ 웃기네",
            "하하ㅎㅎ",
            "흑흑ㅠㅠ",
            "엉엉ㅜㅜ",
            "으ㅡ",
            "나쁜...놈...♡",
            "<b>는 태그가 아님",
            "0x1F는 숫자",
        ] {
            assert!(!garbled_issue(source), "source={source:?}");
        }
    }

    #[test]
    fn garbled_text_is_a_per_id_issue_with_display() {
        let issue = ValidationIssue::GarbledText {
            id: 3,
            text: "ㅆ".into(),
        };
        assert_eq!(issue.to_string(), "garbled text in id 3: ㅆ");
    }

    #[test]
    fn preserves_other_japanese_kana_while_removing_small_tsu() {
        for source in [
            "こんにちは",
            "ママ",
            "있잖아 こんにちは",
            "っこんにちは",
            "ママ♪",
            "カタカナ",
            "ｶﾀｶﾅ",
        ] {
            let json = format!(
                r#"{{"translations":[{{"id":0,"ko":{}}}]}}"#,
                serde_json::to_string(source).unwrap()
            );
            assert!(
                matches!(validate_response(&json, &[0]), Err(issues) if issues.iter().any(|issue| matches!(issue, ValidationIssue::JapaneseRemains { .. }))),
                "source={source:?}"
            );
        }
    }

    #[test]
    fn validation_normalizes_text_and_rejects_number_and_glossary_mismatches() {
        let mk_input = |jp: &str, glossary: Vec<crate::GlossaryItem>| crate::PageInput {
            regions: vec![crate::RegionInput {
                id: 0,
                jp: jp.into(),
                class: "speech".into(),
            }],
            glossary,
            previous: Vec::new(),
            memory: Vec::new(),
        };
        let run = |input: &crate::PageInput, ko: &str| {
            validate_response_for_input(
                &format!(
                    r#"{{"translations":[{{"id":0,"ko":{}}}]}}"#,
                    serde_json::to_string(ko).unwrap()
                ),
                input,
            )
        };
        let glossary = vec![crate::GlossaryItem {
            src: "美咲".into(),
            dst: "미사키".into(),
        }];
        assert!(run(&mk_input("美咲が来た", glossary.clone()), "미사키가 왔다").is_ok());
        assert!(
            matches!(run(&mk_input("美咲が来た", glossary), "그녀가 왔다"), Err(issues) if issues.iter().any(|i| matches!(i, ValidationIssue::GlossaryMismatch { id: 0, term } if term == "미사키")))
        );
        assert!(
            matches!(run(&mk_input("3人", vec![]), "사람"), Err(issues) if issues.iter().any(|i| matches!(i, ValidationIssue::NumberMismatch { id: 0, .. })))
        );
        assert!(run(&mk_input("3人", vec![]), "3명").is_ok());
        assert!(run(
            &mk_input("2人とも...一緒に...いるわ...ッ♡", vec![]),
            "두 사람 모두... 같이... 있는 거야... 아아♡"
        )
        .is_ok());
        assert!(run(
            &mk_input("鬼頭家の嫁でボウズ2人の母ちゃんの......ッ!", vec![]),
            "귀두가의 아내이자 두 명의 아이의 엄마인......!"
        )
        .is_ok());
        assert!(run(&mk_input("2人", vec![]), "세 사람").is_err());
        assert!(run(&mk_input("12", vec![]), "스물").is_err());
        assert!(run(&mk_input("3年", vec![]), "삼 년").is_ok());
        assert!(run(&mk_input("3年", vec![]), "년").is_err());
        assert!(run(&mk_input("２人", vec![]), "두 명").is_ok());
        assert!(run(&mk_input("人", vec![]), "사람").is_ok());
        assert!(run(&mk_input("３人", vec![]), "3명").is_ok());
        assert!(run(&mk_input("人", vec![]), "사람").is_ok());
        let normalized = run(&mk_input("歓声", vec![]), "야・・・똥・・・").unwrap();
        assert_eq!(normalized[0].ko, "야…똥…");
    }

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
            Some("{\"translations\":[{\"id\":0,\"ko\":\"안녕\"}]}".to_string())
        );
    }

    #[test]
    fn extract_json_with_prefixed_explanation() {
        // Prefixed explanation should not prevent extraction
        let c = "다음은 번역입니다:\n{\"translations\":[{\"id\":0,\"ko\":\"안녕\"}]}\n이상입니다.";
        assert_eq!(
            extract_json(c),
            Some("{\"translations\":[{\"id\":0,\"ko\":\"안녕\"}]}".to_string())
        );
    }

    #[test]
    fn extract_json_with_fenced_and_explanation() {
        // Fenced JSON with explanation before/after
        let c = "Here is the result:\n```json\n{\"translations\":[{\"id\":0,\"ko\":\"안녕\"}]}\n```\nDone.";
        assert_eq!(
            extract_json(c),
            Some("{\"translations\":[{\"id\":0,\"ko\":\"안녕\"}]}".to_string())
        );
    }

    #[test]
    fn extract_json_with_braces_in_string() {
        // JSON with braces inside string values
        let c = r#"{"translations":[{"id":0,"ko":"{not json}"}]}"#;
        assert_eq!(
            extract_json(c),
            Some(r#"{"translations":[{"id":0,"ko":"{not json}"}]}"#.to_string())
        );
    }

    #[test]
    fn extract_json_prefers_translations_object() {
        // Multiple JSON objects - should pick the one with translations
        let c = r#"{"other":1}{"translations":[{"id":0,"ko":"안녕"}]}"#;
        assert_eq!(
            extract_json(c),
            Some(r#"{"translations":[{"id":0,"ko":"안녕"}]}"#.to_string())
        );
    }

    #[test]
    fn reject_no_json() {
        // No JSON at all should return None
        let c = "This is just text with no JSON.";
        assert!(extract_json(c).is_none());
    }

    #[test]
    fn reject_prefixed_text_only_no_json() {
        // Original test: prefixed text without valid JSON structure
        let c = "Here is the translation:\n{\"translations\":[]}";
        // This should now extract the JSON since it's valid
        assert_eq!(extract_json(c), Some("{\"translations\":[]}".to_string()));
    }

    #[test]
    fn detect_kana_excludes_symbols() {
        // Non-phonetic Japanese symbols should NOT be detected as kana
        assert!(!has_japanese_kana("오오・・・")); // U+30FB (・) middle dot
        assert!(!has_japanese_kana("좋아ー♪")); // U+30FC (ー) prolonged sound, U+266A (♪)
        assert!(!has_japanese_kana("야・・・ㅁ・・・도・・・")); // U+30FB middle dots
        assert!(!has_japanese_kana("···")); // U+30FB middle dots
        assert!(!has_japanese_kana("…")); // U+2026 horizontal ellipsis
        assert!(!has_japanese_kana("♪")); // U+266A music note
        assert!(!has_japanese_kana("♡")); // U+2661 heart
        assert!(!has_japanese_kana("゠")); // U+30A0 double hyphen
        assert!(!has_japanese_kana("ヿ")); // U+30FF digraph koto

        // Actual phonetic kana SHOULD be detected
        assert!(has_japanese_kana("안녕 こんにちは")); // hiragana
        assert!(has_japanese_kana("カタカナ")); // katakana
        assert!(has_japanese_kana("ママ大好き♪")); // katakana + symbol (katakana detected)
        assert!(has_japanese_kana("아...아아...クッ♡イクッ♡♡")); // katakana
        assert!(has_japanese_kana("ｺﾝﾆﾁﾊ")); // halfwidth katakana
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
    fn detect_chinese_mix_any_hanja_is_mix() {
        // 계약 강화: 한자 1자 이상이면 한글 비율과 무관하게 ChineseMix.
        // 기존 25% 임계는 긴 문장 속 한자 단어를 통과시켰다(review4 잔존 사례).
        assert!(has_chinese_mix("안녕하세요你"));
        assert!(has_chinese_mix(
            "이렇게 거리 위에 서서 축제의人来人往을 바라보는 것도"
        ));
    }

    #[test]
    fn detect_chinese_mix_review4_residual_cases() {
        // review4 실제 잔존 문자열(검증 통과 → 강화 후 거부되어야 함)
        assert!(has_chinese_mix(
            "올해는 아버지인 키토 씨가 일 때문에 못 데려going给出的情况下... 그래서 이번엔 대신 데려줄 수 있을까... 인데..."
        ));
        assert!(has_chinese_mix(
            "이렇게 거리 위에 서서 축제의人来人往을 바라보는 것도"
        ));
        assert!(has_chinese_mix("암퇘지가效했나♪"));
        assert!(has_chinese_mix(
            "키도 집의 아내, 머리 짧아진 애俩의 엄마...!"
        ));
        assert!(has_chinese_mix("…想起来하니까 화가 나네…"));
    }

    #[test]
    fn detect_chinese_mix_allows_pure_hangul_with_symbols_and_latin() {
        // 가나 잔존 규칙·기호/숫자/라틴 처리는 유지: 이들은 한자가 아니므로 허용.
        assert!(!has_chinese_mix("안녕하세요 33번 A1 ♪ ♡ … ・・・ ー"));
        assert!(!has_chinese_mix("그래 좋아, 가자!!"));
        assert!(!has_chinese_mix("ー♪"));
    }

    #[test]
    fn detect_chinese_mix_regression_from_logs() {
        // Actual failure cases from speed-bench log
        assert!(has_chinese_mix("观望정도는...")); // hanja 观望 + hangul
        assert!(has_chinese_mix("속...衣...?")); // hanja 衣 + hangul
        assert!(has_chinese_mix("说白了就是...")); // hanja 说白了就是 + hangul
        assert!(has_chinese_mix("축제의来往을眺める")); // hanja 来往眺め + hangul
        assert!(has_chinese_mix("사과 사탕为好ー♪")); // hanja 为好 + hangul + symbols
        assert!(has_chinese_mix("그...那就是...なの?!")); // hanja 那就是 + hangul + kana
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
        assert!(is_refusal_or_explanation(
            "도망쳐\n설명: 이전 응답은 설명입니다"
        ));
    }

    #[test]
    fn validate_accepts_multiline_translation_without_explanation() {
        let content = r#"{"translations":[{"id":0,"ko":"안녕.\n좋은 아침이야."}]}"#;
        let got = validate_response(content, &[0]);
        assert!(
            got.is_ok(),
            "multiline translation without explanation should pass: {:?}",
            got.err()
        );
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
            memory: Vec::new(),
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
    fn extract_json_survives_stray_quote_in_explanation() {
        // An unbalanced quote in prose before the JSON must not swallow the object.
        let c = "He said \"hi.\n{\"translations\":[{\"id\":0,\"ko\":\"안녕\"}]}";
        assert_eq!(
            extract_json(c),
            Some("{\"translations\":[{\"id\":0,\"ko\":\"안녕\"}]}".to_string())
        );
    }

    #[test]
    fn extract_json_skips_unbalanced_brace_in_explanation() {
        // A stray '{' in prose has no matching close; the real object must still be found.
        let c = "식 { 는 아님\n{\"translations\":[{\"id\":0,\"ko\":\"안녕\"}]}";
        assert_eq!(
            extract_json(c),
            Some("{\"translations\":[{\"id\":0,\"ko\":\"안녕\"}]}".to_string())
        );
    }

    #[test]
    fn extract_json_handles_escaped_quote_and_brace_in_value() {
        let c = r#"{"translations":[{"id":0,"ko":"a\"}b"}]}"#;
        assert_eq!(extract_json(c), Some(c.to_string()));
    }

    #[test]
    fn extract_json_fenced_with_braces_in_explanation() {
        let c = "설명 {예시}\n```json\n{\"translations\":[{\"id\":0,\"ko\":\"안녕\"}]}\n```\n끝 }";
        assert_eq!(
            extract_json(c),
            Some("{\"translations\":[{\"id\":0,\"ko\":\"안녕\"}]}".to_string())
        );
    }

    #[test]
    fn extract_json_none_for_mixed_text_with_non_translation_object() {
        // Prose around a JSON object without "translations" is not a translation payload.
        let c = "설명 {\"other\":1} 끝";
        assert!(extract_json(c).is_none());
    }

    #[test]
    fn extract_json_plain_json_without_translations_is_returned_as_is() {
        // JSON-only content keeps the original fallback so the schema error surfaces.
        let c = "{\"other\":1}";
        assert_eq!(extract_json(c), Some(c.to_string()));
    }

    #[test]
    fn offending_chars_lists_hanja_in_order_with_duplicates() {
        let issue = ValidationIssue::ChineseMix {
            id: 4,
            text: "어떻든也好美......".to_string(),
        };
        assert_eq!(offending_chars(&issue), vec!['也', '好', '美']);
    }

    #[test]
    fn offending_chars_lists_each_kana_occurrence() {
        let issue = ValidationIssue::JapaneseRemains {
            id: 0,
            text: "ママ 최고♪".to_string(),
        };
        assert_eq!(offending_chars(&issue), vec!['マ', 'マ']);
    }

    #[test]
    fn offending_chars_empty_for_non_text_issues() {
        assert!(offending_chars(&ValidationIssue::MissingId(3)).is_empty());
        assert!(offending_chars(&ValidationIssue::InvalidJson("x".into())).is_empty());
        assert!(offending_chars(&ValidationIssue::TooLong { id: 1, len: 90 }).is_empty());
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

    #[test]
    fn translations_by_id_is_best_effort() {
        let got = translations_by_id(
            r#"{"translations":[{"id":1,"ko":"하나"},{"id":2,"ko":"둘"},{"id":2,"ko":"중복"}]}"#,
        );
        assert_eq!(got.get(&1).map(String::as_str), Some("하나"));
        assert_eq!(
            got.get(&2).map(String::as_str),
            Some("둘"),
            "duplicates keep the first"
        );
        assert!(translations_by_id("not json").is_empty());
        assert!(translations_by_id("").is_empty());
    }

    fn latin_issues_for(ko: &str) -> Vec<ValidationIssue> {
        let content = serde_json::json!({"translations": [{"id": 0, "ko": ko}]}).to_string();
        match validate_response(&content, &[0]) {
            Ok(_) => Vec::new(),
            Err(issues) => issues,
        }
    }

    fn has_latin_issue(issues: &[ValidationIssue]) -> bool {
        issues
            .iter()
            .any(|i| matches!(i, ValidationIssue::LatinRemains { .. }))
    }

    #[test]
    fn latin_remains_rejects_ascii_words_of_four_or_more_letters() {
        for ko in [
            "색기를 드러내서 exposed 하세요",
            "키토 씨가 kadar 해",
            "우리 together 가자",
            "효과 effect 발동",
            "hehe",
            "pampetly",
            "(hehe)",
            "exposed.",
            "ABCD",
            "Korean한글exposed",
        ] {
            let issues = latin_issues_for(ko);
            assert!(
                has_latin_issue(&issues),
                "expected LatinRemains for {ko:?}, got {issues:?}"
            );
        }
    }

    #[test]
    fn latin_remains_allows_short_tokens_digits_symbols_and_hangul() {
        for ko in [
            "좋아 OK!",
            "A1 확인",
            "TV 앞에서",
            "33번째",
            "좋아♪",
            "♡ 그래 ♡",
            "안녕, 좋은 아침이야!!",
            "A1B2 abc1d",
            "don't 그래",
            "ABC 3D",
        ] {
            let issues = latin_issues_for(ko);
            assert!(
                !has_latin_issue(&issues),
                "unexpected LatinRemains for {ko:?}: {issues:?}"
            );
        }
    }

    #[test]
    fn latin_remains_text_is_the_full_translation() {
        let ko = "색기를 드러내서 exposed 하세요";
        let issues = latin_issues_for(ko);
        assert!(
            issues.iter().any(|i| matches!(
                i,
                ValidationIssue::LatinRemains { id: 0, text } if text == ko
            )),
            "{issues:?}"
        );
    }

    #[test]
    fn latin_remains_hyphen_and_url_parts_are_checked_separately() {
        // 하이픈으로 나뉜 조각 각각을 단어로 본다: well, known 모두 4자 이상이라 거부.
        assert!(has_latin_issue(&latin_issues_for("well-known 사이")));
        // 조각이 3자 이하면 허용.
        assert!(!has_latin_issue(&latin_issues_for("A-B 사이")));
        // URL 의 "http" 조각(4자)은 거부.
        assert!(has_latin_issue(&latin_issues_for("http://kr.example 링크")));
    }

    #[test]
    fn latin_remains_display_names_id_and_text() {
        let s = ValidationIssue::LatinRemains {
            id: 20,
            text: "exposed".to_string(),
        }
        .to_string();
        assert_eq!(s, "latin remains in id 20: exposed");
    }

    #[test]
    fn offending_latin_words_lists_each_word_in_order_with_duplicates() {
        let issue = ValidationIssue::LatinRemains {
            id: 4,
            text: "exposed 하고 kadar, exposed!".to_string(),
        };
        assert_eq!(
            offending_latin_words(&issue),
            vec![
                "exposed".to_string(),
                "kadar".to_string(),
                "exposed".to_string()
            ]
        );
    }

    #[test]
    fn offending_latin_words_empty_for_short_tokens_and_other_issues() {
        let short = ValidationIssue::LatinRemains {
            id: 0,
            text: "OK A1 TV 33".to_string(),
        };
        assert!(offending_latin_words(&short).is_empty());
        let chinese = ValidationIssue::ChineseMix {
            id: 0,
            text: "你好 exposed".to_string(),
        };
        assert!(offending_latin_words(&chinese).is_empty());
    }

    #[test]
    fn offending_chars_is_empty_for_latin_remains() {
        let issue = ValidationIssue::LatinRemains {
            id: 0,
            text: "exposed".to_string(),
        };
        assert!(offending_chars(&issue).is_empty());
    }

    #[test]
    fn validate_partial_keeps_latin_id_out_of_accepted() {
        let content = r#"{"translations":[{"id":0,"ko":"좋아"},{"id":1,"ko":"together 가자"}]}"#;
        let v = validate_partial(
            content,
            &[0, 1],
            &std::collections::BTreeMap::new(),
            &[],
            true,
        );
        assert!(v.accepted.contains_key(&0));
        assert!(!v.accepted.contains_key(&1));
        assert!(v
            .issues
            .iter()
            .any(|i| matches!(i, ValidationIssue::LatinRemains { id: 1, .. })));
    }
}
