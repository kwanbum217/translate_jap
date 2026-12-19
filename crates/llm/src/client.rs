use std::time::Duration;

use serde::{Deserialize, Serialize};
use tracing::{debug, info, warn};
use translate_jap_core::config::normalize_ollama_url;

use crate::prompt::{
    build_messages, build_partial_messages, build_rescue_messages, translation_json_schema,
};
use crate::validate::{
    offending_chars, offending_latin_words, translations_by_id, validate_partial,
};
use crate::{
    ChatMessage, ChatOptions, ChatResult, LlmError, LlmHealth, PageInput, TranslateOutcome,
    Translation, ValidationIssue,
};

/// Default Ollama model used when none is provided.
pub const DEFAULT_MODEL: &str = "huihui_ai/Qwen3.8-abliterated:27b-q3_K";
pub const DEFAULT_BASE_URL: &str = "http://localhost:11434";
pub const DEFAULT_NUM_CTX: u32 = 8192;
pub const DEFAULT_TEMPERATURE: f32 = 0.2;
/// Output-token budget for page translation. Large pages (11-19 regions, long JP
/// text) produced truncated JSON at 1024, so the page budget has a hard floor.
pub const DEFAULT_NUM_PREDICT: u32 = 4096;
/// Temperatures for retry 1 and retry 2 (attempt 1 uses the configured temperature).
pub const RETRY_TEMPERATURES: [f32; 2] = [0.1, 0.3];
/// First attempt plus up to two corrective retries.
pub const MAX_TRANSLATE_ATTEMPTS: u32 = 3;
/// Temperatures for the single-id rescue calls made after the page attempts.
/// Each remaining id gets one call per entry, in order (0.5, 0.7, 0.9).
pub const RESCUE_TEMPERATURES: [f32; 3] = [0.5, 0.7, 0.9];
/// Hard cap on rescue chat calls for one page (up to three per remaining id, but
/// bounded so a page with many bad ids cannot explode the cost).
pub const MAX_RESCUE_CALLS_PER_PAGE: usize = 12;
/// Extra chat calls after Ollama aborts a prediction for repeating a token
/// (`HTTP 500 ... token repeat limit reached`). Not page attempts.
pub const REPEAT_LIMIT_RETRIES: u32 = 2;
/// Temperature added per repeat-limit retry (0.2 -> 0.5 -> 0.8), capped at 1.0.
pub const REPEAT_LIMIT_TEMP_STEP: f32 = 0.3;
/// Extra chat calls after a dropped or refused connection (Ollama runner restart).
pub const CONNECTION_RETRIES: u32 = 2;
/// Default pause before each connection retry.
pub const DEFAULT_CONNECTION_RETRY_DELAY: Duration = Duration::from_secs(5);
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
    /// Pause before retrying a chat call after a dropped/refused connection.
    retry_delay: Duration,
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
        Self {
            cfg,
            http,
            retry_delay: DEFAULT_CONNECTION_RETRY_DELAY,
        }
    }

    /// Pause before each connection-error retry (default 5 s: Ollama needs time to
    /// restart a crashed runner). Tests use `Duration::ZERO`.
    #[must_use]
    pub fn with_retry_delay(mut self, delay: Duration) -> Self {
        self.retry_delay = delay;
        self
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

    /// Embed `inputs` with `model` (`POST /api/embed`), one vector per input in
    /// order. No request is made for an empty input. A response with a different
    /// number of vectors is rejected.
    pub async fn embed(&self, model: &str, inputs: &[String]) -> Result<Vec<Vec<f32>>, LlmError> {
        if inputs.is_empty() {
            return Ok(Vec::new());
        }
        let url = format!("{}/api/embed", self.cfg.base_url);
        let body = serde_json::json!({ "model": model, "input": inputs });
        let resp = self.http.post(&url).json(&body).send().await?;
        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            return Err(LlmError::HttpStatus {
                status: status.as_u16(),
                body: truncate_body(&text, 500),
            });
        }
        #[derive(Deserialize)]
        struct EmbedResponse {
            embeddings: Vec<Vec<f32>>,
        }
        let parsed: EmbedResponse = serde_json::from_str(&text)?;
        if parsed.embeddings.len() != inputs.len() {
            warn!(
                got = parsed.embeddings.len(),
                want = inputs.len(),
                "ollama embed returned the wrong number of vectors"
            );
            return Err(LlmError::EmptyContent);
        }
        Ok(parsed.embeddings)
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
///
/// Up to three attempts: the first uses the configured temperature, retry 1 uses
/// 0.1 and retry 2 uses 0.3. Translations that already passed validation are
/// kept; after a failed attempt only the still-problematic ids are requested
/// again (their source text plus a concise fix hint), and the partial answer is
/// merged into the kept ones. When the first answer has no usable translation
/// (invalid JSON, no id present), the retry falls back to a full-page corrective
/// message. Returns `LlmError::Validation { attempts: 3, .. }` after the last
/// failure. When problems remain after the third attempt, each remaining id is
/// retried alone with a minimal prompt at temperatures 0.5, 0.7 and 0.9 (capped),
/// and any success is merged; `attempts` still reports the page attempts only
/// (rescue calls are internal). The returned translations follow the input id
/// order exactly.
pub async fn translate_page(
    client: &OllamaClient,
    input: &PageInput,
) -> Result<TranslateOutcome, LlmError> {
    let expected: Vec<i64> = input.regions.iter().map(|r| r.id).collect();
    let jp_by_id: std::collections::BTreeMap<i64, String> =
        input.regions.iter().map(|r| (r.id, r.jp.clone())).collect();
    let format = Some(translation_json_schema());
    let num_predict = page_num_predict(client.cfg.num_predict, client.cfg.num_ctx);

    let mut full_messages = build_messages(input);
    let mut partial: Option<PartialRetry> = None;
    let mut merged: std::collections::BTreeMap<i64, String> = std::collections::BTreeMap::new();
    // Every rejected answer per id across the page attempts, so a rescue prompt
    // can show the model what not to repeat even when the last answer omitted
    // the id entirely.
    let mut rejected: std::collections::BTreeMap<i64, Vec<String>> =
        std::collections::BTreeMap::new();

    let mut attempt: u32 = 0;
    loop {
        attempt += 1;
        let temperature = match attempt {
            1 => client.cfg.temperature,
            2 => RETRY_TEMPERATURES[0],
            _ => RETRY_TEMPERATURES[1],
        };
        let opts = ChatOptions {
            temperature,
            num_predict,
        };
        let messages = match &partial {
            Some(p) => p.messages.clone(),
            None => full_messages.clone(),
        };
        let result = chat_retrying_transient(client, &messages, format.clone(), &opts).await?;
        let raw = result.content.clone();
        for (id, ko) in translations_by_id(&raw) {
            push_unique(rejected.entry(id).or_default(), ko);
        }

        let (requested, report_unexpected): (&[i64], bool) = match &partial {
            Some(p) => (&p.ids, false),
            None => (&expected, true),
        };
        let validation = validate_partial(
            &raw,
            requested,
            &jp_by_id,
            &input.glossary,
            report_unexpected,
        );
        let had_accepted = !validation.accepted.is_empty();
        for (id, ko) in validation.accepted {
            merged.insert(id, ko);
        }
        let remaining: Vec<i64> = expected
            .iter()
            .copied()
            .filter(|id| !merged.contains_key(id))
            .collect();

        if remaining.is_empty() {
            let translations: Vec<Translation> = expected
                .iter()
                .filter_map(|id| {
                    merged.get(id).map(|ko| Translation {
                        id: *id,
                        ko: ko.clone(),
                    })
                })
                .collect();
            return Ok(TranslateOutcome {
                translations,
                attempts: attempt,
                raw,
                usage: Some(result),
            });
        }

        if attempt >= MAX_TRANSLATE_ATTEMPTS {
            warn!(
                attempt,
                issues = ?validation.issues,
                "translation validation failed after retries"
            );
            return rescue_after_failure(
                client,
                input,
                &jp_by_id,
                &mut merged,
                &remaining,
                &validation.issues,
                &raw,
                &rejected,
                num_predict,
            )
            .await;
        }
        warn!(
            attempt,
            issues = ?validation.issues,
            "translation validation failed, retrying"
        );

        if partial.is_none() && !had_accepted {
            // Nothing usable to keep (invalid JSON, no id present): correct the
            // whole page as before.
            full_messages.push(ChatMessage::assistant(raw));
            full_messages.push(ChatMessage::user(build_correction_message(
                &validation.issues,
            )));
        } else {
            let problem_lines: Vec<String> = validation.issues.iter().map(issue_fix_hint).collect();
            partial = Some(PartialRetry {
                ids: remaining.clone(),
                messages: build_partial_messages(input, &remaining, &problem_lines),
            });
        }
    }
}

/// Give the ids still invalid after the page attempts one last chance and
/// convert the rescue result into the page outcome.
#[allow(clippy::too_many_arguments)]
async fn rescue_after_failure(
    client: &OllamaClient,
    input: &PageInput,
    jp_by_id: &std::collections::BTreeMap<i64, String>,
    merged: &mut std::collections::BTreeMap<i64, String>,
    remaining: &[i64],
    page_issues: &[ValidationIssue],
    page_raw: &str,
    rejected: &std::collections::BTreeMap<i64, Vec<String>>,
    num_predict: u32,
) -> Result<TranslateOutcome, LlmError> {
    match rescue_remaining(
        client,
        input,
        jp_by_id,
        merged,
        remaining,
        page_issues,
        page_raw,
        rejected,
        num_predict,
    )
    .await?
    {
        RescueOutcome::Done(done) => {
            let translations: Vec<Translation> = input
                .regions
                .iter()
                .filter_map(|r| {
                    merged.get(&r.id).map(|ko| Translation {
                        id: r.id,
                        ko: ko.clone(),
                    })
                })
                .collect();
            Ok(TranslateOutcome {
                translations,
                attempts: MAX_TRANSLATE_ATTEMPTS,
                raw: done.raw,
                usage: done.usage,
            })
        }
        RescueOutcome::Failed(failure) => Err(LlmError::Validation {
            attempts: MAX_TRANSLATE_ATTEMPTS,
            issues: failure.issues,
            raw: failure.raw,
        }),
    }
}

/// Successful rescue pass: the last raw answer and its usage.
struct RescueResult {
    raw: String,
    usage: Option<ChatResult>,
}

/// Rescue failure: the issues still open for the ids that remain invalid and the
/// last raw answer.
struct RescueFailure {
    issues: Vec<ValidationIssue>,
    raw: String,
}

/// Result of the rescue pass: all remaining ids recovered, or still invalid.
enum RescueOutcome {
    Done(RescueResult),
    Failed(RescueFailure),
}

/// Retranslate every remaining id on its own with a minimal prompt.
///
/// Runs only after all [`MAX_TRANSLATE_ATTEMPTS`] page attempts failed. Each id
/// gets at most [`RESCUE_TEMPERATURES`].len() calls (temperature 0.5, 0.7, then
/// 0.9) and the page is capped at [`MAX_RESCUE_CALLS_PER_PAGE`] rescue calls. An
/// answer is validated for its own id only and merged into `merged`; there is
/// no partial success, so `Done` means every remaining id is now valid.
#[allow(clippy::too_many_arguments)]
async fn rescue_remaining(
    client: &OllamaClient,
    input: &PageInput,
    jp_by_id: &std::collections::BTreeMap<i64, String>,
    merged: &mut std::collections::BTreeMap<i64, String>,
    remaining: &[i64],
    page_issues: &[ValidationIssue],
    page_raw: &str,
    rejected: &std::collections::BTreeMap<i64, Vec<String>>,
    num_predict: u32,
) -> Result<RescueOutcome, LlmError> {
    let mut calls = 0usize;
    info!(remaining = ?remaining, "llm rescue start");
    let mut issues: Vec<ValidationIssue> = Vec::new();
    let mut prior: std::collections::BTreeMap<i64, Vec<String>> = rejected.clone();
    let mut last_raw = page_raw.to_string();
    let mut last_usage: Option<ChatResult> = None;

    for id in remaining {
        let mut rescued = false;
        for (retry, temperature) in RESCUE_TEMPERATURES.iter().enumerate() {
            if calls >= MAX_RESCUE_CALLS_PER_PAGE {
                break;
            }
            let problem_lines: Vec<String> = page_issues
                .iter()
                .filter(|issue| issue_id(issue) == Some(*id))
                .map(issue_fix_hint)
                .collect();
            let messages = build_rescue_messages(
                input,
                *id,
                prior.get(id).map(Vec::as_slice).unwrap_or(&[]),
                &problem_lines,
                retry as u32 + 1,
            );
            let opts = ChatOptions {
                temperature: *temperature,
                num_predict,
            };
            calls += 1;
            let result = client
                .chat(&messages, Some(translation_json_schema()), &opts)
                .await?;
            last_raw = result.content.clone();
            let validation = validate_partial(&last_raw, &[*id], jp_by_id, &input.glossary, false);
            if let Some(ko) = validation.accepted.get(id) {
                merged.insert(*id, ko.clone());
                last_usage = Some(result);
                rescued = true;
                break;
            }
            issues.extend(validation.issues);
            if let Some(ko) = translations_by_id(&last_raw).get(id) {
                push_unique(prior.entry(*id).or_default(), ko.clone());
            }
            last_usage = Some(result);
        }
        if !rescued && !issues.iter().any(|issue| issue_id(issue) == Some(*id)) {
            issues.push(ValidationIssue::MissingId(*id));
        }
    }

    let still_remaining: Vec<i64> = remaining
        .iter()
        .copied()
        .filter(|id| !merged.contains_key(id))
        .collect();
    // 호출당 종료 로그 1줄: 성공/실패 id 수와 실제 호출 수(page 정보는 상위 로그가 담당).
    if still_remaining.is_empty() {
        info!(calls, recovered = remaining.len(), "llm rescue succeeded");
        return Ok(RescueOutcome::Done(RescueResult {
            raw: last_raw,
            usage: last_usage,
        }));
    }

    warn!(
        calls,
        recovered = remaining.len() - still_remaining.len(),
        failed_ids = ?still_remaining,
        "llm rescue failed for some ids"
    );
    let mut final_issues: Vec<ValidationIssue> = Vec::new();
    for id in &still_remaining {
        for issue in issues.iter().filter(|issue| issue_id(issue) == Some(*id)) {
            push_issue_unique(&mut final_issues, issue.clone());
        }
        if !final_issues
            .iter()
            .any(|issue| issue_id(issue) == Some(*id))
        {
            final_issues.push(ValidationIssue::MissingId(*id));
        }
    }
    Ok(RescueOutcome::Failed(RescueFailure {
        issues: final_issues,
        raw: last_raw,
    }))
}

/// Append `value` unless an equal string is already listed.
fn push_unique(items: &mut Vec<String>, value: String) {
    if !items.contains(&value) {
        items.push(value);
    }
}

/// Append `issue` unless the same kind of issue for the same id is already listed.
/// Rescue can produce the same kind several times with different text; one entry
/// per id and kind keeps the error readable.
fn push_issue_unique(items: &mut Vec<ValidationIssue>, issue: ValidationIssue) {
    let id = issue_id(&issue);
    let kind = std::mem::discriminant(&issue);
    if !items
        .iter()
        .any(|existing| issue_id(existing) == id && std::mem::discriminant(existing) == kind)
    {
        items.push(issue);
    }
}

/// The region id an issue refers to, or `None` for whole-response issues.
fn issue_id(issue: &ValidationIssue) -> Option<i64> {
    match issue {
        ValidationIssue::InvalidJson(_) => None,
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
    }
}

/// Pending partial retranslation: the ids still missing a valid translation and
/// the request that asks for exactly those ids.
struct PartialRetry {
    ids: Vec<i64>,
    messages: Vec<ChatMessage>,
}

/// True for Ollama's HTTP 500 abort when the model loops on one token.
fn is_repeat_limit_error(err: &LlmError) -> bool {
    matches!(err, LlmError::HttpStatus { status: 500, body } if body.contains("token repeat limit"))
}

/// True for a transport failure worth retrying: the connection was refused,
/// reset or closed before a response (Ollama restarting its runner). Timeouts and
/// body-decode errors are not retried.
fn is_transient_connection_error(err: &LlmError) -> bool {
    matches!(err, LlmError::Http(e) if !e.is_timeout() && (e.is_connect() || e.is_request()))
}

/// `client.chat` with two bounded, independent retry budgets:
/// - Ollama aborting for a token repeat loop: retried at a higher temperature;
/// - a dropped/refused connection: retried after `retry_delay`, same temperature.
///
/// Any other error is returned at once.
async fn chat_retrying_transient(
    client: &OllamaClient,
    messages: &[ChatMessage],
    format: Option<serde_json::Value>,
    opts: &ChatOptions,
) -> Result<ChatResult, LlmError> {
    let mut repeat_retries: u32 = 0;
    let mut connection_retries: u32 = 0;
    loop {
        let temperature =
            (opts.temperature + REPEAT_LIMIT_TEMP_STEP * repeat_retries as f32).min(1.0);
        let attempt_opts = ChatOptions {
            temperature,
            num_predict: opts.num_predict,
        };
        match client.chat(messages, format.clone(), &attempt_opts).await {
            Err(err) if is_repeat_limit_error(&err) && repeat_retries < REPEAT_LIMIT_RETRIES => {
                repeat_retries += 1;
                warn!(
                    repeat_retries,
                    "ollama aborted for token repeat limit, retrying hotter"
                );
            }
            Err(err)
                if is_transient_connection_error(&err)
                    && connection_retries < CONNECTION_RETRIES =>
            {
                connection_retries += 1;
                warn!(connection_retries, error = %err, "ollama connection error, retrying");
                tokio::time::sleep(client.retry_delay).await;
            }
            other => return other,
        }
    }
}

/// Output-token budget for a page request: the configured value is a floor-aware
/// budget (never below [`DEFAULT_NUM_PREDICT`]) and never exceeds `num_ctx`.
fn page_num_predict(configured: u32, num_ctx: u32) -> u32 {
    configured.max(DEFAULT_NUM_PREDICT).min(num_ctx)
}

/// Corrective user message for a retry. Lists each issue with its id, the
/// offending text and characters, and a concrete fix; asks for the full JSON
/// object again (not a diff) and tells the model not to reuse the old answer.
fn build_correction_message(issues: &[ValidationIssue]) -> String {
    let mut s = String::from(
        "이전 응답에 문제가 있습니다. 아래 항목만 고쳐서 JSON 객체 하나로 다시 출력하세요. 설명/코드펜스/서론 금지. 이전 응답을 그대로 재사용하지 말고 다시 번역하세요.\n문제:\n",
    );
    for issue in issues {
        s.push_str("- ");
        s.push_str(&issue_fix_hint(issue));
        s.push('\n');
    }
    s.push_str(
        "번역문에 영문 단어(알파벳 4자 이상)·한자·가나를 남기지 마라. 모든 region id를 빠짐없이 한 번씩 포함한 {\"translations\":[{\"id\":0,\"ko\":\"...\"}]} 형식의 JSON 객체 하나만 출력하라.",
    );
    s
}

/// `(문제 문자: 也, 好, 美)` for text-based issues, empty otherwise.
fn offending_chars_hint(issue: &ValidationIssue) -> String {
    let chars = offending_chars(issue);
    if chars.is_empty() {
        return String::new();
    }
    let list: Vec<String> = chars.iter().map(|c| c.to_string()).collect();
    format!("(문제 문자: {})", list.join(", "))
}

/// `(문제 단어: exposed, kadar)` for a Latin-word issue, empty otherwise.
fn latin_words_hint(issue: &ValidationIssue) -> String {
    let words = offending_latin_words(issue);
    if words.is_empty() {
        return String::new();
    }
    format!("(문제 단어: {})", words.join(", "))
}

/// One line per issue: the id (or the failing form), the offending text, and the fix.
fn issue_fix_hint(issue: &ValidationIssue) -> String {
    match issue {
        ValidationIssue::InvalidJson(_) => {
            "JSON 형식 오류: 설명 없이 JSON 객체 하나만({\"translations\": [...]}) 출력하라."
                .to_string()
        }
        ValidationIssue::MissingId(id) => {
            format!("id {id}: 번역이 빠졌다. 이 id의 번역을 추가하라.")
        }
        ValidationIssue::UnexpectedId(id) => {
            format!("id {id}: 입력에 없는 id다. 이 항목을 삭제하라.")
        }
        ValidationIssue::DuplicateId(id) => {
            format!("id {id}: 중복되었다. 한 번만 남겨라.")
        }
        ValidationIssue::EmptyTranslation(id) => {
            format!("id {id}: 번역이 비어 있다. 한국어 번역을 채워라.")
        }
        ValidationIssue::JapaneseRemains { id, text } => format!(
            "id {id}: \"{text}\" 에 일본어 가나가 남아 있다{}. 가나는 반드시 한국어 발음이나 의성어/의태어로 바꿔라(예: 두근두근).",
            offending_chars_hint(issue)
        ),
        ValidationIssue::ChineseMix { id, text } => format!(
            "id {id}: \"{text}\" 에 한자가 섞여 있다{}. 한자를 쓰지 말고 반드시 한국어 한글로만 번역하라.",
            offending_chars_hint(issue)
        ),
        ValidationIssue::LatinRemains { id, text } => format!(
            "id {id}: \"{text}\" 에 영문 단어가 남아 있다{}. 영문 단어는 한국어 발음이나 한국어 표현으로 바꿔라.",
            latin_words_hint(issue)
        ),
        ValidationIssue::NumberMismatch { id, text } => format!(
            "id {id}: \"{text}\" 에 원문의 숫자가 보존되지 않았다. 숫자 값과 개수를 원문과 동일하게 유지하라."
        ),
        ValidationIssue::GarbledText { id, text } => format!(
            "id {id}: \"{text}\" 에 깨진 문자(<0x..> 토큰 또는 단독 자음/모음)가 있다. 완성된 한글 단어로 다시 쓰고, 작은 っ 같은 소리는 점이나 생략으로 처리하라."
        ),
        ValidationIssue::GlossaryMismatch { id, term } => {
            format!("id {id}: 용어집 필수 표기 \"{term}\" 를 번역에 포함하라.")
        }
        ValidationIssue::TooLong { id, len } => {
            format!("id {id}: {len}자로 너무 길다. 원문 길이에 맞게 짧게 줄여라.")
        }
        ValidationIssue::RefusalOrExplanation { id, text } => {
            format!("id {id}: \"{text}\" 은 설명/거부 문장이다. 번역문만 남겨라.")
        }
    }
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
    fn garbled_text_hint_names_the_problem_and_fix() {
        let hint = issue_fix_hint(&ValidationIssue::GarbledText {
            id: 4,
            text: "이...거...ㅆ...".into(),
        });
        assert!(hint.contains("id 4"), "{hint}");
        assert!(hint.contains("깨진"), "{hint}");
        assert_eq!(
            issue_id(&ValidationIssue::GarbledText {
                id: 4,
                text: "x".into()
            }),
            Some(4)
        );
    }

    #[test]
    fn correction_message_japanese_remains_names_id_text_and_fix() {
        let msg = build_correction_message(&[ValidationIssue::JapaneseRemains {
            id: 3,
            text: "좋아ー! こんにちは".to_string(),
        }]);
        assert!(msg.contains("id 3"), "missing id: {msg}");
        assert!(
            msg.contains("좋아ー! こんにちは"),
            "missing offending text: {msg}"
        );
        assert!(
            msg.contains("한국어 발음"),
            "missing kana fix instruction: {msg}"
        );
    }

    #[test]
    fn correction_message_chinese_mix_asks_hangul_only() {
        let msg = build_correction_message(&[ValidationIssue::ChineseMix {
            id: 1,
            text: "观望정도는...".to_string(),
        }]);
        assert!(msg.contains("id 1"), "missing id: {msg}");
        assert!(
            msg.contains("观望정도는..."),
            "missing offending text: {msg}"
        );
        assert!(msg.contains("한자"), "missing hanja instruction: {msg}");
        assert!(
            msg.contains("한글로만"),
            "missing hangul-only instruction: {msg}"
        );
    }

    #[test]
    fn correction_message_invalid_json_asks_single_object() {
        let msg =
            build_correction_message(&[ValidationIssue::InvalidJson("expected value".into())]);
        assert!(
            msg.contains("JSON 객체 하나"),
            "missing single-object instruction: {msg}"
        );
        assert!(
            msg.contains("JSON 객체 하나만"),
            "missing single-object-only instruction: {msg}"
        );
    }

    #[test]
    fn correction_message_chinese_mix_lists_offending_chars() {
        let msg = build_correction_message(&[ValidationIssue::ChineseMix {
            id: 4,
            text: "어떻든也好美......".to_string(),
        }]);
        assert!(msg.contains("id 4"), "missing id: {msg}");
        assert!(
            msg.contains("문제 문자: 也, 好, 美"),
            "missing offending char list: {msg}"
        );
        assert!(
            msg.contains("한글로만"),
            "missing hangul-only instruction: {msg}"
        );
    }

    #[test]
    fn correction_message_japanese_remains_lists_each_kana() {
        let msg = build_correction_message(&[ValidationIssue::JapaneseRemains {
            id: 0,
            text: "ママ 최고♪".to_string(),
        }]);
        assert!(
            msg.contains("문제 문자: マ, マ"),
            "missing offending kana list: {msg}"
        );
        assert!(msg.contains("한국어 발음"), "missing kana fix: {msg}");
    }

    #[test]
    fn correction_message_asks_not_to_reuse_previous_response() {
        let msg = build_correction_message(&[ValidationIssue::ChineseMix {
            id: 1,
            text: "观望정도는...".to_string(),
        }]);
        assert!(
            msg.contains("재사용하지 말"),
            "missing no-reuse instruction: {msg}"
        );
    }

    #[test]
    fn correction_message_latin_remains_lists_words_and_forbids_english() {
        let msg = build_correction_message(&[ValidationIssue::LatinRemains {
            id: 20,
            text: "색기를 드러내서 exposed 하세요".to_string(),
        }]);
        assert!(msg.contains("id 20"), "missing id: {msg}");
        assert!(
            msg.contains("문제 단어: exposed"),
            "missing offending word: {msg}"
        );
        assert!(
            msg.contains("영문"),
            "missing english fix instruction: {msg}"
        );
        assert!(
            msg.contains("한국어"),
            "missing korean fix instruction: {msg}"
        );
    }

    #[test]
    fn issue_fix_hint_latin_remains_names_every_word() {
        let hint = issue_fix_hint(&ValidationIssue::LatinRemains {
            id: 4,
            text: "kadar 하고 kadar".to_string(),
        });
        assert!(hint.contains("문제 단어: kadar, kadar"), "{hint}");
    }

    #[test]
    fn issue_fix_hints_require_preserved_numbers_and_glossary_terms() {
        let number = issue_fix_hint(&ValidationIssue::NumberMismatch {
            id: 7,
            text: "사람".into(),
        });
        let glossary = issue_fix_hint(&ValidationIssue::GlossaryMismatch {
            id: 8,
            term: "미사키".into(),
        });
        assert!(number.contains("숫자 값과 개수"), "{number}");
        assert!(glossary.contains("미사키"), "{glossary}");
    }

    #[test]
    fn rescue_budget_is_three_temperatures_and_twelve_calls_per_page() {
        assert_eq!(RESCUE_TEMPERATURES.len(), 3);
        assert_eq!(RESCUE_TEMPERATURES.get(2).copied(), Some(0.9));
        assert_eq!(MAX_RESCUE_CALLS_PER_PAGE, 12);
    }

    #[test]
    fn page_num_predict_has_4096_floor() {
        assert_eq!(page_num_predict(1024, 8192), 4096);
        assert_eq!(page_num_predict(4096, 8192), 4096);
        assert_eq!(page_num_predict(6000, 8192), 6000);
    }

    #[test]
    fn page_num_predict_never_exceeds_num_ctx() {
        assert_eq!(page_num_predict(1024, 2048), 2048);
        assert_eq!(page_num_predict(8192, 8192), 8192);
    }

    #[test]
    fn correction_message_covers_length_refusal_and_id_set_issues() {
        let msg = build_correction_message(&[
            ValidationIssue::TooLong { id: 4, len: 90 },
            ValidationIssue::RefusalOrExplanation {
                id: 5,
                text: "설명입니다".to_string(),
            },
            ValidationIssue::MissingId(6),
            ValidationIssue::UnexpectedId(7),
            ValidationIssue::DuplicateId(8),
            ValidationIssue::EmptyTranslation(9),
        ]);
        assert!(
            msg.contains("id 4") && msg.contains("90자"),
            "length: {msg}"
        );
        assert!(
            msg.contains("id 5") && msg.contains("설명입니다"),
            "refusal: {msg}"
        );
        assert!(
            msg.contains("id 6") && msg.contains("빠졌"),
            "missing: {msg}"
        );
        assert!(
            msg.contains("id 7") && msg.contains("삭제"),
            "unexpected: {msg}"
        );
        assert!(
            msg.contains("id 8") && msg.contains("중복"),
            "duplicate: {msg}"
        );
        assert!(msg.contains("id 9") && msg.contains("비어"), "empty: {msg}");
    }

    #[test]
    fn correction_message_preserves_issue_order() {
        let msg = build_correction_message(&[
            ValidationIssue::MissingId(2),
            ValidationIssue::UnexpectedId(7),
            ValidationIssue::DuplicateId(0),
        ]);
        let a = msg.find("id 2").expect("id 2 present");
        let b = msg.find("id 7").expect("id 7 present");
        let c = msg.find("id 0").expect("id 0 present");
        assert!(a < b && b < c, "issue order not preserved: {msg}");
    }

    #[test]
    fn correction_message_empty_issues_keeps_base_instruction() {
        let msg = build_correction_message(&[]);
        assert!(msg.contains("이전 응답에 문제가 있습니다"));
        assert!(msg.contains("JSON 객체 하나"));
        assert!(
            msg.contains("{\"translations\""),
            "retry format missing: {msg}"
        );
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
