mod common;

use common::spawn_mock;
use translate_jap_llm::{
    translate_page, ChatMessage, ChatOptions, LlmError, OllamaClient, PageInput, RegionInput,
    ValidationIssue,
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
    translate_page(&client, &input).await.expect("should succeed");
    let body = chat_body_json(&mock.requests()[0]);
    let num_predict = body["options"]["num_predict"].as_u64().expect("num_predict");
    assert!(num_predict >= 4096, "page output budget too small: {num_predict}");
    assert_eq!(body["options"]["num_ctx"].as_u64(), Some(8192));
}

#[tokio::test]
async fn translate_page_budget_floor_overrides_small_config() {
    let (v, p) = version_ps();
    let mock = spawn_mock(
        v,
        p,
        vec![chat_response(r#"{"translations":[{"id":0,"ko":"안녕."}]}"#)],
    );
    let mut cfg = translate_jap_llm::LlmConfig::default();
    cfg.base_url = format!("http://{}", mock.addr);
    cfg.num_predict = 1024;
    let client = OllamaClient::with_config(cfg);
    let input = sample_input();
    translate_page(&client, &input).await.expect("should succeed");
    let body = chat_body_json(&mock.requests()[0]);
    let num_predict = body["options"]["num_predict"].as_u64().expect("num_predict");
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
    let mut cfg = translate_jap_llm::LlmConfig::default();
    cfg.base_url = format!("http://{}", mock.addr);
    cfg.num_ctx = 2048;
    let client = OllamaClient::with_config(cfg);
    let input = sample_input();
    translate_page(&client, &input).await.expect("should succeed");
    let body = chat_body_json(&mock.requests()[0]);
    let num_predict = body["options"]["num_predict"].as_u64().expect("num_predict");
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
    assert!(reqs.iter().all(|r| r.path == "/api/chat" && r.method == "POST"));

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
    assert!(contents
        .iter()
        .any(|c| c.contains("id 0: 번역이 빠졌다")));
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
        .map(|r| chat_body_json(r)["options"]["temperature"].as_f64().expect("temp"))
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
    assert_eq!(corrections, 2, "expected two corrective messages: {contents:?}");
    let assistant_raws = contents
        .iter()
        .filter(|c| c.as_str() == r#"{"translations":[]}"#)
        .count();
    assert_eq!(assistant_raws, 2, "expected two echoed raw responses: {contents:?}");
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
            assert!(issues.iter().any(|i| matches!(i, ValidationIssue::MissingId(0))));
            assert_eq!(raw, r#"{"translations":[]}"#);
        }
        other => panic!("expected LlmError::Validation, got {other:?}"),
    }
    assert_eq!(mock.requests().len(), 3);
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
