mod common;

use common::{spawn_mock, spawn_mock_with_embed};
use translate_jap_llm::{
    system_prompt, translate_page, ChatMessage, ChatOptions, LlmError, OllamaClient, PageInput,
    RegionInput, ValidationIssue,
};

fn sample_input() -> PageInput {
    PageInput {
        regions: vec![RegionInput {
            id: 0,
            jp: "こんにちは".to_string(),
            class: "speech".to_string(),
        }],
        glossary: Vec::new(),
        previous: Vec::new(),
        memory: Vec::new(),
    }
}

fn version_ps() -> (String, String) {
    (
        "{\"version\":\"0.5.0\"}".to_string(),
        "{\"models\":[]}".to_string(),
    )
}

/// Wrap a chat payload (a JSON `translations` object) in Ollama's
/// `message.content` envelope.
fn chat_response(payload: &str) -> String {
    let content = serde_json::to_string(payload).expect("payload json");
    let mut s = String::from("{\"message\":{\"role\":\"assistant\",\"content\":");
    s.push_str(&content);
    s.push_str("}}");
    s
}

fn chat_body_json(raw: &common::RawRequest) -> serde_json::Value {
    serde_json::from_str(&raw.body).expect("chat request body is JSON")
}

fn message_contents(raw: &common::RawRequest) -> Vec<String> {
    let v = chat_body_json(raw);
    let msgs = v["messages"].as_array().expect("messages array");
    msgs.iter()
        .map(|m| m["content"].as_str().expect("message content").to_string())
        .collect()
}

#[tokio::test]
async fn chat_missing_message_returns_empty_content_error() {
    let (v, p) = version_ps();
    let mock = spawn_mock(v, p, vec![r#"{"message":null}"#.to_string()]);
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let messages = vec![ChatMessage::user("ping")];
    let opts = ChatOptions::default();
    let err = client
        .chat(&messages, None, &opts)
        .await
        .expect_err("missing message should be an error");
    assert!(matches!(err, LlmError::EmptyContent));
}

#[tokio::test]
async fn chat_empty_content_returns_empty_content_error() {
    let (v, p) = version_ps();
    let mock = spawn_mock(v, p, vec![r#"{"message":{"content":"   "}}"#.to_string()]);
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let messages = vec![ChatMessage::user("ping")];
    let opts = ChatOptions::default();
    let err = client
        .chat(&messages, None, &opts)
        .await
        .expect_err("empty content should be an error");
    assert!(matches!(err, LlmError::EmptyContent));
}

#[tokio::test]
async fn translate_page_propagates_empty_content_without_retry() {
    let (v, p) = version_ps();
    let mock = spawn_mock(v, p, vec![r#"{"message":null}"#.to_string()]);
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let input = sample_input();
    let err = translate_page(&client, &input)
        .await
        .expect_err("empty message should propagate");
    assert!(matches!(err, LlmError::EmptyContent));
    assert_eq!(mock.requests().len(), 1, "no retry on chat-level error");
}

#[tokio::test]
async fn translate_page_request_uses_page_output_budget() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![chat_response(r#"{"translations":[{"id":0,"ko":"안녕."}]}"#)],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let input = sample_input();
    translate_page(&client, &input)
        .await
        .expect("should succeed");
    let body = chat_body_json(&mock.requests()[0]);
    let num_predict = body["options"]["num_predict"]
        .as_u64()
        .expect("num_predict");
    assert!(
        num_predict >= 4096,
        "page output budget too small: {num_predict}"
    );
    assert_eq!(body["options"]["num_ctx"].as_u64(), Some(8192));
}

#[tokio::test]
async fn translate_page_returns_normalized_korean_text() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![chat_response(
            r#"{"translations":[{"id":0,"ko":"야・・・똥・・・"}]}"#,
        )],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let translated = translate_page(&client, &sample_input())
        .await
        .expect("translation should pass");
    assert_eq!(translated.translations[0].ko, "야…똥…");
}

#[tokio::test]
async fn translate_page_retries_number_and_glossary_issues_with_required_hints() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(r#"{"translations":[{"id":0,"ko":"사람"},{"id":1,"ko":"그녀가 왔다"}]}"#),
            chat_response(
                r#"{"translations":[{"id":0,"ko":"3명"},{"id":1,"ko":"미사키가 왔다"}]}"#,
            ),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let input = PageInput {
        regions: vec![
            RegionInput {
                id: 0,
                jp: "3人".into(),
                class: "speech".into(),
            },
            RegionInput {
                id: 1,
                jp: "美咲が来た".into(),
                class: "speech".into(),
            },
        ],
        glossary: vec![translate_jap_llm::GlossaryItem {
            src: "美咲".into(),
            dst: "미사키".into(),
        }],
        previous: Vec::new(),
        memory: Vec::new(),
    };
    let translated = translate_page(&client, &input)
        .await
        .expect("corrected page should pass");
    assert_eq!(
        translated
            .translations
            .iter()
            .map(|t| t.ko.as_str())
            .collect::<Vec<_>>(),
        ["3명", "미사키가 왔다"]
    );
    let retry_messages = message_contents(&mock.requests()[1]).join("\n");
    assert!(
        retry_messages.contains("숫자 값과 개수"),
        "number fix hint missing: {retry_messages}"
    );
    assert!(
        retry_messages.contains("미사키"),
        "glossary fix hint missing: {retry_messages}"
    );
}

#[tokio::test]
async fn translate_page_budget_floor_overrides_small_config() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![chat_response(r#"{"translations":[{"id":0,"ko":"안녕."}]}"#)],
    );
    let cfg = translate_jap_llm::LlmConfig {
        base_url: format!("http://{}", mock.addr),
        num_predict: 1024,
        ..Default::default()
    };
    let client = OllamaClient::with_config(cfg);
    let input = sample_input();
    translate_page(&client, &input)
        .await
        .expect("should succeed");
    let body = chat_body_json(&mock.requests()[0]);
    let num_predict = body["options"]["num_predict"]
        .as_u64()
        .expect("num_predict");
    assert!(
        num_predict >= 4096,
        "configured 1024 must not shrink the page budget: {num_predict}"
    );
}

#[tokio::test]
async fn translate_page_budget_never_exceeds_num_ctx() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![chat_response(r#"{"translations":[{"id":0,"ko":"안녕."}]}"#)],
    );
    let cfg = translate_jap_llm::LlmConfig {
        base_url: format!("http://{}", mock.addr),
        num_ctx: 2048,
        ..Default::default()
    };
    let client = OllamaClient::with_config(cfg);
    let input = sample_input();
    translate_page(&client, &input)
        .await
        .expect("should succeed");
    let body = chat_body_json(&mock.requests()[0]);
    let num_predict = body["options"]["num_predict"]
        .as_u64()
        .expect("num_predict");
    assert!(
        num_predict <= 2048,
        "num_predict must not exceed num_ctx: {num_predict}"
    );
}

#[tokio::test]
async fn translate_page_retry_success_uses_corrective_message_and_temperature_0_1() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(r#"{"translations":[]}"#),
            chat_response(r#"{"translations":[{"id":0,"ko":"안녕."}]}"#),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let input = sample_input();
    let out = translate_page(&client, &input)
        .await
        .expect("retry should succeed");
    assert_eq!(out.attempts, 2);
    assert_eq!(out.translations.len(), 1);
    assert_eq!(out.translations[0].ko, "안녕.");

    let reqs = mock.requests();
    assert_eq!(reqs.len(), 2);
    assert!(reqs
        .iter()
        .all(|r| r.path == "/api/chat" && r.method == "POST"));

    // First attempt: default temperature 0.2.
    let first = chat_body_json(&reqs[0]);
    assert!((first["options"]["temperature"].as_f64().expect("temp") - 0.2).abs() < 1e-6);
    // Second attempt: corrective retry uses temperature 0.1.
    let second = chat_body_json(&reqs[1]);
    assert!((second["options"]["temperature"].as_f64().expect("temp") - 0.1).abs() < 1e-6);

    // The retry request must contain the corrective message.
    let contents = message_contents(&reqs[1]);
    assert!(contents
        .iter()
        .any(|c| c.contains("이전 응답에 문제가 있습니다")));
    assert!(contents.iter().any(|c| c.contains("id 0: 번역이 빠졌다")));
    // The first attempt's raw content is echoed as an assistant message.
    assert!(contents
        .iter()
        .any(|c| c.contains(r#"{"translations":[]}"#)));
}

#[tokio::test]
async fn translate_page_second_retry_success_uses_temperature_0_3() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(r#"{"translations":[]}"#),
            chat_response(r#"{"translations":[]}"#),
            chat_response(r#"{"translations":[{"id":0,"ko":"안녕."}]}"#),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let input = sample_input();
    let out = translate_page(&client, &input)
        .await
        .expect("second retry should succeed");
    assert_eq!(out.attempts, 3);

    let reqs = mock.requests();
    assert_eq!(reqs.len(), 3);
    let temps: Vec<f64> = reqs
        .iter()
        .map(|r| {
            chat_body_json(r)["options"]["temperature"]
                .as_f64()
                .expect("temp")
        })
        .collect();
    assert!((temps[0] - 0.2).abs() < 1e-6, "attempt 1 temp: {temps:?}");
    assert!((temps[1] - 0.1).abs() < 1e-6, "retry 1 temp: {temps:?}");
    assert!((temps[2] - 0.3).abs() < 1e-6, "retry 2 temp: {temps:?}");

    // The second retry accumulates both raw responses and both corrections.
    let contents = message_contents(&reqs[2]);
    let corrections = contents
        .iter()
        .filter(|c| c.contains("이전 응답에 문제가 있습니다"))
        .count();
    assert_eq!(
        corrections, 2,
        "expected two corrective messages: {contents:?}"
    );
    let assistant_raws = contents
        .iter()
        .filter(|c| c.as_str() == r#"{"translations":[]}"#)
        .count();
    assert_eq!(
        assistant_raws, 2,
        "expected two echoed raw responses: {contents:?}"
    );
}

#[tokio::test]
async fn translate_page_retry_failure_returns_validation_error_after_three_attempts() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(r#"{"translations":[]}"#),
            chat_response(r#"{"translations":[]}"#),
            chat_response(r#"{"translations":[]}"#),
            chat_response(r#"{"translations":[]}"#),
            chat_response(r#"{"translations":[]}"#),
            chat_response(r#"{"translations":[]}"#),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let input = sample_input();
    let err = translate_page(&client, &input)
        .await
        .expect_err("third attempt should fail validation");
    match err {
        LlmError::Validation {
            attempts,
            issues,
            raw,
        } => {
            assert_eq!(attempts, 3);
            assert!(issues
                .iter()
                .any(|i| matches!(i, ValidationIssue::MissingId(0))));
            assert_eq!(raw, r#"{"translations":[]}"#);
        }
        other => panic!("expected LlmError::Validation, got {other:?}"),
    }
    // Three page attempts + three single-id rescue attempts for the only missing id.
    assert_eq!(mock.requests().len(), 6);
}

#[tokio::test]
async fn translate_page_single_attempt_success() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![chat_response(r#"{"translations":[{"id":0,"ko":"안녕."}]}"#)],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let input = sample_input();
    let out = translate_page(&client, &input)
        .await
        .expect("single attempt should succeed");
    assert_eq!(out.attempts, 1);
    assert_eq!(mock.requests().len(), 1);
    let first = chat_body_json(&mock.requests()[0]);
    assert!((first["options"]["temperature"].as_f64().expect("temp") - 0.2).abs() < 1e-6);
}

#[tokio::test]
async fn health_parses_version_and_ps_fixtures() {
    let v = "{\"version\":\"0.5.0\"}".to_string();
    let p = "{\"models\":[{\"name\":\"test-model\",\"size\":27100000000,\"size_vram\":14100000000,\"context_length\":8192}]}"
        .to_string();
    let mock = spawn_mock(v, p, Vec::new());
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let health = client.health().await;
    assert!(health.ok);
    assert_eq!(health.ollama_version.as_deref(), Some("0.5.0"));
    assert!(health.model_loaded);
    assert_eq!(health.size_vram, Some(14100000000));
    assert_eq!(health.size_total, Some(27100000000));
    assert_eq!(health.context_length, Some(8192));
    assert_eq!(health.processor.as_deref(), Some("52% GPU"));
}

#[tokio::test]
async fn health_incomplete_version_response_is_not_ok() {
    let v = "{}".to_string();
    let p = "{\"models\":[]}".to_string();
    let mock = spawn_mock(v, p, Vec::new());
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let health = client.health().await;
    assert!(!health.ok);
    assert_eq!(health.ollama_version, None);
}

#[tokio::test]
async fn health_empty_ps_body_sets_error() {
    let v = "{\"version\":\"0.5.0\"}".to_string();
    let p = "".to_string();
    let mock = spawn_mock(v, p, Vec::new());
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let health = client.health().await;
    assert!(!health.ok);
    assert!(health
        .error
        .as_deref()
        .unwrap_or_default()
        .contains("ps decode"));
}

#[tokio::test]
async fn health_ok_without_loaded_model() {
    let v = "{\"version\":\"0.5.0\"}".to_string();
    let p = "{\"models\":[]}".to_string();
    let mock = spawn_mock(v, p, Vec::new());
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let health = client.health().await;
    assert!(health.ok);
    assert_eq!(health.ollama_version.as_deref(), Some("0.5.0"));
    assert!(!health.model_loaded);
}

#[tokio::test]
async fn health_invalid_version_body_sets_error() {
    let v = "not json".to_string();
    let p = "{\"models\":[]}".to_string();
    let mock = spawn_mock(v, p, Vec::new());
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let health = client.health().await;
    assert!(!health.ok);
    assert!(health
        .error
        .as_deref()
        .unwrap_or_default()
        .contains("version decode"));
}

// ---------------------------------------------------------------------------
// Partial retranslation: keep validated ids, re-translate only the failed ids.
// ---------------------------------------------------------------------------

fn three_region_input() -> PageInput {
    PageInput {
        regions: vec![
            RegionInput {
                id: 0,
                jp: "いちばんめ".to_string(),
                class: "speech".to_string(),
            },
            RegionInput {
                id: 1,
                jp: "にばんめ".to_string(),
                class: "speech".to_string(),
            },
            RegionInput {
                id: 2,
                jp: "さんばんめ".to_string(),
                class: "speech".to_string(),
            },
        ],
        glossary: Vec::new(),
        previous: Vec::new(),
        memory: Vec::new(),
    }
}

fn kos(out: &translate_jap_llm::TranslateOutcome) -> Vec<(i64, &str)> {
    out.translations
        .iter()
        .map(|t| (t.id, t.ko.as_str()))
        .collect()
}

fn issue_ids(issues: &[ValidationIssue]) -> Vec<i64> {
    let mut ids = Vec::new();
    for id in issues.iter().filter_map(|i| match i {
        ValidationIssue::MissingId(id)
        | ValidationIssue::UnexpectedId(id)
        | ValidationIssue::DuplicateId(id)
        | ValidationIssue::EmptyTranslation(id)
        | ValidationIssue::JapaneseRemains { id, .. }
        | ValidationIssue::ChineseMix { id, .. }
        | ValidationIssue::LatinRemains { id, .. }
        | ValidationIssue::NumberMismatch { id, .. }
        | ValidationIssue::GarbledText { id, .. }
        | ValidationIssue::GlossaryMismatch { id, .. }
        | ValidationIssue::TooLong { id, .. }
        | ValidationIssue::RefusalOrExplanation { id, .. } => Some(*id),
        ValidationIssue::InvalidJson(_) => None,
    }) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

fn temp_of(raw: &common::RawRequest) -> f64 {
    chat_body_json(raw)["options"]["temperature"]
        .as_f64()
        .expect("temperature")
}

#[tokio::test]
async fn translate_page_partial_retry_merges_valid_ids_and_targets_only_failed_id() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(
                r#"{"translations":[{"id":0,"ko":"첫째"},{"id":1,"ko":"观望정도는..."},{"id":2,"ko":"셋째"}]}"#,
            ),
            chat_response(r#"{"translations":[{"id":1,"ko":"둘째"}]}"#),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let out = translate_page(&client, &three_region_input())
        .await
        .expect("partial retry should succeed");
    assert_eq!(out.attempts, 2);
    assert_eq!(kos(&out), vec![(0, "첫째"), (1, "둘째"), (2, "셋째")]);

    let reqs = mock.requests();
    assert_eq!(reqs.len(), 2);
    assert!((temp_of(&reqs[1]) - 0.1).abs() < 1e-6);
    let joined = message_contents(&reqs[1]).join("\n");
    assert!(
        joined.contains("にばんめ"),
        "target id source missing: {joined}"
    );
    assert!(
        !joined.contains("いちばんめ") && !joined.contains("さんばんめ"),
        "valid ids must not be repeated in the partial request: {joined}"
    );
    assert!(
        joined.contains("观望정도는..."),
        "previous bad translation missing: {joined}"
    );
    assert!(
        joined.contains("한자"),
        "issue-specific fix rule missing: {joined}"
    );
}

#[tokio::test]
async fn translate_page_partial_retry_twice_then_success_uses_temperature_0_3() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(
                r#"{"translations":[{"id":0,"ko":"첫째"},{"id":1,"ko":"观望정도는..."},{"id":2,"ko":"셋째"}]}"#,
            ),
            chat_response(r#"{"translations":[{"id":1,"ko":"观望또..."}]}"#),
            chat_response(r#"{"translations":[{"id":1,"ko":"둘째"}]}"#),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let out = translate_page(&client, &three_region_input())
        .await
        .expect("third attempt should succeed");
    assert_eq!(out.attempts, 3);
    assert_eq!(kos(&out), vec![(0, "첫째"), (1, "둘째"), (2, "셋째")]);

    let reqs = mock.requests();
    assert_eq!(reqs.len(), 3);
    let temps: Vec<f64> = reqs.iter().map(temp_of).collect();
    assert!((temps[0] - 0.2).abs() < 1e-6, "temps: {temps:?}");
    assert!((temps[1] - 0.1).abs() < 1e-6, "temps: {temps:?}");
    assert!((temps[2] - 0.3).abs() < 1e-6, "temps: {temps:?}");
    let joined = message_contents(&reqs[2]).join("\n");
    assert!(
        joined.contains("にばんめ"),
        "third request must target id 1: {joined}"
    );
    assert!(
        !joined.contains("いちばんめ") && !joined.contains("さんばんめ"),
        "third request must not repeat valid ids: {joined}"
    );
}

#[tokio::test]
async fn translate_page_partial_retry_exhausted_reports_only_remaining_issues() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(
                r#"{"translations":[{"id":0,"ko":"첫째"},{"id":1,"ko":"观望정도는..."},{"id":2,"ko":"셋째"}]}"#,
            ),
            chat_response(r#"{"translations":[{"id":1,"ko":"观望또..."}]}"#),
            chat_response(r#"{"translations":[{"id":1,"ko":"观望또또..."}]}"#),
            chat_response(r#"{"translations":[{"id":1,"ko":"观望또또또..."}]}"#),
            chat_response(r#"{"translations":[{"id":1,"ko":"观望또또또또..."}]}"#),
            chat_response(r#"{"translations":[{"id":1,"ko":"观望또또또또또..."}]}"#),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let err = translate_page(&client, &three_region_input())
        .await
        .expect_err("partial retries should exhaust");
    match err {
        LlmError::Validation {
            attempts,
            issues,
            raw,
        } => {
            assert_eq!(attempts, 3);
            assert_eq!(issue_ids(&issues), vec![1], "issues: {issues:?}");
            assert!(
                issues
                    .iter()
                    .all(|i| matches!(i, ValidationIssue::ChineseMix { id: 1, .. })),
                "issues: {issues:?}"
            );
            assert!(raw.contains("观望또또"), "raw: {raw}");
        }
        other => panic!("expected LlmError::Validation, got {other:?}"),
    }
    // Three page attempts + three single-id rescue attempts for the remaining id.
    assert_eq!(mock.requests().len(), 6);
}

#[tokio::test]
async fn translate_page_invalid_json_first_response_falls_back_to_full_page_retry() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response("sorry, no json"),
            chat_response(
                r#"{"translations":[{"id":0,"ko":"첫째"},{"id":1,"ko":"둘째"},{"id":2,"ko":"셋째"}]}"#,
            ),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let out = translate_page(&client, &three_region_input())
        .await
        .expect("full-page fallback retry should succeed");
    assert_eq!(out.attempts, 2);

    let reqs = mock.requests();
    assert_eq!(reqs.len(), 2);
    let contents = message_contents(&reqs[1]);
    let joined = contents.join("\n");
    for jp in ["いちばんめ", "にばんめ", "さんばんめ"] {
        assert!(
            joined.contains(jp),
            "full-page fallback must repeat {jp}: {joined}"
        );
    }
    assert!(
        contents.iter().any(|c| c == "sorry, no json"),
        "first raw response must be echoed: {contents:?}"
    );
    assert!(
        joined.contains("이전 응답에 문제가 있습니다") && joined.contains("JSON 형식 오류"),
        "corrective message missing: {joined}"
    );
}

#[tokio::test]
async fn translate_page_missing_id_retranslates_only_missing_id() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(r#"{"translations":[{"id":0,"ko":"첫째"},{"id":2,"ko":"셋째"}]}"#),
            chat_response(r#"{"translations":[{"id":1,"ko":"둘째"}]}"#),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let out = translate_page(&client, &three_region_input())
        .await
        .expect("missing id retry should succeed");
    assert_eq!(out.attempts, 2);
    assert_eq!(kos(&out), vec![(0, "첫째"), (1, "둘째"), (2, "셋째")]);
    let joined = message_contents(&mock.requests()[1]).join("\n");
    assert!(
        joined.contains("にばんめ"),
        "missing id source missing: {joined}"
    );
    assert!(
        !joined.contains("いちばんめ") && !joined.contains("さんばんめ"),
        "valid ids must not be repeated: {joined}"
    );
}

#[tokio::test]
async fn translate_page_partial_response_extra_id_is_ignored() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(
                r#"{"translations":[{"id":0,"ko":"첫째"},{"id":1,"ko":"观望정도는..."},{"id":2,"ko":"셋째"}]}"#,
            ),
            chat_response(r#"{"translations":[{"id":1,"ko":"둘째"},{"id":0,"ko":"덮어쓰기"}]}"#),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let out = translate_page(&client, &three_region_input())
        .await
        .expect("extra id in partial response should be ignored");
    assert_eq!(out.attempts, 2);
    assert_eq!(kos(&out), vec![(0, "첫째"), (1, "둘째"), (2, "셋째")]);
}

#[tokio::test]
async fn translate_page_partial_response_missing_requested_id_retries_again() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(
                r#"{"translations":[{"id":0,"ko":"첫째"},{"id":1,"ko":"观望정도는..."},{"id":2,"ko":"셋째"}]}"#,
            ),
            chat_response(r#"{"translations":[]}"#),
            chat_response(r#"{"translations":[{"id":1,"ko":"둘째"}]}"#),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let out = translate_page(&client, &three_region_input())
        .await
        .expect("third attempt should fill the requested id");
    assert_eq!(out.attempts, 3);
    assert_eq!(kos(&out), vec![(0, "첫째"), (1, "둘째"), (2, "셋째")]);
    let joined = message_contents(&mock.requests()[2]).join("\n");
    assert!(
        joined.contains("にばんめ"),
        "third request must target id 1: {joined}"
    );
}

#[tokio::test]
async fn translate_page_duplicate_id_is_retranslated() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(
                r#"{"translations":[{"id":0,"ko":"첫째"},{"id":0,"ko":"다른"},{"id":1,"ko":"둘째"},{"id":2,"ko":"셋째"}]}"#,
            ),
            chat_response(r#"{"translations":[{"id":0,"ko":"첫째2"}]}"#),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let out = translate_page(&client, &three_region_input())
        .await
        .expect("duplicated id should be retranslated");
    assert_eq!(out.attempts, 2);
    assert_eq!(kos(&out), vec![(0, "첫째2"), (1, "둘째"), (2, "셋째")]);
    let joined = message_contents(&mock.requests()[1]).join("\n");
    assert!(
        joined.contains("いちばんめ"),
        "duplicate id source missing: {joined}"
    );
    assert!(
        !joined.contains("にばんめ") && !joined.contains("さんばんめ"),
        "valid ids must not be repeated: {joined}"
    );
}

// ---------------------------------------------------------------------------
// Rescue: after the three page attempts, retry each remaining id alone with a
// minimal single-id prompt at fresh temperatures and merge any success.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn translate_page_rescue_after_three_failures_merges_single_id() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(
                r#"{"translations":[{"id":0,"ko":"첫째"},{"id":1,"ko":"观望정도는..."},{"id":2,"ko":"셋째"}]}"#,
            ),
            chat_response(r#"{"translations":[{"id":1,"ko":"观望또..."}]}"#),
            chat_response(r#"{"translations":[{"id":1,"ko":"观望또또..."}]}"#),
            chat_response(r#"{"translations":[{"id":1,"ko":"둘째"}]}"#),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let out = translate_page(&client, &three_region_input())
        .await
        .expect("rescue should succeed after page attempts failed");
    // Rescue is an internal call: the page-attempt contract (1..=3) is unchanged.
    assert_eq!(out.attempts, 3);
    assert_eq!(kos(&out), vec![(0, "첫째"), (1, "둘째"), (2, "셋째")]);

    let reqs = mock.requests();
    assert_eq!(reqs.len(), 4);
    assert!(
        (temp_of(&reqs[3]) - 0.5).abs() < 1e-6,
        "rescue temp: {}",
        temp_of(&reqs[3])
    );
    let contents = message_contents(&reqs[3]);
    assert_eq!(
        contents[0],
        system_prompt(),
        "system prompt must stay byte-identical"
    );
    let joined = contents.join("\n");
    assert!(
        joined.contains("[단일 항목 재번역]"),
        "rescue marker missing: {joined}"
    );
    assert!(
        joined.contains("にばんめ"),
        "target source missing: {joined}"
    );
    assert!(
        !joined.contains("いちばんめ") && !joined.contains("さんばんめ"),
        "rescue must not include other regions: {joined}"
    );
    assert!(
        joined.contains("观望또또..."),
        "previous bad translation missing: {joined}"
    );
    assert!(
        joined.contains("이전과 다른"),
        "no-different-translation rule missing: {joined}"
    );
    let body = chat_body_json(&reqs[3]);
    assert_eq!(body["options"]["num_ctx"].as_u64(), Some(8192));
    assert!(
        body["options"]["num_predict"].as_u64().unwrap_or(0) >= 4096,
        "rescue must keep the page budget floor"
    );
}

#[tokio::test]
async fn translate_page_rescue_second_temperature_then_success() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(
                r#"{"translations":[{"id":0,"ko":"观望정도는..."},{"id":1,"ko":"좋아"},{"id":2,"ko":"셋째"}]}"#,
            ),
            chat_response(r#"{"translations":[{"id":0,"ko":"观望가..."}]}"#),
            chat_response(r#"{"translations":[{"id":0,"ko":"观望나..."}]}"#),
            chat_response(r#"{"translations":[{"id":0,"ko":"观望다..."}]}"#),
            chat_response(r#"{"translations":[{"id":0,"ko":"첫째"}]}"#),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let out = translate_page(&client, &three_region_input())
        .await
        .expect("second rescue should succeed");
    assert_eq!(out.attempts, 3);
    assert_eq!(kos(&out), vec![(0, "첫째"), (1, "좋아"), (2, "셋째")]);

    let reqs = mock.requests();
    assert_eq!(reqs.len(), 5);
    let temps: Vec<f64> = reqs.iter().map(temp_of).collect();
    assert!((temps[0] - 0.2).abs() < 1e-6, "temps: {temps:?}");
    assert!((temps[1] - 0.1).abs() < 1e-6, "temps: {temps:?}");
    assert!((temps[2] - 0.3).abs() < 1e-6, "temps: {temps:?}");
    assert!((temps[3] - 0.5).abs() < 1e-6, "temps: {temps:?}");
    assert!((temps[4] - 0.7).abs() < 1e-6, "temps: {temps:?}");
    let second_rescue = message_contents(&reqs[4]).join("\n");
    assert!(
        second_rescue.contains("观望나..."),
        "page raw missing: {second_rescue}"
    );
    assert!(
        second_rescue.contains("观望다..."),
        "first rescue bad answer missing: {second_rescue}"
    );
    assert!(
        second_rescue.contains("두 번째"),
        "second rescue must say it is a second try: {second_rescue}"
    );
}

#[tokio::test]
async fn translate_page_rescue_exhausted_returns_validation_error_attempts_3() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(r#"{"translations":[{"id":0,"ko":"观望정도는..."}]}"#),
            chat_response(r#"{"translations":[{"id":0,"ko":"观望가..."}]}"#),
            chat_response(r#"{"translations":[{"id":0,"ko":"观望나..."}]}"#),
            chat_response(r#"{"translations":[{"id":0,"ko":"观望다..."}]}"#),
            chat_response(r#"{"translations":[{"id":0,"ko":"观望라..."}]}"#),
            chat_response(r#"{"translations":[{"id":0,"ko":"观望마..."}]}"#),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let err = translate_page(&client, &sample_input())
        .await
        .expect_err("rescue should exhaust");
    match err {
        LlmError::Validation {
            attempts,
            issues,
            raw,
        } => {
            assert_eq!(attempts, 3, "page-attempt contract must stay 3");
            assert_eq!(issue_ids(&issues), vec![0], "issues: {issues:?}");
            assert!(raw.contains("观望마..."), "raw: {raw}");
        }
        other => panic!("expected LlmError::Validation, got {other:?}"),
    }
    // 3 page attempts + 3 rescue attempts (0.5, 0.7, 0.9) then give up.
    assert_eq!(mock.requests().len(), 6);
}

#[tokio::test]
async fn translate_page_rescue_partial_id_success_still_errors_without_partial_return() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(r#"{"translations":[{"id":0,"ko":"观望하나"},{"id":1,"ko":"观望둘"}]}"#),
            chat_response(r#"{"translations":[{"id":0,"ko":"观望가"},{"id":1,"ko":"观望나"}]}"#),
            chat_response(r#"{"translations":[{"id":0,"ko":"观望다"},{"id":1,"ko":"观望라"}]}"#),
            chat_response(r#"{"translations":[{"id":0,"ko":"첫째"}]}"#),
            chat_response(r#"{"translations":[{"id":1,"ko":"观望마"}]}"#),
            chat_response(r#"{"translations":[{"id":1,"ko":"观望바"}]}"#),
            chat_response(r#"{"translations":[{"id":1,"ko":"观望사"}]}"#),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let input = PageInput {
        regions: vec![
            RegionInput {
                id: 0,
                jp: "ひとつめ".to_string(),
                class: "speech".to_string(),
            },
            RegionInput {
                id: 1,
                jp: "ふたつめ".to_string(),
                class: "speech".to_string(),
            },
        ],
        glossary: Vec::new(),
        previous: Vec::new(),
        memory: Vec::new(),
    };
    let err = translate_page(&client, &input)
        .await
        .expect_err("one id still invalid must fail the page");
    match err {
        LlmError::Validation {
            attempts,
            issues,
            raw,
        } => {
            assert_eq!(attempts, 3);
            assert_eq!(issue_ids(&issues), vec![1], "issues: {issues:?}");
            assert!(raw.contains("观望사"), "raw: {raw}");
        }
        other => panic!("expected LlmError::Validation, got {other:?}"),
    }
    // 3 page attempts + 1 rescue for id 0 + 3 rescue for id 1.
    assert_eq!(mock.requests().len(), 7);
}

#[tokio::test]
async fn translate_page_rescue_calls_are_capped_per_page() {
    let (v, p) = version_ps();
    let five_bad = r#"{"translations":[{"id":0,"ko":"观望"},{"id":1,"ko":"观望"},{"id":2,"ko":"观望"},{"id":3,"ko":"观望"},{"id":4,"ko":"观望"}]}"#;
    let five_bad2 = r#"{"translations":[{"id":0,"ko":"观望가"},{"id":1,"ko":"观望가"},{"id":2,"ko":"观望가"},{"id":3,"ko":"观望가"},{"id":4,"ko":"观望가"}]}"#;
    let five_bad3 = r#"{"translations":[{"id":0,"ko":"观望나"},{"id":1,"ko":"观望나"},{"id":2,"ko":"观望나"},{"id":3,"ko":"观望나"},{"id":4,"ko":"观望나"}]}"#;
    let rescue_bad = r#"{"translations":[{"id":0,"ko":"观望다"}]}"#;
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(five_bad),
            chat_response(five_bad2),
            chat_response(five_bad3),
            chat_response(rescue_bad),
            chat_response(rescue_bad),
            chat_response(rescue_bad),
            chat_response(rescue_bad),
            chat_response(rescue_bad),
            chat_response(rescue_bad),
            chat_response(rescue_bad),
            chat_response(rescue_bad),
            chat_response(rescue_bad),
            chat_response(rescue_bad),
            chat_response(rescue_bad),
            chat_response(rescue_bad),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let input = PageInput {
        regions: (0..5)
            .map(|id| RegionInput {
                id,
                jp: format!("{id}번째"),
                class: "speech".to_string(),
            })
            .collect(),
        glossary: Vec::new(),
        previous: Vec::new(),
        memory: Vec::new(),
    };
    let err = translate_page(&client, &input)
        .await
        .expect_err("rescue cap leaves ids invalid");
    match err {
        LlmError::Validation {
            attempts, issues, ..
        } => {
            assert_eq!(attempts, 3);
            assert_eq!(
                issue_ids(&issues),
                vec![0, 1, 2, 3, 4],
                "issues: {issues:?}"
            );
        }
        other => panic!("expected LlmError::Validation, got {other:?}"),
    }
    // 3 page attempts + 12 rescue calls (3 each for ids 0..=3, the page cap); id 4 gets none.
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 15);
    let rescue_temps: Vec<f64> = reqs[3..].iter().map(temp_of).collect();
    let expected: Vec<f64> = [0.5, 0.7, 0.9, 0.5, 0.7, 0.9, 0.5, 0.7, 0.9, 0.5, 0.7, 0.9].to_vec();
    assert_eq!(rescue_temps.len(), expected.len());
    for (got, want) in rescue_temps.iter().zip(&expected) {
        assert!(
            (got - want).abs() < 1e-6,
            "rescue temperatures must be 0.5/0.7/0.9 per id: {rescue_temps:?}"
        );
    }
}

#[tokio::test]
async fn translate_page_latin_remains_is_retried_as_partial_with_word_hint() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(
                r#"{"translations":[{"id":0,"ko":"색기를 드러내서 exposed 하세요"},{"id":1,"ko":"좋아"},{"id":2,"ko":"셋째"}]}"#,
            ),
            chat_response(r#"{"translations":[{"id":0,"ko":"색기를 드러내서 노출하세요"}]}"#),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let out = translate_page(&client, &three_region_input())
        .await
        .expect("partial retry should fix the latin word");
    assert_eq!(out.attempts, 2);
    assert_eq!(
        kos(&out),
        vec![(0, "색기를 드러내서 노출하세요"), (1, "좋아"), (2, "셋째")]
    );
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 2);
    let retry = message_contents(&reqs[1]).join("\n");
    assert!(
        retry.contains("문제 단어: exposed"),
        "latin word hint missing: {retry}"
    );
    assert!(
        retry.contains("영문"),
        "latin fix instruction missing: {retry}"
    );
}

#[tokio::test]
async fn translate_page_rescue_third_temperature_then_success_uses_0_9() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(
                r#"{"translations":[{"id":0,"ko":"观望정도는..."},{"id":1,"ko":"좋아"},{"id":2,"ko":"셋째"}]}"#,
            ),
            chat_response(r#"{"translations":[{"id":0,"ko":"观望가..."}]}"#),
            chat_response(r#"{"translations":[{"id":0,"ko":"观望나..."}]}"#),
            chat_response(r#"{"translations":[{"id":0,"ko":"观望다..."}]}"#),
            chat_response(r#"{"translations":[{"id":0,"ko":"观望라..."}]}"#),
            chat_response(r#"{"translations":[{"id":0,"ko":"첫째"}]}"#),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let out = translate_page(&client, &three_region_input())
        .await
        .expect("third rescue should succeed");
    assert_eq!(out.attempts, 3);
    assert_eq!(kos(&out), vec![(0, "첫째"), (1, "좋아"), (2, "셋째")]);

    let reqs = mock.requests();
    assert_eq!(reqs.len(), 6);
    let temps: Vec<f64> = reqs.iter().map(temp_of).collect();
    let want = [0.2, 0.1, 0.3, 0.5, 0.7, 0.9];
    for (got, w) in temps.iter().zip(want.iter()) {
        assert!((got - w).abs() < 1e-6, "temps: {temps:?}");
    }
    let third_rescue = message_contents(&reqs[5]).join("\n");
    assert!(
        third_rescue.contains("rescue 3/3"),
        "budget marker missing: {third_rescue}"
    );
    assert!(
        third_rescue.contains("세 번째"),
        "third try marker missing: {third_rescue}"
    );
    assert!(
        third_rescue.contains("观望라..."),
        "second rescue bad answer missing: {third_rescue}"
    );
}

#[tokio::test]
async fn translate_page_rescue_sees_rejected_answers_from_earlier_attempts() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            chat_response(r#"{"translations":[{"id":0,"ko":"观望첫"}]}"#),
            chat_response(r#"{"translations":[]}"#),
            chat_response(r#"{"translations":[]}"#),
            chat_response(r#"{"translations":[]}"#),
            chat_response(r#"{"translations":[{"id":0,"ko":"좋아"}]}"#),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let out = translate_page(&client, &sample_input())
        .await
        .expect("second rescue should succeed");
    assert_eq!(out.attempts, 3);
    assert_eq!(kos(&out), vec![(0, "좋아")]);
    let reqs = mock.requests();
    assert_eq!(reqs.len(), 5);
    // The first rescue must list the id 0 answer rejected on attempt 1 even
    // though the later page answers omitted id 0 entirely.
    let rescue = message_contents(&reqs[3]).join("\n");
    assert!(
        rescue.contains("观望첫"),
        "earlier rejected answer missing: {rescue}"
    );
}

const REPEAT_LIMIT_500: &str = r#"@500@{"error":"prediction aborted, token repeat limit reached"}"#;

#[tokio::test]
async fn translate_page_retries_token_repeat_limit_with_higher_temperature() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            REPEAT_LIMIT_500.to_string(),
            REPEAT_LIMIT_500.to_string(),
            chat_response(r#"{"translations":[{"id":0,"ko":"안녕하세요"}]}"#),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let out = translate_page(&client, &sample_input())
        .await
        .expect("third call should succeed after repeat-limit aborts");
    assert_eq!(out.attempts, 1, "transport retries are not page attempts");
    let reqs = mock.requests();
    let chats: Vec<&common::RawRequest> = reqs.iter().filter(|r| r.path == "/api/chat").collect();
    assert_eq!(chats.len(), 3);
    let temps: Vec<f64> = chats.iter().map(|r| temp_of(r)).collect();
    assert!((temps[0] - 0.2).abs() < 1e-6, "temps: {temps:?}");
    assert!((temps[1] - 0.5).abs() < 1e-6, "temps: {temps:?}");
    assert!((temps[2] - 0.8).abs() < 1e-6, "temps: {temps:?}");
}

#[tokio::test]
async fn translate_page_gives_up_after_two_repeat_limit_retries() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            REPEAT_LIMIT_500.to_string(),
            REPEAT_LIMIT_500.to_string(),
            REPEAT_LIMIT_500.to_string(),
        ],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let err = translate_page(&client, &sample_input())
        .await
        .expect_err("persistent repeat-limit aborts must surface");
    assert!(
        matches!(err, LlmError::HttpStatus { status: 500, .. }),
        "{err:?}"
    );
    let chats = mock
        .requests()
        .into_iter()
        .filter(|r| r.path == "/api/chat")
        .count();
    assert_eq!(chats, 3, "first call plus exactly two retries");
}

#[tokio::test]
async fn translate_page_does_not_retry_other_http_500() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![r#"@500@{"error":"llama-server process has terminated: exit status 1"}"#.to_string()],
    );
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let err = translate_page(&client, &sample_input())
        .await
        .expect_err("other 500 must not be retried");
    assert!(
        matches!(err, LlmError::HttpStatus { status: 500, .. }),
        "{err:?}"
    );
    let chats = mock
        .requests()
        .into_iter()
        .filter(|r| r.path == "/api/chat")
        .count();
    assert_eq!(chats, 1);
}

const DROP: &str = "@DROP@";

fn fast_client(addr: std::net::SocketAddr) -> OllamaClient {
    OllamaClient::new(format!("http://{addr}"), "test-model")
        .with_retry_delay(std::time::Duration::ZERO)
}

#[tokio::test]
async fn translate_page_retries_dropped_connection_with_same_temperature() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![
            DROP.to_string(),
            DROP.to_string(),
            chat_response(r#"{"translations":[{"id":0,"ko":"안녕하세요"}]}"#),
        ],
    );
    let client = fast_client(mock.addr);
    let out = translate_page(&client, &sample_input())
        .await
        .expect("third call should succeed after dropped connections");
    assert_eq!(out.attempts, 1);
    let reqs = mock.requests();
    let chats: Vec<&common::RawRequest> = reqs.iter().filter(|r| r.path == "/api/chat").collect();
    assert_eq!(chats.len(), 3);
    for r in &chats {
        assert!(
            (temp_of(r) - 0.2).abs() < 1e-6,
            "connection retries keep the temperature"
        );
    }
}

#[tokio::test]
async fn translate_page_gives_up_after_two_connection_retries() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![DROP.to_string(), DROP.to_string(), DROP.to_string()],
    );
    let client = fast_client(mock.addr);
    let err = translate_page(&client, &sample_input())
        .await
        .expect_err("persistent connection drops must surface");
    assert!(matches!(err, LlmError::Http(_)), "{err:?}");
    let chats = mock
        .requests()
        .into_iter()
        .filter(|r| r.path == "/api/chat")
        .count();
    assert_eq!(chats, 3, "first call plus exactly two retries");
}

#[tokio::test]
async fn translate_page_does_not_retry_connection_refused_forever() {
    // Nothing listens on this port: refused connections are retried twice, then surface.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("addr");
    drop(listener);
    let client = fast_client(addr);
    let err = translate_page(&client, &sample_input())
        .await
        .expect_err("refused connection must surface after bounded retries");
    assert!(matches!(err, LlmError::Http(_)), "{err:?}");
}

fn embed_mock(embed_bodies: Vec<String>) -> common::MockServer {
    let (v, p) = version_ps();
    spawn_mock_with_embed(v, p, vec![], embed_bodies)
}

#[tokio::test]
async fn embed_returns_vectors_in_input_order_and_sends_model_and_inputs() {
    let mock = embed_mock(vec![r#"{"embeddings":[[1.0,0.0],[0.0,1.0]]}"#.to_string()]);
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let inputs = vec!["あ".to_string(), "い".to_string()];
    let out = client.embed("bge-m3", &inputs).await.expect("embed");
    assert_eq!(out, vec![vec![1.0, 0.0], vec![0.0, 1.0]]);
    let reqs = mock.requests();
    let req = reqs
        .iter()
        .find(|r| r.path == "/api/embed")
        .expect("embed request");
    let body: serde_json::Value = serde_json::from_str(&req.body).unwrap();
    assert_eq!(body["model"], "bge-m3");
    assert_eq!(body["input"], serde_json::json!(["あ", "い"]));
}

#[tokio::test]
async fn embed_with_no_inputs_makes_no_request() {
    let mock = embed_mock(vec![]);
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let out = client.embed("bge-m3", &[]).await.expect("embed");
    assert!(out.is_empty());
    assert!(mock.requests().iter().all(|r| r.path != "/api/embed"));
}

#[tokio::test]
async fn embed_rejects_a_response_with_the_wrong_vector_count() {
    let mock = embed_mock(vec![r#"{"embeddings":[[1.0]]}"#.to_string()]);
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let inputs = vec!["あ".to_string(), "い".to_string()];
    let err = client
        .embed("bge-m3", &inputs)
        .await
        .expect_err("count mismatch");
    assert!(matches!(err, LlmError::EmptyContent), "{err:?}");
}

#[tokio::test]
async fn embed_surfaces_http_errors() {
    let mock = embed_mock(vec![r#"@500@{"error":"model not found"}"#.to_string()]);
    let client = OllamaClient::new(format!("http://{}", mock.addr), "test-model");
    let err = client
        .embed("bge-m3", &["あ".to_string()])
        .await
        .expect_err("500");
    assert!(
        matches!(err, LlmError::HttpStatus { status: 500, .. }),
        "{err:?}"
    );
}
