# Worker: LLM contract review fixes

## Mission
Address the confirmed LLM correctness/test gaps in `docs/reviews/core-llm-render-review.md` while preserving the active public API used by `crates/server`.

## Read first
- `AGENTS.md`
- `docs/architecture/CONTRACT.md` sections 0–3
- `docs/guides/TDD.md` sections 3–6
- `docs/reference/MODELS.md` section 5
- `docs/reviews/core-llm-render-review.md`
- `crates/llm/Cargo.toml` and all files under `crates/llm/src/`
- `crates/core/src/config.rs` for the shared Ollama URL normalizer

## Required changes
1. Add deterministic, network-independent tests for `translate_page` retry success and retry failure, including attempt count, corrective message, and retry temperature `0.1`; use a local mock HTTP server or an injectable test seam.
2. Add fixture-based health parsing tests for `/api/ps` and `/api/version`, plus an incomplete/empty response case. Do not call a live Ollama service.
3. Add/verify tests for missing/empty chat content and appropriate error propagation.
4. Resolve stale, uncompiled source files (`types.rs`, `error.rs`, `translate.rs`) that duplicate or conflict with the active implementation. Consolidate needed tests/behavior into the active module tree or remove genuinely obsolete files; do not simply add `mod` declarations if that breaks the current API. Preserve server-facing signatures.
5. Bring URL normalization in line with `translate_jap_core::config::normalize_ollama_url` for missing scheme/port and wildcard hosts, with regression tests.
6. Align the ChineseMix 25% boundary and newline/explanation behavior with CONTRACT 3. Add boundary tests: exact-threshold ChineseMix, legitimate multiline translation, and multiline explanatory output. If any wording remains ambiguous, explain the choice and keep the behavior narrow.

## TDD and verification
- Work test-by-test: add a failing test, run it, then implement and rerun. Capture actual Red and Green output for the retry/health behavior and any validation boundary changed.
- Run `source "$HOME/.cargo/env" && cargo test -p translate-jap-llm` and `cargo check -p translate-jap-llm --all-targets`; report exact results and workspace blockers.
- Do not run the ignored live Ollama test unless explicitly authorized; use local deterministic fixtures.
- Include test matrix, Red→Green evidence, and any remaining contract ambiguity in `worker_done`.

## Constraints
- Edit only `crates/llm/**`.
- No git commands, `unsafe`, or non-test `unwrap()/expect()`.
- Do not edit docs, other crates, or unrelated server code. The coordinator owns `docs/qa/TEST_MATRIX.md` and `docs/orchestration/README.md`.
