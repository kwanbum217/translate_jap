# Worker: Builder-Server (`crates/server`)

You are **Builder-Server** in an Orca orchestration. Workspace (shared with other workers):
`/Users/kwanbum/Documents/korea_IT/langchain_ai_vision/translate_jap`

## Read first
1. `docs/architecture/CONTRACT.md` — sections **0, 1, 2, 3, 4, 5, and 6 (your API/DB/pipeline/CLI — the authoritative spec)**; also section 8 (done criteria).
2. `docs/planning/PLAN.md` — sections 3.3, 5.3, 5.4, 6, 8, 9.
3. `crates/core/src/*.rs` (actual types) and the public API headers of `crates/llm`, `crates/ml`, `crates/render` as specified in CONTRACT sections 3–5.

Environment: Rust 1.100.1 (`source "$HOME/.cargo/env"`). Other builders are concurrently implementing `crates/llm` (Ollama client/translate_page/cache_key), `crates/ml` (Detector/MangaOcr/Lama/group_and_order/dilate_mask), `crates/render` (render_page/RenderOptions/encode_webp/thumbnail/export_cbz/document types/functions). They may still be placeholders when you start — implement your code against CONTRACT, then compile/integrate as their crates land.

## Task
Implement `crates/server` completely per CONTRACT section 6:
- `Cargo.toml`: deps listed in CONTRACT (axum 0.8, tower-http 0.7, tokio, tokio-util, futures, rusqlite bundled, image 0.25, zip 9.9, clap 4 derive, tracing, tracing-subscriber env-filter, serde, serde_json, thiserror, anyhow, uuid, plus path deps core/llm/ml/render). Add whatever else you need.
- `src/store.rs`: SQLite schema exact per CONTRACT 6.1 (extended columns), `Store` (Clone, `Arc<Mutex<Connection>>` with `spawn_blocking` at async call sites or sync methods; handle poisoned locks), CRUD for books/pages/regions/glossary/jobs/cache, aggregate counts for `Book` (`page_count`, `translated_count` = pages with status rendered or translated, `cover_page_id` = first page id), `upsert_regions` preserving ids for existing idx, `update_region` partial patch.
- `src/ingest.rs`: `ingest_path(config, store, path: &Path, title: Option<String>) -> Result<Book>` for image file / directory / zip-cbz; `ingest_upload(...)` from bytes/filenames (multipart); natural sort, ignore `__MACOSX`/hidden, support jpg jpeg png webp avif bmp gif tif tiff; copy original bytes unchanged to `books/{book_id}/pages/{idx:03}.{ext}`; read dimensions with `image::load_from_memory` / `image::ImageReader`; title default from file/folder stem; error if no valid pages. Store paths relative to `data_dir`.
- `src/pipeline.rs`: `PageEngine` (Clone, Arc inner; `load(config, store) -> Result<Self>`, holds Detector/MangaOcr/Lama/OllamaClient, `Arc<Semaphore>` LLM permit=1 shared across jobs), `PageOptions { force, skip_inpaint? }` (skip_inpaint optional; default false), `PageOutcome`, `process_page`, `translate_book`, `rerender_page` (no LLM: reuse clean bg cache or re-inpaint, typeset current ko, save webp+thumb, update DB), `retranslate_page` (LLM; optional single region_id: send only that region (plus previous context from neighbors? keep simple: that region only) bypassing/using cache per force; or whole page; then rerender), caches exactly per CONTRACT 6.3 (detect cache JSON + mask png `data/cache/masks/{image_sha}.png`, OCR cache, translation cache via `llm::cache_key`, clean bg png `data/cache/clean/{safe_key}.png` where key colons replaced, render cache key stored). Inpaint fallback to white-filled mask area if LaMa fails (log warn). Per-page errors: set page status failed + error, return Err; batch continues and counts failed. Pipeline overlap with `futures::stream::iter(...).map(...).buffered(window.max(1))` + LLM semaphore(1). CancellationToken support. Events via `EventSink = tokio::sync::broadcast::Sender<JobEvent>` optional. Timings logged with tracing::info!.
- `src/jobs.rs`: `JobManager` (Clone) with broadcast channels per job, `start_translate(book_id, from_idx, to_idx, force) -> Result<Job>`, `subscribe(job_id)`, `cancel(job_id)`, `get(job_id)`; spawns `translate_book`, updates DB job row (total/done/failed/current_page/status/finished_at/error), emits job.started/page.*/job.done|failed|cancelled. If job already finished before subscribe, emit terminal event immediately. Resolve initial job status from DB for `get` after server restart.
- `src/api.rs`: `AppState { config, store, engine, jobs }`, `pub fn router(state: AppState) -> axum::Router` with every endpoint in CONTRACT 6.5 (axum 0.8 `{id}` path syntax, SSE with `axum::response::sse`, multipart upload with fields `file` and/or `files`, PATCH region invalidation deleting translated/thumb files and resetting status to translated, rerender/retranslate returning PageDetail, image serving with content types, export writing `data/exports/{book_id}/...` and returning `/api/exports/{book_id}/{filename}` URL, glossary CRUD, ServeDir UI fallback). JSON errors `{ "error": ... }` with proper status codes. `POST /api/books/:id/export`: cbz = zip of translated webp (name `{idx+1:03}.webp`) + a `translation.html`/`translation.md`/`translation.json` inside if easy; markdown/html/json built from `render::TranslationDocument` + `document_to_markdown/html` with `translated_file` names relative to export.
- `src/main.rs`: clap derive CLI with `serve`, `translate`, `health`, `models` subcommands exactly per CONTRACT 6.6. `translate` prints per-page progress (stderr), writes output dir (`pages/{idx+1:03}.webp`, `translation.{json,md,html}`, `translated.cbz`), `--json` prints BatchSummary JSON to stdout, exit code 0/2/1. `serve` runs axum with graceful ctrl-c, background warmup unless `--no-warmup`, `--open` runs `open <url>` on macOS. `health` and `models` usable without loading ONNX models (only file checks + Ollama client).
- `src/lib.rs`: `pub mod store, ingest, pipeline, jobs, api;` plus re-exports if useful.

## Build/integration notes
- Other crates are in flux. First write all modules. Then run `cargo check -p translate-jap-server --bin translate-jap` repeatedly. If compile errors come from `crates/llm|ml|render` not yet implemented or signature mismatches, re-read their actual `src/lib.rs` (and adapt your usage to the CONTRACT; if their API genuinely deviates, report it and work around minimally without editing their crate).
- Axum 0.8: path params are `/api/books/{id}` (not `:id`). `Multipart` requires feature `multipart`. For SSE use `futures::stream::Stream` + `tokio_stream::wrappers::BroadcastStream` (add `tokio-stream = { version = "0.1", features = ["sync"] }`) or manual `async_stream`-free stream; `Sse::new(stream).keep_alive(KeepAlive::default())`.
- Avoid holding `std::sync::MutexGuard` across `.await`.
- `image::load_from_memory` / encoders: `image` 0.25 default features include webp decode; encoding webp via `render::encode_webp`.

## Tests / evidence (required)
- `cargo check -p translate-jap-server` and `cargo build -p translate-jap-server --bin translate-jap` succeed; `cargo test -p translate-jap-server` passes (unit tests: store CRUD/cache/glossary/jobs, ingest natural sort + zip ingest using an in-memory zip written to temp dir, pipeline cache key behaviors if feasible without live models; API JSON serialization shapes).
- Once `llm`/`ml`/`render` are available AND models are present (`data/models`), run smoke tests:
  1. `cargo run -p translate-jap-server --bin translate-jap -- models`
  2. `cargo run -p translate-jap-server --bin translate-jap -- health`
  3. Optionally start server `--no-warmup` on a free port and curl `/api/health`, `/api/books`, `/api/glossary` (kill afterwards).
- If other crates are still placeholders when you finish your code, report exact status and which crates are blocking compile; coordinator will send a follow-up to integrate/test once they land. Do NOT edit their crates.

## Rules
- Only edit `crates/server/**`. Never touch root `Cargo.toml`, `crates/core`, docs, other crates. No git commit/checkout. No `unsafe`.
- Finish with a concise report: files, deviations/assumptions, commands + results, open issues/blockers.


## TDD 필수 규칙 (추가 지침, 2026-12-17)

이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 남은 모듈/함수는 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다.
2. 이미 구현한 모듈도 CONTRACT 항목별 테스트 커버리지를 점검해 누락(경계값, 에러 경로, 취소, 빈 입력, 순서 보존 등)을 보강한다. 정상 경로만 테스트하는 것은 불충분하다.
3. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않아야 하며 임시 디렉터리를 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]`/`examples/` 로 분리한다.
4. 구현을 그대로 베낀 무의미한 테스트(`assert!(true)`, 호출만 하고 검증 없음)는 금지한다. 공개 API/계약 동작을 검증한다.
5. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(먼저 실패한 테스트 목록 + 최종 `cargo test -p <pkg>` 결과)** 를 포함한다. `docs/qa/TEST_MATRIX.md` 는 코디네이터가 갱신하므로 직접 수정하지 않는다.
