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
