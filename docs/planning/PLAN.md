# 일본 만화 번역 풀스택 — 기능 구현 계획 (조사·실측 기반)

> 작성일: 2026-12-17
> 대상: 로컬 Ollama(`richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS`) + Rust 풀스택(프론트/백엔드 모두 Rust)
> 최우선 원칙: **빠르게, 병목 없이** (사용자 체감 지연 최소화 + 배치 처리량 최대화)

---

## 0. 결론 요약 (TL;DR)

1. **만화 페이지를 통째로 비전 모델에 보내는 방식은 쓰지 않는다.** 실측 결과 페이지 1장당 **148초**가 걸렸다(이미지 프리필이 110초). 36페이지 한 권이면 약 90분이다.
2. 대신 **검출(ONNX) → OCR(manga-ocr, ONNX) → 텍스트 LLM 번역(Ollama) → 인페인팅(LaMa, ONNX) → 조판(cosmic-text)** 의 "텍스트 영역 파이프라인"을 쓴다. 같은 페이지 기준 **약 10~15초/페이지**가 목표이며, LLM은 텍스트만 처리한다.
3. **LLM은 페이지당 정확히 1회 호출**한다. 말풍선 15개를 각각 호출하면 15× 지연이 되므로, 한 페이지의 모든 대사를 한 요청으로 번역한다(JSON 스키마 강제).
4. **콜드 로드 93.7초**가 실측으로 확인됐다. 서버 시작 시 모델을 미리 로드하고 `keep_alive: -1`, `num_ctx` 고정으로 재로드를 없앤다.
5. **파이프라인 단계 중첩**: GPU가 페이지 N을 번역하는 동안 CPU/ONNX가 페이지 N+1을 검출·OCR·인페인팅한다. LLM 동시성은 1(단일 GPU 슬롯)로 두고 병렬성은 단계 간 중첩에서 얻는다.
6. **3단 캐시**(검출/OCR 결과, 번역 결과, 렌더 결과)로 재실행·부분 수정 시 LLM 호출을 0회로 만든다.
7. 기술 스택: **Axum 0.8 + Leptos 0.8(CSR, WASM) + SQLite(sqlx/rusqlite) + ort 2.0(ONNX Runtime, CoreML EP) + image/cosmic-text/zip**. 패키징은 브라우저 로컬 웹앱으로 시작하고, 필요 시 Tauri로 감싼다.
8. 일정: **Phase 0~3까지 약 3.5일(MVP 동작), Phase 4~5까지 약 2일(품질/배치/패키징)** — 합계 약 5.5일.

---

## 1. 현재 환경 실측

### 1.1 하드웨어 / 소프트웨어

| 항목 | 값 |
|---|---|
| 기기 | Mac mini, Apple M4 Pro (24GB 통합 메모리), Metal |
| OS | macOS 27.3 |
| Ollama | 0.40.23 (실행 중, `localhost:11434`) |
| 설치 모델 | `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS` (27.2GB, vision/tools/thinking 지원), `gemma4:e2b` (7.2GB), `bge-m3` (1.2GB) |
| 디스크 | 44Gi 여유 |
| Rust | **미설치** (rustup/cargo 없음) → Phase 0에서 설치 필요 |
| 기타 | brew, node, npm, python3 있음. trunk/wasm-pack 없음 |
| 폰트 | 시스템에 AppleSDGothicNeo.ttc 있음 → 번들용으로 Noto Sans KR 별도 포함 권장 |
| 테스트 데이터 | `~/Downloads/山姫の実 好美 第3話/01~36.webp` (약 1969×2880, 36페이지) — 실제 벤치마크에 사용 |

### 1.2 실측 벤치마크 (2026-12-17, 같은 모델로 직접 호출)

| 시나리오 | 입력/조건 | 실측 결과 |
|---|---|---|
| 콜드 로드 | 오랜 유휴 후 첫 요청, 27GB GGUF | **load 93.7초**, prefill 5t/s (가중치 mmap 페이징) |
| 웜 텍스트 번역 (6줄) | prompt 145t / gen 71t, `num_ctx 8192` | **wall 10.5초** (prefill 41t/s, gen 27t/s) |
| 웜 텍스트 번역 (~400t 입력) | prompt 604t / gen 200t | **wall 18.5초** (prefill 73t/s, gen 54.5t/s) |
| 웜 텍스트 번역 (반복 프롬프트) | prompt 1444t / gen 200t | **wall 7.8초** (prefill **692t/s** ← 프리픽스 캐시 히트) |
| 페이지 비전 1콜 (JSON 스키마) | `12.webp` → 1056×1536 jpg, 15개 말풍선 추출+번역 | **wall 148초** (prefill 1700t/109.8초 = 15t/s, gen 552t/36.1초 = 15.3t/s) |
| 생성 속도 | 웜, 200~400t 출력 | **27~55 t/s** (편차 큼, 문서의 55.6 t/s는 상한으로 간주) |

**해석**
- 비전 호출 비용은 대부분 **이미지 토큰 프리필**이다. 텍스트만 보내면 같은 작업이 10~20배 빠르다.
- 출력도 JSON 스키마로 박스를 함께 받으면 토큰이 크게 늘어난다(552t). 번역만 받으면 200~300t면 충분하다.
- **프리픽스 캐시가 실제로 잘 동작한다**(692t/s). 고정 시스템 프롬프트+규칙을 앞에 두고 가변적인 페이지 대사만 뒤에 두면 페이지당 프리필 비용이 크게 줄어든다.
- 생성 속도 편차가 크므로(27~55t/s) 목표치는 **보수적으로 30t/s**로 잡는다.
- 비전 출력 품질 자체는 나쁘지 않았으나(15개 말풍선 검출, 박스 정상), 일부 오독/중국어 혼입("너真是…")이 있었다 → 텍스트 파이프라인에서도 **출력 검증 + 재시도**가 필요하다.

---

## 2. 병목 분석 — 무엇이 느리게 만드는가

| # | 병목 | 실측/원인 | 해결책 |
|---|---|---|---|
| B1 | 콜드 로드 94초 | 유휴 후 모델 언로드 → 27GB 재적재 | 서버 시작 시 워밍업, 모든 요청에 `keep_alive: -1`, `num_ctx` 고정(요청마다 다르면 재로드) |
| B2 | 이미지 프리필 | 이미지 1700t ≈ 110초 | LLM에 이미지를 보내지 않음. 검출·OCR은 ONNX(로컬, 수백 ms)로 |
| B3 | 말풍선별 개별 호출 | 15회 × (프리필+생성) = 수십 초 | 페이지(또는 챕터) 단위 **1요청**으로 묶고 JSON 스키마로 ID 매핑 |
| B4 | 긴 프롬프트 | prefill 70t/s → 1000t면 14초 | 시스템/규칙 고정(프리픽스 캐시), 용어집은 **매칭된 항목만** 주입, 이전 맥락은 1페이지 요약만 |
| B5 | 직렬 대기 | LLM 1요청 처리 중 CPU 유휴 | 단계 간 중첩(파이프라인). LLM은 `Semaphore(1)`, CPU/ONNX는 워커 풀 |
| B6 | 재실행/수정 시 전체 재번역 | — | 3단 캐시(해시 키) |
| B7 | WASM UI 빌드/전송 | 큰 이미지를 WASM에서 처리하면 느림 | 무거운 작업은 전부 서버. UI는 썸네일+DOM 오버레이만 |
| B8 | 메모리 | 페이지당 RGBA 약 22MB, 36장 상주 시 800MB | 페이지 이미지는 LRU 2~3장만 유지, 나머지는 디스크/재디코드 |
| B9 | 요청 큐 정체 | Ollama 기본 `NUM_PARALLEL=1`, 요청이 몰리면 대기 | 서버가 큐를 소유(작업 상태 노출), LLM in-flight 1 보장 |

---

## 3. 아키텍처 결정

### 3.1 검토한 대안

| 방식 | 페이지 지연 | 품질 | 구현 난이도 | 판정 |
|---|---|---|---|---|
| A. VLM 단일 호출(페이지→JSON 박스+원문+번역) | **148초** (실측) | 보통(박스 부정확, 오독) | 낮음 | ❌ 속도 목표 위반 |
| B. **검출+OCR(ONNX) + 텍스트 LLM + 인페인팅 + 조판** | **10~15초 추정** | 좋음(정밀 박스/마스크, 수정 용이) | 중간 | ✅ **채택** |
| C. A를 MVP로 두고 B로 전환 | — | — | 중복 작업 | ❌ 처음부터 B 골격으로 시작 |

> B는 기존 Rust 프로젝트 `koharu`(Tauri+ONNX)와 `XianScan`이 쓰는 검증된 구성이다. 우리 차이점은 **번역 LLM을 Ollama(로컬 Qwen4)로** 쓴다는 점이며, koharu의 모델 래퍼(`koharu-models` 크레이트: comic-text-detector / manga-ocr / lama, Apache-2.0)를 참고/의존할 수 있다.

### 3.2 시스템 구성도

```
┌──────────────────────────── 브라우저 (Leptos 0.8 CSR / WASM) ────────────────────────────┐
│  라이브러리(책·회차) │ 뷰어(원본/번역 토글, 영역 오버레이) │ 편집(번역문/박스) │ 용어집 │ 진행률 │
└───────────────▲──────────────────────────────┬──────────────────────────────────────────┘
        SSE(진행 이벤트)                REST(JSON) + 정적 이미지
┌───────────────┴──────────────────────────────▼──────────────────────────────────────────┐
│                         server (Axum 0.8 / tokio)  — 단일 바이너리                       │
│  라우터 · 작업 큐(Job queue) · SSE 브로드캐스트 · SQLite(pages, regions, cache, glossary) │
│                                                                                          │
│   ┌─ Pipeline (페이지 단위) ──────────────────────────────────────────────────────────┐  │
│   │ Decode → Detect(ONNX) → Group/Order → OCR(manga-ocr) → Prompt → [LLM sem=1] →     │  │
│   │            Inpaint(LaMa, ONNX) → Typeset(cosmic-text) → Render PNG/WebP          │  │
│   └───────────────────────────────────────────────────────────────────────────────────┘  │
│                         │ HTTP (NDJSON/SSE)                        │ 파일                     │
└─────────────────────────┼─────────────────────────────────────────┼──────────────────────┘
                  Ollama :11434                              data/ (sqlite, cache, outputs)
                  qwen4-35b IQ3_XXS (keep_alive -1)
```

### 3.3 데이터 흐름 (페이지 1장)

1. **Ingest**: 폴더/이미지 업로드 또는 CBZ(zip) → 원본을 `data/books/{book}/pages/{n}.webp` 로 저장(재인코딩 없이 원본 유지).
2. **Decode**: `image` 크레이트로 디코드(WebP 네이티브 지원). 장변 1024로 리사이즈해 검출 입력 생성(원본은 OCR/인페인팅용으로 유지).
3. **Detect**: `comic-text-detector.onnx` → 말풍선/텍스트 박스 + 세그멘테이션 마스크. 결과를 정규화 좌표(0~1000)로 저장.
4. **Group/Order**: 같은 말풍선의 여러 줄을 병합, 일본어 만화 읽기 순서(상→하, 우→좌; 세로쓰기는 우측 열부터)로 정렬. 텍스트 없는 효과음/작은 글씨는 클래스로 구분.
5. **OCR**: 각 영역 크롭 → `manga-ocr`(encoder/decoder ONNX) → 일본어 원문. 영역별 결과 캐시.
6. **Prompt build → LLM**:
   - 고정 프리픽스(시스템+번역 규칙+말투) + 매칭된 용어집 + (선택) 이전 페이지 마지막 대사 몇 줄 + 현재 페이지 대사(JSON 배열).
   - `format`: JSON 스키마 `{ "translations": [{ "id": number, "ko": string }] }`, `think: false`, `temperature: 0.2`, `num_predict: 1024`.
   - 응답 검증(한국어 비율, ID 누락/추가, 한자/중국어 혼입) → 실패 시 1회 재시도.
7. **Inpaint**: 영역 마스크로 `LaMa`(512 패치) → 원문 제거된 배경.
8. **Typeset**: 번역문을 영역 크기에 맞춰 자동 폰트 크기/줄바꿈(가로쓰기, `cosmic-text` 셰이핑)으로 렌더 → 합성.
9. **Persist + SSE**: 영역별 결과를 DB에 쓰고 `page.done` 이벤트 발행. UI는 페이지 단위로 즉시 표시.

---

## 4. 기술 스택 (crates.io 최신 확인, 2026-12-17)

### 4.1 워크스페이스 구성

```
translate_jap/
├── Cargo.toml                 # workspace
├── crates/
│   ├── core/                  # 도메인 타입(Book/Page/Region/Job), 에러, 설정, 해시
│   ├── ml/                    # ort 세션 래퍼: detector, ocr, inpaint (+모델 다운로드/캐시)
│   ├── llm/                   # Ollama 클라이언트, 프롬프트 빌더, JSON 스키마, 출력 검증
│   ├── render/                # typeset(cosmic-text), 합성, 썸네일, 내보내기(CBZ/PDF)
│   ├── server/                # axum 라우터, 작업 큐, 파이프라인, sqlite, SSE  (bin: translate-jap)
│   └── ui/                    # leptos CSR 컴포넌트 (wasm)
├── assets/fonts/NotoSansKR-*.ttf
├── data/                      # 런타임: app.db, models/, books/, cache/
├── scripts/bench_ollama.py    # 워밍/벤치마크 재현 스크립트
└── docs/PLAN.md
```

### 4.2 의존성

| 영역 | 크레이트 | 버전 | 메모 |
|---|---|---|---|
| 비동기 런타임 | tokio, tokio-util | 1.x / 0.7.20 | `rt-multi-thread`, `sync`, `CancellationToken` |
| HTTP | axum, tower-http | 0.8.9 / 0.7.1 | `multipart`, `fs`, `compression`, `cors` |
| HTTP 클라이언트 | reqwest | 0.13.5 | `json`, `stream` (Ollama NDJSON) |
| 직렬화 | serde, serde_json | 1.x | |
| DB | sqlx (sqlite) 또는 rusqlite | 0.9.1 / 0.44 | 초기엔 rusqlite(동기, `spawn_blocking`)가 단순·빠름. 마이그레이션은 sqlx가 편함 |
| 이미지 | image | 0.25.10 | webp/avif/jpeg/png 디코드·인코드 |
| ONNX | ort | 2.0.0-rc.15 | `coreml` feature (macOS ANE/GPU), 실패 시 CPU 폴백 |
| 모델 래퍼 참고 | koharu-models (선택) | 0.10.x | comic-text-detector / manga-ocr / lama 구현 참고 또는 의존 |
| 조판 | cosmic-text, ab_glyph | 0.19.0 | 셰이핑·줄바꿈·CJK, 한글 폰트 로드 |
| 압축 | zip (CBZ), (선택) printpdf/pdf-writer | 9.9.0 | 내보내기 |
| 관측 | tracing, tracing-subscriber | 0.1 / 0.3 | 요청별 소요시간 로그(병목 추적) |
| 프론트 | leptos, leptos_router | 0.8.23 | `csr` feature, Trunk 0.22.2로 빌드 |
| 프론트 HTTP/SSE | gloo-net 또는 web-sys EventSource | | SSE 구독 |
| WASM 유틸 | wasm-bindgen, js-sys, web-sys | | 파일 선택, 드래그드롭 |

> **Leptos는 0.8.23 안정판**을 쓴다(0.9는 아직 RC). CSR 모드라 서버는 Axum이 정적 파일(`target/site`)을 서빙하고 API만 제공한다.

---

## 5. 성능 설계 (병목 없이)

### 5.1 Ollama 설정 (필수)

```bash
# macOS: Ollama 앱을 재시작해야 적용됨
launchctl setenv OLLAMA_KEEP_ALIVE -1            # 언로드 금지
launchctl setenv OLLAMA_NUM_PARALLEL 1           # 슬롯 1 = KV 1벌 (메모리 절약)
launchctl setenv OLLAMA_FLASH_ATTENTION 1        # KV 양자화 전제
launchctl setenv OLLAMA_KV_CACHE_TYPE q8_0       # KV 캐시 절반 → 8k/16k 여유
launchctl setenv OLLAMA_CONTEXT_LENGTH 8192      # 기본 컨텍스트 고정
```

- 서버 부팅 시 `/api/chat`에 1토큰 더미 요청(`keep_alive: -1`)으로 모델을 미리 적재(부팅 시 94초 1회 소요, 이후 0초).
- 모든 LLM 호출은 **`num_ctx`를 동일한 값(8192)** 으로 보낸다. 다르면 러너가 재로드된다.
- `think: false` 필수. 이 모델은 thinking을 지원하므로 켜두면 출력 토큰이 수 배로 늘어난다.
- 모델 상태는 `/api/ps`로 주기 확인해 `processor == 100% GPU`인지 UI 상태 표시(일부라도 CPU로 가면 수 배 느려짐).

### 5.2 프롬프트/토큰 예산 (페이지당)

| 구성 | 토큰(예상) | 캐시 |
|---|---|---|
| 시스템 + 번역 규칙(고정, 바이트 동일) | ~150 | ✅ 프리픽스 캐시 |
| 용어집 매칭 항목(없으면 생략 / 있으면 고정 정렬) | 0~120 | 부분 |
| 이전 페이지 마지막 2~4줄(맥락) | 0~100 | ❌ |
| 현재 페이지 대사(15영역, 원문+id) | ~350~500 | ❌ |
| **응답(번역문만)** | ~250~350 | — |

- 고정 프리픽스는 **페이지마다 바이트 단위로 같아야** 캐시가 맞는다(타임스탬프/페이지 번호 삽입 금지).
- 응답은 **번역문만** 받는다(박스·원문 재출력 금지 → 출력 토큰 절반).
- 설명/서론 금지, JSON만. `format`에 JSON 스키마 전달.

### 5.3 동시성·스케줄링

```
              ┌ worker pool (spawn_blocking / rayon, = CPU 코어 수) ─────────────┐
요청 → [Decode+Detect+OCR] ──► prompt ──► [LLM semaphore(1)] ──► [Inpaint+Typeset] ──► 저장/SSE
                                              ▲
                    페이지 N번역 중, 페이지 N+1은 CPU 풀에서 전처리 완료된 상태로 대기
```

- LLM은 `Semaphore(1)`로 정확히 1건만 in-flight.
- CPU/ONNX 단계는 페이지 N+1을 미리 처리해 두어 LLM이 놀지 않게 한다(파이프라인 오버랩).
- 페이지 내 OCR은 영역별로 병렬 처리(코어 수만큼), `ort::Session`은 스레드 안전하게 공유하거나 모델별 풀 구성.
- 작업 취소: `CancellationToken`으로 페이지/배치 중단.

### 5.4 캐시 키

| 캐시 | 키 | 저장 |
|---|---|---|
| Detector | `sha256(image_bytes)` | regions(박스, 마스크 경로) |
| OCR | `sha256(image_bytes) + region_box` | `jp_text` |
| **번역** | `sha256(model + prompt_version + glossary_hash + context_hash + jp_text_joined)` | `ko_text`, usage 메타 |
| 렌더 | `sha256(page_id + regions_version + style_version)` | `translated.webp` |

→ 재실행 시 번역 캐시 히트는 LLM 호출 0회. 문장 하나만 수정해도 나머지는 캐시에서 꺼낸다.

### 5.5 성능 예산 (추정, Phase 1에서 실측 보정)

| 단계 | 추정(페이지당) | 비고 |
|---|---|---|
| Decode + resize | 0.1~0.3s | WebP 1969×2880 |
| Detect (1024²) | 0.2~0.8s | CoreML EP 시 더 빠름 |
| Group/Order | < 5ms | |
| OCR 15영역 | 0.3~1.2s | 병렬화 시 0.2~0.4s |
| **LLM 텍스트 번역 1요청** | **6~15s** | 프리픽스 캐시 히트 여부에 따라 변동 |
| Inpaint 15패치 | 0.8~2.0s | 병렬화 |
| Typeset + 합성 | 0.1~0.3s | |
| **임계 경로(체감)** | **약 8~18s/페이지** | 목표: P50 ≤ 12s, P95 ≤ 20s |
| **처리량(오버랩 시)** | **약 10~12s/페이지** | 36페이지 ≈ 6~7분 (비전 단일 호출 대비 약 15배) |

> 첫 페이지는 모델 워밍업이 끝나 있으면 바로 시작. 워밍업 전이면 +94초가 1회 발생하므로 서버 부팅 시 선행 적재.

---

## 6. API 설계 (Axum)

| 메서드 | 경로 | 설명 |
|---|---|---|
| GET | `/api/health` | 서버·Ollama 상태, 모델 로드 여부(`/api/ps`), GPU 비율 |
| POST | `/api/books` | 폴더 경로 스캔 또는 multipart 업로드(이미지/CBZ) → book 생성 |
| GET | `/api/books` | 책 목록(표지 썸네일, 페이지 수, 번역 진행률) |
| GET | `/api/books/:id` | 책 상세 + 페이지 목록(상태 포함) |
| POST | `/api/books/:id/translate` | `{ from, to, force?, mode? }` → job 생성, `{ job_id }` |
| GET | `/api/jobs/:id` | job 상태(진행/대기/실패 페이지 수, 큐 길이) |
| GET | `/api/jobs/:id/events` | **SSE**: `page.started`, `page.ocr`, `page.translated`, `page.rendered`, `page.failed`, `job.done` |
| POST | `/api/jobs/:id/cancel` | 취소 |
| GET | `/api/pages/:id` | 원본/번역 URL, 크기, regions(박스, jp, ko, 스타일, 상태) |
| PATCH | `/api/regions/:id` | 번역문/폰트 크기/박스 수정 → 렌더 캐시 무효화 |
| POST | `/api/pages/:id/rerender` | LLM 없이 재조판/재인페인팅 |
| POST | `/api/pages/:id/retranslate` | 특정 영역만 재번역(캐시 무시 가능) |
| GET | `/api/pages/:id/image/:kind` | `original` / `translated` / `thumb` (긴 변 1280 webp) |
| GET/POST | `/api/glossary` | 용어집(일→한, 고유명사/말투/금지어) |
| POST | `/api/books/:id/export` | `cbz` 또는 `pdf` 생성 → 다운로드 URL |

이벤트 예시:
```json
{ "type": "page.translated", "page": 4, "regions": 15, "cache_hit": false, "ms": 9340 }
```

---

## 7. 프론트엔드 설계 (Leptos 0.8 CSR)

### 7.1 화면

1. **라이브러리**: 책 카드(표지, 진행률 바), 폴더/파일 드롭 영역, "번역 시작" 버튼(범위 선택).
2. **뷰어**: 좌측 페이지 썸네일 스트립, 중앙 큰 이미지.
   - 원본 ↔ 번역 토글(또는 슬라이더 비교), 확대/축소.
   - 번역 이미지는 서버 렌더 결과를 `<img>`로 표시(가장 빠르고 단순).
   - "편집 모드"일 때만 원본 위에 영역 박스/텍스트를 절대 위치 DOM 오버레이(클릭 → 인라인 편집).
3. **편집 패널**: 선택 영역의 원문(OCR)·번역문·폰트 크기·박스 조정, "이 영역만 재번역".
4. **진행 패널**: 작업 큐/페이지별 상태, 예상 남은 시간, 실패 페이지 재시도.
5. **용어집**: 검색/추가/삭제, 책별·전역 구분.

### 7.2 구현 원칙 (성능)

- WASM 번들에 이미지 처리 로직을 넣지 않는다. 브라우저는 서버가 만든 **썸네일/번역본**만 표시.
- SSE(`EventSource`)로 페이지 단위 갱신. 폴링 없음.
- 스타일은 손으로 쓴 CSS(빌드 도구 최소화). 필요하면 Tailwind standalone은 선택.
- 신호(signal)는 페이지 목록/선택/작업 상태 단위로만 두고, 큰 이미지는 URL만 보관.

---

## 8. 데이터 모델 (SQLite)

```sql
books(id TEXT PK, title TEXT, source_path TEXT, created_at INTEGER)
pages(id TEXT PK, book_id TEXT, idx INTEGER, image_path TEXT, width INT, height INT,
      status TEXT,  -- pending|ocr_done|translated|rendered|failed
      error TEXT, translated_path TEXT, updated_at INTEGER)
regions(id TEXT PK, page_id TEXT, idx INTEGER, x1 REAL, y1 REAL, x2 REAL, y2 REAL,
        class TEXT,        -- speech|sfx|narration|other
        jp TEXT, ko TEXT, font_size REAL, style_json TEXT)
glossary(id INTEGER PK, src TEXT, dst TEXT, scope TEXT, note TEXT)
jobs(id TEXT PK, book_id TEXT, from_idx INT, to_idx INT, status TEXT, created_at INTEGER)
cache(k TEXT PK, v TEXT, created_at INTEGER)   -- 또는 테이블 분리
```

---

## 9. 구현 로드맵

### Phase 0 — 툴체인/골격 (0.5일)
- [ ] `rustup` 설치, `wasm32-unknown-unknown` 타깃, `trunk`, `cargo-watch` 설치
- [ ] Ollama 환경변수 적용 + 서버 시작 시 워밍업 코드
- [ ] 워크스페이스 6개 크레이트 생성, `axum` `/api/health`, `leptos` "hello" 페이지, `trunk serve` 연동
- [ ] `scripts/bench_ollama.py`로 웜/콜드/프롬프트 크기별 **중앙값** 재측정(편차 확인)
- **완료 기준**: `cargo leptos watch`(또는 trunk + cargo run)로 UI가 뜨고 `/api/health`가 모델 로드 상태를 반환. 워밍 후 첫 페이지 요청에 재로드 0회.

### Phase 1 — 번역 파이프라인 CLI (1일)
- [ ] `ml`: comic-text-detector ONNX 로드·추론, 박스+마스크 파싱, 그룹핑/읽기 순서
- [ ] `ml`: manga-ocr ONNX 추론
- [ ] `llm`: Ollama 클라이언트(NDJSON 스트림), 프롬프트 빌더, JSON 스키마, 출력 검증/재시도
- [ ] `server`에 headless 파이프라인 함수 + `tests/` 실제 36페이지 배치 실행
- [ ] 단계별 소요시간 로깅(tracing)
- **완료 기준**: 36페이지 배치가 사람 개입 없이 완료, 평균 페이지 시간·P95 측정치 기록, 번역 품질 샘플 5페이지 수동 검수.

### Phase 2 — API/저장/작업 큐 (1일)
- [ ] SQLite 스키마/마이그레이션, ingest(폴더/CBZ/멀티파트)
- [ ] Job 큐 + LLM 세마포어 + CPU 워커풀 + 단계 오버랩
- [ ] SSE 이벤트, 취소, 실패 페이지 재시도
- [ ] 3단 캐시
- **완료 기준**: API만으로 책 등록→번역→상태 조회 가능. 동시 2요청에도 LLM in-flight 1 유지.

### Phase 3 — Leptos UI (1.5일)
- [ ] 라이브러리/뷰어/진행 패널/편집 패널/용어집
- [ ] SSE 구독으로 페이지 완료 즉시 표시, 번역본 토글
- [ ] 영역 인라인 편집 → PATCH → 재렌더
- **완료 기준**: UI에서 책 등록부터 번역 결과 확인·수정까지 전 과정 수행. **MVP 완성.**

### Phase 4 — 품질 (1일)
- [ ] `render`: LaMa 인페인팅, cosmic-text 조판(폰트 자동 맞춤, 줄바꿈, 세로→가로), 합성, 썸네일
- [ ] 출력 검증 강화(중국어/한자 혼입, 길이 폭주, ID 누락) + 재시도 전략
- [ ] 용어집 주입(아호코라식 매칭), 이전 페이지 맥락 요약
- [ ] (선택) `gemma4:e2b` 등 소형 모델 속도/품질 비교 실험
- **완료 기준**: 번역본 이미지가 원문 제거+한국어 조판 상태로 자연스럽게 보임. 재번역 시 캐시 히트율 90%+.

### Phase 5 — 배치/내보내기/패키징 (0.5~1일)
- [ ] CBZ/PDF 내보내기, 책 단위 일괄 번역
- [ ] 릴리스 빌드(서버 바이너리 + `target/site`), 실행 스크립트, README
- [ ] (선택) Tauri 래핑으로 데스크톱 앱화
- **완료 기준**: 더블클릭/단일 명령으로 실행, 브라우저 자동 오픈.

---

## 10. 리스크와 대응

| 리스크 | 영향 | 대응 |
|---|---|---|
| IQ3_XXS 양자화로 일본어 OCR/번역 품질 저하, 중국어 혼입 | 품질 | 출력 검증기 + 1회 재시도(temp 0.1), few-shot 1개 예시(고정 프리픽스에 포함), 용어집. 필요 시 더 큰 양자화/다른 모델 비교 |
| 생성 속도 편차(27~55t/s) | 예측 어려움 | 보수적 예산(30t/s), 단계별 실측 로그, UI에 실제 경과/예상 시간 표시 |
| ONNX 모델(CoreML EP) 미지원 연산으로 CPU 폴백 | 검출/OCR 지연 | Phase 1에서 CoreML vs CPU 실측 비교. 필요 시 `ort` CPU 최적화(스레드 수) 또는 candle 대안 |
| 모델 파일 라이선스/용량 | 배포 | comic-text-detector/manga-ocr/LaMa 라이선스 확인, 첫 실행 시 자동 다운로드 + 해시 검증 |
| WebP 디코드 메모리/속도 | 메모리 | 원본 유지 + LRU 2~3장, 필요 시 페이지 로드 시점에만 디코드 |
| 27GB GGUF + ONNX 모델 메모리 경합 | 스왑/OOM | KV q8_0, 8k 컨텍스트 고정, ONNX는 CPU(또는 ANE) 사용, `ollama ps` 모니터링 |
| 디스크 44GB | 빌드 캐시로 소진 가능 | `cargo` 타깃 크기 관리, 불필요 아티팩트 정리 |

---

## 11. 즉시 실행할 셋업 명령 (Phase 0)

```bash
# 1) Rust 툴체인
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable
source "$HOME/.cargo/env"
rustup target add wasm32-unknown-unknown
cargo install trunk --locked
cargo install cargo-watch   # 선택

# 2) Ollama 상주 설정 (적용 후 Ollama 앱 재시작)
launchctl setenv OLLAMA_KEEP_ALIVE -1
launchctl setenv OLLAMA_NUM_PARALLEL 1
launchctl setenv OLLAMA_FLASH_ATTENTION 1
launchctl setenv OLLAMA_KV_CACHE_TYPE q8_0

# 3) 모델 파일 (예시: koharu가 쓰는 HF 리포)
#    mayocream/comic-text-detector-onnx / comic-text-detector.onnx
#    mayocream/manga-ocr-onnx / encoder_model.onnx, decoder_model.onnx, vocab.txt
#    LaMa ONNX는 Phase 4에서 리포/라이선스 확정 후 고정 URL로 기록
# 4) 폰트
#    assets/fonts/NotoSansKR-Regular.ttf, NotoSansKR-Bold.ttf (SIL OFL)
```

첨부 문서의 제안(로컬 Python 배치 스크립트)은 이 계획의 **Phase 1 CLI를 Rust로 구현하는 것으로 대체**한다. Python 스크립트는 벤치마크 재현용(`scripts/bench_ollama.py`) 외에는 두지 않는다.

---

## 12. 부록: 실측에 사용한 재현 스크립트

- `scripts/bench_ollama.py` — 모델 워밍업 + 텍스트 프롬프트 크기별 프리필/생성 속도 측정
- 비전 1콜 측정: `sips -Z 1536 12.webp` 로 리사이즈 후 `messages[].images`에 base64로 첨부, `format`에 JSON 스키마 지정 (결과: 148초/페이지)
