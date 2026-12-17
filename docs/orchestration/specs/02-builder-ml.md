# Worker: Builder-ML (`crates/ml`)

You are **Builder-ML** in an Orca orchestration. Workspace (shared with other workers):
`/Users/kwanbum/Documents/korea_IT/langchain_ai_vision/translate_jap`

## Read first
1. `docs/architecture/CONTRACT.md` — sections **0, 1, 2, 4 (your API)**.
2. `docs/reference/MODELS.md` — sections **1–4, 6** (exact I/O, preprocessing, tile algorithm).
3. `.refs/koharu-models/src/{comic_text_detector,manga_ocr,lama}.rs` — local reference for how the mayocream ONNX models are fed (write your own original code; do not copy verbatim).
4. `crates/core/src/*.rs`.

Environment: Rust 1.100.1 (`source "$HOME/.cargo/env"`), models already at `data/models/...`, test image at `~/Downloads/山姫の実 好美 第3話/01.webp` (1969×2880). `ort = "=2.0.0-rc.15"` (default features include `download-binaries`, `ndarray`, `api-31`; CPU is fine, CoreML optional).

## Task
Implement `crates/ml` completely per CONTRACT section 4:
- `ModelPaths::{from_models_dir, missing}` (detector file, ocr dir with encoder/decoder/vocab, lama file).
- `Detector::load(path)` + `Detector::detect(&self, image: &RgbImage, conf_threshold, nms_threshold) -> Result<DetectionOutput>`:
  - input `images` f32[1,3,1024,1024] RGB [0,1], 1024×1024 CatmullRom exact resize.
  - `blk` [1,N,7]: decode cx,cy,w,h,conf,class scores → scale back to original pixels → filter conf → per-class NMS (IoU) → `class 0 = Speech`, `class 1 = Narration`.
  - `seg` [0,1,1024,1024] → u8 threshold (`round(255*x) < 30 → 0`) → resize back to original size → `GrayImage` mask.
  - `ort` rc15 `Session::run` needs `&mut self`; wrap `Mutex<Session>`; `Detector: Send + Sync`.
- `group_and_order(regions, width, height) -> Vec<TextRegion>`: merge lines of the same bubble, drop tiny noise boxes (< ~12px min side), sort in Japanese manga reading order (top→bottom, right→left; vertical text columns right→left). Implement deterministic pure logic + solid unit tests.
- `MangaOcr::load(ocr_dir)` + `recognize(&self, crop: &RgbImage) -> Result<String>`: grayscale→rgb, 224×224 Lanczos3, [-1,1] normalize, encoder `pixel_values`, greedy decoder from token 2 until EOS 3 or max 200 steps, decode token ids >= 5 via vocab. Must be `Send + Sync`; internal decoder session pool (default 4, env `TRANSLATE_JAP_OCR_POOL`) so parallel `recognize` calls from server threads actually parallelize (e.g., `Mutex<Vec<Session>>` pop/push; load extra decoder sessions lazily or upfront).
- `Lama::load(path)` + `inpaint(&self, image: &RgbImage, mask: &GrayImage) -> Result<RgbImage>`: 512 tiles, 128 overlap (stride 384), skip tiles with no mask pixel, reflect-pad edges, inputs `image` f32[1,3,512,512] RGB [0,1], `mask` f32[1,1,512,512] {0,1}, output `output` f32[1,3,512,512]; raised-cosine weighted blend only inside mask; pixels outside mask stay original. `Lama: Send + Sync` (`Mutex<Session>`).
- `dilate_mask(mask, radius) -> GrayImage`.
- `MlError` (`thiserror`), `Result<T>` alias, tracing of stage timings.

## Tests / evidence (required)
1. Unit tests: `group_and_order` (adjacent lines merged, reading order top→bottom/right→left, noise filtered), `dilate_mask`, `ModelPaths::missing`, pure post-processing helpers (NMS, blk parsing, threshold). `fn assert_send_sync<T: Send + Sync>() {}` compile-time checks for `Detector`, `MangaOcr`, `Lama`.
2. `examples/probe.rs`: args: optional image path (default `$HOME/Downloads/山姫の実 好美 第3話/01.webp`), `--models-dir` default `data/models`.
   - Load models, run Detector (conf 0.4, nms 0.5), print raw box count + grouped/ordered regions (count, coords, class, crop px size), save `data/debug/detect-mask.png`.
   - Save each region crop (with small padding) to `data/debug/region-XX.png`; run OCR (parallel or serial) on each; save `data/debug/ocr.json` with bbox/class/text and ms; print OCR texts.
   - Run LaMa inpaint (use dilated mask, radius 2) → save `data/debug/clean.png`; print ms.
   - Also save a composited debug PNG showing region boxes (`data/debug/boxes.png`) if easy.
   Run: `cargo run -p translate-jap-ml --release --example probe` (release is faster; debug must also compile). Include in report: detector box count, grouped count, OCR texts (first few + all in ocr.json), stage timings, debug file paths. If a model's actual I/O names/shapes differ from MODELS.md, inspect outputs and adapt, then report the exact behavior.
3. `cargo test -p translate-jap-ml` passing.

## Rules
- Only edit `crates/ml/**`. Never touch root `Cargo.toml`, `crates/core`, docs, other crates. No git commit/checkout. No `unsafe`.
- Other workers share `target/` (cargo lock waits are normal). Builds may take a few minutes (ort downloads onnxruntime binaries on first build).
- Finish with a concise report: files, public API deviations, commands + results (include real OCR output and timings), open issues.


## TDD 필수 규칙 (추가 지침, 2026-12-17)

이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 남은 모듈/함수는 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다.
2. 이미 구현한 모듈도 CONTRACT 항목별 테스트 커버리지를 점검해 누락(경계값, 에러 경로, 취소, 빈 입력, 순서 보존 등)을 보강한다. 정상 경로만 테스트하는 것은 불충분하다.
3. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않아야 하며 임시 디렉터리를 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]`/`examples/` 로 분리한다.
4. 구현을 그대로 베낀 무의미한 테스트(`assert!(true)`, 호출만 하고 검증 없음)는 금지한다. 공개 API/계약 동작을 검증한다.
5. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(먼저 실패한 테스트 목록 + 최종 `cargo test -p <pkg>` 결과)** 를 포함한다. `docs/qa/TEST_MATRIX.md` 는 코디네이터가 갱신하므로 직접 수정하지 않는다.
