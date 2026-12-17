# Worker: Builder-UI (`crates/ui`)

You are **Builder-UI** in an Orca orchestration. Workspace (shared with other workers):
`/Users/kwanbum/Documents/korea_IT/langchain_ai_vision/translate_jap`

## Read first
1. `docs/design/DESIGN_SYSTEM.md` — **필수 디자인 룰 (Apple Inspired)**. CSS 토큰 스타터(8장)로 `style.css` 시작, 컴포넌트 규칙(5장)·화면별 매핑(6장)·Do/Don't 체크리스트(7장)를 그대로 준수한다. 디자인 리뷰어가 이 체크리스트로 검증한다.
2. `docs/architecture/CONTRACT.md` — sections **0, 1, 6.5 (REST/SSE API), 7 (your UI spec)**.
3. `docs/planning/PLAN.md` — section 7 (프론트엔드 설계).
4. `crates/core/src/types.rs` — JSON shapes you must mirror (`Book`, `Page`, `Region`, `PageDetail`, `GlossaryEntry`, `Job`, `JobEvent` with `type` tag strings).

Environment: Rust 1.100.1 (`source "$HOME/.cargo/env"`), wasm target `wasm32-unknown-unknown` installed, `trunk 0.22.2` at `~/.cargo/bin/trunk` (in PATH after sourcing cargo env). No UI files exist yet — you create `crates/ui/**` from scratch. `crates/ui` is excluded from the root workspace; it has its own `Cargo.toml` (not `[workspace] members`).

## Task
Create a Leptos 0.8.23 CSR (WASM) SPA in `crates/ui` built with Trunk:
- `Cargo.toml`: `leptos = { version = "0.8.23", features = ["csr"] }`, `leptos_router = "0.8"` (optional if you implement simple signal-based routing), `gloo-net = { version = "0.6", features = ["http", "json"] }`, `wasm-bindgen`, `js-sys`, `web-sys` (EventSource, Event, HtmlInputElement, HtmlSelectElement, File, FileList, FormData, Window, Document, Location, etc.), `serde`, `serde_json`, `console_error_panic_hook`. `[lib] crate-type = ["cdylib", "rlib"]`. Dev features optional.
- `Trunk.toml`: `[build] target = "index.html"`, `dist = "../../target/site"` (so the server's default `ui_dir` finds it), `[serve]` optional. `index.html` with `<link data-trunk rel="css" href="style.css">`, `<link data-trunk rel="rust" data-wasm-opt="0" />` (avoid wasm-opt download; size not critical), mount `<div id="app">` or trunk's default body. `src/main.rs` with `#[wasm_bindgen(start)]` or `fn main()` mount to body (`leptos::mount::mount_to_body(App)`).
- Hand-written `style.css` (clean cards/grid, viewer layout, progress bars, edit panel, modal/drop zone).

### Views (hash or history routing; hash routing is simpler and works with static ServeDir fallback)
1. **Library** (`#/`): fetch `GET /api/books`; show cards (cover `/api/pages/{cover_page_id}/image/thumb`, title, page count, translated count / progress bar); "새 책 등록" form: path text input → `POST /api/books {path,title}`; multipart file input (accept `.zip,.cbz,image/*`, multiple) → `POST /api/books` FormData with `files` (if single zip: field `file`); title input optional; on success refresh list or navigate to book. Each card has link to viewer and "번역 시작" (range from/to 1-based inputs optional, force checkbox) → `POST /api/books/{id}/translate {from?, to?, force?}` (from/to are **0-based page idx**; if user enters 1-based convert `-1`) → navigate to `#/books/{id}?job={job_id}` (or store job id and show progress panel).
2. **Viewer/Editor** (`#/books/{id}`): fetch `GET /api/books/{id}` (BookDetail: book + pages). Left: page thumbnail strip (click selects). Center: selected page image; toggle 원본/번역 (`/api/pages/{id}/image/original` vs `/translated`, cache-bust with `?t=timestamp` when refreshed); if translated missing show original with hint. Edit mode toggle: overlay region boxes (absolute positioned using page natural width/height from `Page.width/height` and `region.bbox` pixels, scaled with CSS; original image inside relatively positioned container) — clicking a box selects region; right panel shows selected region: jp (read-only), ko textarea, font size number input, 저장 → `PATCH /api/regions/{region_id}` with `{ko, font_size}`, then `POST /api/pages/{page_id}/rerender` → refresh page detail; "이 영역만 재번역" → `POST /api/pages/{page_id}/retranslate {region_id}` → refresh; page-level buttons: "재렌더" (`POST /api/pages/{page_id}/rerender`), "이 페이지 번역" (`POST /api/books/{id}/translate {from: idx, to: idx, force: true}`), "내보내기" (buttons CBZ/HTML/Markdown/JSON → `POST /api/books/{id}/export {format}` → open returned `url` in new tab / link).
3. **Progress panel** (component shown on viewer/book or floating): when a job is active, fetch `GET /api/jobs/{job_id}`, subscribe to SSE `GET /api/jobs/{job_id}/events` via `web_sys::EventSource::new(&format!("/api/jobs/{job_id}/events"))` (or absolute origin). Register listeners for `job.started`, `page.started`, `page.ocr`, `page.translated`, `page.rendered`, `page.failed`, `job.done`, `job.cancelled`, `job.failed` (event names match `event_type()`), parse `event.data()` JSON (with `#[serde(tag="type")]` enum mirroring core `JobEvent`). Update progress bar (done/total, failed count, current page), log lines, on `page.rendered`/`page.failed` refresh book pages/page detail and bump image cache-buster. Cancel button → `POST /api/jobs/{job_id}/cancel`. Close EventSource on terminal events and on component cleanup (`on_cleanup`). Show failed pages with retry button (retranslate/rerender that page).
4. **Glossary** (`#/glossary`): list `GET /api/glossary`, filter client-side, add form (`src`, `dst`, `scope` default "global" or a book id, `note`) → `POST /api/glossary`, delete → `DELETE /api/glossary/{id}`.

### Implementation notes
- Use `leptos::prelude::*` (0.8 signals: `RwSignal`, `signal`, `Effect::new`, `Resource::new` / `LocalResource::new`, `#[component]`, `view!`, `For`, `Show`, `Suspense` optional). Since this is CSR, `gloo_net::http::Request::get(...).send().await?.json::<T>().await?` inside `spawn_local` / `LocalResource`; errors shown in a toast/banner.
- JSON field names: core serializes snake_case. `JobEvent` `type` values: `"job.started"`, `"page.started"`, `"page.ocr"`, `"page.translated"`, `"page.rendered"`, `"page.failed"`, `"job.done"`, `"job.cancelled"`, `"job.failed"`. `PageDetail` flattens Page fields + `regions: [...]`. `Region` has `bbox:{x1,y1,x2,y2}` (flattened x1.. fields? **Important**: `BBox` is a nested struct `bbox: {x1,y1,x2,y2}` in `Region`, and PATCH accepts `bbox: [x1,y1,x2,y2]` array per CONTRACT 6.5 — mirror carefully).
- Avoid heavy crates (no image processing in WASM). No Tailwind build tool; plain CSS.
- Handle missing server (fetch errors) gracefully in UI.

## Verification (required)
- `source "$HOME/.cargo/env" && cd crates/ui && trunk build --release` succeeds (first build compiles leptos/wasm, can take several minutes). Output `target/site/index.html`, `.js`, `.wasm` exist — report file list + sizes.
- `cargo check --target wasm32-unknown-unknown` in `crates/ui` passes (or trunk build already proves it).
- If a server is running (ask coordinator / check `curl -s http://127.0.0.1:8787/api/health`), optionally verify `/` serves your index.html and the built assets load. Don't start long-running servers in foreground; kill anything you start.
- Report: files created, build commands + results (bundle sizes), known limitations.

## Rules
- Only create/edit `crates/ui/**`. Never touch root `Cargo.toml`, `crates/core`, docs, other crates, or `target/site` manually (trunk writes there). No git commit/checkout. No `unsafe`.
- Finish with a concise report via `worker_done`: what's implemented (each view/action), verification output, open issues.


## TDD 필수 규칙 (추가 지침, 2026-12-17)

이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 남은 모듈/함수는 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다.
2. 이미 구현한 모듈도 CONTRACT 항목별 테스트 커버리지를 점검해 누락(경계값, 에러 경로, 취소, 빈 입력, 순서 보존 등)을 보강한다. 정상 경로만 테스트하는 것은 불충분하다.
3. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않아야 하며 임시 디렉터리를 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]`/`examples/` 로 분리한다.
4. 구현을 그대로 베낀 무의미한 테스트(`assert!(true)`, 호출만 하고 검증 없음)는 금지한다. 공개 API/계약 동작을 검증한다.
5. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(먼저 실패한 테스트 목록 + 최종 `cargo test -p <pkg>` 결과)** 를 포함한다. `docs/qa/TEST_MATRIX.md` 는 코디네이터가 갱신하므로 직접 수정하지 않는다.
