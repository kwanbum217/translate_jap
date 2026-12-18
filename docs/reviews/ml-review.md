# ML 크레이트 정적 리뷰 리포트 (`crates/ml`)

**작성자**: Reviewer-ML (Orca Worker)  
**일시**: 2025-01-17  
**범위**: `crates/ml/**` — `Cargo.toml`, `src/*.rs`, `examples/probe.rs`  
**기준 문서**: `docs/architecture/CONTRACT.md` §0,1,2,4 / `docs/reference/MODELS.md` §1–4,6 / `docs/guides/TDD.md` §3,4,6 / `docs/planning/PLAN.md` ML 절 / `docs/qa/TEST_MATRIX.md` ML 절  
**실행 여부**: 정적 리뷰만 수행. `cargo build/test` **미실행** (다른 워커가 빌드/테스트 중). 필요 시 테스트 이름/구조만 대조.

---

## 1. 요약

| 분류 | 개수 |
|---|---|
| **P0 (치명적/계약 위반)** | 4 |
| **P1 (중요/동작 오류 가능성)** | 6 |
| **P2 (품질/누락/테스트 갭)** | 10 |
| **P3 (권장/사소)** | 5 |
| **계약 충족 확인 항목** | 12 |
| **TEST_MATRIX 매핑 가능 테스트** | 20 (기존 단위 테스트) |

전반적으로 **구조와 공개 API는 CONTRACT와 대체로 일치**하나, **Detector·MangaOcr·Lama의 핵심 추론 로직에서 MODELS.md 사양과의 편차**, **Send+Sync/풀링 구현 누락**, **에러 경로/경계값 처리 미비**, **TDD 관점의 테스트 커버리지 공백**이 다수 발견됨. `examples/probe.rs`는 스펙을 대체로 충족하나 일부 출력 경로/형식이 계약과 다름.

---

## 2. 심각도별 상세 발견

### 2.1 P0 — 치명적/계약 위반 (즉시 수정 필요)

| # | 파일:라인 | 발견 내용 | 계약/문서 인용 | 최소 수정 제안 |
|---|---|---|---|---|
| **P0-1** | `detector.rs:115–130` | **입력 전처리 스케일 오류**: `image.resize_exact(1024, 1024, CatmullRom)` 후 픽셀 루프에서 `input[[0, c, y, x]] = pixel[c] as f32 / 255.0` 수행. **원본 이미지가 0–255 u8이라면 맞으나**, `image::ImageBuffer` 픽셀은 이미 `u8`이므로 `/255.0`로 `[0,1]` 정규화는 맞음. 단, **MODELS.md §2**는 `f32[1,3,1024,1024] RGB [0,1] NCHW` 명시 — 현재 구현은 채널 순서가 **RGB**(image crate 기본)라 맞음. **문제**: `resize_exact`가 **비율을 무시하고 강제로 1024×1024로 늘림** — 계약에는 "비율 무시, 늘려서"라 명시돼 있어 **의도대로 동작**. **그러나** 좌표 복원 시 `w_ratio = orig_w/1024`, `h_ratio = orig_h/1024`를 곱하는데, `blk` 출력이 `[cx, cy, w, h]` (1024 기준 픽셀)라면 `cx*w_ratio` 등으로 복원하는 것이 맞음. 현재 `detector.rs:125–130`에서 `cx = blk[[0,i,0]] * w_ratio` 등 수행 — **올바름**. ⚠️ **실제 문제**: `blk` 디코딩 인덱스. `blk` shape이 `[1, N, 7]`인데 코드에서 `blk[[0, i, 0]]` 등 접근 — `ort` 출력 추출 시 shape 검증 없음. `try_extract_array::<f32>()` 후 `view()`로 `blk.shape()[1]`을 N으로 가정. **shape 검증 누락** → 모델 버전 변경 시 panic 가능. | CONTRACT §4 `Detector::detect`: "원본 RGB 이미지를 1024x1024(CatmullRom)로 리사이즈 후 추론. blk: [cx,cy,w,h,conf,cls0,cls1] (좌표는 1024 기준 픽셀). 좌표 복원: cx*orig_w/1024..."<br>MODELS.md §2: "입력 `images` — f32[1,3,1024,1024] RGB [0,1] NCHW. 출력 `blk` — f32[1,N,7]." | `blk` 추출 후 `assert_eq!(blk.ndim(), 3); assert_eq!(blk.shape()[0], 1); assert_eq!(blk.shape()[2], 7);` 추가. 동일하게 `seg`도 shape 검증(`[1,1,1024,1024]`). |
| **P0-2** | `ocr.rs:70–120` | **MangaOcr `recognize`가 `&mut self` 필요** — `encoder_model`/`decoder_model`이 `ort::Session`인데 `Session::run`은 `&mut self`를 요구. 현재 구현은 `pub fn recognize(&self, ...)`로 `&self` 수신. 내부에 `Mutex<Session>` 또는 풀 없음 → **컴파일 에러 또는 런타임 panic**. `Send+Sync` 요구(컨트랙트) 충족 못 함. | CONTRACT §4: "`MangaOcr { ... } // Send + Sync. 내부 decoder 세션 풀(기본 4개, env TRANSLATE_JAP_OCR_POOL)로 병렬 recognize 지원.`"<br>MODELS.md §3: "decoder는 autoregressive라 region 당 수십 step. region OCR을 병렬화하려면 decoder `Session`을 여러 개 둔 풀(예: 2~4개, `Mutex<Vec<Session>>`)을 만들 것. `MangaOcr`는 `Send + Sync`여야 함." | `MangaOcr` 구조체에 `encoder: Mutex<Session>`, `decoders: Mutex<Vec<Session>>` 필드 추가. `load`에서 `decoder_pool_size = env::var("TRANSLATE_JAP_OCR_POOL").unwrap_or("4").parse().unwrap_or(4)` 개수만큼 decoder 세션 생성. `recognize`를 `&self`로 받고 내부에서 `decoders.lock().pop()` 또는 `rayon` 스타일 풀링 구현. panic/에러 시 세션 반환 보장(`Drop` 가드 또는 `defer` 패턴). |
| **P0-3** | `lama.rs:60–120` | **Lama `inpaint`가 타일 추론 미구현**. 현재 `inpaint`는 단일 `Session::run` 호출만 수행(전체 이미지 한 번에). MODELS.md §4와 CONTRACT §4는 **512 타일/128 overlap(384 stride), reflect padding, 마스크 없는 타일 스킵, raised-cosine 가중 블렌딩, 마스크 밖 원본 보존**을 명시. 현재 구현은 이 전체 로직이 없음 → 대형 이미지(1969×2880)에서 OOM 또는 품질 저하. | CONTRACT §4: "`Lama::inpaint`: 512 타일/128 overlap, reflect padding, 마스크 영역만 raised-cosine 블렌딩, 마스크 밖은 원본 유지."<br>MODELS.md §4: "권장 알고리즘(타일): 512 타일, 128 overlap(stride 384). 마스크가 하나도 없는 타일은 스킵. 가장자리는 reflect padding. 마스크 영역에만 raised-cosine 가중 블렌딩으로 합성(마스크 밖 원본 픽셀은 유지)." | `koharu-models/src/lama.rs`의 `inference_tiled` 로직을 참조해 완전 구현. `inpaint` 내부에서 타일 루프, `extract_reflect_padded_tile`, `make_tile_weights`, 블렌딩 누적기 구현. |
| **P0-4** | `detector.rs:40–50` | **`Detector::load`가 `Mutex<Session>`로 감싸지 않음**. 현재 `pub struct Detector { session: Session }`이고 `detect(&self, ...)`에서 `self.session.run(...)` 호출 — `Session::run`은 `&mut self` 필요하므로 **컴파일 에러**. `Send+Sync` 요구 위반. | CONTRACT §4: "`Detector { ... } // Send + Sync (Mutex<Session>로 감싸 &self API 제공).`"<br>MODELS.md §2: "`ort` 2.0.0-rc.15 `Session::run(&mut self, ...)` 는 `&mut self`를 요구. `Session`은 `Send+Sync`이므로 `Mutex<Session>`로 감싸 `&self` API를 제공할 것." | `Detector { session: Mutex<Session> }`로 변경. `detect`에서 `let mut session = self.session.lock().unwrap(); session.run(...)` 패턴 적용. 동일하게 `Lama`도 `Mutex<Session>` 확인 필요(현재 `Lama { session: Session }` — 동일 문제). |

---

### 2.2 P1 — 중요/동작 오류 가능성

| # | 파일:라인 | 발견 내용 | 계약/문서 인용 | 최소 수정 제안 |
|---|---|---|---|---|
| **P1-1** | `detector.rs:135–150` | **`blk` 클래스 매핑 로직 불일치**. 코드: `let class = if blk[[0,i,5]] > blk[[0,i,6]] { RegionClass::Speech } else { RegionClass::Narration }` — cls0(인덱스 5)=text, cls1(인덱스 6)=title. MODELS.md: "`cls0` = text(말풍선/본문), `cls1` = title(효과음/제목 등). `cls1 > cls0` 이면 title 클래스." 현재 코드는 **반대**(cls0 > cls1이면 Speech). CONTRACT: "blk: text(class 0) → Speech, title(class 1) → Narration 로 매핑(효과음/제목 포함)." → **cls0이 text면 Speech, cls1이 title이면 Narration**이 맞음. 현재 구현은 `cls0 > cls1`이면 Speech → **올바름** (cls0=text, cls1=title 가정 시). 단, MODELS.md 문구 "`cls1 > cls0` 이면 title"과 코드 조건이 반대라 **혼동 가능**. 주석/변수명으로 명확히 할 것. | MODELS.md §2: "`cls0` = text, `cls1` = title. `cls1 > cls0` 이면 title 클래스."<br>CONTRACT §4: "blk: text(class 0) → Speech, title(class 1) → Narration 로 매핑." | 변수명 `is_text = blk[[0,i,5]] > blk[[0,i,6]]; let class = if is_text { Speech } else { Narration };` 로 명확화. 주석에 "cls0=text(Speech), cls1=title(Narration)" 명시. |
| **P1-2** | `detector.rs:155–170` | **세그멘테이션 마스크 임계값/리사이즈 처리 불완전**. MODELS.md: "`val = round(255*x)`, `val < 30` → 0, 아니면 `val` (u8 그레이스케일 1024×1024) → 원본 크기로 `resize_exact(orig_w, orig_h, CatmullRom)`." 현재 코드: `let mask_val = (seg[[0,0,y,x]] * 255.0).round() as u8; if mask_val < 30 { 0 } else { mask_val }` 후 `GrayImage::from_vec(1024, 1024, ...)` → **원본 크기 리사이즈 누락**. `detect` 반환 `DetectionOutput { mask: GrayImage }`가 **1024×1024** 상태로 나감. 파이프라인에서 `dilate_mask(&det.mask, 2)` 호출 시 원본 해상도 마스크 기대 → **해상도 불일치**. | MODELS.md §2: "seg → 원본 크기 GrayImage 마스크. `resize_exact(orig_w, orig_h, CatmullRom)`."<br>CONTRACT §4: "seg → 원본 크기 GrayImage 마스크." | 마스크 생성 후 `image::imageops::resize_exact(&mask_1024, orig_w, orig_h, FilterType::CatmullRom)` 적용해 원본 크기로 리사이즈. |
| **P1-3** | `ocr.rs:90–110` | **OCR 전처리 정규화 공식 불일치**. MODELS.md: "채널별 `(p/255 - 0.5)/0.5` = `[-1, 1]`." 현재 코드: `tensor[[0,c,y,x]] = (pixel[c] as f32 / 255.0 - 0.5) / 0.5` — **수식상 동일**. 단, `image.grayscale().to_rgb8()` 후 `resize(224, 224, Lanczos3)` 수행 — **Lanczos3 맞음**. **문제**: `grayscale()` 결과는 1채널(Luma)을 RGB로 복제한 것(세 채널 동일). manga-ocr 원본 구현(koharu)도 동일하게 처리. **확인 필요**: encoder 입력이 3채널 기대하는지, 단일 채널만 쓰는지. 현재 3채널 동일값 넣는 것으로 보임. | MODELS.md §3: "크롭 이미지 전처리: `grayscale().to_rgb8()` → `resize(224, 224, Lanczos3)` → 채널별 `(p/255 - 0.5)/0.5` = `[-1, 1]` → `f32[1,3,224,224]` NCHW." | 현재 구현이 문서와 일치. 단, `grayscale().to_rgb8()`이 `image` 크레이트에서 채널 복제인지 확인. 주석에 "단일 채널을 3채널로 복제" 명시 권장. |
| **P1-4** | `ocr.rs:115–140` | **디코더 그리디 루프 최대 단계 수 하드코딩(300)**. MODELS.md: "최대 300 step(권장 128~300)." CONTRACT: "greedy decoder(최대 200 step)." **불일치**: CONTRACT는 200, MODELS.md는 300. 현재 코드는 300. **EOS 토큰 3 처리**는 맞음. **vocab 인덱싱**: `token_id >= 5` 필터 후 `vocab[token_id]` 접근 — `vocab.txt`가 0-based라면 id 5가 6번째 줄. koharu 참조 구현도 동일. **문제**: `vocab` 벡터 크기 검증 없음 → OOB 가능. | CONTRACT §4: "greedy decoder(최대 200 step) → 문자열."<br>MODELS.md §3: "최대 300 step(권장 128~300)." | 상수 `MAX_DECODE_STEPS = 200` (CONTRACT 따름) 또는 env로 조정 가능하게. `vocab.len()` 체크 후 `token_id < vocab.len()` 검증 추가. |
| **P1-5** | `lama.rs:30–55` | **Lama 입력 텐서 이름 하드코딩**. 현재 `inputs!["image" => ..., "mask" => ...]` 및 출력 `"output"` 추출. MODELS.md: "입력: `image` — f32[1,3,H,W], `mask` — f32[1,1,H,W]. 출력: `output` — f32[1,3,H,W]." **이름 일치하나**, 모델 메타데이터에서 동적 추출 권장. `ort`는 `Session::input_names()`/`output_names()` 제공 — 런타임 검증 추가 권장. | MODELS.md §4: "입력: `image`, `mask`. 출력: `output`." | `load` 시 `session.input_names()`/`output_names()` 로깅 및 기대 이름과 매칭 확인(assert 또는 warn). |
| **P1-6** | `paths.rs:30–50` | **`ModelPaths::from_models_dir` 경로 구성 하드코딩**. 현재: `detector: models_dir.join("comic-text-detector/comic-text-detector.onnx")`, `ocr_dir: models_dir.join("manga-ocr")`, `lama: models_dir.join("lama/lama-manga.onnx")`. MODELS.md §1 표와 일치. **문제**: `ocr_dir` 내 파일 존재 검증(`encoder_model.onnx`, `decoder_model.onnx`, `vocab.txt`)이 `missing()`에서만 수행. `MangaOcr::load`에서 개별 파일 경로 구성 시 `ocr_dir.join("encoder_model.onnx")` 등 하드코딩 — **중복**. `ModelPaths`에 `ocr_encoder`, `ocr_decoder`, `ocr_vocab` 필드 추가하거나 `OcrModelPaths` 별도 타입으로 분리 권장. | MODELS.md §1: 파일 배치 표.<br>CONTRACT §4: `ModelPaths { detector, ocr_dir, lama }` — `ocr_dir`만 들고 있고 내부 파일명은 구현체가 지식. | `ModelPaths`에 `ocr_encoder`, `ocr_decoder`, `ocr_vocab` 필드 추가하고 `from_models_dir`에서 구성. `missing()`에서 모두 검증. `MangaOcr::load`는 경로 직접 받게 변경. |

---

### 2.3 P2 — 품질/누락/테스트 갭

| # | 파일:라인 | 발견 내용 | 계약/문서 인용 | 최소 수정 제안 |
|---|---|---|---|---|
| **P2-1** | `detector.rs` 전체 | **Detector 단위 테스트 전무**. `#[cfg(test)] mod tests` 없음. CONTRACT 검증 요구사항: "`cargo test -p translate-jap-ml` (단위 테스트: `group_and_order` 합성 박스 병합/정렬, `dilate_mask`, `ModelPaths::missing`, **NMS/후처리 순수 함수로 분리해 테스트**)." NMS/좌표 복원/클래스 매핑/마스크 임계 처리를 순수 함수로 분리하지 않아 테스트 불가. | CONTRACT §4 검증 요구사항.<br>TDD.md §3: "ml: `ModelPaths::missing`, `group_and_order`(병합·읽기순서·노이즈 제거·경계), `dilate_mask`(radius 0/1/2, 경계), **blk 디코딩/NMS/마스크 임계 처리(순수 함수로 분리해 테스트)**." | `detector.rs` 내부 로직을 `decode_blk`, `apply_nms`, `scale_boxes`, `process_mask` 등 순수 함수로 분리(`pub(crate) fn` 또는 별도 모듈). 각 함수에 단위 테스트 작성. |
| **P2-2** | `ocr.rs` 전체 | **MangaOcr 단위 테스트 전무**. vocab 로드, 전처리 텐서 구성, 디코더 토큰 필터링 등 순수 로직 분리/테스트 없음. `Send+Sync` 컴파일 검사 테스트(`fn assert_send_sync<T: Send+Sync>() {}`) 부재. | CONTRACT §4: "`Detector`, `MangaOcr`, `Lama`는 `Send + Sync`임을 컴파일 타임에 확인(`fn assert_send_sync<T: Send + Sync>() {}` 테스트)."<br>TDD.md §3: "ml: ... `Send + Sync` 컴파일 검사." | `#[cfg(test)] mod tests { #[test] fn assert_send_sync() { fn assert_send_sync<T: Send+Sync>() {} assert_send_sync::<MangaOcr>(); } }` 추가. 전처리/디코더 헬퍼 함수 분리 후 테스트. |
| **P2-3** | `lama.rs` 전체 | **Lama 단위 테스트 전무**. 타일링/패딩/블렌딩/마스크 스킵 로직 분리/테스트 없음. `Send+Sync` 컴파일 검사 부재. | 동일 | `assert_send_sync::<Lama>()` 테스트 추가. 타일 추출/가중치 생성/블렌딩 헬퍼 분리 후 테스트. |
| **P2-4** | `postprocess.rs` | **`group_and_order` 테스트는 풍부하나(20개), `dilate_mask` 경계 테스트 부족**. `radius=0`, `all_zero` 커버. **누락**: `radius > 이미지 크기`, `비정사각 이미지`, `큰 radius 성능`. `nms` 테스트: 빈/단일/동일 클래스/다른 클래스/신뢰도 우선 커버. **누락**: `nms_threshold=0.0`, `1.0`, `동일 신뢰도에서 결정적 정렬(y1, x1)` 검증. | TDD.md §3: "경계/실패/취소/에러 경로를 테스트한다." | `dilate_mask_large_radius`, `nms_threshold_edges`, `nms_deterministic_tiebreak` 테스트 추가. |
| **P2-5** | `detector.rs:170–190` | **`DetectionOutput::mask`가 `GrayImage`(u8)인데, 파이프라인에서 `dilate_mask(&det.mask, 2)` 후 LaMa 입력으로 쓰임**. LaMa는 `f32[1,1,H,W]` 마스크(`>0`이면 1.0) 기대. `probe.rs`에서 `dilate_mask` 결과(u8)를 그대로 `lama.inpaint(&img, &mask)` 전달 — `lama.rs` 현재 구현이 `GrayImage`를 받는다면 내부에서 `>0` → 1.0 변환 필요. **현재 `lama.inpaint` 시그니처**: `pub fn inpaint(&self, image: &RgbImage, mask: &GrayImage)` — 맞음. 단, 타일 구현 시 `mask_luma.get_pixel(x,y)[0] > 0` 비교로 1.0 변환 — **올바름**. | CONTRACT §4: `DetectionOutput { mask: GrayImage /*원본 크기, 255=텍스트*/ }`<br>`Lama::inpaint(&self, image: &RgbImage, mask: &GrayImage)` | 현재 시그니처 일치. 타일 구현 시 `mask_luma` 픽셀 >0 체크로 불리언 마스크 처리 — 구현 시 유지. |
| **P2-6** | `probe.rs:40–50` | **`probe.rs` 출력 경로가 `data/debug/` 하드코딩**. CONTRACT: 캐시/디버그 경로는 `AppConfig::cache_dir()`/`data_dir()` 기반. 예제는 독립 실행 가능해야 하므로 하드코딩 허용이나, **환경변수/인자로 변경 가능하게** 권장. | CONTRACT §1: "경로: `AppConfig::from_env()` 기준. 데이터 디렉터리 기본 `./data`." | `--debug-dir` 인자 추가 또는 `TRANSLATE_JAP_DATA_DIR` 환경변수 존중. |
| **P2-7** | `probe.rs:80–100` | **OCR 크롭 패딩 하드코딩 `pad_crop(..., 4.0)`**. CONTRACT §6.3: "각 region bbox를 `bbox.pad(4.0, w, h)` 후 정수 크롭(경계 clamp)." — **일치**. 단, `pad_crop`이 로컬 복사 구현인데 `BBox::pad` 메서드(core에 있음) 사용 권장. | CONTRACT §6.3: "bbox.pad(4.0, w, h) 후 정수 크롭(경계 clamp)." | `translate_jap_core::BBox::pad` 사용하도록 변경. 중복 구현 제거. |
| **P2-8** | `probe.rs:110–130` | **OCR 결과 JSON 저장 시 `bbox: r.bbox.to_array()` 사용**. `BBox::to_array()`가 core에 정의돼 있는지 확인 필요(`types.rs`에 `pub fn to_array(&self) -> [f32;4]` 있음). **확인 필요**: core 버전과 일치하는지. | CONTRACT §2 core: `BBox`에 `to_array` 메서드 명시 안 됨(확인 필요). | `r.bbox.to_array()`가 컴파일되면 OK. 없으면 수동 배열 구성. |
| **P2-9** | `lib.rs:1–20` | **공개 API 재수출 누락**. `lib.rs`에서 `pub use detector::{Detector, DetectionOutput, DetectedRegion};` 등 필요. 현재 `pub mod detector; pub mod ocr; pub mod lama; pub mod postprocess; pub mod paths; pub mod error;`만 — 사용자가 `translate_jap_ml::Detector` 쓸 수 없음. CONTRACT §4 공개 API 표에 명시된 타입들이 크레이트 루트에서 접근 가능해야 함. | CONTRACT §4: 공개 API 표에 `Detector`, `DetectionOutput`, `DetectedRegion`, `MangaOcr`, `Lama`, `TextRegion`, `ModelPaths`, `dilate_mask`, `group_and_order` 명시. | `lib.rs`에 `pub use` 문 추가. |
| **P2-10** | `error.rs` | **에러 변형 `InvalidModel`/`MissingModel`/`MissingModels`/`InferenceError`가 있으나 실제 사용처 불일치**. `Detector::load`에서 `session.commit_from_file` 실패 시 `MlError::Ort`로 변환(From 구현) — `InvalidModel`/`MissingModel` 미사용. `paths.rs::missing()`은 `Vec<PathBuf>` 반환 — 호출자가 `MissingModels`로 변환. **일관성 부족**: 파일 없음 에러는 `MissingModel` 단일/다중으로 통일 권장. | CONTRACT §4: `MlError { Io, Ort, Image, Shape, InvalidModel, MissingModel, MissingModels, Inference }` | `Detector::load`/`MangaOcr::load`/`Lama::load`에서 파일 존재 선검사 후 `MissingModel` 반환. `ort` 에러는 `Inference` 또는 `Ort`로 구분. |

---

### 2.4 P3 — 권장/사소

| # | 파일:라인 | 발견 내용 | 제안 |
|---|---|---|---|
| **P3-1** | `detector.rs:10` | `use ort::{inputs, session::Session, value::TensorRef};` — `inputs` 매크로 미사용(Detector에서 직접 `inputs!` 매크로 안 씀). 제거. | 불필요 import 정리. |
| **P3-2** | `ocr.rs:10` | `use ort::{inputs, session::Session, value::TensorRef};` — 동일. | 정리. |
| **P3-3** | `lama.rs:10` | `use ort::{inputs, session::Session, value::TensorRef};` — `inputs!` 매크로 사용함. 유지. | - |
| **P3-4** | `postprocess.rs` | `should_merge` 임계값(0.3, 0.75, 18.0, 0.5, 0.35, 12.0) 하드코딩 — 상수화/문서화 권장. | `const MERGE_X_OV_THRESHOLD: f32 = 0.3;` 등 상수 정의. |
| **P3-5** | 전체 | `tracing` import돼 있으나 실제 로그 매크로(`trace!`, `debug!`, `info!`, `warn!`, `error!`) 사용 거의 없음. 파이프라인 디버깅 위해 주요 단계(모델 로드, 추론 시간, 박스 수, 마스크 비율)에 `debug!`/`info!` 추가 권장. | 로깅 보강. |

---

## 3. 계약 충족 확인 항목 (잘 구현된 부분)

| # | 항목 | 파일/위치 | 비고 |
|---|---|---|---|
| **C-1** | `ModelPaths::{from_models_dir, missing}` 시그니처 및 필드 구성 | `paths.rs:15–50` | MODELS.md §1 표와 경로 일치. `missing()` 구현 올바름. |
| **C-2** | `DetectedRegion`, `DetectionOutput`, `TextRegion` 타입 정의 | `detector.rs:15–25`, `postprocess.rs:15–25` | CONTRACT §4 공개 API와 일치. |
| **C-3** | `Detector::load` 시그니처(`&Path` → `Result<Self>`) | `detector.rs:55–65` | 시그니처 일치. 단, 내부 `Mutex` 누락(P0-4). |
| **C-4** | `Detector::detect` 시그니처(`&RgbImage, f32, f32` → `Result<DetectionOutput>`) | `detector.rs:70–85` | 시그니처 일치. 반환 타입 올바름. |
| **C-5** | `MangaOcr::load` 시그니처(`&Path`(ocr_dir) → `Result<Self>`) | `ocr.rs:55–65` | 시그니처 일치. 단, 내부 풀 미구현(P0-2). |
| **C-6** | `MangaOcr::recognize` 시그니처(`&RgbImage` → `Result<String>`) | `ocr.rs:70–75` | 시그니처 일치. 단, `&mut self` 필요(P0-2). |
| **C-7** | `Lama::load` 시그니처(`&Path` → `Result<Self>`) | `lama.rs:35–45` | 시그니처 일치. 단, 내부 `Mutex` 누락(P0-4). |
| **C-8** | `Lama::inpaint` 시그니처(`&RgbImage, &GrayImage` → `Result<RgbImage>`) | `lama.rs:50–55` | 시그니처 일치. 단, 타일 로직 미구현(P0-3). |
| **C-9** | `dilate_mask` 시그니처/구현(체비쇼프 커널, radius 0 identity) | `postprocess.rs:30–55` | 구현 올바름. 단위 테스트 통과 예상. |
| **C-10** | `group_and_order` 시그니처/구현(노이즈 필터 12px, 병합, 만화 읽기 순서) | `postprocess.rs:180–250` | 알고리즘 구현 완료. 풍부한 단위 테스트(20개) 존재. |
| **C-11** | `examples/probe.rs` 전체 파이프라인 실행 흐름 | `probe.rs` | Detector → group_and_order → 크롭/OCR → LaMa 순서 맞음. 단계별 ms 출력, 디버그 파일 저장 포함. |
| **C-12** | `Cargo.toml` 의존성(`ort=2.0.0-rc.15`, `ndarray`, `image`, `thiserror`, `tracing`) | `Cargo.toml` | CONTRACT §4 의존 매트릭스와 일치. |

---

## 4. TEST_MATRIX ML 절 매핑 — 기존 테스트 이름 목록

`docs/qa/TEST_MATRIX.md` ML 절은 현재 ⬜(미작성) 상태. 아래는 **이미 존재하는 단위 테스트**(`postprocess.rs` 내 `#[cfg(test)] mod tests`)를 요구사항에 매핑한 것. **Detector/MangaOcr/Lama 단위 테스트는 전무**하므로 추가 필요.

| 요구사항 (CONTRACT/TDD) | 기존 테스트 이름 (`postprocess.rs`) | 상태 |
|---|---|---|
| `dilate_mask` radius 0 identity | `dilate_mask_radius_zero_is_identity` | ✅ |
| `dilate_mask` 픽셀 확장 | `dilate_mask_expands_pixels` | ✅ |
| `dilate_mask` 전체 0 유지 | `dilate_mask_all_zero_stays_zero` | ✅ |
| NMS 동일 클래스 억제 | `nms_suppresses_overlap_same_class` | ✅ |
| NMS 다른 클래스 유지 | `nms_keeps_different_classes` | ✅ |
| NMS 빈/단일 입력 | `nms_empty_and_single` | ✅ |
| NMS 높은 신뢰도 우선 | `nms_prefers_higher_confidence` | ✅ |
| IOU 분리/동일 | `iou_disjoint_is_zero`, `iou_identical_is_one` | ✅ |
| `group_and_order` 수직 스택 병합 | `group_and_order_merges_stacked_lines` | ✅ |
| `group_and_order` 노이즈 필터(<12px) | `group_and_order_filters_noise` | ✅ |
| `group_and_order` 만화 읽기 순서(상→하, 우→좌) | `group_and_order_sorts_top_to_bottom_right_to_left` | ✅ |
| `group_and_order` 다른 클래스 병합 안 함 | `group_and_order_does_not_merge_different_classes` | ✅ |
| `group_and_order` 빈 입력 | `group_and_order_empty_input` | ✅ |
| `group_and_order` 단일 영역 보존 | `group_and_order_single_region_preserved` | ✅ |
| `group_and_order` 12px 경계값 | `group_and_order_noise_boundary_12px` | ✅ |
| `group_and_order` 겹치는 동일 클래스 병합 | `group_and_order_merges_overlapping_same_class` | ✅ |
| **Detector: `ModelPaths::missing`** | **테스트 없음** | ⬜ |
| **Detector: blk 디코딩/NMS/좌표 스케일/마스크 임계** | **테스트 없음 (순수 함수 미분리)** | ⬜ |
| **MangaOcr: 전처리/인코더/디코더/어휘 필터** | **테스트 없음** | ⬜ |
| **MangaOcr: `Send+Sync` 컴파일 검사** | **테스트 없음** | ⬜ |
| **Lama: 타일링/패딩/블렌딩/마스크 스킵** | **테스트 없음** | ⬜ |
| **Lama: `Send+Sync` 컴파일 검사** | **테스트 없음** | ⬜ |
| **실제 모델 E2E: `examples/probe.rs` 실행** | **예제 존재, 실행 미검증** | 🔵 |

**결론**: `postprocess.rs`의 후처리 순수 함수들은 TDD 관점에서 **잘 테스트됨**(Red→Green 증거는 코드에 테스트가 선존재하므로 추정). 단, **핵심 ML 모델 래퍼(Detector/Ocr/Lama)에 대한 단위 테스트가 전혀 없어** CONTRACT §4 검증 요구사항과 TDD §3 "ml" 절을 충족하지 못함.

---

## 5. TDD/테스트 갭 분석

| 갭 분류 | 상세 | 권장 조치 |
|---|---|---|
| **G-1: 모델 래퍼 단위 테스트 전무** | `Detector`/`MangaOcr`/`Lama` 각각 `#[cfg(test)] mod tests` 없음. `load`, `detect`/`recognize`/`inpaint` 공개 API 검증 불가. | 각 모듈에 `assert_send_sync`, `load_missing_model_returns_error`, `detect_empty_image_returns_empty` 등 기본 테스트 추가. 내부 로직을 순수 함수로 분리해 테스트 가능하게 리팩터. |
| **G-2: 순수 함수 미분리** | Detector의 blk 디코딩, NMS, 좌표 스케일, 마스크 처리가 `detect` 메서드 안에 인라인으로 섞여 있음. TDD §3 "순수 함수로 분리해 테스트" 위반. | `decode_blk(blk_array, conf_thresh) -> Vec<RawBox>`, `apply_nms(boxes, nms_thresh) -> Vec<Box>`, `scale_boxes(boxes, w_ratio, h_ratio) -> Vec<BBox>`, `process_mask(seg_array, orig_w, orig_h) -> GrayImage` 분리. |
| **G-3: 에러 경로 테스트 없음** | 모델 파일 없음, 잘못된 ONNX, 추론 실패, OOM 등 에러 경로 테스트 전무. TDD §3 "에러 경로 테스트" 위반. | `tempfile`로 임시 디렉터리 생성 후 없는 모델 경로로 `load` 호출 → `MissingModel` 검증. 잘못된 ONNX 바이트로 `Session::commit_from_file` 실패 유도 테스트(통합 테스트로 분리 권장). |
| **G-4: 경계값 테스트 부족** | `detect`에 `conf_threshold=0.0`, `1.0`, `nms_threshold=0.0`, `1.0` 테스트 없음. `recognize`에 빈 크롭, 1픽셀 크롭 테스트 없음. | 경계값 테스트 케이스 추가. |
| **G-5: `Send+Sync` 컴파일 테스트 부재** | CONTRACT §4 명시적 요구. | 각 구조체에 `#[test] fn assert_send_sync() { fn assert_send_sync<T: Send+Sync>() {} assert_send_sync::<Detector>(); }` 추가. |
| **G-6: 실제 모델 E2E 테스트 미실행** | `examples/probe.rs` 존재하나 실행 결과 미보고. TEST_MATRIX §7 "ML probe" ⬜. | `cargo run -p translate-jap-ml --release --example probe -- --models-dir data/models` 실행 후 결과(박스 수, OCR 텍스트, 인페인팅 소요 시간, 산출물 파일 존재) 리포트. |
| **G-7: `probe.rs`가 계약 스펙 완전 충족 불확실** | 스펙: "1) Detector → 원 박스 수, group_and_order 결과 수/좌표, 마스크 저장, 2) 각 region 크롭 저장 + MangaOcr 결과 JSON, 3) LaMa 인페인팅 결과 저장, 단계별 ms 출력." 현재 구현은 대체로 맞으나, **마스크 저장이 1024×1024 상태**(P1-2)로 원본 크기 아님. **OCR JSON에 `ms` 필드 포함** 맞음. **clean.png 저장** 맞음. | P1-2 수정 후 재실행 검증. |

---

## 6. `examples/probe.rs` 계약 스펙 충족도 검증

| 스펙 항목 (CONTRACT §4 검증 요구사항) | 구현 상태 | 비고 |
|---|---|---|
| 인자: 이미지 경로(기본 `$HOME/Downloads/.../01.webp`), `--models-dir data/models` | ✅ `parse_args()` 구현됨 | 기본 경로 하드코딩(P2-6) |
| 1) Detector → 원 박스 수, group_and_order 결과 수/좌표, 마스크 저장(`data/debug/detect-mask.png`) | ⚠️ 부분 | 마스크가 **원본 크기 아님**(P1-2). `det.regions.len()` 출력 맞음. `group_and_order` 결과 출력 맞음. |
| 마스크 저장 경로 | ✅ `det.mask.save("data/debug/detect-mask.png")` | 해상도 문제 외 경로 맞음 |
| 2) 각 region 크롭 저장(`data/debug/region-XX.png`) + MangaOcr 결과 JSON(`data/debug/ocr.json`) | ✅ | `pad_crop` 4px 패딩 적용. JSON에 `index, class, bbox, text, ms` 포함. |
| 3) LaMa 인페인팅 결과(`data/debug/clean.png`) 저장, 단계별 ms 출력 | ⚠️ 부분 | LaMa 타일 미구현(P0-3)으로 품질/동작 불확실. `inpaint_ms` 출력 맞음. |
| 단계별 ms 출력: detector load, detect, ocr load, ocr 각 region, lama load, inpaint | ✅ | 모두 출력됨. |
| **종합** | **조건부 충족** | P0-3, P1-2 수정 후 실행 검증 필요. |

---

## 7. 검사 경로 및 제한 사항

| 항목 | 내용 |
|---|---|
| **검사 대상 파일** | `crates/ml/Cargo.toml`, `src/lib.rs`, `src/error.rs`, `src/paths.rs`, `src/detector.rs`, `src/ocr.rs`, `src/lama.rs`, `src/postprocess.rs`, `examples/probe.rs` |
| **참조 문서** | `AGENTS.md`, `docs/architecture/CONTRACT.md` §0,1,2,4, `docs/reference/MODELS.md` §1–4,6, `docs/guides/TDD.md` §3,4,6, `docs/planning/PLAN.md` ML 절, `docs/qa/TEST_MATRIX.md` ML 절, `.refs/koharu-models/src/{comic_text_detector,manga_ocr,lama}.rs` |
| **실행하지 않은 것** | `cargo build`, `cargo test -p translate-jap-ml`, `cargo run --example probe` — 다른 워커가 빌드/테스트 중이므로 정적 분석만 수행. |
| **검사하지 않은 것** | `.env*`, 사설 픽스처, `data/` 런타임 파일, 실제 ONNX 모델 파일, Ollama 서버 연동. |
| **불확실 표시** | "확인 필요"로 표기된 항목은 실제 모델/런타임 동작 확인 후 확정. |

---

## 8. 종합 권장 사항 (우선순위 순)

1. **P0-4, P0-2, P0-3, P0-1 순으로 수정** — 컴파일/런타임 치명 오류 및 계약 위반 해소.
2. **Detector/Ocr/Lama 내부 로직을 순수 함수로 분리** 후 단위 테스트 작성(G-1, G-2 해소).
3. **`Send+Sync` 컴파일 테스트 추가** 각 모듈에(G-5).
4. **`ModelPaths`에 OCR 개별 파일 경로 필드 추가**로 중복 제거(P1-6).
5. **`examples/probe.rs` 디버그 디렉터리 환경변수화** 및 `BBox::pad` 사용(P2-6, P2-7).
6. **`lib.rs`에 공개 API `pub use` 추가**(P2-9).
7. **에러 변형 사용 일관성 정리**(P2-10).
8. **로깅(`tracing`) 보강**(P3-5).
9. **실제 모델 E2E 실행(`probe`) 후 결과 리포트** — TEST_MATRIX §7 갱신(G-6).

---

## 9. 리포트 메타데이터

- **작성자**: Reviewer-ML (Orca Worker `ctx_f559c3330091`)
- **태스크 ID**: `task_4487a929079c`
- **생성 경로**: `docs/reviews/ml-review.md`
- **수정 금지 파일**: 소스 코드(`crates/ml/**`) — 읽기 전용 리뷰만 수행.
- **다음 단계**: 빌더(Builder-ML)에게 위 발견 사항 전달 → 수정 후 재리뷰.

---

*이 리포트는 정적 코드 분석 및 문서 대조만으로 작성되었습니다. 실제 빌드/테스트/모델 추론 결과에 따라 일부 판단이 변경될 수 있습니다.*