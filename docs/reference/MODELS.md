# 로컬 모델 레퍼런스 (ONNX / Ollama / 폰트)

구현 기준일: 2026-12-17. 모든 모델 파일은 이미 `data/models/` 아래에 내려받아져 있으며, 아래 SHA-256으로 무결성을 확인할 수 있습니다.
(`data/models/` 는 런타임 데이터이므로 git에는 커밋하지 않습니다. `scripts/download_models.sh` 참고.)

## 1. 파일 배치와 출처

| 용도 | 로컬 경로 (기본 `data/models/`) | 출처 URL | 크기 | SHA-256 |
|---|---|---|---|---|
| 텍스트 검출 | `comic-text-detector/comic-text-detector.onnx` | https://huggingface.co/mayocream/comic-text-detector-onnx/resolve/main/comic-text-detector.onnx | 94,669,756 B | `1a86ace74961413cbd650002e7bb4dcec4980ffa21b2f19b86933372071d718f` |
| OCR encoder | `manga-ocr/encoder_model.onnx` | https://huggingface.co/mayocream/manga-ocr-onnx/resolve/main/encoder_model.onnx | 343,454,249 B | `15fa8155fe9bc1a7d25d9bb353debaa4def033d0174e907dbd2dd6d995def85f` |
| OCR decoder | `manga-ocr/decoder_model.onnx` | https://huggingface.co/mayocream/manga-ocr-onnx/resolve/main/decoder_model.onnx | 117,480,262 B | `ef7765261e9d1cdc34d89356986c2bbc2a082897f753a89605ae80fdfa61f5e8` |
| OCR vocab | `manga-ocr/vocab.txt` | https://huggingface.co/mayocream/manga-ocr-onnx/resolve/main/vocab.txt | 30,216 B (6144줄) | `5cb5c5586d98a2f331d9f8828e4586479b0611bfba5d8c3b6dadffc84d6a36a3` |
| 인페인팅 | `lama/lama-manga.onnx` | https://huggingface.co/mayocream/lama-manga-onnx/resolve/main/lama-manga.onnx | 207,482,644 B | `4512adab295ee5a5e02ccd1bdf8d45dccbac88309d9cff1532ffd5de876f02a4` |
| 한글 폰트 | `assets/fonts/NotoSansKR-Variable.ttf` | https://github.com/google/fonts/raw/main/ofl/notosanskr/NotoSansKR%5Bwght%5D.ttf | 10,414,588 B | `194018e6b2b293a7964f037b25c0249ce1418bc9ab3c971060a03aa57861e252` |

보조 파일(참고용, 이미 받아짐): `manga-ocr/generation_config.json`, `manga-ocr/preprocessor_config.json`.
라이선스: comic-text-detector / manga-ocr = Apache-2.0 (모델 카드 기준), LaMa-manga = koharu 배포본(참고용), Noto Sans KR = SIL OFL 1.1.
참고 구현: `.refs/koharu-models/src/{comic_text_detector,manga_ocr,lama}.rs` (gitignored, 로컬 참고용. 코드를 복사하지 말고 원리만 참고해 원저작 구현을 작성).

## 2. Comic Text Detector (`comic-text-detector.onnx`)

- 입력: `images` — `f32[1, 3, 1024, 1024]`, RGB 순서, `[0,1]` 스케일, NCHW.
  - 원본 이미지를 `resize_exact(1024, 1024, CatmullRom)` 로 리사이즈해서 넣는다(비율 무시, 늘려서).
- 출력:
  - `blk` — `f32[1, N, 7]`. 각 행: `[cx, cy, w, h, conf, cls0, cls1]` (좌표는 1024 기준 픽셀).
    - `cls0` = text(말풍선/본문), `cls1` = title(효과음/제목 등). `cls1 > cls0` 이면 title 클래스.
    - 좌표 복원: `cx*orig_w/1024`, `cy*orig_h/1024`, `w*orig_w/1024`, `h*orig_h/1024` → `BBox { x1: cx-w/2, ... }`.
    - `conf >= conf_threshold` (기본 0.4) 만 사용, 클래스별 NMS(`nms_threshold` 기본 0.5) 적용.
  - `seg` — `f32[1, 1, 1024, 1024]`, `[0,1]` 텍스트 마스크 확률.
    - `val = round(255*x)`, `val < 30` → 0, 아니면 `val` (u8 그레이스케일 1024×1024) → 원본 크기로 `resize_exact(orig_w, orig_h, CatmullRom)`.
- 참고: `ort` 2.0.0-rc.15 `Session::run(&mut self, ...)` 는 `&mut self` 를 요구. `Session` 은 `Send + Sync` 이므로 `Mutex<Session>` 로 감싸 `&self` API를 제공할 것.

## 3. Manga OCR (`manga-ocr/encoder_model.onnx`, `decoder_model.onnx`, `vocab.txt`)

- 크롭 이미지 전처리: `grayscale().to_rgb8()` → `resize(224, 224, Lanczos3)` → 채널별 `(p/255 - 0.5)/0.5` = `[-1, 1]` → `f32[1,3,224,224]` NCHW (`pixel_values`).
- Encoder: 입력 `pixel_values`, 출력 0 = `encoder_hidden_states` (`f32[1, seq, hidden]`, 고정값).
- Decoder: 입력 `encoder_hidden_states`, `input_ids` (`i64[1, seq]`), 출력 `logits` (`f32[1, seq, vocab]`).
  - 시작 토큰 `2` (`[CLS]`), EOS `3` (`[SEP]`), PAD `0`. 최대 300 step(권장 128~300).
  - greedy argmax 로 마지막 토큰 logits 선택 → 토큰 append, `3` 나오면 종료.
  - 디코딩: `token_id >= 5` 인 토큰만 `vocab[token_id]` 로 이어붙임(시퀀스 앞의 `[CLS]`/unused 토큰 제거). `vocab.txt` 첫 줄에 UTF-8 BOM이 있으나 id 0은 필터링되므로 무해.
- 성능: decoder 는 autoregressive 라 region 당 수십 step. region OCR 을 병렬화하려면 decoder `Session` 을 여러 개 둔 풀(예: 2~4개, `Mutex<Vec<Session>>`)을 만들 것. `MangaOcr` 는 `Send + Sync` 여야 함.

## 4. LaMa Inpainting (`lama-manga.onnx`)

- 입력: `image` — `f32[1,3,H,W]` RGB `[0,1]`; `mask` — `f32[1,1,H,W]` (`>0` 이면 인페인팅 대상, 값 1.0). 모델은 512×512 타일 기준.
- 출력: `output` — `f32[1,3,H,W]` RGB `[0,1]`.
- 기본 알고리즘(coarse): 페이지+마스크를 512×512(비율 유지 letterbox + reflect padding)로 다운스케일하고 마스크는 범위 커버(max-pool)로 축소 → LaMa 1회 추론 → 원본 크기로 업샘플 → 원본 마스크 픽셀만 합성(마스크 밖 원본 픽셀 완전 보존). 페이지당 ~1.1초(M4 Pro CPU), 기준선 40~84초 대비 ~36~75배.
- 대안(windowed, `TRANSLATE_JAP_LAMA_MODE=windowed`): 512 타일/128 overlap + 마스크 클러스터(48px 컨텍스트) 타깃 창 계획/raised-cosine 블렌딩으로 고해상도 품질을 유지하되 페이지당 16~60초.
- EP: 기본 CPU. `TRANSLATE_JAP_LAMA_EP`로 LaMa만 EP 오버라이드(미설정 시 `TRANSLATE_JAP_ML_EP` 폴백). CoreML은 이 환경에서 CPU보다 느리고 경고가 있어 비채택(실험 경로만 유지).
- 단일 512 추론: `image`/`mask`를 타일 크기에 맞춰 NCHW 로 채우고 `output` 을 `*255` clamp 해 RGB 로 변환.

## 5. Ollama (텍스트 LLM)

- 엔드포인트 `http://localhost:11434`, 모델 `huihui_ai/Qwen3.8-abliterated:27b-q3_K` (14GB, `qwen35` 아키텍처, Q3_K_M, env `OLLAMA_MODEL` 로 변경 가능). 2026-12-19 모델 게이트 36p 36/0 통과(약 8.5분). 선정 근거와 탈락 후보는 [`docs/reviews/model-selection-2026-12-19.md`](../reviews/model-selection-2026-12-19.md).
- 번역 메모리 임베딩: `bge-m3`(약 1.2GB, env `TRANSLATE_JAP_EMBED_MODEL`) 로 `POST /api/embed` — 같은 책의 유사한 이전 줄을 찾는 데만 쓰며, 번역 모델과 함께 상주해도 Qwen3.8 게이트 시간이 약 8.5분에서 9.4분(+10%)이었다. 끄려면 `TRANSLATE_JAP_TM=0`.
- `/api/chat` 요청 공통:
  ```json
  {
    "model": "<model>", "messages": [...], "stream": false, "think": false, "keep_alive": -1,
    "format": { /* JSON schema */ },
    "options": { "num_ctx": 8192, "temperature": 0.2, "num_predict": 4096 }
  }
  ```
- 응답 JSON: `message.content`, `prompt_eval_count`, `eval_count`, `total_duration`, `load_duration`, `prompt_eval_duration`, `eval_duration` (ns 단위).
- `/api/ps`: `models[]`에 `name`, `size`, `size_vram`, `context_length`, `expires_at`, `details` 등. `processor` 필드가 있으면 그대로 노출, 없으면 `size_vram/size` 로 GPU 비율 추정.
- `/api/version`: `{ "version": "..." }`.
- 측정치(계획서 1.2): 콜드 로드 93.7초, 웜 텍스트 번역 10~18초, 프리픽스 캐시 히트 시 7.8초. **모든 호출에서 `num_ctx=8192`, `think=false`, `keep_alive=-1` 고정.**

## 6. 테스트 데이터

- `~/Downloads/山姫の実 好美 第3話/01.webp` ~ `36.webp` (1969×2880, 총 36페이지). E2E/벤치마크에 사용. git에는 커밋하지 않음.

## 8. Ollama 설정 확인 결과 (2026-12-17)

- (2026-12-17 기록, 이후 교체됨) 이전 기본 `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS`(27 GB)는 2026-12-18 삭제. 현재 기본은 위 5장 모델.
- 모델 설치 확인(과거): `ollama list` → `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS` (27 GB, `qwen4exp`, IQ3_XXS). `/api/ps` 에서 로드 상태(VRAM 14.1 GB, `context_length: 8192`) 확인.
- 코드 기본값: `crates/core` `DEFAULT_OLLAMA_MODEL` = `huihui_ai/Qwen3.8-abliterated:27b-q3_K`(2026-12-19 변경), `DEFAULT_OLLAMA_HOST` = `http://localhost:11434`, `DEFAULT_NUM_CTX` = `8192`. `OLLAMA_MODEL` / `OLLAMA_BASE_URL` / `OLLAMA_HOST` 로 덮어쓰기 가능.
- 실호출 검증(2026-12-17): `POST /api/chat` (`think:false`, `keep_alive:-1`, `num_ctx:8192`, `temperature:0.2`) 로 「おい、起きろ。」 → `야, 일어나.` (eval 5 tokens, eval 105ms, thinking 비어 있음). 첫 요청은 모델 로드로 약 1분 50초 소요됨 → 서버 시작 시 `warmup()` 필수.
- 주의: 셸 환경에 `OLLAMA_HOST=0.0.0.0` (서버 바인드용, 포트 없음)이 설정되어 있을 수 있음. `normalize_ollama_url` 이
  ① 스킴 없으면 `http://` 추가, ② 포트 없으면 `:11434` 추가, ③ `0.0.0.0`/`::` → `127.0.0.1` 로 변환하며,
  `OLLAMA_BASE_URL` 이 있으면 `OLLAMA_HOST` 보다 우선한다. `scripts/bench_ollama.py` 도 동일하게 정규화한다.
