# Worker: Builder-LLM (`crates/llm`)

You are **Builder-LLM** in an Orca orchestration. Workspace (shared with other workers):
`/Users/kwanbum/Documents/korea_IT/langchain_ai_vision/translate_jap`

## Read first
1. `docs/architecture/CONTRACT.md` — sections **0 (rules), 1, 2, 3 (your API)**.
2. `docs/reference/MODELS.md` — section **5 (Ollama)**.
3. `docs/planning/PLAN.md` — sections 3.3 (step 6), 5.2 (prompt/token budget), 10 (risks).
4. `crates/core/src/*.rs` — actual core types/helpers you must use.

## Task
Implement `crates/llm` completely per CONTRACT section 3:
- `OllamaClient` (`new`, `with_config`, `config`, `model_name`, `health`, `warmup`, `chat`) using `reqwest 0.13` JSON (not streaming needed).
  - Every request: `stream:false`, `think:false`, `keep_alive:-1`, `options.num_ctx` fixed (default 8192), `options.temperature`, `options.num_predict`; optional `format` JSON schema.
  - `health()`: `GET /api/ps` + `GET /api/version`, never fails hard (returns `ok=false, error=Some(..)`), extracts whether the configured model is loaded, `processor` if present else derive from `size_vram/size`, context_length, size_vram, size_total.
  - `warmup()`: tiny chat (e.g. user "ping", num_predict 1) to preload with `keep_alive:-1`.
- Prompt builder: `system_prompt()` (fixed byte-identical Korean rules + 1 few-shot example), `build_messages(input)`, `translation_json_schema()` per CONTRACT.
- `match_glossary` (Aho-Corasick or equivalent; only matched entries, unique, sorted by `src`).
- `cache_key(model, input)` deterministic (uses `translate_jap_core::translation_cache_key`, includes `PROMPT_VERSION`, `system_prompt` hash, matched glossary, previous context, regions id/jp/class). Must be independent of HashMap iteration order.
- `validate_response(content, expected_ids)` with all `ValidationIssue` variants and rules in CONTRACT (JSON only with optional code fence, exact id set, no duplicate/missing/extra, empty, kana remains, Chinese/Hanja mix ratio, too long, refusal/explanation text; sort output by expected_ids order).
- `translate_page(client, input)`: build → chat(format=schema) → validate; on validation failure retry **once** with corrective message appended and temperature 0.1; return `LlmError::Validation { attempts, issues, raw }` after second failure; success gives attempts = 1 or 2.

Use `thiserror` for `LlmError` (variants for HTTP/transport, non-2xx with body snippet, JSON decode, Validation, etc.), `tracing::debug!/warn!` for timings (prompt_eval_count, eval_count, durations). No `unwrap()` in non-test code. `OllamaClient` must be `Clone + Send + Sync`.

Suggested deps (edit `crates/llm/Cargo.toml`; keep `translate-jap-core` path dep): `reqwest = { version = "0.13", default-features = false, features = ["json", "rustls-tls"] }` (if rustls build is slow, default features with native-tls is also fine on macOS), `tokio = { version = "1", features = ["sync", "time", "rt", "macros"] }`, `serde`, `serde_json`, `thiserror`, `tracing`, `aho-corasick`. Dev-deps: `tokio = { version = "1", features = ["full"] }`.

## Tests / evidence (required)
- Unit tests (no model/network): schema validity, deterministic `system_prompt`/`build_messages` (no timestamps, same input → identical bytes), `match_glossary`, `cache_key` stability & sensitivity, all `validate_response` cases (valid, fenced json, missing id, duplicate id, extra id, empty, kana remains, Hanja/Chinese mix, too long, explanation/refusal).
- One `#[ignore]` live test using Ollama at `http://localhost:11434` (already running, model loaded): 2–3 short Japanese lines → Korean JSON. Run it: `cargo test -p translate-jap-llm -- --ignored --nocapture` and include actual output (translations + timing) in your report. If it fails, include the exact error.
- Run `cargo test -p translate-jap-llm` and report the summary.

## Rules
- Only edit `crates/llm/**`. Never touch root `Cargo.toml`, `crates/core`, `docs/` (except nothing), other crates. No git commit/checkout. No `unsafe`.
- Other workers are implementing other crates in the same workspace; ignore their files and cargo lock waits.
- Finish with a concise report: what you implemented (files), public API deviations from CONTRACT (if any), commands + results, open issues.
