# Worker: Builder-Render (`crates/render`)

You are **Builder-Render** in an Orca orchestration. Workspace (shared with other workers):
`/Users/kwanbum/Documents/korea_IT/langchain_ai_vision/translate_jap`

## Read first
1. `docs/architecture/CONTRACT.md` — sections **0, 1, 2, 5 (your API)**.
2. `docs/reference/MODELS.md` — section 1 (font path).
3. `.refs/cosmic-text/src/buffer.rs` (Buffer API: `Buffer::new`, `Metrics`, `set_size`, `set_wrap`, `set_text`, `shape_until_scroll`, `layout_runs`, `draw(&mut font_system, &mut swash_cache, color, callback)` or `SwashCache::get_image` + `LayoutGlyph::physical`), `.refs/image/src/codecs/webp/encoder.rs`.
4. `crates/core/src/*.rs`.

Environment: Rust 1.100.1 (`source "$HOME/.cargo/env"`), font at `assets/fonts/NotoSansKR-Variable.ttf` (family name "Noto Sans KR", variable weight; bold can be simulated by drawing twice with 1px offset or ignore if not easy).

## Task
Implement `crates/render` completely per CONTRACT section 5:
- `RenderOptions::default()` with `font_path: assets/fonts/NotoSansKR-Variable.ttf`, `font_family: "Noto Sans KR"`, `default_font_size: 40.0`, `min_font_size: 10.0`, `max_font_size: 72.0`, `line_height_scale: 1.15`, `padding: 4.0`, `color: [20,20,20]`, `background_override: None`.
- `render_page(background, regions, opts) -> Result<RgbImage>`:
  - Load font bytes from `opts.font_path` into a `FontSystem` (`FontSystem::new()` + `db_mut().load_font_data(bytes)`; consider `db_mut().set_sans_serif_family(font_family)` / use family name).
  - For each region with non-empty `ko`: layout horizontal Korean text inside the bbox (minus padding) using `cosmic_text::Buffer` with `Wrap::WordOrGlyph` (enable `set_wrap`), center-aligned (`set_align(Some(Align::Center))` if available, or center by run.line_w), vertically centered. Auto-fit font size: if `region.font_size` given use it but shrink if overflow; else binary search largest size ≤ `max_font_size` that fits within bbox (width & height), down to `min_font_size`; if still too big, use `min_font_size` and clip to bbox. Keep multi-line wrap for long Korean text (spaces + glyph fallback).
  - Rasterize glyphs with `SwashCache` (`get_image` + `Placement` or `buffer.draw` callback — check actual API) and alpha-blend the text color onto a copy of `background`, clipping to the bbox. Be careful with physical glyph coordinates: `glyph.physical((origin_x, origin_y), 1.0)` and placement left/top.
  - Regions with empty `ko` are skipped. Return the composited `RgbImage`.
- `thumbnail(image, max_edge)`: preserve aspect ratio, only downscale.
- `encode_webp(image)` (lossless WebP), `encode_png(image)`.
- `export_cbz(entries: &[(String, Vec<u8>)], out_path: &Path)` using `zip 9.9` (create parent dirs; simple file entries, no compression requirement; store or deflate).
- Document types `RegionDocument`, `PageDocument`, `TranslationDocument` (`Serialize/Deserialize`); `document_to_markdown(doc)` and `document_to_html(doc)`:
  - Markdown: title, generated time (optional), per page `## Page N` with original/translated file names and a table or list `- 원문: ...` / `- 번역: ...` for each region (skip empty both). 
  - HTML: self-contained HTML5 with inline CSS, `<title>`, per page section with `page_number` (1-based from `page_number` field), translated image `<img src="{translated_file}">` if present, table of original/translated text. **Escape all user text** (`& < > " '`) including title/filenames. Korean font stack in CSS.
- `RenderError` (`thiserror`) + `Result<T>` alias.

## Tests / evidence (required)
- `cargo test -p translate-jap-render`: real font glyph rendering test (white 400×200 background, region bbox with Korean text "안녕하세요, 만화 번역 테스트입니다!" → output has dark pixels inside bbox and remains white outside), auto-fit shrink for long text, thumbnail ratio/downscale-only, `encode_webp` starts with `RIFF`/`WEBP` magic, png magic, CBZ reopen with `zip` and entry names/bytes match, markdown/html contain escaped content and 1-based page numbers.
- `examples/render_sample.rs`: render a sample page (e.g., 800×1200 white bg with 3 bubbles of Korean text: short, long wrapped, tiny bbox) → save `data/debug/render-sample.png`. Run it: `cargo run -p translate-jap-render --example render_sample`. Inspect output size/non-white pixel count and report output path (a reviewer may view the image).

## Rules
- Only edit `crates/render/**`. Never touch root `Cargo.toml`, `crates/core`, docs, other crates. No git commit/checkout. No `unsafe`.
- Finish with a concise report: files, API deviations, commands + results, open issues (e.g., bold handling).


## TDD 필수 규칙 (추가 지침, 2026-12-17)

이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 남은 모듈/함수는 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다.
2. 이미 구현한 모듈도 CONTRACT 항목별 테스트 커버리지를 점검해 누락(경계값, 에러 경로, 취소, 빈 입력, 순서 보존 등)을 보강한다. 정상 경로만 테스트하는 것은 불충분하다.
3. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않아야 하며 임시 디렉터리를 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]`/`examples/` 로 분리한다.
4. 구현을 그대로 베낀 무의미한 테스트(`assert!(true)`, 호출만 하고 검증 없음)는 금지한다. 공개 API/계약 동작을 검증한다.
5. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(먼저 실패한 테스트 목록 + 최종 `cargo test -p <pkg>` 결과)** 를 포함한다. `docs/qa/TEST_MATRIX.md` 는 코디네이터가 갱신하므로 직접 수정하지 않는다.
