# AGENTS.md — 에이전트 공통 지침 (translate_jap)

이 파일은 이 저장소에서 작업하는 **모든 AI 에이전트(코디네이터·빌더·리뷰어)** 가 가장 먼저 읽는 지침이다.
세부 명세는 아래 문서를 따르며, 이 문서와 충돌하면 상세 문서가 우선한다.

## 1. 프로젝트 한 줄 요약

일본 만화(zip/CBZ/이미지/폴더)를 **로컬 모델만으로** 한국어로 번역하는 Rust 풀스택 앱.

- **ML(ONNX, `ort`)**: `comic-text-detector`(텍스트 영역/마스크) → `manga-ocr`(일본어 OCR) → `lama-manga`(인페인팅)
- **LLM(Ollama)**: `huihui_ai/Qwen3.8-abliterated:27b-q3_K`(abliterated, 정책 제한 없음) 로 페이지 단위 번역(JSON 스키마)
- **Render**: `cosmic-text` + `Noto Sans KR` 로 번역문 조판, WebP/PNG/CBZ/문서(md·html·json) 출력
- **Server/CLI (`translate-jap`)**: Axum 0.8 REST + SSE, SQLite(rusqlite), `serve`/`translate`/`health`/`models`
- **UI (`crates/ui`)**: Leptos 0.8.23 CSR + Trunk 0.22.2 (Apple Inspired 디자인 시스템)

## 2. 필독 문서 (작업 전 순서대로)

| 순서 | 문서 | 내용 |
|---|---|---|
| 1 | **`AGENTS.md`** (이 파일) | 공통 규칙 요약 |
| 2 | [`docs/architecture/CONTRACT.md`](docs/architecture/CONTRACT.md) | 크레이트별 공개 API·DB 스키마·REST/CLI·파일 소유권 (권위 문서) |
| 3 | [`docs/guides/TDD.md`](docs/guides/TDD.md) | **TDD 필수 규칙** (Red→Green→Refactor, 테스트 매트릭스, 리뷰 체크리스트) |
| 4 | [`docs/planning/PLAN.md`](docs/planning/PLAN.md) | 원 구현 계획/요구사항 |
| 5 | [`docs/reference/MODELS.md`](docs/reference/MODELS.md) | ONNX 모델 I/O·전처리·해시, Ollama 설정, 폰트 |
| 6 | [`docs/design/DESIGN_SYSTEM.md`](docs/design/DESIGN_SYSTEM.md) | UI/HTML 내보내기 디자인 룰 (Apple Inspired, 토큰/체크리스트) |
| 7 | [`docs/qa/TEST_MATRIX.md`](docs/qa/TEST_MATRIX.md) | 요구사항 ↔ 테스트 추적표 |
| 8 | [`docs/orchestration/README.md`](docs/orchestration/README.md) | Orca 오케스트레이션 로스터/명세/영수증/진행 로그 |
| 9 | [`docs/orchestration/TDD_DISPATCH.md`](docs/orchestration/TDD_DISPATCH.md) | **코디네이터 TDD 지시·검수 프로토콜** (표준 TDD 블록, 지시 명령, `worker_done` 검수 체크리스트, 명세 템플릿 [`specs/00-spec-template.md`](docs/orchestration/specs/00-spec-template.md)) |
| 10 | [`docs/orchestration/APPROVAL_TIERS.md`](docs/orchestration/APPROVAL_TIERS.md) | **변경 등급별 승인 수준** (탐색/일상/핵심, 핵심은 사람 승인 + 코드/E2E 리뷰) |
| 11 | [`docs/orchestration/METRICS.md`](docs/orchestration/METRICS.md) | **속도·품질 쌍 지표** (t0~t5 단계 시간, first-pass/rework/escaped defect, 병목 판정, `scripts/orca_metrics.py`) |
| 12 | [`docs/orchestration/REVIEW_SHADOW.md`](docs/orchestration/REVIEW_SHADOW.md) · [`shadow-log.md`](docs/orchestration/shadow-log.md) | **리뷰 규칙 섀도 모드/eval 세트**와 실제 섀도 실행 기록 |
| 참고 | `docs/README.md`, `docs/reviews/`, `docs/qa/` | 문서 인덱스, 리뷰 리포트, QA 증거 |

### 새 세션 시작 체크리스트 (세션이 바뀌어도 유지)

- opencode 세션은 시작 시 이 저장소의 `AGENTS.md`를 자동 주입받는다. pi 워커는 모든 명세(`specs/*.md`)의 `Read first`에 `AGENTS.md`가 포함되어 시작 시 읽는다. 새 세션은 이 파일 2장의 필독 문서(특히 9~12번)를 먼저 확인한다.
- **코디네이터**: ① 명세 작성 시 `specs/00-spec-template.md`의 `Change tier`(탐색/일상/핵심)를 정하고 `TDD_DISPATCH.md` 2장 표준 TDD 블록을 첨부 ② 완료 검수 후 `METRICS.md` 표에 1행 기록 ③ 새 리뷰 규칙은 `REVIEW_SHADOW.md`/`shadow-log.md`에 먼저 섀도 기록 ④ 새 세션/머신에서는 먼저 `bash scripts/policy/install_hooks.sh` 실행(git hooks + pi 훅 동기화, 멱등) ⑤ 워커 시작은 `python3 scripts/policy/worker_start.py <spec-file> ...` 래퍼 사용(명세 정책 위반 시 시작 거부).
- **빌더/리뷰어**: 자신의 명세에서 `Change tier`·TDD 블록·소유 범위·git 금지 규칙을 확인한다. 명세에 없는 규칙은 `AGENTS.md`와 정책 문서를 따른다.
- 반복 지시는 개인 프롬프트에만 두지 않는다. 새 규칙이 생기면 이 저장소의 `AGENTS.md`/`docs/orchestration/`/`scripts/hooks/`에 반영하고 커밋한다(코디네이터).

## 3. 저장소 구조

```
Cargo.toml                 # 워크스페이스(members: core, llm, ml, render, server / exclude: ui)
crates/core                # 공유 타입/설정/에러/해시 (코디네이터 소유, 수정 금지)
crates/llm                 # Ollama 클라이언트, 프롬프트, 검증/재시도, 캐시 키
crates/ml                  # Detector / MangaOcr / Lama / group_and_order / dilate_mask
crates/render              # render_page(cosmic-text), thumbnail, webp/png/cbz, 문서 생성
crates/server              # store/ingest/pipeline/jobs/api + bin translate-jap (CLI)
crates/ui                  # Leptos CSR SPA (별도 Cargo.toml, trunk; 워크스페이스 exclude)
assets/fonts/              # NotoSansKR-Variable.ttf (git 제외)
data/                      # 런타임 데이터: models/, books/, cache/, exports/, outputs/, app.db (git 제외)
docs/                      # 용도별 문서 (planning/architecture/reference/design/guides/orchestration/qa/reviews)
scripts/                   # download_models.sh, bench_ollama.py, orca_metrics.py, hooks/orca-worker-mode.ts
```

## 4. 절대 규칙 (모든 에이전트)

1. **파일 소유권 준수**: 자신에게 배정된 디렉터리만 수정한다. `crates/core`, 루트 `Cargo.toml`, `docs/`(자기 리포트 `docs/reviews/`·`docs/qa/` 제외), 다른 크레이트는 건드리지 않는다. 계약 변경이 필요하면 코디네이터에게 `orca orchestration send`/보고로 요청한다.
2. **git 금지(빌더/리뷰어)**: 커밋·체크아웃·리셋·브랜치 변경·push 는 **코디네이터만** 한다. 빌더/리뷰어는 `git add`/`commit`도 하지 않는다.
3. **TDD 필수**: 모든 구현은 **실패하는 테스트 먼저(Red) → 최소 구현(Green) → 리팩터**. 정상 경로뿐 아니라 경계/실패/취소/에러 경로를 테스트한다. 완료 보고에 **테스트 매트릭스(요구사항↔테스트 이름)** 와 **Red→Green 증거**, `cargo test -p <pkg>` 결과를 포함한다.
4. **외부 상태 비의존 단위 테스트**: 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 말고 임시 디렉터리를 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리하고 실행 방법·결과를 보고한다.
5. **`unsafe` 금지**, 비테스트 코드의 `unwrap()/expect()` 금지(불변식/테스트만 허용). 에러는 `thiserror` 열거형 + `pub type Result<T>`.
6. **추측 완료 보고 금지**: 실행한 명령과 실제 결과만 보고한다. 미해결/가정/블로커를 명시한다.
7. **대용량 파일 git 금지**: `data/`(모델 600MB+), `assets/fonts/`(10MB)는 `.gitignore` 대상이다. 새 바이너리 산출물을 커밋하지 말 것(리뷰/QA 증거는 `docs/qa/` 에 텍스트/스크린샷으로).
8. **비밀/자격증명**: 토큰/키를 코드·문서·로그에 남기지 않는다.
9. **테스트·실험 산출물 정리(사용자 지시 2026-12-20)**: 모델 게이트/벤치/번역 실험으로 만든 결과 폴더·파일은 **검증과 보고가 끝나면 삭제**해 저장공간을 차지하지 않게 한다.
   - 대상: `data/outputs/` 의 실험·게이트·벤치 폴더(`model-gate-*`, `opt-bench*`, `screen8-*`, `exp_ctx/` 등), 임시 데이터 디렉터리(`/tmp/tj-*`, `mktemp` 로 만든 `TRANSLATE_JAP_DATA_DIR`), 스크래치 이미지/덤프.
   - 보존: 사용자가 확인 중이거나 요청한 **최종 번역 결과 1세트**(가장 최근 것), `data/models/`, `data/books/`, `data/app.db`. 이전 세대 결과는 새 최종본이 나오면 지운다.
   - 절차: ① 결과를 사용자에게 보고(비교 수치·경로)한 뒤 ② `ls`/`du` 로 대상 확인 ③ 보존 항목을 제외하고 삭제 ④ 남은 용량 보고. 보고 전에는 비교에 필요하므로 지우지 않는다.
   - 일회성 실험 도구(예: `crates/ml/examples/*_probe.rs`)는 쓸모가 끝나면 커밋하지 않고 삭제한다. 삭제는 자신이 만든 산출물에만 적용하고, 모델 삭제는 여전히 사용자 확인이 필요하다.

## 5. 빌드·테스트 명령 (macOS, zsh)

```bash
source "$HOME/.cargo/env"                 # Rust 1.100.1 (rustup 설치 위치)
cargo test -p translate-jap-core
cargo test -p translate-jap-llm
cargo test -p translate-jap-ml
cargo test -p translate-jap-render
cargo test -p translate-jap-server
cargo test --workspace
cargo build --workspace
cargo run -p translate-jap-server --bin translate-jap -- health
cargo run -p translate-jap-server --bin translate-jap -- models
cargo run -p translate-jap-ml --release --example probe        # 실제 모델 E2E
cargo run -p translate-jap-render --example render_sample
cargo test -p translate-jap-llm -- --ignored --nocapture       # 실제 Ollama 라이브
cd crates/ui && trunk build --release                          # UI → target/site
```

- 여러 워커가 같은 `target/` 를 공유하므로 cargo 락 대기·빌드 지연은 정상이다.
- 서버/브라우저 테스트는 기본 포트 `8787` 과 겹치지 않게 별도 포트(예: `8799`)를 쓰고, 띄운 프로세스는 반드시 종료한다.
- `.refs/` 는 참고용 로컬 소스(커밋 제외). 베끼지 말고 참고만 한다.

## 6. 핵심 도메인 규칙

- **좌표**: `BBox {x1,y1,x2,y2}` 는 **원본 페이지 픽셀 좌표**(f32, 좌상단 원점). `idx` 는 페이지/영역 모두 **0-based**. 문서 출력의 페이지 번호는 `idx+1`.
- **경로**: DB `image_path`/`translated_path`/`thumb_path` 는 `data_dir` 기준 **상대 경로**(`books/<id>/pages/000.webp`). 원본은 **바이트 그대로** 복사(`books/<id>/pages/{idx:03}.{ext}`), 번역본은 `translated/{idx:03}.webp`, 썸네일 `thumbs/{idx:03}.webp`(긴 변 1280).
- **캐시**: `translate_jap_core::hash` 키 사용. detect(`detect:{image_sha}`, 마스크 `cache/masks/{sha}.png`), OCR(`ocr:{sha}:{x1}:{y1}:{x2}:{y2}`), 번역(`llm::cache_key`), clean bg(`cache/clean/{safe_key}.png`), render(`render_cache_key`). `--force`/`force:true` 는 번역·렌더 캐시 무시.
- **LLM 호출 규칙**: 페이지당 1회, `stream:false`, `think:false`, `keep_alive:-1`, `options.num_ctx=8192`, `temperature:0.2`, `num_predict=4096`(`max(config,4096)`을 num_ctx로 상한), `format`=JSON 스키마. 검증 실패 시 **최대 2회 재시도**(1차 temperature 0.1, 2차 0.3; 총 3회 시도). 재시도는 유효 id를 유지하고 **문제 id만 부분 재번역·병합**하며, InvalidJson 등 유효 id가 없으면 전체 페이지 교정으로 폴백한다. 3회 시도 후에도 남은 문제 id는 페이지 문맥을 뺀 **id별 rescue 재번역**(id당 최대 3회, temp 0.5→0.7→0.9, 페이지당 12회 상한)으로 구제하며, 모든 id가 유효할 때만 성공한다(attempts는 페이지 시도 수 1..=3 유지). 검증에는 한자 1자 이상(`ChineseMix`) + ASCII 라틴 4자 이상 단어(`LatinRemains`) + 깨진 문자(`GarbledText`: 바이트 토큰 `<0xED>`, `ㅋㅎㅠㅜㅡ` 외 고립 자모) 거부 포함(`PROMPT_VERSION v4`). **번역 메모리**: 번역 캐시 미스 시 같은 책의 번역된 줄에서 동일한 원문(정확 일치)과 `bge-m3` 코사인 ≥0.82 유사 줄(줄당 최대 2, 총 최대 8)을 `[참고 번역]`으로 사용자 메시지에 넣는다(시스템 프롬프트·캐시 키 불변, 임베딩 실패 시 정확 일치만, 검증 대상 아님). HTTP 호출은 Ollama `token repeat limit` 중단 시 온도 +0.3씩 최대 2회, 연결 거부/끊김 시 5초 간격 최대 2회 재시도한다(페이지 시도 수에 포함하지 않음). 동시 in-flight 는 전역 세마포어(permits=1) 로 1.
- **LLM 검증**: 코드펜스 외 설명 금지, id 집합 정확 일치(누락/중복/추가 금지), 빈 번역 금지, 가나 잔존 금지, 한자/한국어 한자 표기 비율 제한, 과다 길이 금지, 거부/설명 문장 금지. 시스템 프롬프트는 페이지마다 바이트 동일(접두 캐시).
- **Inpaint fallback**: LaMa 실패 시 마스크 영역을 흰색(255)으로 채워 페이지는 계속 출력(경고 로그).
- **실패 격리**: 페이지 실패는 `status='failed', error=...` 저장 후 배치 계속. 취소는 `CancellationToken`.
- **Inpaint/Detect/OCR ML**: `Detector`/`MangaOcr`/`Lama` 는 `Send + Sync`, `ort` Session 은 `Mutex`/풀로 감싼다. `ml`/`render` 은 동기 CPU 함수(서버는 `spawn_blocking`).

## 7. Ollama / 모델 / 환경변수

- 실행 중: `http://localhost:11434`, 모델 `huihui_ai/Qwen3.8-abliterated:27b-q3_K` (14GB, Q3_K_M, `/api/ps` context 8192). 선정 근거: [`docs/reviews/model-selection-2026-12-19.md`](docs/reviews/model-selection-2026-12-19.md). 첫 요청은 모델 로드로 ~2분 걸릴 수 있어 서버 시작 시 백그라운드 `warmup()`.
- 주의: 셸에 `OLLAMA_HOST=0.0.0.0`(바인드용, 포트 없음)이 있을 수 있음 → `AppConfig::from_env()` 의 `normalize_ollama_url` 이 스킴/`:11434`/`0.0.0.0→127.0.0.1` 보정하고 `OLLAMA_BASE_URL` 우선.
- 주요 env: `TRANSLATE_JAP_DATA_DIR`(./data), `TRANSLATE_JAP_MODELS_DIR`({data}/models), `OLLAMA_BASE_URL`/`OLLAMA_HOST`, `OLLAMA_MODEL`, `TRANSLATE_JAP_HOST`(127.0.0.1), `TRANSLATE_JAP_PORT`(8787), `TRANSLATE_JAP_FONT`(assets/fonts/NotoSansKR-Variable.ttf), `TRANSLATE_JAP_UI_DIR`(target/site), `TRANSLATE_JAP_DETECTOR_CONF`(0.4), `TRANSLATE_JAP_DETECTOR_NMS`(0.5), `TRANSLATE_JAP_PIPELINE_WINDOW`(2), `TRANSLATE_JAP_NUM_CTX`(8192), `TRANSLATE_JAP_OCR_POOL`(4), `TRANSLATE_JAP_LAMA_MODE`(`coarse` 기본 | `windowed`), `TRANSLATE_JAP_LAMA_EP`(LaMa 전용 EP 오버라이드, 미설정 시 `TRANSLATE_JAP_ML_EP`/CPU), `TRANSLATE_JAP_TM`(번역 메모리, 기본 켬; `0`/`off`/`false`/`no`로 끔), `TRANSLATE_JAP_EMBED_MODEL`(번역 메모리 임베딩 모델, 기본 `bge-m3`).
- 모델 다운로드/검증: `bash scripts/download_models.sh` (SHA-256 검증). 모델 파일/해시/I/O는 `docs/reference/MODELS.md`.
- 테스트 샘플: `~/Downloads/山姫の実 好美 第3話/01.webp .. 36.webp` (1969×2880).

## 8. 디자인 규칙 (UI 및 HTML 내보내기)

[`docs/design/DESIGN_SYSTEM.md`](docs/design/DESIGN_SYSTEM.md) 를 **필수**로 따른다. 요약:

- **Do**: 단일 액센트 Action Blue `#0066cc`(다크 표면은 `#2997ff`), 표면 교대(white ↔ parchment `#f5f5f7` ↔ dark `#272729`/`#2a2a2c`/`#252527`)로 구분, 유틸리티 카드(18px radius + 1px `#e0e0e0`, 그림자 없음), 주요 CTA primary pill(`9999px`, active `scale(0.95)`, focus `2px solid #0071e3`), 본문 17px/1.47/weight 400, 헤드라인 600 + 음수 자간, 캡션 14px, 최소 터치 44px, 반응형(1440/1068/834/640/480). CSS 토큰 스타터(DESIGN_SYSTEM 8장)로 `style.css` 시작.
- **Don't**: 두 번째 액센트 컬러(오류 `#d70015` 제외), 카드/버튼/텍스트 box-shadow, 장식용 CSS 그라디언트, weight 500, 본문 16px/행간 1.47 미만, 풀블리드 타일 라운드, 다크 표면에 `#0066cc` 링크, hover 전용 스타일 의존.
- 그림자는 **이미지(만화 페이지/표지)에만**: `rgba(0,0,0,0.22) 3px 5px 30px 0`.
- UI 리뷰어는 DESIGN_SYSTEM 7장 Do/Don't 체크리스트로 검증한다.

## 9. Orca 오케스트레이션 규칙 (코디네이터 전용)

- **TDD 지시·검수 필수**: 코디네이터는 모든 작업 지시(새 명세 `docs/orchestration/specs/*.md`, `orca orchestration send` 후속 수정·세션 재개·모델 교체 메시지 포함)에 TDD 방식을 명시해야 한다. 복사용 표준 블록·지시 명령·완료 검수 체크리스트는 [`docs/orchestration/TDD_DISPATCH.md`](docs/orchestration/TDD_DISPATCH.md) 를 따르고, [`docs/guides/TDD.md`](docs/guides/TDD.md) 8장을 함께 확인한다.
  - 빌더 지시에는 `TDD_DISPATCH.md` 2장의 **표준 TDD 지침 블록**(실패 테스트 먼저 → Red 실제 실행/출력 캡처 → 최소 구현 Green → 리팩터 → 테스트 매트릭스 + Red→Green 증거 보고)을 본문에 반드시 첨부한다. 리뷰어 지시에는 3장의 TDD 검증 블록을 첨부한다.
  - `worker_done` 완료 보고는 (a) 테스트 매트릭스, (b) 실제 실행 명령, (c) Red였던 테스트 이름/실패 메시지, (d) 최종 통과 수/실패 0/무시 수가 모두 있어야 수락한다. 하나라도 없으면 표준 TDD 블록을 다시 첨부해 보완을 지시하고 재검수한다.
  - 빌더 완료 후 코디네이터가 실제 워크스페이스에서 `cargo test -p <pkg>`(UI는 `trunk build --release`)를 직접 실행·기록한다. 테스트 후행·무의미한 테스트·외부 상태 의존 테스트가 확인되면 반려한다.
- 워커 시작: `orca orchestration worker-start --environment local --spec-file <spec> --worktree current --agent opencode --model opencode/<free> --task-title "..." --json > docs/orchestration/receipts/<name>.json`. 명세는 `docs/orchestration/specs/*.md`.
- **모델 배정 우선순위(2026-12-18 사용자 지시 갱신)**: **Claude Haiku는 제외**하고 Codex CLI **`gpt-6-luna`**를 우선 배정한다 — `orca orchestration worker-start ... --agent codex --model gpt-6-luna --effort medium` (기본). **gpt-6-luna 토큰 소진/사용 불가 시 pi OpenRouter 무료 모델로 교체**한다: Rust/TDD 구현·수정 작업은 `openrouter/recursive/flint-v1.1:free`(또는 `openrouter/~recursive/flint-latest:free`), 리뷰·E2E 검증·QA는 `openrouter/nvidia/nemotron-3.5-super-vl:free`(심층 검토는 `openrouter/nvidia/nemotron-3-ultra-550b-a55b:free`), 경량 작업은 `openrouter/nvidia/nemotron-3.5-lightning:free`. OpenRouter 한도/장애 시 `opencode-go/subq-savant-1.4-free`. 딥시크 무료 모델 사용 금지.
- **워커 오류 대응**: 한도/점검/오류로 워커가 멈추면 [`docs/orchestration/WORKER_FAILURE_RUNBOOK.md`](docs/orchestration/WORKER_FAILURE_RUNBOOK.md) 절차(감지→`worker-stop/release` 회수→폴백 체인 교체→로그)를 따른다.
- **모델 제한(사용자 지시)**: `opencode/deepseek-v4.1-flash-free` 등 **딥시크 무료 모델 사용 금지**. 딥시크가 아닌 무료 모델 사용(예: `opencode/muse-ember-1.1-free`, `opencode/mimo-v2.6-flash-free`, `opencode/tidepool-alpha-free`, `opencode/nemotron-3.5-super-vl-free`, `opencode/flint-v1.1-free` 등).
- 병렬 실행: 독립 워커는 한 셸에서 백그라운드로 동시에 시작하고 각각 영수증 파일 분리. 시작 직후엔 턴을 종료하고 Orca wake(오케스트레이션 메시지)를 기다린다 — 폴링/대기 스크립트 금지.
- 후속 지시/질문: `orca orchestration send --environment local --to dispatch:<id> --subject ... --body-file <file> --json`. worker_done 수신 후 코디네이터가 검증(테스트 실행/산출물 확인)하고, 리뷰어(`06-reviewer-code.md`, `07-reviewer-e2e.md`)에게 리뷰를 맡긴다.
- 빌더 완료 시 코디네이터가: (1) 실제 워크스페이스에서 `cargo test -p <pkg>` 확인 (2) `docs/qa/TEST_MATRIX.md`/`docs/orchestration/README.md` 갱신 (3) 관련 파일만 커밋·`git push origin main` (4) `docs/reviews/` 에 리뷰 리포트 보존.
- **변경 등급·승인 차등화**: 모든 명세는 [`docs/orchestration/APPROVAL_TIERS.md`](docs/orchestration/APPROVAL_TIERS.md) 의 **탐색/일상/핵심** 중 하나를 `Change tier`에 적는다. 탐색은 머지하지 않고, 일상은 TDD 증거+코디네이터 검증+리뷰어 판정으로 처리하며, **핵심**(core API/DB/LLM 검증/ML 추론/계약·경로·비밀)은 사람 승인 전 커밋 금지 + 코드·E2E 리뷰 필수.
- **속도·품질 쌍 지표**: 워커 완료 시 [`docs/orchestration/METRICS.md`](docs/orchestration/METRICS.md) 에 단계별 대기 시간(t0 dispatch, t3 보고, t4 검증, t5 머지)과 품질 지표(first-pass, rework, escaped defect, 테스트 증감)를 같은 행에 기록한다. `python3 scripts/orca_metrics.py` 로 inbox 타임라인을 계산한다. 한쪽만 좋아진 변경은 채택하지 않는다. 병목이 모델이 아니라 보고·검증 게이트면 게이트를 먼저 고친다.
- **섀도 모드**: 새 리뷰 규칙·자동 승인 정책은 바로 차단하지 말고 [`docs/orchestration/REVIEW_SHADOW.md`](docs/orchestration/REVIEW_SHADOW.md) 의 eval 세트로 섀도 실행해 사람/코디네이터 판정과의 일치도를 확인한 뒤 켠다(P0는 FN 0, P1 이하는 precision ≥ 0.8).
- **반복 지시는 공용 정책 파일에만**: 같은 지시를 개인 프롬프트/메시지에 반복하지 말고 `AGENTS.md`, `docs/orchestration/*.md`, `specs/00-spec-template.md`, 훅(`~/.pi/agent/extensions/orca-worker-mode.ts`)에 기록해 세션이 바뀌어도 같은 표준이 적용되게 한다.
- **자동 강제(스크립트/훅)**: `bash scripts/policy/install_hooks.sh`로 설치되는 `.githooks/pre-commit`·`commit-msg`가 ① 스테이징된 명세의 `Change tier`/`Read first`/TDD 블록 누락을 차단 ② `crates/**` Rust/UI 변경에 테스트 추가가 없으면 커밋 차단(예외: 커밋 메시지 트레일러 `TDD-Exempt: <사유>`) ③ 핵심 경로(`crates/core`, `crates/llm`, `crates/ml`, `crates/server/src/store.rs`·`api.rs`) 변경은 커밋 메시지 `Human-Approved: <승인자/날짜>` 트레일러 없으면 차단 ④ pi worker-mode 훅을 저장소 사본과 자동 동기화. pi 훅은 저장소에서(캡슐 없는 경우) 워커의 git 상태 변경 명령, 리뷰어 범위 밖 쓰기, 정책 파일 쓰기, 증거 없는 완료 보고를 차단하고 보고 누락 시 턴 종료를 넛지한다.

## 10. Git / 커밋 규칙 (코디네이터)

- 원격: `origin` = `https://github.com/kwanbum217/translate_jap.git`, 브랜치 `main` tracks `origin/main`.
- 커밋은 소유 단위(크레이트/문서)로, 메시지는 Conventional Commits 스타일(`feat(render): ...`, `docs(tdd): ...`). 작업 전 `git status` 로 워커의 미완성 파일을 섞지 않도록 경로를 명시해 `git add`.
- `PLAN.md` 루트는 `docs/planning/PLAN.md` 포인터 스텁이다.

## 11. 완료 전 체크리스트

- [ ] 소유 범위 밖 파일을 수정하지 않았는가?
- [ ] 새/변경 동작마다 **먼저 실패한 테스트 → 통과** 증거가 있는가?
- [ ] `cargo test -p <pkg>` (또는 `--workspace`) 통과, 경고/실패 0인가?
- [ ] 실제 모델/네트워크 테스트는 분리(`#[ignore]`/`examples`)하고 실행 결과를 보고했는가?
- [ ] CONTRACT 의 공개 API/JSON/DB/경로/캐시/에러 형식을 정확히 따랐는가?
- [ ] UI 변경 시 Apple 디자인 체크리스트를 통과했는가?
- [ ] 문서(`docs/qa/TEST_MATRIX.md`, `docs/orchestration/README.md`, 필요 시 `docs/reference/`, `docs/guides/`)를 갱신했는가?
- [ ] 완료 보고에 구현 요약, 테스트 매트릭스, Red→Green 증거, 실행 명령/결과, 남은 이슈를 포함했는가?
