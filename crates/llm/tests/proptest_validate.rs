//! Property tests (proptest) for `translate-jap-llm` validation rules and cache keys.
//!
//! Scope note: `validate_length` (src/validate.rs) is not re-exported by the
//! crate root, and `src/` is out of scope for this task. Its rule
//! (`ko.chars().count() > max(80, jp_chars * 6)` -> `TooLong`) is exercised
//! here through `validate_response_for_input`, which applies the same
//! `validate_length` per region. The 80-char floor of `validate_length`
//! (unknown JP) is exercised through `validate_response`.

use proptest::prelude::*;

use translate_jap_llm::{
    cache_key, validate_response, validate_response_for_input, PageInput, RegionInput,
    ValidationIssue,
};

fn config() -> ProptestConfig {
    ProptestConfig::with_cases(128)
}

fn response_content(items: &[(i64, String)]) -> String {
    let arr: Vec<serde_json::Value> = items
        .iter()
        .map(|(id, ko)| serde_json::json!({"id": id, "ko": ko}))
        .collect();
    serde_json::json!({"translations": arr}).to_string()
}

// ---------------------------------------------------------------------------
// Generators
// ---------------------------------------------------------------------------

fn valid_korean_fragment() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("안녕".to_string()),
        Just("하나요".to_string()),
        Just("것입니다".to_string()),
        Just("입니다".to_string()),
        Just("합니다".to_string()),
        Just("했어요".to_string()),
        Just("좋아요".to_string()),
        Just("아주".to_string()),
        Just("매우".to_string()),
        Just("그렇습니다".to_string()),
        Just("이".to_string()),
        Just("가".to_string()),
    ]
}

fn valid_korean_text() -> impl Strategy<Value = String> {
    prop::collection::vec(valid_korean_fragment(), 1..4)
        .prop_map(|v| v.join(" "))
}

// Mixed strings covering Hangul / hiragana / katakana / hanja / ASCII.
fn mixed_text() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("한글 혼합".to_string()),
        Just("가나".to_string()),
        Just("漢字".to_string()),
        Just("abcd".to_string()),
        Just("abc".to_string()),
        Just("あア".to_string()),
        Just("exposed".to_string()),
    ]
}

// ids are drawn from 0..=20.
fn id_ko_pair() -> impl Strategy<Value = (i64, String)> {
    (0i64..21, valid_korean_text()).prop_map(|(id, ko)| (id, ko))
}

fn id_ko_list() -> impl Strategy<Value = Vec<(i64, String)>> {
    prop::collection::vec(id_ko_pair(), 1..4)
        .prop_map(|v| {
            let mut seen = std::collections::BTreeSet::new();
            v.into_iter().filter(|(id, _)| seen.insert(*id)).collect()
        })
}

fn region_text() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("逃げろ！".to_string()),
        Just("ドキドキ".to_string()),
        Just("こんにちは".to_string()),
        mixed_text(),
    ]
}

fn input_strategy() -> impl Strategy<Value = PageInput> {
    prop::collection::vec((0i64..21, region_text()), 1..4)
        .prop_map(|v| {
            let mut seen = std::collections::BTreeSet::new();
            let regions = v
                .into_iter()
                .filter(|(id, _)| seen.insert(*id))
                .map(|(id, jp)| RegionInput {
                    id,
                    jp,
                    class: "speech".into(),
                })
                .collect();
            PageInput {
                regions,
                glossary: vec![],
                previous: vec![],
            }
        })
}

// ---------------------------------------------------------------------------
// Rules ①~④: validate_response
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(config())]

    // Rule ②: 모든 id가 유효한 한국어 번역이고 id 집합이 일치하면 이슈 없음.
    #[test]
    fn validate_response_accepts_matching_id_set_with_valid_korean(pairs in id_ko_list()) {
        let expected_ids: Vec<i64> = pairs.iter().map(|(id, _)| *id).collect();
        // Response order is reversed: id order must not matter.
        let mut items: Vec<(i64, String)> = pairs.clone();
        items.reverse();
        let content = response_content(&items);
        match validate_response(&content, &expected_ids) {
            Ok(translations) => {
                prop_assert_eq!(translations.len(), expected_ids.len());
                for (t, (id, ko)) in translations.iter().zip(pairs.iter()) {
                    prop_assert_eq!(t.id, *id);
                    prop_assert_eq!(&t.ko, ko.trim());
                }
            }
            Err(issues) => {
                panic!("expected Ok for matching id set with valid Korean, got issues: {issues:?}");
            }
        }
    }

    #[test]
    fn validate_response_rejects_missing_id(pairs in id_ko_list()) {
        let mut items: Vec<(i64, String)> = pairs.clone();
        let missing_id = items.pop().expect("id list is non-empty").0;
        let content = response_content(&items);
        let expected_ids: Vec<i64> = pairs.iter().map(|(id, _)| *id).collect();
        match validate_response(&content, &expected_ids) {
            Ok(_) => panic!("missing id {missing_id} must be rejected"),
            Err(issues) => {
                prop_assert!(
                    issues.iter().any(|i| matches!(i, ValidationIssue::MissingId(id) if *id == missing_id)),
                    "expected MissingId({missing_id}), got {issues:?}"
                );
            }
        }
    }

    #[test]
    fn validate_response_rejects_duplicate_id(pairs in id_ko_list()) {
        let expected_ids: Vec<i64> = pairs.iter().map(|(id, _)| *id).collect();
        let mut items: Vec<(i64, String)> = pairs.clone();
        let (dup_id, dup_ko) = items[0].clone();
        items.push((dup_id, dup_ko));
        let content = response_content(&items);
        match validate_response(&content, &expected_ids) {
            Ok(_) => panic!("duplicate id {dup_id} must be rejected"),
            Err(issues) => {
                prop_assert!(
                    issues.iter().any(|i| matches!(i, ValidationIssue::DuplicateId(id) if *id == dup_id)),
                    "expected DuplicateId({dup_id}), got {issues:?}"
                );
            }
        }
    }

    #[test]
    fn validate_response_rejects_unexpected_id(pairs in id_ko_list()) {
        let expected_ids: Vec<i64> = pairs.iter().map(|(id, _)| *id).collect();
        let mut items: Vec<(i64, String)> = pairs.clone();
        let extra_id = (0i64..21)
            .find(|i| !expected_ids.contains(i))
            .expect("id space 0..=20 has an unused id");
        items.push((extra_id, "안녕".to_string()));
        let content = response_content(&items);
        match validate_response(&content, &expected_ids) {
            Ok(_) => panic!("unexpected id {extra_id} must be rejected"),
            Err(issues) => {
                prop_assert!(
                    issues.iter().any(|i| matches!(i, ValidationIssue::UnexpectedId(id) if *id == extra_id)),
                    "expected UnexpectedId({extra_id}), got {issues:?}"
                );
            }
        }
    }

    #[test]
    fn validate_response_rejects_japanese_kana_in_translation(pairs in id_ko_list()) {
        let expected_ids: Vec<i64> = pairs.iter().map(|(id, _)| *id).collect();
        let mut items: Vec<(i64, String)> = pairs.clone();
        let (id, _) = items[0].clone();
        items[0].1 = "こんにちは".to_string();
        let content = response_content(&items);
        match validate_response(&content, &expected_ids) {
            Ok(_) => panic!("kana in id {id} must be rejected"),
            Err(issues) => {
                prop_assert!(
                    issues.iter().any(|i| matches!(i, ValidationIssue::JapaneseRemains { id: id2, .. } if *id2 == id)),
                    "expected JapaneseRemains({id}), got {issues:?}"
                );
            }
        }
    }

    #[test]
    fn validate_response_rejects_hanja_mix(pairs in id_ko_list()) {
        let expected_ids: Vec<i64> = pairs.iter().map(|(id, _)| *id).collect();
        let mut items: Vec<(i64, String)> = pairs.clone();
        let (id, _) = items[0].clone();
        items[0].1 = "漢字".to_string();
        let content = response_content(&items);
        match validate_response(&content, &expected_ids) {
            Ok(_) => panic!("hanja in id {id} must be rejected"),
            Err(issues) => {
                prop_assert!(
                    issues.iter().any(|i| matches!(i, ValidationIssue::ChineseMix { id: id2, .. } if *id2 == id)),
                    "expected ChineseMix({id}), got {issues:?}"
                );
            }
        }
    }

    #[test]
    fn validate_response_rejects_latin_remains(pairs in id_ko_list()) {
        let expected_ids: Vec<i64> = pairs.iter().map(|(id, _)| *id).collect();
        let mut items: Vec<(i64, String)> = pairs.clone();
        let (id, _) = items[0].clone();
        items[0].1 = "exposed".to_string();
        let content = response_content(&items);
        match validate_response(&content, &expected_ids) {
            Ok(_) => panic!("Latin word in id {id} must be rejected"),
            Err(issues) => {
                prop_assert!(
                    issues.iter().any(|i| matches!(i, ValidationIssue::LatinRemains { id: id2, .. } if *id2 == id)),
                    "expected LatinRemains({id}), got {issues:?}"
                );
            }
        }
    }

    #[test]
    fn validate_response_rejects_empty_translation(pairs in id_ko_list()) {
        let expected_ids: Vec<i64> = pairs.iter().map(|(id, _)| *id).collect();
        let mut items: Vec<(i64, String)> = pairs.clone();
        let (id, _) = items[0].clone();
        items[0].1 = String::new();
        let content = response_content(&items);
        match validate_response(&content, &expected_ids) {
            Ok(_) => panic!("empty translation for id {id} must be rejected"),
            Err(issues) => {
                prop_assert!(
                    issues.iter().any(|i| matches!(i, ValidationIssue::EmptyTranslation(id2) if *id2 == id)),
                    "expected EmptyTranslation({id}), got {issues:?}"
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Rule ④: length (validate_length rule via validate_response / validate_response_for_input)
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(config())]

    // validate_length floor (80) via validate_response: ko longer than 80
    // chars is a TooLong issue, 80 chars is not (boundary included).
    #[test]
    fn validate_response_length_boundary(n in 1usize..=90) {
        let ids = vec![0i64];
        let ko = "이".repeat(n);
        let content = response_content(&[(0, ko)]);
        let too_long = match validate_response(&content, &ids) {
            Ok(_) => false,
            Err(issues) => issues
                .iter()
                .any(|i| matches!(i, ValidationIssue::TooLong { id: 0, len } if *len == n)),
        };
        prop_assert!(too_long == (n > 80), "ko length {} vs limit 80", n);
    }

    // validate_length with the JP-derived limit via validate_response_for_input:
    // limit = max(80, jp_chars * 6); jp has 14..=20 chars so limit = l*6.
    #[test]
    fn validate_response_for_input_too_long_uses_jp_limit(l in 14usize..=20, n in 1usize..=130) {
        let jp = "あ".repeat(l);
        let input = PageInput {
            regions: vec![RegionInput {
                id: 0,
                jp,
                class: "speech".into(),
            }],
            glossary: vec![],
            previous: vec![],
        };
        let ko = "이".repeat(n);
        let content = response_content(&[(0, ko)]);
        let limit = l * 6;
        let too_long = match validate_response_for_input(&content, &input) {
            Ok(_) => false,
            Err(issues) => issues
                .iter()
                .any(|i| matches!(i, ValidationIssue::TooLong { id: 0, len } if *len == n)),
        };
        prop_assert!(too_long == (n > limit), "n={} limit={}", n, limit);
    }
}

// ---------------------------------------------------------------------------
// Rule ⑤: cache_key
// ---------------------------------------------------------------------------

proptest! {
    #![proptest_config(config())]

    #[test]
    fn cache_key_is_deterministic(model in "model-[a-z]+", input in input_strategy()) {
        let k1 = cache_key(&model, &input);
        let k2 = cache_key(&model, &input);
        prop_assert_eq!(k1, k2);
    }

    #[test]
    fn cache_key_changes_with_model(model in "model-[a-z]+", input in input_strategy()) {
        let other = format!("{model}-variant");
        prop_assert_ne!(cache_key(&model, &input), cache_key(&other, &input));
    }

    #[test]
    fn cache_key_changes_with_input_text(model in "model-[a-z]+", input in input_strategy()) {
        let mut input2 = input.clone();
        if let Some(r) = input2.regions.first_mut() {
            r.jp = "변경된 텍스트".to_string();
        }
        prop_assert_ne!(cache_key(&model, &input), cache_key(&model, &input2));
    }

    // previous (직전 페이지 문맥)은 캐시 키에서 제외된다.
    #[test]
    fn cache_key_ignores_previous(model in "model-[a-z]+", input in input_strategy()) {
        let mut input2 = input.clone();
        input2.previous = vec!["이전 페이지 문맥".to_string()];
        prop_assert_eq!(cache_key(&model, &input), cache_key(&model, &input2));
    }
}
