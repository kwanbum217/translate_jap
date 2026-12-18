use std::time::Duration;

use serde::{Deserialize, Serialize};
use tracing::{debug, warn};
use translate_jap_core::config::normalize_ollama_url;

use crate::prompt::{build_messages, translation_json_schema};
use crate::validate::validate_response_for_input;
use crate::{
    ChatMessage, ChatOptions, ChatResult, LlmError, LlmHealth, PageInput, TranslateOutcome,
    ValidationIssue,
};

/// Default Ollama model used when none is provided.
pub const DEFAULT_MODEL: &str = "richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS";
pub const DEFAULT_BASE_URL: &str = "http://localhost:11434";
pub const DEFAULT_NUM_CTX: u32 = 8192;
pub const DEFAULT_TEMPERATURE: f32 = 0.2;
pub const DEFAULT_NUM_PREDICT: u32 = 1024;
pub const DEFAULT_TIMEOUT_SECS: u64 = 180;

/// Runtime configuration for the Ollama client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmConfig {
    pub base_url: String,
    pub model: String,
    pub num_ctx: u32,
    pub temperature: f32,
    pub num_predict: u32,
    pub timeout_secs: u64,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_BASE_URL.to_string(),
            model: DEFAULT_MODEL.to_string(),
            num_ctx: DEFAULT_NUM_CTX,
            temperature: DEFAULT_TEMPERATURE,
            num_predict: DEFAULT_NUM_PREDICT,
            timeout_secs: DEFAULT_TIMEOUT_SECS,
        }
    }
}

/// Ollama HTTP client. Cheap to clone.
#[derive(Debug, Clone)]
pub struct OllamaClient {
    cfg: LlmConfig,
    http: reqwest::Client,
}

impl OllamaClient {
    pub fn new(base_url: impl Into<String>, model: impl Into<String>) -> Self {
        let cfg = LlmConfig {
            base_url: normalize_ollama_url(&base_url.into()),
            model: model.into(),
            ..LlmConfig::default()
        };
        Self::with_config(cfg)
    }

    pub fn with_config(cfg: LlmConfig) -> Self {
        let mut cfg = cfg;
        cfg.base_url = normalize_ollama_url(&cfg.base_url);
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(cfg.timeout_secs))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { cfg, http }
    }

    pub fn config(&self) -> &LlmConfig {
        &self.cfg
    }

    pub fn model_name(&self) -> &str {
        &self.cfg.model
    }

    /// GET /api/ps + /api/version. Never fails hard; returns `ok=false` on errors.
    pub async fn health(&self) -> LlmHealth {
        let base = &self.cfg.base_url;
        let mut out = LlmHealth {
            ok: false,
            error: None,
            base_url: base.clone(),
            model: self.cfg.model.clone(),
            ollama_version: None,
            model_loaded: false,
            processor: None,
            size_vram: None,
            size_total: None,
            context_length: None,
        };

        // /api/version
        match self.http.get(format!("{base}/api/version")).send().await {
            Ok(resp) => {
                if resp.status().is_success() {
                    match resp.json::<VersionResponse>().await {
                        Ok(v) => {
                            out.ollama_version = v.version;
                        }
                        Err(e) => {
                            out.error = Some(format!("version decode: {e}"));
                        }
                    }
                } else {
                    out.error = Some(format!("version status: {}", resp.status()));
                }
            }
            Err(e) => {
                out.error = Some(format!("version request: {e}"));
                return out;
            }
        }

        // /api/ps
        match self.http.get(format!("{base}/api/ps")).send().await {
            Ok(resp) => {
                if resp.status().is_success() {
                    match resp.json::<PsResponse>().await {
                        Ok(ps) => {
                            if let Some(m) = pick_loaded_model(&self.cfg.model, &ps.models) {
                                out.model_loaded = true;
                                out.size_vram = m.size_vram;
                                out.size_total = m.size;
                                out.context_length = m.context_length;
                                out.processor = m
                                    .processor
                                    .clone()
                                    .or_else(|| derive_processor(m.size_vram, m.size));
                            } else {
                                out.model_loaded = false;
                            }
                        }
                        Err(e) => {
                            out.error = Some(format!("ps decode: {e}"));
                        }
                    }
                } else {
                    out.error = Some(format!("ps status: {}", resp.status()));
                }
            }
            Err(e) => {
                out.error = Some(format!("ps request: {e}"));
            }
        }

        // ok requires a decoded version and no endpoint error,
        // even if the model is not loaded.
        out.ok = out.ollama_version.is_some() && out.error.is_none();

        out
    }

    /// Warmup: tiny 1-token chat to preload model with keep_alive=-1 and fixed num_ctx.
    pub async fn warmup(&self) -> Result<(), LlmError> {
        let messages = vec![ChatMessage::user("ping")];
        let opts = ChatOptions {
            temperature: 0.0,
            num_predict: 1,
        };
        let _ = self.chat(&messages, None, &opts).await?;
        debug!(model = %self.cfg.model, "ollama warmup complete");
        Ok(())
    }

    /// Common chat call.
    ///
    /// Always sends `stream:false`, `think:false`, `keep_alive:-1`, and fixed `options.num_ctx`.
    pub async fn chat(
        &self,
        messages: &[ChatMessage],
        format: Option<serde_json::Value>,
        opts: &ChatOptions,
    ) -> Result<ChatResult, LlmError> {
        let url = format!("{}/api/chat", self.cfg.base_url);
        let mut body = serde_json::json!({
            "model": self.cfg.model,
            "messages": messages,
            "stream": false,
            "think": false,
            "keep_alive": -1,
            "options": {
                "num_ctx": self.cfg.num_ctx,
                "temperature": opts.temperature,
                "num_predict": opts.num_predict,
            }
        });
        if let Some(fmt) = format {
            if let Some(obj) = body.as_object_mut() {
                obj.insert("format".to_string(), fmt);
            }
        }

        debug!(model = %self.cfg.model, num_ctx = self.cfg.num_ctx, temp = opts.temperature, num_predict = opts.num_predict, "ollama chat request");

        let resp = self.http.post(&url).json(&body).send().await?;
        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            let snippet = truncate_body(&text, 500);
            return Err(LlmError::HttpStatus {
                status: status.as_u16(),
                body: snippet,
            });
        }

        let parsed: ChatResponse = serde_json::from_str(&text)?;
        let content = match parsed.message {
            Some(m) => m.content,
            None => {
                warn!(model = %self.cfg.model, "ollama chat response has no message");
                return Err(LlmError::EmptyContent);
            }
        };
        if content.trim().is_empty() {
            warn!(model = %self.cfg.model, "ollama returned empty content");
            return Err(LlmError::EmptyContent);
        }

        let result = ChatResult {
            content,
            prompt_eval_count: parsed.prompt_eval_count,
            eval_count: parsed.eval_count,
            total_duration_ns: parsed.total_duration,
            load_duration_ns: parsed.load_duration,
            prompt_eval_duration_ns: parsed.prompt_eval_duration,
            eval_duration_ns: parsed.eval_duration,
        };

        debug!(
            model = %self.cfg.model,
            prompt_eval_count = ?result.prompt_eval_count,
            eval_count = ?result.eval_count,
            total_duration_ns = ?result.total_duration_ns,
            load_duration_ns = ?result.load_duration_ns,
            prompt_eval_duration_ns = ?result.prompt_eval_duration_ns,
            eval_duration_ns = ?result.eval_duration_ns,
            "ollama chat response"
        );

        Ok(result)
    }
}

fn truncate_body(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        let mut end = max;
        while end > 0 && !s.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}...", &s[..end])
    }
}

fn pick_loaded_model<'a>(configured: &str, models: &'a [PsModel]) -> Option<&'a PsModel> {
    // exact match on name or model field
    if let Some(m) = models
        .iter()
        .find(|m| m.name.as_deref() == Some(configured) || m.model.as_deref() == Some(configured))
    {
        return Some(m);
    }
    // prefix/contains fallback (tags like :latest)
    let cfg = configured.to_lowercase();
    models.iter().find(|m| {
        let name = m.name.as_deref().unwrap_or("").to_lowercase();
        let model = m.model.as_deref().unwrap_or("").to_lowercase();
        name == cfg
            || model == cfg
            || name.starts_with(&cfg)
            || cfg.starts_with(&name)
            || model.starts_with(&cfg)
            || cfg.starts_with(&model)
    })
}

fn derive_processor(size_vram: Option<u64>, size_total: Option<u64>) -> Option<String> {
    match (size_vram, size_total) {
        (Some(vram), Some(total)) if total > 0 => {
            let pct = ((vram as f64 / total as f64) * 100.0).round() as i64;
            Some(format!("{}% GPU", pct))
        }
        _ => None,
    }
}

#[derive(Debug, Deserialize)]
struct VersionResponse {
    version: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PsResponse {
    #[serde(default)]
    models: Vec<PsModel>,
}

#[derive(Debug, Deserialize)]
struct PsModel {
    name: Option<String>,
    model: Option<String>,
    size: Option<u64>,
    size_vram: Option<u64>,
    context_length: Option<u32>,
    processor: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ChatResponse {
    message: Option<ChatResponseMessage>,
    prompt_eval_count: Option<u64>,
    eval_count: Option<u64>,
    total_duration: Option<u64>,
    load_duration: Option<u64>,
    prompt_eval_duration: Option<u64>,
    eval_duration: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct ChatResponseMessage {
    content: String,
}

/// Translate a page: build messages -> chat (format=schema) -> validate.
/// On validation failure retry once with corrective message and temperature 0.1.
/// Returns `LlmError::Validation` after the second failure.
pub async fn translate_page(
    client: &OllamaClient,
    input: &PageInput,
) -> Result<TranslateOutcome, LlmError> {
    let mut messages = build_messages(input);
    let format = Some(translation_json_schema());

    // Attempt 1
    let opts1 = ChatOptions {
        temperature: client.cfg.temperature,
        num_predict: client.cfg.num_predict,
    };
    let result1 = client.chat(&messages, format.clone(), &opts1).await?;
    let raw1 = result1.content.clone();
    match validate_response_for_input(&raw1, input) {
        Ok(translations) => {
            return Ok(TranslateOutcome {
                translations,
                attempts: 1,
                raw: raw1,
                usage: Some(result1),
            });
        }
        Err(issues1) => {
            warn!(attempt = 1, issues = ?issues1, "translation validation failed, retrying");
            // Attempt 2: append corrective message
            let correction = build_correction_message(&issues1);
            messages.push(ChatMessage::assistant(raw1.clone()));
            messages.push(ChatMessage::user(correction));
            let opts2 = ChatOptions {
                temperature: 0.1,
                num_predict: client.cfg.num_predict,
            };
            let result2 = client.chat(&messages, format, &opts2).await?;
            let raw2 = result2.content.clone();
            match validate_response_for_input(&raw2, input) {
                Ok(translations) => {
                    return Ok(TranslateOutcome {
                        translations,
                        attempts: 2,
                        raw: raw2,
                        usage: Some(result2),
                    });
                }
                Err(issues2) => {
                    warn!(attempt = 2, issues = ?issues2, "translation validation failed after retry");
                    return Err(LlmError::Validation {
                        attempts: 2,
                        issues: issues2,
                        raw: raw2,
                    });
                }
            }
        }
    }
}

fn build_correction_message(issues: &[ValidationIssue]) -> String {
    let mut s = String::from(
        "이전 응답에 문제가 있습니다. 아래 문제를 고치고 JSON 객체만 다시 출력하세요. 설명/코드펜스/서론 금지.\n문제:\n",
    );
    for issue in issues {
        s.push_str("- ");
        s.push_str(&issue.to_string());
        s.push('\n');
    }
    s.push_str("위 항목을 id 그대로 한국어로 번역해 JSON으로만 응답하라.");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_base_url_matches_core_rules() {
        // Missing scheme and port -> add scheme and default port.
        let c = OllamaClient::new("0.0.0.0", "m");
        assert_eq!(c.config().base_url, "http://127.0.0.1:11434");
        let c = OllamaClient::new("localhost", "m");
        assert_eq!(c.config().base_url, "http://localhost:11434");
        // Existing scheme/port is preserved.
        let c = OllamaClient::new("http://127.0.0.1:11434", "m");
        assert_eq!(c.config().base_url, "http://127.0.0.1:11434");
        // No port -> default port appended.
        let c = OllamaClient::new("https://ollama.example", "m");
        assert_eq!(c.config().base_url, "https://ollama.example:11434");
        // Wildcard bind address with explicit port.
        let c = OllamaClient::new("0.0.0.0:11434", "m");
        assert_eq!(c.config().base_url, "http://127.0.0.1:11434");
    }

    #[test]
    fn derive_processor_pct() {
        assert_eq!(
            derive_processor(Some(50), Some(100)),
            Some("50% GPU".to_string())
        );
        assert_eq!(derive_processor(None, Some(100)), None);
    }
}
