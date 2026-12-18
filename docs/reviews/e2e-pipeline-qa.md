# E2E 파이프라인 QA 리포트 — 실제 모델/샘플 백엔드 검증

**작업 ID:** task_1ce0c0f413ca
**역할:** Reviewer-E2E-Backend (읽기 전용 소스 — 소스 코드 미수정)
**환경:** macOS, Rust 1.100.1, Ollama 0.40.23 (`http://127.0.0.1:11434`), 모델 `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS`
**샘플:** `~/Downloads/山姫の実 好美 第3話/01.webp..36.webp` (1967×2880, 36페이지)
**산출물 보존:** `docs/qa/` (텍스트·대표 스크린샷만), `data/` (임시/산출물)
**소스 수정:** 없음 (허용 범위: `docs/reviews/e2e-pipeline-qa.md`, `docs/qa/**`, `data/**`)

---

## 1. 기본 상태 — `cargo test --workspace`

전체 워크스페이스 테스트 재실행 결과: **모든 테스트 통과, 실패 0**.

| 크레이트 | 결과 | 비고 |
|---|---|---|
| translate-jap-core | 7 passed | |
| translate-jap-llm | 39 passed, 1 ignored | ignored = 실제 Ollama 라이브 테스트 |
| llm_http_mock | 11 passed | |
| translate-jap-ml | 31 passed | |
| translate-jap-render | 2 passed + render_tests 14 passed | |
| translate-jap-server | 41 passed + main 2 + api_integration 6 | |
| **전체** | **모두 통과 / 실패 0** | |

경고: 소스 내 미사용 import(`std::io::Write`, `std::result::Result`)가 빌드 경고로 표시됨(기능 영향 없음, 리뷰 대상 아님).

빌드: `cargo build -p translate-jap-server --bin translate-jap --release` 성공(43.6s). 예제 실행은 release 프로파일 사용.

---

## 2. ML probe — `cargo run -p translate-jap-ml --release --example probe`

**입력:** `~/Downloads/山姫の実 好美 第3話/01.webp` (1967×2880)

| 항목 | 결과 |
|---|---|
| detector 로드 | 1931 ms |
| detector 추론 | 351 ms, raw_boxes=2, grouped regions=2 |
| 영역[0] | narration conf=0.709, bbox=(1860.6,2447.2,1965.8,2806.5), 105×359 |
| 영역[1] | speech conf=0.703, bbox=(1860.3,2448.7,1966.2,2805.0), 106×356 |
| OCR 로드 | 2495 ms |
| OCR[0] | 169 ms → `それは` |
| OCR[1] | 125 ms → `それは` |
| OCR 총계 | 294 ms (2 영역) |
| LaMa 로드 | 14808 ms |
| 인페인팅 | 28224 ms |

**생성 산출물 → `docs/qa/`:**
- `ml-ocr.json` (OCR 원문 2건)
- `ml-clean.png`, `ml-boxes.png`, `ml-detect-mask.png`, `ml-detect-mask-dilated.png`
- `ml-region-00.png`, `ml-region-01.png`

**문제 (중간):** 영역[0]과 영역[1]이 거의 동일한 좌표(1860,2447~1966,2806)로 중복 검출됨. 클래스만 narration/speech 다름. 이는 중복 검출·과검출 가능성을 시사하며, 후속 OCR·번역·렌더에서 동일한 영역을 이중 처리할 수 있음.

---

## 3. Render sample — `cargo run -p translate-jap-render --example render_sample`

- 출력 크기: 800×1200
- non-white 픽셀: 19,480
- 바이트: 54,717 (PNG)
- 출력: `data/debug/render-sample.png` → `docs/qa/render-sample.png` 갱신(기존 파일과 동일 결정적 출력)
- 서식: 본문 17px/행간 1.47, 액센트 `#0066cc` (DESIGN_SYSTEM 준수 확인)

---

## 4. CLI — `models` / `health`

`models`:
- detector `data/models/comic-text-detector/comic-text-detector.onnx` (94,669,756 B)
- ocr encoder/decoder/vocab 존재
- lama `data/models/lama/lama-manga.onnx` (207,482,244 B)
- **status: ready**

`health`:
- status: ok, ollama: ok (ver 0.40.23), base_url `http://127.0.0.1:11434`
- model: `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS`, **loaded: no** (첫 요청 시 냉기동 로드, 1~2분 이상 소요 가능)
- models: ready

---

## 5. CLI 번역 — 페이지 1~3

명령:
```
./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" --to 3 --out data/outputs/e2e-sample
```
(`--to`는 1-based inclusive → 페이지 1~3 처리)

**결과: 종료 코드 2 (부분 실패). 1 성공 / 2 실패.**

| 페이지 | 결과 | 타이밍 | 비고 |
|---|---|---|---|
| 1 (idx 0) | **실패** | — | detector 단계에서 CoreML EP 에러, OCR 도달 못 함(재현 2회 동일) |
| 2 (idx 1) | **성공** | total 680 ms (decode 24, detect 439, typeset 197) | 텍스트 영역 0개 → `(no text regions)` |
| 3 (idx 2) | **실패** | — | 페이지 1과 동일한 CoreML EP 에러 |

**생성 산출물 (`data/outputs/e2e-sample/`):**
- `pages/002.webp` (37,150 B) — 페이지 2 번역본
- `translated.cbz` (39,281 B) — 002.webp + translation.md/html/json
- `translation.md`, `translation.html`, `translation.json`
- 번역 내용(페이지 2): 텍스트 영역 없음(빈 페이지 처리). 번역 품질 표본 없음.

**번역 품질 표본(서버 쪽에서 확보, 6절 참조):** `それは` → `그것은` (문맥상 "그것은 / 이는", 자연스러움 양호, 가나·한자 잔존 없음). 단 표본이 1구절에 불과해 전체 페이지 품질은 단정 불가.

**캐시 히트 2회차:** 미실행(시간 허용 범위 내 미수행).

**치명적 발견:** 페이지 1·3이 **detector 단계에서 ONNX Runtime CoreML Execution Provider 에러**로 실패함.
- 메시지: `Unable to compute the prediction using a neural network model. ... (error code: -1)`, 노드 `..._CoreMLExecutionProvider_..._45` / `..._55`
- 에러 로그 다수(716줄) — ort가 재시도/반복 로깅
- **재현 가능:** 페이지 1 단독 실행(`--from 1 --to 1`)도 종료 코드 2, 동일한 에러.
- probe(동일 `ml::Detector`/`MangaOcr` 사용)는 페이지 1 탐지·OCR 모두 성공. 차이: CLI/서버 PageEngine은 detector+manga-ocr+LaMa를 **시작 시점에 모두 적재**한 상태에서 추론을 수행하는 반면, probe는 탐지 실행 시점에 detector만 적재. **추정 원인:** macOS ort CoreML EP가 3개 대형 ONNX 모델(합계 ~600MB) 상주 시 메모리/동시 모델 한계를 초과해 detector 추론 실패. 본 건은 소스 결함보다 실행 환경(ort CoreML EP) 문제로 보이며, 재현·확인이 필요함.

---

## 6. 서버 API 스모크 — 포트 8799 (격리 데이터 디렉터리)

기동:
```
TRANSLATE_JAP_DATA_DIR=$PWD/data/e2e-server-data
TRANSLATE_JAP_MODELS_DIR=$PWD/data/models
./target/release/translate-jap serve --port 8799 --no-warmup
```
프로세스 종료 후 포트 8799 미사용 확인 완료.

| 엔드포인트 | 결과 |
|---|---|
| `GET /api/health` | `{"status":"ok", ...models:{detector:true,lama:true,ocr:true}, ollama:{ok:true, model_loaded:false}, version:"0.1.0"}` |
| `GET /api/books` | `[]` (초기) |
| `GET /api/glossary` | `[]` |
| `POST /api/books` (경로 등록) | 책 등록 성공: id `bb2ccd37-a28e-4f08-a52e-def356bc49f9`, 36페이지 |
| `POST /api/books/{id}/translate` (`from=0,to=2`) | `202 Accepted`, job id `23c05292-7363-408e-a64f-0cf9a7e9c724` |
| `GET /api/jobs/{id}` | 실행 중 → 페이지 0 완료(done=1) 후 페이지 idx 1에서 정지(60초 이상), 메모리 771MB 이상 증가, CoreML 에러 713줄 → **취소** |
| SSE `GET /api/jobs/{id}/events` | `page.translated` 이벤트 수신: 페이지 0, regions=2, `それは`→`그것은`, 8629 ms |
| `POST /api/books/{id}/export` (`format=json`) | 성공, `/api/exports/{id}/translation.json` 제공 |
| `GET /api/exports/{id}/translation.json` | 36페이지 JSON, 페이지 0 번역 완료(`それは`→`그것은` ×2), 나머지 페이지 미처리(작업 취소로 인해) |

**서버 측 관찰:**
- 페이지 0(텍스트 2영역)은 CLI와 달리 **성공** (탐지·OCR·번역·렌더 전체 8629 ms, 냉기동 포함).
- 이어진 페이지 idx 1에서 모든 모델 상부 하중으로 메모리 급증·정지 → 5절과 동일한 CoreML EP 문제 재현.
- 취소 엔드포인트(`POST /api/jobs/{id}/cancel`) 정상 응답(`{"ok":true}`).

---

## 7. 번역 품질 표본 (원문 ↔ 번역)

| 원문(JP) | 번역(KO) | 판정 |
|---|---|---|
| `それは` | `그것은` | 의미 전달 양호, 자연스러움, 가나/한자 잔존 없음 |

※ 표본 1구절뿐. 페이지 1·3이 ML 실패로 번역 이미지 미생성 → 시각 검증(잘림/겹침/인페인팅 흔적) 불가.

---

## 8. 발견 이슈 및 미해결/제약

| 심각도 | 증상 | 재현 | 추정 원인 | 조치/권고 |
|---|---|---|---|---|
| **치명** | CLI 번역: 텍스트 포함 페이지(1, 3)가 detector 단계에서 CoreML EP 에러로 실패(종료 코드 2). 텍스트 없는 페이지만 성공. | 예(2회 동일) | macOS ort CoreML EP가 detector+manga-ocr+LaMa 동시 상부 시 메모리/동시모델 한계 초과 | ort CPU 제공자 명시·모델 지연 적재 순서 조정 또는 CoreML EP 메모리 제한 완화 검토 |
| **높음** | 서버 번역 작업: 페이지 0 성공 후 페이지 idx 1에서 정지, 메모리 771MB+ 증가, CoreML 에러 다수 → 수동 취소 필요 | 예 | 위와 동일(모든 모델 상부 하중) | 위와 동일 |
| **중간** | 탐지 결과 중복: narration/speech 영역이 거의 동일 좌표로 2개 검출(과검출) | 예(페이지 1) | group_and_order가 클래스 differ로 병합 안 함 | 영역 병합/중복 제거 로직 검토 |
| **정보** | 번역 표본 1구절만 확보; 번역 이미지 시각 검증 불가 | — | ML 실패로 페이지 1·3 번역 이미지 미생성 | CoreML 문제 해결 후 전체 페이지 시각 검증 필요 |

**미수행 항목:**
- CLI 번역 2회차(캐시 히트/속도 차이 측정) — 시간 부족.
- 번역 이미지 시각 검증(잘림/겹침/인페인팅 흔적) — 페이지 1·3 번역 이미지 미생성.
- 서버 SSE 종료 이벤트(`completed`/`failed`) 정상 수신 확인 — 작업이 정지·취소되어 terminal 이벤트 미관측.
- UI(Leptos/trunk) 빌드·E2E는 별도 워커 담당(본 과업 범위 제외).

**환경 제약:** 첫 Ollama 호출은 모델 냉기동으로 1~2분 이상 소요. `target/` 락 대기로 다른 워커와 빌드 경쟁 가능.

---

## 9. 산출물 경로 요약

- `docs/qa/ml-ocr.json`, `ml-clean.png`, `ml-boxes.png`, `ml-detect-mask.png`, `ml-detect-mask-dilated.png`, `ml-region-00.png`, `ml-region-01.png` (ML probe)
- `docs/qa/render-sample.png` (render sample, 800×1200)
- `data/outputs/e2e-sample/` (CLI 번역 1~3페이지, 부분 성공: pages/002.webp, translated.cbz, translation.md/html/json)
- `data/outputs/e2e-p1/` (페이지 1 단독 재현 — 실패)
- `data/e2e-server-data/` (서버 스모크용 격리 DB/export, 미제거 방침: data 하위 보관)
- `/tmp/e2e-server.log`, `/tmp/e2e-sse.log`, `/tmp/e2e-p1.log` (임시 로그, 검증용)

**결론:** 단위 테스트와 모델 준비 상태, `health`/`books`/`glossary`/`export` API, 페이지 0 번역(SSE 이벤트 포함)은 정상. 그러나 **macOS CoreML EP 하에서 텍스트 포함 페이지의 detector 추론이 실패**해 CLI 번역(페이지 1·3)과 서버 번역 작업이 중단되는 치명적 문제가 확인됨. 이는 소스 코드 변경 없이 설정/환경(ort 제공자·모델 적재 순서) 조정으로 해결 가능할 것으로 추정되며, 확인 후 재검증이 필요함.
