# AGENTS.md — 에이전트 공통 지침 (translate_jap)

이 파일은 이 저장소에서 작업하는 **모든 AI 에이전트(코디네이터·빌더·리뷰어)** 가 가장 먼저 읽는 지침이다.
세부 명세는 아래 문서를 따르며, 이 문서와 충돌하면 상세 문서가 우선한다.

## 1. 프로젝트 한 줄 요약

일본 만화(zip/CBZ/이미지/폴더)를 **로컬 모델만으로** 한국어로 번역하는 Rust 풀스택 앱.

- **ML(ONNX, `ort`)**: `comic-text-detector`(텍스트 영역/마스크) → `manga-ocr`(일본어 OCR) → `lama-manga`(인페인팅)
- **LLM(Ollama)**: `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS` 로 페이지 단위 번역(JSON 스키마)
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
| 참고 | `docs/README.md`, `docs/reviews/`, `docs/qa/` | 문서 인덱스, 리뷰 리포트, QA 증거 |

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
scripts/                   # download_models.sh, bench_ollama.py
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
- **LLM 호출 규칙**: 페이지당 1회, `stream:false`, `think:false`, `keep_alive:-1`, `options.num_ctx=8192`, `temperature:0.2`, `num_predict=1024`, `format`=JSON 스키마. 검증 실패 시 **1회 재시도**(temperature 0.1, 교정 메시지). 동시 in-flight 는 전역 세마포어(permits=1) 로 1.
- **LLM 검증**: 코드펜스 외 설명 금지, id 집합 정확 일치(누락/중복/추가 금지), 빈 번역 금지, 가나 잔존 금지, 한자/한국어 한자 표기 비율 제한, 과다 길이 금지, 거부/설명 문장 금지. 시스템 프롬프트는 페이지마다 바이트 동일(접두 캐시).
- **Inpaint fallback**: LaMa 실패 시 마스크 영역을 흰색(255)으로 채워 페이지는 계속 출력(경고 로그).
- **실패 격리**: 페이지 실패는 `status='failed', error=...` 저장 후 배치 계속. 취소는 `CancellationToken`.
- **Inpaint/Detect/OCR ML**: `Detector`/`MangaOcr`/`Lama` 는 `Send + Sync`, `ort` Session 은 `Mutex`/풀로 감싼다. `ml`/`render` 은 동기 CPU 함수(서버는 `spawn_blocking`).

## 7. Ollama / 모델 / 환경변수

- 실행 중: `http://localhost:11434`, 모델 `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS` (27GB, `/api/ps` context 8192). 첫 요청은 모델 로드로 ~2분 걸릴 수 있어 서버 시작 시 백그라운드 `warmup()`.
- 주의: 셸에 `OLLAMA_HOST=0.0.0.0`(바인드용, 포트 없음)이 있을 수 있음 → `AppConfig::from_env()` 의 `normalize_ollama_url` 이 스킴/`:11434`/`0.0.0.0→127.0.0.1` 보정하고 `OLLAMA_BASE_URL` 우선.
- 주요 env: `TRANSLATE_JAP_DATA_DIR`(./data), `TRANSLATE_JAP_MODELS_DIR`({data}/models), `OLLAMA_BASE_URL`/`OLLAMA_HOST`, `OLLAMA_MODEL`, `TRANSLATE_JAP_HOST`(127.0.0.1), `TRANSLATE_JAP_PORT`(8787), `TRANSLATE_JAP_FONT`(assets/fonts/NotoSansKR-Variable.ttf), `TRANSLATE_JAP_UI_DIR`(target/site), `TRANSLATE_JAP_DETECTOR_CONF`(0.4), `TRANSLATE_JAP_DETECTOR_NMS`(0.5), `TRANSLATE_JAP_PIPELINE_WINDOW`(2), `TRANSLATE_JAP_NUM_CTX`(8192), `TRANSLATE_JAP_OCR_POOL`(4).
- 모델 다운로드/검증: `bash scripts/download_models.sh` (SHA-256 검증). 모델 파일/해시/I/O는 `docs/reference/MODELS.md`.
- 테스트 샘플: `~/Downloads/山姫の実 好美 第3話/01.webp .. 36.webp` (1969×2880).

## 8. 디자인 규칙 (UI 및 HTML 내보내기)

[`docs/design/DESIGN_SYSTEM.md`](docs/design/DESIGN_SYSTEM.md) 를 **필수**로 따른다. 요약:

- **Do**: 단일 액센트 Action Blue `#0066cc`(다크 표면은 `#2997ff`), 표면 교대(white ↔ parchment `#f5f5f7` ↔ dark `#272729`/`#2a2a2c`/`#252527`)로 구분, 유틸리티 카드(18px radius + 1px `#e0e0e0`, 그림자 없음), 주요 CTA primary pill(`9999px`, active `scale(0.95)`, focus `2px solid #0071e3`), 본문 17px/1.47/weight 400, 헤드라인 600 + 음수 자간, 캡션 14px, 최소 터치 44px, 반응형(1440/1068/834/640/480). CSS 토큰 스타터(DESIGN_SYSTEM 8장)로 `style.css` 시작.
- **Don't**: 두 번째 액센트 컬러(오류 `#d70015` 제외), 카드/버튼/텍스트 box-shadow, 장식용 CSS 그라디언트, weight 500, 본문 16px/행간 1.47 미만, 풀블리드 타일 라운드, 다크 표면에 `#0066cc` 링크, hover 전용 스타일 의존.
- 그림자는 **이미지(만화 페이지/표지)에만**: `rgba(0,0,0,0.22) 3px 5px 30px 0`.
- UI 리뷰어는 DESIGN_SYSTEM 7장 Do/Don't 체크리스트로 검증한다.

## 9. Orca 오케스트레이션 규칙 (코디네이터 전용)

- 워커 시작: `orca orchestration worker-start --environment local --spec-file <spec> --worktree current --agent opencode --model opencode/<free> --task-title "..." --json > docs/orchestration/receipts/<name>.json`. 명세는 `docs/orchestration/specs/*.md`.
- **모델 제한(사용자 지시)**: `opencode/deepseek-v4.1-flash-free` 등 **딥시크 무료 모델 사용 금지**. 딥시크가 아닌 무료 모델 사용(예: `opencode/muse-ember-1.1-free`, `opencode/mimo-v2.6-flash-free`, `opencode/tidepool-alpha-free`, `opencode/nemotron-3.5-super-vl-free`, `opencode/flint-v1.1-free` 등).
- 병렬 실행: 독립 워커는 한 셸에서 백그라운드로 동시에 시작하고 각각 영수증 파일 분리. 시작 직후엔 턴을 종료하고 Orca wake(오케스트레이션 메시지)를 기다린다 — 폴링/대기 스크립트 금지.
- 후속 지시/질문: `orca orchestration send --environment local --to dispatch:<id> --subject ... --body-file <file> --json`. worker_done 수신 후 코디네이터가 검증(테스트 실행/산출물 확인)하고, 리뷰어(`06-reviewer-code.md`, `07-reviewer-e2e.md`)에게 리뷰를 맡긴다.
- 빌더 완료 시 코디네이터가: (1) 실제 워크스페이스에서 `cargo test -p <pkg>` 확인 (2) `docs/qa/TEST_MATRIX.md`/`docs/orchestration/README.md` 갱신 (3) 관련 파일만 커밋·`git push origin main` (4) `docs/reviews/` 에 리뷰 리포트 보존.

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
