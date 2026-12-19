//! Ollama-backed translation client and prompt/validation helpers.
//!
//! This crate provides a small, deterministic interface for translating manga page
//! text regions with a local Ollama model.

mod client;
mod memory;
mod prompt;
mod validate;

pub use client::{translate_page, LlmConfig, OllamaClient};
pub use memory::{
    cosine, select_memory, MemoryCandidate, MemoryQuery, FUZZY_PER_QUERY, MIN_FUZZY_CHARS,
    SIMILARITY_THRESHOLD,
};
pub use prompt::{
    build_messages, cache_key, match_glossary, system_prompt, translation_json_schema,
};
pub use validate::{validate_response, validate_response_for_input, ValidationIssue};

use serde::{Deserialize, Serialize};

/// Prompt/schema version used in cache keys.
pub const PROMPT_VERSION: &str = "v4";

/// Chat message sent to Ollama.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

impl ChatMessage {
    pub fn system(content: impl Into<String>) -> Self {
        Self {
            role: "system".to_string(),
            content: content.into(),
        }
    }

    pub fn user(content: impl Into<String>) -> Self {
        Self {
            role: "user".to_string(),
            content: content.into(),
        }
    }

    pub fn assistant(content: impl Into<String>) -> Self {
        Self {
            role: "assistant".to_string(),
            content: content.into(),
        }
    }
}

/// Sampling/options for a chat request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatOptions {
    pub temperature: f32,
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

/// Raw Ollama chat result with timing/usage metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ChatResult {
    pub content: String,
    pub prompt_eval_count: Option<u64>,
    pub eval_count: Option<u64>,
    pub total_duration_ns: Option<u64>,
    pub load_duration_ns: Option<u64>,
    pub prompt_eval_duration_ns: Option<u64>,
    pub eval_duration_ns: Option<u64>,
}

/// Health snapshot for the configured Ollama model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmHealth {
    pub ok: bool,
    pub error: Option<String>,
    pub base_url: String,
    pub model: String,
    pub ollama_version: Option<String>,
    pub model_loaded: bool,
    pub processor: Option<String>,
    pub size_vram: Option<u64>,
    pub size_total: Option<u64>,
    pub context_length: Option<u32>,
}

/// A glossary entry used for prompt injection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlossaryItem {
    pub src: String,
    pub dst: String,
}

/// A previously translated pair offered to the model as a reference so repeated
/// or similar lines keep one wording across the book (translation memory).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryItem {
    pub src: String,
    pub dst: String,
}

/// Input region for translation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionInput {
    /// Region index (region.idx), used as the stable translation id.
    pub id: i64,
    pub jp: String,
    /// One of: speech|narration|sfx|other
    pub class: String,
}

/// Per-page translation input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PageInput {
    pub regions: Vec<RegionInput>,
    pub glossary: Vec<GlossaryItem>,
    pub previous: Vec<String>,
    /// Reference translations of similar earlier lines; prompt-only, not part of
    /// the cache key.
    pub memory: Vec<MemoryItem>,
}

/// A single translated region.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Translation {
    pub id: i64,
    pub ko: String,
}

/// Successful translation output.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TranslateOutcome {
    pub translations: Vec<Translation>,
    pub attempts: u32,
    pub raw: String,
    pub usage: Option<ChatResult>,
}

/// Errors returned by the LLM client/translation pipeline.
#[derive(Debug, thiserror::Error)]
pub enum LlmError {
    #[error("http request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("ollama returned HTTP {status}: {body}")]
    HttpStatus { status: u16, body: String },

    #[error("failed to decode JSON response: {0}")]
    Json(#[from] serde_json::Error),

    #[error("translation validation failed after {attempts} attempt(s)")]
    Validation {
        attempts: u32,
        issues: Vec<ValidationIssue>,
        raw: String,
    },

    #[error("empty response content")]
    EmptyContent,
}

#[cfg(test)]
mod contract_tests {
    use super::*;
    use crate::validate::validate_response_for_input;

    fn sample_input() -> PageInput {
        PageInput {
            regions: vec![
                RegionInput {
                    id: 0,
                    jp: "逃げろ！".into(),
                    class: "speech".into(),
                },
                RegionInput {
                    id: 1,
                    jp: "ドキドキ".into(),
                    class: "sfx".into(),
                },
            ],
            glossary: vec![
                GlossaryItem {
                    src: "山姫".into(),
                    dst: "산히메".into(),
                },
                GlossaryItem {
                    src: "太郎".into(),
                    dst: "타로".into(),
                },
            ],
            previous: vec!["괜찮아.".into()],
            memory: Vec::new(),
        }
    }

    #[test]
    fn system_prompt_is_byte_identical_and_has_rules() {
        let a = system_prompt();
        let b = system_prompt();
        assert_eq!(a.as_bytes(), b.as_bytes());
        assert!(a.contains("JSON 객체 하나만"));
        assert!(a.contains("한자/중국어"));
        assert!(a.contains("도망쳐!"));
        assert!(a.contains("두근두근"));
        assert!(!a.contains("{date}"));
        assert!(!a.contains("2026"));
    }

    #[test]
    fn build_messages_deterministic_and_shape() {
        let mut input = sample_input();
        input.regions[0].jp = "山姫が逃げろ！".into();
        let a = build_messages(&input);
        let b = build_messages(&input);
        assert_eq!(a, b);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].role, "system");
        assert_eq!(a[1].role, "user");
        assert_eq!(a[0].content, system_prompt());
        let u = &a[1].content;
        assert!(u.contains("[용어집]"));
        assert!(u.contains("山姫 = 산히메"));
        assert!(!u.contains("太郎 = 타로"));
        assert!(u.contains("[이전 페이지 맥락]"));
        assert!(u.contains("괜찮아."));
        assert!(u.contains("[현재 페이지]"));
        assert!(u.contains("\"id\":0"));
        assert!(u.contains("\"class\":\"speech\""));
        assert!(u.ends_with("위 항목을 id 그대로 한국어로 번역해 JSON으로만 응답하라."));
    }

    #[test]
    fn build_messages_omits_empty_sections() {
        let input = PageInput {
            regions: vec![RegionInput {
                id: 0,
                jp: "はい".into(),
                class: "speech".into(),
            }],
            glossary: vec![],
            previous: vec![],
            memory: Vec::new(),
        };
        let msgs = build_messages(&input);
        let u = &msgs[1].content;
        assert!(!u.contains("[용어집]"));
        assert!(!u.contains("[이전 페이지 맥락]"));
        assert!(u.contains("[현재 페이지]"));
    }

    #[test]
    fn translation_schema_shape() {
        let s = translation_json_schema();
        assert_eq!(s["type"], "object");
        assert_eq!(s["additionalProperties"], false);
        assert_eq!(s["required"][0], "translations");
        let item = &s["properties"]["translations"]["items"];
        assert_eq!(item["required"][0], "id");
        assert_eq!(item["required"][1], "ko");
        assert_eq!(item["additionalProperties"], false);
    }

    #[test]
    fn match_glossary_returns_only_matched_unique_sorted() {
        let glossary = vec![
            GlossaryItem {
                src: "佐藤".into(),
                dst: "사토".into(),
            },
            GlossaryItem {
                src: "山姫".into(),
                dst: "산히메".into(),
            },
            GlossaryItem {
                src: "東京".into(),
                dst: "도쿄".into(),
            },
            GlossaryItem {
                src: "山姫".into(),
                dst: "산히메-중복".into(),
            },
        ];
        let texts = vec!["山姫は東京へ行く".to_string(), "山姫は笑う".to_string()];
        let got = match_glossary(&glossary, &texts);
        let srcs: Vec<&str> = got.iter().map(|g| g.src.as_str()).collect();
        assert_eq!(srcs, vec!["山姫", "東京"]);
        assert_eq!(got[0].dst, "산히메");
    }

    #[test]
    fn match_glossary_empty_cases() {
        assert!(match_glossary(&[], &["a".into()]).is_empty());
        let g = vec![GlossaryItem {
            src: "x".into(),
            dst: "y".into(),
        }];
        assert!(match_glossary(&g, &[]).is_empty());
    }

    #[test]
    fn cache_key_ignores_memory() {
        let base = sample_input();
        let mut with_mem = base.clone();
        with_mem.memory = vec![MemoryItem {
            src: "逃げろ！".into(),
            dst: "도망쳐!".into(),
        }];
        assert_eq!(cache_key("model-a", &base), cache_key("model-a", &with_mem));
    }

    #[test]
    fn cache_key_ignores_previous_but_prompt_still_carries_it() {
        let base = sample_input();
        let mut with_ctx = base.clone();
        with_ctx.previous = vec!["이전 대사A".into(), "이전 대사B".into()];
        let mut other_ctx = base.clone();
        other_ctx.previous = vec!["전혀 다른 문맥".into()];
        // 같은 입력이면 직전 문맥이 달라도 캐시 키는 같아야 한다.
        assert_eq!(
            cache_key("model-a", &with_ctx),
            cache_key("model-a", &other_ctx)
        );
        assert_eq!(cache_key("model-a", &base), cache_key("model-a", &with_ctx));
        // 프롬프트 품질을 위해 previous 는 사용자 메시지에 그대로 들어간다.
        let msgs = build_messages(&with_ctx);
        let user = &msgs[1].content;
        assert!(
            user.contains("이전 대사A"),
            "previous context missing from prompt: {user}"
        );
        assert!(
            user.contains("이전 대사B"),
            "previous context missing from prompt: {user}"
        );
        // 캐시 키 민감도(모델/영역/용어집)는 그대로 유지된다.
        assert_ne!(
            cache_key("model-a", &with_ctx),
            cache_key("model-b", &with_ctx)
        );
        let mut jp_changed = with_ctx.clone();
        jp_changed.regions[0].jp = "走れ！".into();
        assert_ne!(
            cache_key("model-a", &with_ctx),
            cache_key("model-a", &jp_changed)
        );
    }

    #[test]
    fn cache_key_stable_and_sensitive() {
        let input = sample_input();
        let k1 = cache_key("model-a", &input);
        let k2 = cache_key("model-a", &input);
        assert_eq!(k1, k2);
        assert!(k1.starts_with("translate:"));
        assert_ne!(k1, cache_key("model-b", &input));
        let mut changed = input.clone();
        changed.regions[0].jp = "走れ！".into();
        assert_ne!(k1, cache_key("model-a", &changed));
        let mut changed = input.clone();
        changed.regions[0].class = "narration".into();
        assert_ne!(k1, cache_key("model-a", &changed));
        // previous 문맥은 캐시 키에서 제외된다(웜 재실행 안정화).
        let mut changed = input.clone();
        changed.previous.push("추가".into());
        assert_eq!(k1, cache_key("model-a", &changed));
        let mut changed = input.clone();
        changed.previous.clear();
        assert_eq!(k1, cache_key("model-a", &changed));
        let mut changed = input.clone();
        changed.regions[0].jp = "山姫が逃げろ！".into();
        let k_match = cache_key("model-a", &changed);
        changed.glossary[0].dst = "다른이름".into();
        assert_ne!(k_match, cache_key("model-a", &changed));
        let mut changed2 = input.clone();
        changed2.glossary[0].dst = "다른이름".into();
        assert_eq!(k1, cache_key("model-a", &changed2));
        let mut a = input.clone();
        let mut b = input.clone();
        a.glossary = vec![
            GlossaryItem {
                src: "ZZZ".into(),
                dst: "z".into(),
            },
            GlossaryItem {
                src: "AAA".into(),
                dst: "a".into(),
            },
        ];
        b.glossary = vec![
            GlossaryItem {
                src: "AAA".into(),
                dst: "a".into(),
            },
            GlossaryItem {
                src: "ZZZ".into(),
                dst: "z".into(),
            },
        ];
        assert_eq!(cache_key("model-a", &a), cache_key("model-a", &b));
    }

    #[test]
    fn validate_ok_and_trims_and_sorts() {
        let content = r#"{"translations":[{"id":1,"ko":"  둘째  "},{"id":0,"ko":"첫째"}]}"#;
        let got = validate_response(content, &[0, 1]).unwrap();
        assert_eq!(
            got[0],
            Translation {
                id: 0,
                ko: "첫째".into()
            }
        );
        assert_eq!(
            got[1],
            Translation {
                id: 1,
                ko: "둘째".into()
            }
        );
    }

    #[test]
    fn validate_accepts_fenced_json() {
        let content = "```json\n{\"translations\":[{\"id\":0,\"ko\":\"안녕\"}]}\n```";
        let got = validate_response(content, &[0]).unwrap();
        assert_eq!(got[0].ko, "안녕");
    }

    #[test]
    fn validate_rejects_missing_id() {
        let content = r#"{"translations":[{"id":0,"ko":"안녕"}]}"#;
        let err = validate_response(content, &[0, 1]).unwrap_err();
        assert!(err
            .iter()
            .any(|e| matches!(e, ValidationIssue::MissingId(1))));
    }

    #[test]
    fn validate_rejects_extra_id() {
        let content = r#"{"translations":[{"id":0,"ko":"안녕"},{"id":2,"ko":"덤"}]}"#;
        let err = validate_response(content, &[0]).unwrap_err();
        assert!(err
            .iter()
            .any(|e| matches!(e, ValidationIssue::UnexpectedId(2))));
    }

    #[test]
    fn validate_rejects_duplicate_id() {
        let content = r#"{"translations":[{"id":0,"ko":"안녕"},{"id":0,"ko":"또"}]}"#;
        let err = validate_response(content, &[0]).unwrap_err();
        assert!(err
            .iter()
            .any(|e| matches!(e, ValidationIssue::DuplicateId(0))));
    }

    #[test]
    fn validate_rejects_empty() {
        let content = r#"{"translations":[{"id":0,"ko":"   "}]}"#;
        let err = validate_response(content, &[0]).unwrap_err();
        assert!(err
            .iter()
            .any(|e| matches!(e, ValidationIssue::EmptyTranslation(0))));
    }

    #[test]
    fn validate_rejects_japanese_kana_remains() {
        let content2 = r#"{"translations":[{"id":0,"ko":"도망쳐よ"}]}"#;
        let err = validate_response(content2, &[0]).unwrap_err();
        assert!(err
            .iter()
            .any(|e| matches!(e, ValidationIssue::JapaneseRemains { id: 0, .. })));
    }

    #[test]
    fn validate_rejects_chinese_mix() {
        let content = r#"{"translations":[{"id":0,"ko":"逃走吧"}]}"#;
        let err = validate_response(content, &[0]).unwrap_err();
        assert!(err
            .iter()
            .any(|e| matches!(e, ValidationIssue::ChineseMix { id: 0, .. })));
    }

    #[test]
    fn validate_rejects_too_long_floor() {
        let long = "가".repeat(81);
        let content = format!("{{\"translations\":[{{\"id\":0,\"ko\":\"{}\"}}]}}", long);
        let err = validate_response(&content, &[0]).unwrap_err();
        assert!(err
            .iter()
            .any(|e| matches!(e, ValidationIssue::TooLong { id: 0, .. })));
    }

    #[test]
    fn validate_rejects_refusal_or_explanation() {
        let content = r#"{"translations":[{"id":0,"ko":"번역: 도망쳐"}]}"#;
        let err = validate_response(content, &[0]).unwrap_err();
        assert!(err
            .iter()
            .any(|e| matches!(e, ValidationIssue::RefusalOrExplanation { id: 0, .. })));
        let content2 = r#"{"translations":[{"id":0,"ko":"도망쳐\n설명입니다"}]}"#;
        let err2 = validate_response(content2, &[0]).unwrap_err();
        assert!(err2
            .iter()
            .any(|e| matches!(e, ValidationIssue::RefusalOrExplanation { id: 0, .. })));
    }

    #[test]
    fn validate_accepts_json_with_prefixed_explanation() {
        // New behavior: extract JSON even with prefixed explanation
        let content = "Sure! {\"translations\":[{\"id\":0,\"ko\":\"안녕\"}]}";
        let got = validate_response(content, &[0]).unwrap();
        assert_eq!(got[0].ko, "안녕");
    }

    #[test]
    fn validate_rejects_invalid_json() {
        let err = validate_response("{not json", &[0]).unwrap_err();
        assert!(err
            .iter()
            .any(|e| matches!(e, ValidationIssue::InvalidJson(_))));
    }

    #[test]
    fn validate_jp_aware_length_uses_formula() {
        let input = PageInput {
            regions: vec![RegionInput {
                id: 0,
                jp: "あいうえおかきくけこ".into(),
                class: "speech".into(),
            }],
            glossary: vec![],
            previous: vec![],
            memory: Vec::new(),
        };
        let long = "가".repeat(81);
        let content = format!("{{\"translations\":[{{\"id\":0,\"ko\":\"{}\"}}]}}", long);
        let err = validate_response_for_input(&content, &input).unwrap_err();
        assert!(err
            .iter()
            .any(|e| matches!(e, ValidationIssue::TooLong { id: 0, len: 81 })));

        let input2 = PageInput {
            regions: vec![RegionInput {
                id: 0,
                jp: "あ".repeat(30),
                class: "speech".into(),
            }],
            glossary: vec![],
            previous: vec![],
            memory: Vec::new(),
        };
        let ok = "가".repeat(100);
        let content2 = format!("{{\"translations\":[{{\"id\":0,\"ko\":\"{}\"}}]}}", ok);
        let got = validate_response_for_input(&content2, &input2).unwrap();
        assert_eq!(got[0].ko.chars().count(), 100);
    }

    #[test]
    fn chat_message_constructors() {
        assert_eq!(ChatMessage::system("s").role, "system");
        assert_eq!(ChatMessage::user("u").role, "user");
        assert_eq!(ChatMessage::assistant("a").role, "assistant");
    }

    #[test]
    fn defaults() {
        let opts = ChatOptions::default();
        assert_eq!(opts.temperature, 0.2);
        assert_eq!(opts.num_predict, 1024);
        let cfg = LlmConfig::default();
        assert_eq!(cfg.num_ctx, 8192);
        assert_eq!(cfg.base_url, "http://localhost:11434");
        assert_eq!(cfg.model, "huihui_ai/Qwen3.8-abliterated:27b-q3_K");
    }

    /// Live smoke test against a running local Ollama.
    /// Run: cargo test -p translate-jap-llm -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn live_translate_short_lines() {
        let base = std::env::var("OLLAMA_HOST")
            .ok()
            .filter(|v| !v.trim().is_empty() && v.trim() != "0.0.0.0")
            .unwrap_or_else(|| "http://localhost:11434".to_string());
        let model = std::env::var("OLLAMA_MODEL")
            .unwrap_or_else(|_| "huihui_ai/Qwen3.8-abliterated:27b-q3_K".to_string());
        let client = OllamaClient::new(base, model);
        let health = client.health().await;
        eprintln!(
            "health: ok={} loaded={} version={:?} processor={:?} error={:?}",
            health.ok, health.model_loaded, health.ollama_version, health.processor, health.error
        );

        let input = PageInput {
            regions: vec![
                RegionInput {
                    id: 0,
                    jp: "おはよう！".into(),
                    class: "speech".into(),
                },
                RegionInput {
                    id: 1,
                    jp: "逃げろ！".into(),
                    class: "speech".into(),
                },
                RegionInput {
                    id: 2,
                    jp: "ドキドキ".into(),
                    class: "sfx".into(),
                },
            ],
            glossary: vec![],
            previous: vec![],
            memory: Vec::new(),
        };

        let start = std::time::Instant::now();
        let out = translate_page(&client, &input)
            .await
            .expect("translate_page should succeed");
        let elapsed = start.elapsed();
        eprintln!("elapsed_ms={}", elapsed.as_millis());
        eprintln!("attempts={}", out.attempts);
        for t in &out.translations {
            eprintln!("id={} ko={}", t.id, t.ko);
        }
        if let Some(u) = &out.usage {
            eprintln!(
                "prompt_eval_count={:?} eval_count={:?} total_duration_ns={:?} eval_duration_ns={:?}",
                u.prompt_eval_count, u.eval_count, u.total_duration_ns, u.eval_duration_ns
            );
        }
        assert_eq!(out.translations.len(), 3);
        assert!(out.translations.iter().all(|t| !t.ko.trim().is_empty()));
    }
}
