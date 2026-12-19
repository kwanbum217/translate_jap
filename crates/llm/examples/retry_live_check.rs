//! Live check of the retry contract on pages that failed the optimized E2E run.
//!
//! Reads the benchmark `translation.json`, rebuilds each page's `PageInput`
//! (regions + last 4 Korean lines of the previous page), and calls
//! `translate_page` against a real Ollama. Prints one line per page with the
//! outcome, attempt count and issue kinds.
//!
//! Run (model already loaded, keep_alive -1 policy):
//! ```sh
//! cargo run -p translate-jap-llm --example retry_live_check
//! # custom pages / file:
//! RETRY_CHECK_PAGES=20,26 RETRY_CHECK_JSON=data/outputs/.../out/translation.json \
//!   cargo run -p translate-jap-llm --example retry_live_check
//! ```
//!
//! This hits a real model and can take minutes; it is not part of `cargo test`.

use std::collections::BTreeMap;

use serde_json::Value;
use translate_jap_llm::{
    translate_page, GlossaryItem, LlmConfig, LlmError, OllamaClient, PageInput, RegionInput,
};

const DEFAULT_JSON: &str = "data/outputs/opt-bench-20261218-180923/out/translation.json";
const DEFAULT_PAGES: &[i64] = &[15, 18, 19, 20, 23, 25, 26];

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let json_path = std::env::var("RETRY_CHECK_JSON").unwrap_or_else(|_| DEFAULT_JSON.to_string());
    let pages: Vec<i64> = match std::env::var("RETRY_CHECK_PAGES") {
        Ok(v) => v
            .split(',')
            .filter_map(|s| s.trim().parse::<i64>().ok())
            .collect(),
        Err(_) => DEFAULT_PAGES.to_vec(),
    };

    let doc: Value = serde_json::from_str(&std::fs::read_to_string(&json_path)?)?;
    let entries = doc["pages"].as_array().ok_or("pages array missing")?;
    let by_idx: BTreeMap<i64, &Value> = entries
        .iter()
        .filter_map(|p| p["page_idx"].as_i64().map(|idx| (idx, p)))
        .collect();

    let base_url = std::env::var("OLLAMA_BASE_URL")
        .or_else(|_| std::env::var("OLLAMA_HOST"))
        .unwrap_or_else(|_| "http://localhost:11434".to_string());
    let model = std::env::var("OLLAMA_MODEL").ok();
    let client = match model {
        Some(m) => OllamaClient::new(base_url, m),
        None => OllamaClient::with_config(LlmConfig {
            base_url,
            ..LlmConfig::default()
        }),
    };

    println!(
        "model={} base_url={} pages={:?} json={}",
        client.model_name(),
        client.config().base_url,
        pages,
        json_path
    );

    let mut ok = 0usize;
    let mut failed = 0usize;
    for idx in pages {
        let Some(entry) = by_idx.get(&idx) else {
            println!("page {idx}: SKIP (not in {json_path})");
            continue;
        };
        let input = page_input(&by_idx, entry);
        let started = std::time::Instant::now();
        match translate_page(&client, &input).await {
            Ok(out) => {
                ok += 1;
                println!(
                    "page {idx}: OK attempts={} regions={} elapsed={:.1}s",
                    out.attempts,
                    out.translations.len(),
                    started.elapsed().as_secs_f64()
                );
            }
            Err(LlmError::Validation {
                attempts,
                issues,
                raw,
            }) => {
                failed += 1;
                let kinds: Vec<String> = issues.iter().map(issue_kind).collect();
                println!(
                    "page {idx}: FAIL attempts={attempts} issues=[{}] raw_len={} elapsed={:.1}s",
                    kinds.join(", "),
                    raw.chars().count(),
                    started.elapsed().as_secs_f64()
                );
                println!("  raw head: {}", snippet(&raw, 0, 160));
                println!(
                    "  raw tail: {}",
                    snippet(&raw, raw.chars().count().saturating_sub(160), 160)
                );
            }
            Err(e) => {
                failed += 1;
                println!(
                    "page {idx}: ERROR {e} elapsed={:.1}s",
                    started.elapsed().as_secs_f64()
                );
            }
        }
    }
    println!("done: {ok} ok / {failed} failed");
    Ok(())
}

fn page_input(by_idx: &BTreeMap<i64, &Value>, entry: &Value) -> PageInput {
    let regions = entry["regions"]
        .as_array()
        .map(|rs| {
            rs.iter()
                .filter_map(|r| {
                    let id = r["idx"].as_i64()?;
                    let jp = r["jp"].as_str()?.to_string();
                    let class = r["class"].as_str().unwrap_or("other").to_string();
                    Some(RegionInput { id, jp, class })
                })
                .collect()
        })
        .unwrap_or_default();

    let idx = entry["page_idx"].as_i64().unwrap_or(-1);
    let previous: Vec<String> = by_idx
        .get(&(idx - 1))
        .and_then(|p| p["regions"].as_array())
        .map(|rs| {
            rs.iter()
                .filter_map(|r| r["ko"].as_str())
                .filter(|ko| !ko.trim().is_empty())
                .map(|ko| ko.trim().to_string())
                .collect::<Vec<_>>()
        })
        .map(|mut kos| {
            let keep = kos.len().saturating_sub(4);
            kos.split_off(keep)
        })
        .unwrap_or_default();

    PageInput {
        regions,
        glossary: Vec::<GlossaryItem>::new(),
        previous,
        memory: Vec::new(),
    }
}

fn issue_kind(issue: &translate_jap_llm::ValidationIssue) -> String {
    use translate_jap_llm::ValidationIssue as V;
    match issue {
        V::InvalidJson(_) => "InvalidJson".to_string(),
        V::MissingId(id) => format!("MissingId({id})"),
        V::UnexpectedId(id) => format!("UnexpectedId({id})"),
        V::DuplicateId(id) => format!("DuplicateId({id})"),
        V::EmptyTranslation(id) => format!("Empty({id})"),
        V::JapaneseRemains { id, .. } => format!("JapaneseRemains({id})"),
        V::ChineseMix { id, .. } => format!("ChineseMix({id})"),
        V::LatinRemains { id, .. } => format!("LatinRemains({id})"),
        V::NumberMismatch { id, .. } => format!("NumberMismatch({id})"),
        V::GarbledText { id, .. } => format!("GarbledText({id})"),
        V::GlossaryMismatch { id, .. } => format!("GlossaryMismatch({id})"),
        V::TooLong { id, .. } => format!("TooLong({id})"),
        V::RefusalOrExplanation { id, .. } => format!("Refusal({id})"),
    }
}

/// `len` chars starting at char offset `start`, with an ellipsis marker.
fn snippet(s: &str, start: usize, len: usize) -> String {
    let total = s.chars().count();
    let body: String = s.chars().skip(start).take(len).collect();
    let mut out = String::new();
    if start > 0 {
        out.push_str("...");
    }
    out.push_str(&body);
    if start + len < total {
        out.push_str("...");
    }
    out.replace('\n', "\\n")
}
