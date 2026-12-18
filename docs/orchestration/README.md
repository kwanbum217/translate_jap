# Orca 오케스트레이션 운영 기록

코디네이터: 이 세션(OpenCode, `deepseek-v4.1-flash-free`). 모든 워커는 Orca `orchestration worker-start` 로 실행하며
`--environment local --worktree current --agent opencode --model <free model>` 를 사용한다.
작업 명세는 [`specs/`](specs/) (신규 명세는 [`specs/00-spec-template.md`](specs/00-spec-template.md) 복사 — TDD 필수 블록 포함), 시작 영수증은 [`receipts/`](receipts/) 에 보관한다.

## 워커 모델 배정 우선순위 (현행, 2026-12-18 사용자 지시)

1. **Claude CLI 우선** (Claude 주간 토큰 잔여 1% 소진까지): `orca orchestration worker-start ... --agent claude --model claude-haiku-5-5 --effort medium` → 한도/토큰 소진 임박 시 `--effort low`.
   - pi CLI/provider 경유 Claude 모델이 아니라 **Claude CLI(`--agent claude`)** 의 모델 ID(`orca agent models --agent claude`의 `claude-haiku-5-5`)를 쓴다.
2. **Claude 주간 토큰 소진 후**: OpenRouter 무료 모델로 교체 — `--agent pi --model openrouter/recursive/flint-v1.1:free` 또는 `openrouter/nvidia/nemotron-3.5-super-vl:free` 등. 딥시크 무료 모델 금지.
3. 이미 실행 중인 워커(36~39)는 기존 배정 유지, 신규·재시도·후속 워커부터 위 우선순위를 적용한다.

## 워커 로스터 (초기 계획)

| 역할 | 담당 범위 | 모델 (opencode CLI free) | 명세 |
|---|---|---|---|
| Builder-LLM | `crates/llm` | `opencode/muse-ember-1.1-free` (Meta Muse Ember 1.1 Free) | [01-builder-llm.md](specs/01-builder-llm.md) |
| Builder-ML | `crates/ml` | `opencode/muse-ember-1.1-free` (Meta Muse Ember 1.1 Free) | [02-builder-ml.md](specs/02-builder-ml.md) |
| Builder-Render | `crates/render` | `opencode/mimo-v2.6-flash-free` | [03-builder-render.md](specs/03-builder-render.md) |
| Builder-Server | `crates/server` | `opencode/muse-ember-1.1-free` (Meta Muse Ember 1.1 Free) | [04-builder-server.md](specs/04-builder-server.md) |
| Builder-UI | `crates/ui` | `opencode/muse-ember-1.1-free` (Meta Muse Ember 1.1 Free) | [05-builder-ui.md](specs/05-builder-ui.md) |
| Reviewer-Code | 전체 코드 리뷰(읽기 전용) | `opencode/tidepool-alpha-free` | [06-reviewer-code.md](specs/06-reviewer-code.md) |
| Reviewer-E2E | 실제 샘플 E2E/번역 품질/비주얼 검증 | `opencode/nemotron-3.5-super-vl-free` | [07-reviewer-e2e.md](specs/07-reviewer-e2e.md) |

- 코디네이터: Phase 0 셋업(Rust/trunk/모델/폰트/문서/`crates/core`/계약), 통합 수정, 커밋·GitHub 푸시, 최종 보고.
- 모든 빌더는 같은 워크스페이스를 공유하되 **자기 크레이트만 수정**한다(소유권은 `docs/architecture/CONTRACT.md` 0장).
- **개발 방식: TDD 필수** — [`../guides/TDD.md`](../guides/TDD.md). 각 빌더는 실패 테스트 먼저 → 구현 → 통과 확인, 완료 보고에 테스트 매트릭스 + Red→Green 증거를 포함한다. 리뷰어는 TDD 체크리스트로 검증한다.
- **코디네이터 TDD 지시·검수 프로토콜(필수)**: 모든 작업 지시(명세 작성 및 `orca orchestration send` 후속 지시·세션 재개·모델 교체 포함)에 표준 TDD 지침 블록을 첨부하고, Red→Green 증거가 없는 `worker_done` 은 수락하지 않는다. 복사용 블록·체크리스트는 [`TDD_DISPATCH.md`](TDD_DISPATCH.md), 운영 규칙은 [`../guides/TDD.md`](../guides/TDD.md) 8장, [`../../AGENTS.md`](../../AGENTS.md) 9장에 명시했다.
- 진행 중인 빌더들에게도 TDD 규칙을 `orca orchestration send` 로 전달했다(2026-12-17).

## 진행 로그

- 2026-12-17: Rust 1.100.1 + wasm32 타깃 + trunk 0.22.2 설치. ONNX 모델 3종/폰트 다운로드 및 SHA-256 확인.
- 2026-12-17: GitHub 원격 `https://github.com/kwanbum217/translate_jap.git` 연결, `main` 푸시 완료.
- 2026-12-17: `docs/` 구조화(planning/architecture/reference/guides/orchestration/reviews/qa), `crates/core` + 계약 문서 커밋.
- 2026-12-17: 1차 시작 — LLM/ML/Server 를 deepseek 무료 모델로 시작했으나, 사용자 지시로 **딥시크 무료 모델 사용 중단** → 해당 3개 워커를 `worker-stop` 후 `opencode/muse-ember-1.1-free` 로 재시작. Render(mimo)는 유지.
- 워커 dispatch 목록:
  - Builder-LLM (Muse Ember): `receipts/01-builder-llm-r2.json`
  - Builder-ML (Muse Ember): `receipts/02-builder-ml-r2.json`
  - Builder-Render (MiMo): `receipts/03-builder-render.json`
  - Builder-Server (Muse Ember): `receipts/04-builder-server-r2.json`
  - Builder-UI (Muse Ember): `receipts/05-builder-ui.json` (dispatch `ctx_f8068022e46d`)
  - 1차 deepseek 시작 영수증(`01/02/04-*-...` r1)은 stopped 처리되어 기록용으로만 보존.
- 2026-12-17: Apple Inspired 디자인 룰을 `docs/design/DESIGN_SYSTEM.md` 로 정리하고 UI 계약/명세(05)에 반영. Builder-UI 시작.
  - dispatch 상태(실행 중): LLM `ctx_3b6b4b97e943`, ML `ctx_d51c3e9ab7fc`, Render `ctx_20727e2b84db`, Server `ctx_4dffd97f877b`, UI `ctx_f8068022e46d`

- 2026-12-17: **개발 방식 TDD 전환** — `docs/guides/TDD.md`, `docs/qa/TEST_MATRIX.md` 추가, CONTRACT 0장(5~7항) 및 빌더 명세 01~05 에 TDD 필수 규칙 부록, 리뷰어 명세 06/07 작성. 실행 중인 빌더 5명에게 `orca orchestration send` 로 TDD 지시 전송 완료(messageId: llm msg_7c0e2f1990ee, ml msg_c368c838b3bc, render msg_3e66c0421c3d, server msg_90efd090b64a, ui msg_64d749e7bd6e).
- 2026-12-17: Ollama qwen4 설정 실호출 검증 완료(정상 응답). `OLLAMA_HOST=0.0.0.0` 환경변수 대응하도록 core `normalize_ollama_url` 보강 + 테스트 1개 추가, bench 스크립트 동일 처리.
- 2026-12-17: **Builder-Render 1차 완료 보고 수신** (MiMo, `ctx_20727e2b84db`): `crates/render` 구현 + 테스트 2 unit + 11 integration(임시 워크스페이스) + `examples/render_sample.rs` (`data/debug/render-sample.png`, non-white 21520 px). 단, 실제 워크스페이스 머지 후 `tests/render_tests.rs` 에 동일 테스트 5개 중복(E0428) 확인 → 후속 수정 지시(`ctx_06fe9ab9f1f5`, follow_up).
- 2026-12-17: **Builder-Render 후속 수정 완료·검증** (`ctx_06fe9ab9f1f5`): 중복 테스트 제거, unused tracing 제거. 실제 워크스페이스 `cargo test -p translate-jap-render` 2 unit + 11 integration 통과, `examples/render_sample` 재실행(800×1200, non-white 21520, 56287 bytes). 코디네이터가 `docs/qa/render-sample.png` 로 육안 확인 — 한글 렌더/줄바꿈/작은 bbox 자동축소 정상. `crates/render` 커밋 대상 확정.
- 2026-12-17: **Builder-LLM 완료 보고 수신** (Muse Ember, `ctx_3b6b4b97e943`): `crates/llm` 구현(`client.rs`, `prompt.rs`, `validate.rs`), `cargo test -p translate-jap-llm` 32 passed/0 failed/1 ignored, 라이브 `--ignored` 통과(3개 대사: 안녕!/도망쳐!/두근두근, attempts=1, 81.5s). 코디네이터 검증: 테스트 32 passed 확인, 경고 4건(unused import/struct/fn) 발견 → 후속 정리 지시(`ctx_179300480e1e`).
- 2026-12-17: **Builder-UI 완료 보고 수신** (Muse Ember, `ctx_f8068022e46d`): `crates/ui` Leptos CSR 전체 뷰(서재/뷰어·편집/진행 패널 SSE/용어집), Apple 디자인 토큰 `style.css`, `trunk build --release` 성공(`target/site` index 1090B, css 19371B, js 41944B, wasm 3072707B), 호스트 `cargo test` 30 passed. 정적 디자인 점검(그라디언트 없음, weight 500 없음, box-shadow 2곳 모두 이미지 클래스) 통과. 서버 연동 E2E는 서버 완료 후 Reviewer-E2E 가 확인.
- 2026-12-17: `AGENTS.md` 작성(에이전트 공통 지침: 필독 문서, 소유권, TDD, 빌드/테스트, 도메인 규칙, Ollama, 디자인, Orca, git, 완료 체크리스트).
- 2026-12-17: **Builder-Server 완료 보고 수신** (Muse Ember, `ctx_4dffd97f877b`): `crates/server` 전체 구현(store/ingest/pipeline/jobs/api/main, deferred engine `load_deferred` 사용), 보고 기준 `cargo test -p translate-jap-server` 46 passed(38 lib + 2 bin + 6 API integration), CLI `models` ready / `health` ok(Ollama 0.40.23) / serve 스모크 / 빈 페이지 translate 스모크 성공. 코디네이터 검증: 현재 Builder-LLM 후속 정리(`ctx_179300480e1e`)가 `crates/llm` 편집 중이라 일시적으로 llm 컴파일 에러(`crate::types` unresolved) → LLM 후속 완료 후 서버/워크스페이스 재검증 예정. Builder-ML(`ctx_d51c3e9ab7fc`)은 아직 진행 중.
- 2026-12-17 (세션 재개): 토큰/세션 중단 시점 이후 워크스페이스 재검증 — `cargo test --workspace` 전체 통과(LLM 39+11, ML 31, Render 14, Server 41+2+6, UI 30 등), `cargo test -p translate-jap-ml` 31 passed, `cargo test -p translate-jap-server` 49+6 passed. 이전 세션의 리뷰 수정/후속 지시(08~27) 및 완료 보고(LLM `ctx_bc1670cfc76a`, Render, ML `ctx_d51c3e9ab7fc`, Server `ctx_d4ca38f279ab`, UI `ctx_f8068022e46d`)가 워크스페이스에 반영되어 있음을 확인.
- 2026-12-18: **중단 작업 재개 — pi CLI 무료 모델 워커 4명 병렬 시작** (사용자 지시: 딥시크 무료 모델 워커 금지, 작업 난이도에 맞는 모델 선택):
  - 1차 시도(opencode provider 4명: `opencode/muse-ember-1.1-free`, `opencode/flint-v1.1-free`, `opencode/nemotron-3.5-super-vl-free`, `opencode/tidepool-alpha-free`)는 모두 OpenCode 무료 사용량 한도 429(`FreeUsageLimitError`)로 즉시 중단됨 → `worker-stop`으로 정리(dispatch `ctx_813cc8b4306c`, `ctx_d0e2f5b7662e`, `ctx_4ed8fd1625d9`, `ctx_29a875acc796`; receipt `*-{28,29,30,31}*.json`은 기록용).
  - 2차(재시도) — 가용성 확인된 OpenRouter/OpenCode-Go 무료 모델로 4명 재시작:
    - Builder-UI 후속 `28-builder-ui-polish.md` — `openrouter/recursive/flint-v1.1:free` (pi), dispatch `ctx_ba8d027a2625`, receipt `receipts/28-builder-ui-polish-r2.json` (P3 44px 터치 타깃, progressbar ARIA, API 계약 테스트)
    - Builder-Server 후속 `29-builder-server-test-hardening.md` — 1차 `opencode-go/iceman-contributor-free` (dispatch `ctx_0b4c3e6600c9`)는 사용자 지시("오픈코드 프로바이더 대신 OpenRouter/Coarena 선호")로 `worker-stop` 후, `openrouter/~recursive/flint-latest:free` (pi), dispatch `ctx_f8c9a8339609`, receipt `receipts/29-builder-server-test-hardening-r3.json` 로 재시작 (Coarena는 현재 503 maintenance_mode라 OpenRouter 사용; SSE CompressionLayer 확인, 서버 리뷰 테스트 갭 보강)
    - Reviewer-E2E-Backend `30-reviewer-e2e-pipeline.md` — `openrouter/nvidia/nemotron-3.5-super-vl:free` (pi, VL), dispatch `ctx_b26b9bd80c9f`, receipt `receipts/30-reviewer-e2e-pipeline-r2.json` (ML probe/CLI/샘플 번역/API 실제 검증, 문서만 작성)
    - Reviewer-ML `31-reviewer-ml.md` — `openrouter/nvidia/nemotron-3-ultra-550b-a55b:free` (pi), dispatch `ctx_f559c3330091`, receipt `receipts/31-reviewer-ml-r2.json` (ML 크레이트 계약/TDD 정적 리뷰)
  - 결과 수신 후 코디네이터가 검증→문서(TEST_MATRIX/README/handoff)→커밋·푸시 예정.
- 2026-12-18 (사용자 지시: 코디네이터도 TDD를 기억하고 항상 TDD 방식으로 지시하도록 명세화):
  - [`TDD_DISPATCH.md`](TDD_DISPATCH.md) 신규 작성 — 코디네이터 불변 규칙, 빌더용/리뷰어용 표준 TDD 블록(복사용), `orca orchestration send` 예시, `worker_done` 검수 체크리스트, 기록 위치.
  - [`../guides/TDD.md`](../guides/TDD.md) 8장 "코디네이터 TDD 운영 규칙(필수)" 추가, [`AGENTS.md`](../../AGENTS.md) 9장에 TDD 지시·검수 필수 조항 추가, [`../README.md`](../README.md) 문서 인덱스 등록.
  - 진행 중인 Builder-UI(`ctx_ba8d027a2625`)·Builder-Server(`ctx_f8c9a8339609`)에게 TDD 필수 지침(테스트 먼저, 실제 Red 출력 캡처, 테스트 매트릭스 + Red→Green 증거 보고)을 `orca orchestration send` 로 전달 완료(msg_195ff6fd53e9, msg_6bff7af34913).
- 2026-12-18 (E2E 백엔드 QA 보고 수신 + 후속 Builder-ML 시작):
  - `Reviewer-E2E-Backend`(`ctx_b26b9bd80c9f`, nemotron-3.5-super-vl:free)가 `docs/reviews/e2e-pipeline-qa.md` 작성. 워크스페이스 테스트 전체 통과(실패 0), CLI `models`/`health` OK, ML probe/렌더 샘플/서버 API 스모크(health·books·glossary·translate·export, SSE `page.translated`, `それは`→`그것은`) 성공. 워크스페이스 미커밋 변경 때문에 harness pre-check 로 outcome failed 보고(작업 산출물은 정상).
  - **치명 발견**: CLI `translate` 1~3페이지 실행 시 텍스트 페이지 1·3이 detector 단계 CoreML EP 오류(error code -1)로 실패, 텍스트 없는 2페이지는 성공. 서버 작업도 페이지 0 성공 후 idx 1에서 정지·메모리 급증(771MB+) 후 취소. 추정 원인: ort-sys macOS prebuilt 에 포함된 CoreML EP 가 세 모델 동시 적재 시 실패(probe는 detector 단독 실행이라 성공). 중간 이슈: 페이지 1 중복 검출(narration/speech 거의 동일 좌표).
  - **Builder-ML 후속 시작**: `docs/orchestration/specs/32-builder-ml-coreml-fix.md` (TDD 필수 블록 포함), `openrouter/recursive/flint-v1.1:free`, dispatch `ctx_3672911712b3`, receipt `receipts/32-builder-ml-coreml-fix.json`. mission: 세션 실행 제공자 CPU 명시 등으로 CoreML 오류 해결, 실제 모델 Red 재현→수정→CLI 단일 페이지 Green 검증.
  - 모델 가용성 조사(사용자 제안 muse-ember-1.1-free): `opencode/muse-ember-1.1-free`는 429 `FreeUsageLimitError`, `opencode-go/muse-ember-1.1-free`는 410 `ModelDeprecated`(→ `muse-ember-1.1` 안내), OpenRouter에는 `:free` 변형 없음 → 현재는 OpenRouter free 모델로 폴백.
- 2026-12-18: **Builder-UI 후속 완료·코디네이터 검증** (`ctx_ba8d027a2625`, flint-v1.1:free): `crates/ui`에 44px 최소 터치 히트 영역(`region_hit_box`, `.region-hit`), 서재/진행 패널 progressbar ARIA(`role`, `aria-valuemin/max/now/label`), API endpoint descriptor 기반 계약 테스트 추가. 보고: Red는 `/tmp/red_ui`에서 신규 API 부재로 컴파일 실패(E0425), Green은 UI `cargo test` 60 passed/0 failed, `trunk build --release` success. 코디네이터 독립 검증: `cd crates/ui && cargo test` 60 passed, `trunk build --release` success, 디자인 금지 규칙(그라디언트/weight 500 없음, box-shadow는 이미지 클래스 2곳만) 확인. worker-mode preflight 이슈로 status 보고 후 코디네이터가 `worker-stop` + `task-update --status completed` 처리.
- 2026-12-18 (사용자 후속 지시 반영):
  - **opencode-go 허용**: `opencode-go` 는 `opencode` 와 별도 토큰/한도를 사용함을 사용자가 확인. `pi auth check --provider opencode-go` ready, `opencode-go/iceman-contributor-free` 응답 확인 → 후속/교체 워커에 사용 가능(딥시크 무료 모델 제외 규칙 유지, Coarena는 여전히 503 maintenance_mode).
  - **어제(12-17) opencode 워크트리 잔류 세션 점검·회수**: 완료된 LLM/Server 리뷰 수정 세션 2개가 재부팅 후 opencode TUI 터미널로 살아 있던 것을 확인(대상: `worker-task_1ee78fa4ab91` / `term_f2c43741-db5d-425e-b9d0-dab3d18940c4`, `worker-task_aa939a065377` / `term_21e919df-a2c0-4415-bbcd-0efca6343f81`). 두 세션 모두 최종 보고까지 완료된 상태이고 산출물(LLM/Server 리뷰 수정)은 이미 워크스페이스에 반영·검증되어 미회수 작업은 없음을 확인. `orca terminal close --terminal <handle> --tab` 으로 두 터미널을 정리하고 opencode 프로세스 2개(PID 1945, 2224)가 종료됨을 확인(현재 남은 opencode 프로세스는 코디네이터 세션 1개뿐).
- 2026-12-18: **Builder-Server 후속 완료·코디네이터 검증** (`ctx_f8c9a8339609`, `~recursive/flint-latest:free`): `crates/server/tests/api_integration.rs`에 SSE 비압축(CompressionLayer predicate), 2MiB+ multipart PNG, rerender/retranslate HTTP 경계, export CBZ/Markdown/HTML/다운로드, page image kind, live job cancel SSE 등 6개 통합 테스트 + `jobs.rs` 단위 테스트 1개 추가. 보고는 terminal tail에만 남고 상태 메시지가 전달되지 않아 코디네이터가 `worker-read`로 확인. 코디네이터 독립 검증: `cargo test -p translate-jap-server` 59 passed / 0 failed, `cargo test --workspace` 175 passed / 1 ignored(core 7, llm 39+11, ml 43, render 2+14, server 45+2+12). `worker-stop` + `task-update --status completed`.
  - 참고: 같은 시점에 `cargo test -p translate-jap-ml`도 43 passed(신규 `execution.rs` EP 선택 테스트 포함) — 서버 보고의 "ml 유닛 테스트 컴파일 오류"는 ML 워커 편집 중 일시 상태였음.
- 2026-12-18: **개발환경 최적화 정책 도입(사용자 지시 검토·반영)**:
  - [`METRICS.md`](METRICS.md): 단계별 대기 시간(t0~t5) + 품질 지표(first-pass/rework/escaped defect/테스트 증감) 쌍 기록, 2026-12-18 기준선 및 병목 판정(모델이 아니라 보고/검증 게이트: dirty tree preflight가 완료 워커 60% 차단, Server 보고 메시지 누락 ≈40m 지연).
  - [`APPROVAL_TIERS.md`](APPROVAL_TIERS.md): 탐색/일상/핵심 등급별 필수 산출물·승인(핵심은 사람 승인 + 코드/E2E 리뷰).
  - [`REVIEW_SHADOW.md`](REVIEW_SHADOW.md): 새 리뷰 규칙 섀도 모드 절차 + 실제 버그 eval 세트(E1~E7), 섀도 대상 S1~S3.
  - [`scripts/orca_metrics.py`](../../scripts/orca_metrics.py): Orca inbox JSON 타임라인/응답 지연/붙여넣기용 지표 행 출력(stdlib only).
  - `AGENTS.md` 9장에 등급·지표·섀도·공용 정책 규칙 추가, `specs/00-spec-template.md`에 `Change tier` + 지표 기록 항목 추가, `docs/README.md` 인덱스 등록.
  - 검토 결론: 지표·등급·공용 정책 파일은 이 규모에서 비용 대비 효과가 큼(단, 지표 기록은 1행으로 제한). 섀도 모드는 eval 세트가 실제 결함 사례로 채워져 있을 때만 이득 — 현재 E1~E7로 시작 가능하나 전면 자동 승인은 아직 이르다. 반복 지시는 이미 AGENTS/TDD_DISPATCH/템플릿/worker-mode 훅으로 이동됨.
- 2026-12-18: **48 Reviewer-E2E-Opt2 완료(최종 콜드 36p 검증)**: `ctx_86eb345cc3ee` (`opencode-go/subq-savant-1.4-free`, HEAD 269a726 / 코드 b9b42eb). 총 벽시계 **290.6s (기준선 23.7분 대비 4.9×)**, inpaint **41.3s (30× 감소)**, translate **379.1s (최대 병목, 직전 233.9s→1.62×)**, 성공/실패 **31/5** (직전 29/7; 실패 4·6·14·19·24, InvalidJson 0), 출력 **36/36**·CBZ 39·문서 36·실패 페이지 픽셀 동일 폴백·exit 2. 품질 **P0 2건 해소**: p1 변경 픽셀 0(제목 보존·오버레이 제거), p33 변경 1,885px(원본 마스크의 0.15%, 작가 글 보존), p3 6→14영역 병합 잡음 소멸(일부 말풍선 넘침 잔여). 테스트 **287 passed/0 failed/2 ignored**, 릴리즈 빌드 11.33s, 피크 footprint 3.58GB(직전 5.28GB). 조건부 판정: 품질 개선 채택, translate 지연 후속 과제. 산출물 `docs/reviews/optimization-e2e-review2.md`, `docs/qa/optimization-e2e-data2.md`, `docs/qa/opt-e2e2-*.png`.
- 2026-12-18: **46 Builder-LLM-R4 완료·검증**: `ctx_571bffcbc02c` (`opencode-go/subq-savant-1.4-free`). `num_predict` floor 4096(max(cfg,4096), num_ctx 상한), 재시도 총 3회(temp 0.2→0.1→0.3), 교정 메시지에 `문제 문자: 也, 好, 美`/`マ, マ` + 이전 응답 재사용 금지 지시. 코디네이터 검증 `cargo test -p translate-jap-llm`: lib 66 + mock 15 = **81 passed/0 failed/1 ignored**. 라이브 `examples/retry_live_check.rs`(기존 실패 5p): p15·18·20·23 1회 성공, p26 2회 성공, p19·p25 최종 실패(가나/긴 응답 반복). CONTRACT/AGENTS/MODELS 계약 문서 갱신(num_predict 4096, 재시도 2회).
- 2026-12-18: **47 Builder-ColumnSplit 완료·검증**: `ctx_13c8dc2c18eb` (`opencode-go/subq-savant-1.4-free`). `split_tall_regions`(height>width*2·height>=200 tall strip, 마스크 y-row 공백 >= max(24, width*0.12) 분할, 16px 미만 조각/무마스크 tall 드롭, 만화 읽기 순서) + pipeline 공통 경로(split→zero-mask filter→upsert/OCR). Red 7+1 실패 → Green. 코디네이터 검증: ml **99 passed/0 failed**, server **67 lib+5 bin+12 api=84 passed/1 ignored**. 실제 p3 마스크 재현: 157×2328→6밴드, 180×1475→4밴드. `CONTRACT.md` 후처리/검출 단계 갱신.
- 2026-12-18: **45 Builder-Quality-Mask 완료·검증**: `ctx_cdcb9f6addcb` (`opencode-go/subq-savant-1.4-free`). `pipeline.rs`: `mask_pixels_in_bbox`/`filter_regions_by_mask`(마스크 0 bbox 오검출 제거), `translatable_boxes`+`scope_mask_to_regions`(번역 대상 jp Some bbox +6px만 보존), 스코프 마스크 해시로 clean 캐시 키 분리, 빈 스코프 → 원본 유지·캐시 미저장. Red: 컴파일 실패 18error → assertion 4건 실패 → Green. 코디네이터 검증: server **66 lib + 5 bin + 12 api = 83 passed/1 ignored**, ml 88 passed. 테스트 중 공유 target 정리와 겹친 일시적 build race 1회 발생(재실행 통과) — 이후 공유 target 추가 삭제 중단.
- 2026-12-18: **47 Builder-ColumnSplit 디스패치**: `ctx_13c8dc2c18eb` (`opencode-go/subq-savant-1.4-free`, spec 47) — tall strip 마스크 y-공백 분할 + pipeline 연결.
- 2026-12-18: **사용자 승인(`승인한다`) → 웨이브 1 코드 커밋·푸시 `d57ae4b`**: `crates/llm`·`crates/ml`·`crates/server` 11파일(+2574/-329), `Human-Approved: user 2026-12-18` 트레일러. (웨이브 3 변경은 검증 후 별도 커밋)
- 2026-12-18: **44 Reviewer-E2E-Opt 완료(콜드 36p 실측)**: `ctx_caac37cc8e92` (`opencode-go/subq-savant-1.4-free`). 총 벽시계 **250.5s (기준선 23.7분 대비 5.7배)**, inpaint 합계 **39.6s (30.7배 감소, 페이지당 1.3~2.1s)**, 남은 병목은 translate 합계 233.9s(82%). 출력 완결성: pages 36/36, CBZ 39 엔트리(36 webp+doc 3), 문서 36섹션, 실패 페이지 원본과 픽셀 동일 폴백, exit code 2. 테스트: `cargo test --workspace` 249 passed/0 failed/2 ignored. 품질: 이전 10실패 중 5 해결(6,9,14,17,30)·5 잔존(18,19,20,23,26)+신규 2(15,25), p1 중복 2→1 해결, **P0 마스크-영역 불일치**(p1 제목·p33 작가글 삭제, p33 마스크 1.25Mpx vs bbox 3.8kpx, p1 bbox 마스크 커버리지 0%), p3 세로 열 병합 미해결(원인: detector blk가 세로로 적층된 말풍선 여러 개를 한 tall strip으로 병합→224 스쿼시). 산출물 `docs/reviews/optimization-e2e-review.md`, `docs/qa/optimization-e2e-data.md`, `docs/qa/opt-e2e-*.png`.
- 2026-12-18: **웨이브 3 디스패치(품질·잔여 실패 수정)**: 45 Builder-Quality-Mask(`ctx_cdcb9f6addcb`, spec 45): 영역 bbox 내 마스크 0인 오검출 제거 + 인페인트 마스크를 번역 대상 영역(+6px)으로 스코프, 스코프 해시로 clean 캐시 키; 46 Builder-LLM-R4(`ctx_571bffcbc02c`, spec 46): `num_predict` 4096 상향(절단 InvalidJson 수정) + 재시도 2회(temp 0.1→0.3) + 교정 메시지 문제 문자 목록. 둘 다 `opencode-go/subq-savant-1.4-free`, TDD 필수. 45 완료 후 47에서 `crates/ml` 마스크 y-투영 기반 tall strip 분할 + pipeline 연결 예정.
- 2026-12-18: **43r3 Builder-Quality-Detector 완료**: `ctx_39571a108414` (`opencode-go/subq-savant-1.4-free`). `crates/ml/src/postprocess.rs`: `should_merge` side-by-side 가로 병합을 가로형 박스(width≥height·0.8)로 제한(tall 세로 열 분리), tall stacked x 겹침 임계 0.6, `group_and_order` merge 전 cross-class IoU≥0.8 중복 제거(confidence→class rank→y1→x1 결정적 tie-break). Red 3건 실패(세로 열 병합 1 vs 4, cross-class 중복 2 vs 1, tie-break 2 vs 1) → Green. 코디네이터 검증: `cargo test -p translate-jap-ml` **88 passed/0 failed**, `cargo test -p translate-jap-server` 69 passed/1 ignored. 실제 p1/p3 개요은 44 E2E 검증에서 확인.
- 2026-12-18: **44 Reviewer-E2E-Opt 디스패치**: `ctx_caac37cc8e92` (`opencode-go/subq-savant-1.4-free`, spec 44) — 콜드 fresh data dir로 36p 실측 E2E(벽시계·단계별·출력 36/36 완결성·p1/p3/기존 10실패 페이지·육안 품질·`cargo test --workspace`).
- 2026-12-18: **42 Builder-Opt-Lama-R3 완료**: `ctx_667605c4de3c` (`opencode-go/iceman-contributor-free`). `crates/ml/src/lama.rs`에 **coarse(전면 512 다운스케일 1회 추론)** 경로를 TDD로 추가하고 기본 채택(`TRANSLATE_JAP_LAMA_MODE=windowed`로 기존 클러스터 경로 폴백), LaMa 전용 `TRANSLATE_JAP_LAMA_EP` 오버라이드 추가, `examples/lama_bench.rs`를 실제 page SHA→mask 캐시 매핑으로 개선. 실측: windowed 16.6~60.3s/페이지(15~54창) vs **coarse 1.12~1.18s/페이지(1창)** = 14.8~51.8배(기준선 40~84s 대비 ~36~75배). CoreML은 CPU보다 느리고 경고 다수로 미채택. 코디네이터 검증: `cargo test -p translate-jap-ml` **81 passed/0 failed**; 비마스크 픽셀 변경 0. 시각 확인 결과 coarse는 마스크 내부 텍스처가 블러/smear로 다소 부드러워지므로 품질 한계를 CONTRACT/MODELS에 기록하고 windowed 폴백을 유지. `CONTRACT.md`·`MODELS.md`·`AGENTS.md` 환경변수 문서 갱신.
- 2026-12-18: **43 Builder-Quality-Detector 디스패치**: 1차 `ctx_5b9fac4f573c`는 pi worker-mode 훅이 프롬프트 내 `리뷰어` 단어(spec 43 문구)로 빌더를 리뷰어로 오분류해 편집 차단됨(베이스라인 81 passed만 확인, 소스 무변경). spec 43에서 `리뷰어` 문구를 제거하고 terminal 회수 후 2차 `ctx_aed23ff07ff5` 재디스패치. (교훈: 빌더 명세/프롬프트 본문에 `reviewer`/`리뷰어` 문자열을 넣지 말 것 — repo-mode 훅이 프롬프트 전체를 검사한다.)
  - 2차 `ctx_aed23ff07ff5`(iceman-contributor-free)는 17분간 "I'll call. I'll do it." 반복 루프(컨텍스트 0K, 편집 0건)로 정체 → `worker-stop` 회수. 3차 `ctx_39571a108414`(`opencode-go/subq-savant-1.4-free`)로 디스패치 — 정상적으로 문서 읽기/작업 시작 확인.
- 2026-12-18: **웨이브 1 결과 수신·검증**:
  - 39r3 Pipeline(`ctx_744f6e960bc1`, Claude Haiku 5.5 medium): 번역·클린배경 중첩(`overlap_stages`), 실패 페이지 원본 WebP 폴백(CBZ·문서·pages 포함), PNG 인코딩/캐시 atomic write offload 구현. 코디네이터 독립 검증 `cargo test -p translate-jap-server`: lib 52 passed/1 ignored, bin 5 passed, api_integration 12 passed, 실패 0. TDD 보고 보완 follow-up은 Claude 주간 한도 99% + 승인 다이얼로그로 미제출 → terminal 회수.
  - 37r2 LaMa(`ctx_d8a4491768cd`, Claude Haiku 5.5 medium): `plan_inpaint_windows`(8-연결 마스크 컴포넌트, 48px 컨텍스트, 512 창 공유 그리디 패킹, 큰 클러스터만 타일링) 구현, `cargo test -p translate-jap-ml` 64 passed/0 failed. 실모델 벤치 15/18·11/13·19/35창, 17.2s·12.4s·22.1s → **목표(≤2s) 미달**(캐시 마스크가 페이지 전역에 커버리지 중앙값 7.8%·최대 22%).
  - 40 EngineSpike-R2(`ctx_cda83fb1aa20`, Claude Haiku 5.5 medium): **No-Go 판정** — 기준선 A 품질 4.17 vs 4B 2.60(위반 35/67), Qwen3 8B(think off 교정 재실행 67/67) 3.40(위반 13/67)·2.6× 빠름이지만 품질·위반 미달, 하이브리드 4영역 실측 악화·추정 2.3× 느림 → 현행 Qwen4-35B LLM 단독 유지 권고. 산출물 `docs/reviews/translation-engine-spike.md`, `docs/qa/translation-engine-spike-data.md`, `docs/qa/engine-spike-result-qwen3-8b-rerun.json`. (기준선 문서 p8 원본 `007.webp` 표기 오류 2건도 코디네이터가 정정)
  - Claude CLI 주간 한도 99% 사용(리셋 20:00 KST)·OpenRouter 무료 일일 한도(리셋 09:00 KST) 소진 → 후속 워커는 `opencode-go/iceman-contributor-free`(pi)로 전환. 재개된 Claude follow-up 2건은 승인 다이얼로그로 시작 실패 → `worker-stop` 회수.
- 2026-12-18: **42 Builder-Opt-Lama-R3 디스패치**: `ctx_667605c4de3c` (`opencode-go/iceman-contributor-free`, spec 42). 실제 detector 마스크 기준 전면 coarse 512 단일 추론/CoreML(LaMa 한정)/스레드 튜닝을 실측·채택해 ≤2초(목표 ≤1초) 달성 및 품질 비교.
- 2026-12-18: **41 follow-up TDD 보고 수신·수락**: worker 41(`ctx_f9cc5913bff8`)이 spec 38/41 결과에 대해 테스트 매트릭스·실행 명령·Red 증거(컴파일 에러 + 신규 9개 로직 실패: 교정 메시지 6, 추출 경계 3 + mock 1)·최종 결과(58 passed/0 failed/1 ignored, mock 11 passed)를 보고. 정직성 고지: 38이 남긴 추출 구현 위에 41이 경계 Red 테스트를 추가·검증했으며 펜스/가나 가드는 처음부터 통과했던 회귀 방지임. 후속 dispatch(`ctx_2b7be44533ad`) 회수 완료. `cargo test -p translate-jap-llm` 코디네이터 재실행 통과. 핵심 경로(`crates/llm`)이므로 **사람 승인(`Human-Approved:`) 전 미커밋 유지**.
- 2026-12-18: **OpenRouter 무료 한도(429)로 37·39r2도 중단/전환**: 39r2(`ctx_d827a19f0837`)는 429로 worker_done 없이 턴 종료(소스 수정 전) → `worker-stop` 회수 후 `39r3`(`ctx_744f6e960bc1`, Claude Haiku 5.5 medium, spec 39 재사용). 37(`ctx_7cb955e56a8d`)은 동일 계정 429 확정 전에 선제 중지·회수 후 `37r2`(`ctx_d8a4491768cd`, Claude Haiku 5.5 medium, spec 37 재사용). 40(EngineSpike-R2)·41 follow-up과 함께 Claude CLI Haiku medium으로 배정(영수증 `37-builder-opt-lama-r2.json`, `39-builder-opt-pipeline-r3.json`).
- 2026-12-18: **Builder-Opt-LLM 38 중단 복구**: worker 38(`ctx_f73e30f5a106`)이 OpenRouter 무료 일일 한도(1000 req/day, 429; 리셋 2026-12-19 09:00 KST)로 턴 종료(worker_done 미제출). `crates/llm/src/{validate.rs,lib.rs}`가 컴파일 불가(테스트 세미콜론/여분 중괄호)인 중간 상태 → `worker-stop`으로 회수 후 `41 Builder-Opt-LLM-R2`(`ctx_f9cc5913bff8`)를 **Claude CLI Haiku 5.5 medium**으로 재디스패치해 잔여(컴파일 복구, `find_translations_object` translations 우선, `build_correction_message` 구체화) 완료 지시. 37(LaMa)·39r2(Pipeline)은 아직 OpenRouter flint로 진행 중(429 시 동일하게 Claude로 교체 예정).
- 2026-12-18: **중단/행 워커 점검 및 복구**: ① Reviewer-EngineSpike 36(`ctx_c10514658d92`)이 `qwen3:8b` 배치 중 Ollama runner 행(무응답 12분+, 컨텍스트 96K)으로 정지 → `worker-stop`으로 회수, Ollama runner 정리·서비스 정상화(테스트 생성 0.96s). ② 이전 Builder-ML 후속 세션의 중단된 잔여 터미널 `term_a54e9b6f`(Operation aborted, `task_4dd224d7e3cb`) → `terminal close`로 회수. ③ 36 후속으로 `40 Reviewer-EngineSpike-R2`(`ctx_cda83fb1aa20`)를 **Claude CLI Haiku 5.5 medium**으로 디스패치(기존 4B/Qwen3 부분/기준선 데이터로 리포트 완성, 탐색 등급). 활성 워커: 37(LaMa), 38(LLM), 39r2(Pipeline), 40(EngineSpike-R2).
- 2026-12-18: **병목 제거 최적화 웨이브 1 디스패치** (사용자 지시: 품질·속도 병목 제거, 100배 고속화): 37 Builder-Opt-Lama (`ctx_7cb955e56a8d`, flint-v1.1:free, LaMa 마스크 클러스터 타깃 추론), 38 Builder-Opt-LLM (`ctx_f73e30f5a106`, nemotron-3-ultra-550b:free, JSON 복구·가나 오탐 제거·교정 메시지), 39 Builder-Opt-Pipeline (`ctx_d827a19f0837`, flint-v1.1:free, 번역·클린배경 중첩 + 실패 페이지 원본 폴백 + PNG 인코딩 offload). 기존 Reviewer-EngineSpike 36(`ctx_c10514658d92`) 진행 중.
  - 39 1차(`ctx_f0efde69fd4d`, `opencode/mimo-v2.6-flash-free`)는 OpenCode 무료 한도 429로 즉시 종료 → `worker-stop`으로 터미널/디스패치 회수(`closed_agent_terminal`, PTY kill).
- 2026-12-18: **워커 모델 배정 우선순위 변경(사용자 지시)**: Claude CLI `claude-haiku-5-5` `--effort medium` → `--effort low` 순으로 잔여 Claude 주간 토큰(1%) 우선 소진, 소진 후 OpenRouter 무료 모델로 교체. `AGENTS.md` 9장·README 상단에 공용 정책으로 기록. 실행 중 워커 36~39는 기존 모델 유지, 신규·재시도·후속 워커부터 적용.
- 2026-12-18: **최적화 항목 전부 적용 완료(사용자 지시)**:
  - 명세 `28/29/30/31/32`에 `Change tier` 기입(28·29 일상, 30·31 탐색, 32 핵심=사람 승인 필요).
  - `docs/orchestration/shadow-log.md` 신규: S1(리뷰 리포트 스냅샷 일치)을 기존 리뷰 5건에 소급 평가(5/5 미명시, 실제 stale 1건=ml-review TP → 차단 대신 섀도 유지), S2(ML 다중 세션 E2E) TP 1건 관찰 중, S3 관찰 대기. 승격/롤백 로그 포함.
  - `scripts/hooks/orca-worker-mode.ts` + `scripts/hooks/README.md`: 로컬 worker-mode 훅 패치를 저장소에 추적·동기화(`cp scripts/hooks/orca-worker-mode.ts ~/.pi/agent/extensions/`). `.orca/capsules` 없는 저장소에서 dirty-tree preflight가 완료 보고를 막지 않도록 하는 정책이 저장소에 보존됨.
  - `TDD_DISPATCH.md` 상단에 등급/지표/섀도 문서 연결, `docs/README.md` 인덱스에 `shadow-log.md`/정책 훅 등록, `METRICS.md` 4.3에 적용 현황 기록.
- 2026-12-18 (자동 강제 장치 + 원격 반영):
  - `git push origin main`으로 로컬 커밋 반영(`3b489fe..cb118d7`): 정책 문서(`60d1543`, `5735c9c`, `4225e4b`), 자동 강제(`5051989`), LLM/Render/Server/UI 완료분(`a02443c`, `38e7bef`, `511026d`, `cb118d7`).
  - `.githooks/pre-commit`·`commit-msg`, `scripts/policy/check_policy.py`·`worker_start.py`·`install_hooks.sh`, pi worker-mode 저장소 모드(`scripts/hooks/orca-worker-mode.ts`) 추가·설치: 명세 정책 위반/테스트 없는 Rust 변경/사람 승인 없는 핵심 경로 커밋 차단, 워커 git 상태 변경·리뷰어 범위 밖 쓰기·증거 없는 완료 보고 차단, 보고 누락 시 넛지.
- 2026-12-18: **Builder-ML CoreML 수정 완료·검수** (`ctx_3672911712b3`, flint-v1.1:free, 핵심 등급):
  - 1차 `worker_done`(13:54)은 테스트 매트릭스/Red 증거 누락 → `TDD_DISPATCH` 표준 블록 재첨부로 보완 요청, 보완 보고(13:58) 수락.
  - 변경: `crates/ml/Cargo.toml`(ort `coreml` feature), `src/execution.rs`(신규: `TRANSLATE_JAP_ML_EP=cpu|coreml`, 기본 CPU, `PreferCPU` auto device policy), `src/lib.rs`(`build_session`에 EP 정책 적용), `examples/coreml_repro.rs`(신규).
  - Red: release `coreml_repro`에서 세 모델 적재 후 OCR recognize가 CoreML EP 오류(`Unable to compute the prediction ... error code: -1`)로 실패. Green: 같은 예제 `detect ok: 2 regions`, `ocr first region: "それは"`, CLI 1페이지 `1 done, 0 failed, EXIT=0`, CoreML 로그 0건.
  - 코디네이터 독립 검증: `cargo test -p translate-jap-ml` 44 passed / 0 failed / 0 ignored, `./target/release/examples/coreml_repro` Green 확인. `docs/orchestration/METRICS.md` 행 기록 완료(first-pass N, rework 1).
  - 후속: `docs/orchestration/specs/33-reviewer-ml-coreml-fix.md`를 `worker_start.py` 래퍼(정책 검증 통과)로 시작 — Reviewer-CodeML `ctx_29f662abdc80`(nemotron-3.5-super-vl:free), 코드/TDD 리뷰 + 깨끗한 CLI 1~3페이지 E2E. 완료 후 사용자 승인(`Human-Approved:`) 전까지 `crates/ml` 커밋 보류.
- 2026-12-18: **Reviewer-CodeML 리뷰·E2E 완료** (`ctx_29f662abdc80`, nemotron-3.5-super-vl:free, `docs/reviews/ml-coreml-fix-review.md`, `docs/qa/ml-coreml-fix-e2e.md`, 스냅샷 HEAD `eb438b4`):
  - 판정: **승인 가능(주의)** — P0/P1 0건, P2 2건(`ocr.rs` 비테스트 `expect()` 2곳, `lib.rs` 테스트 env 복원 누락), P3 1건(`ocr.rs` assertion 없는 테스트).
  - E2E: CLI 페이지 1~3 `3 done / 0 failed`, CoreML 오류 0건, 페이지 3 실제 LLM 13.1s·inpaint 38.2s 성공; `--force` 페이지 1 실제 LLM 734ms `cache_hit=false` EXIT=0; 서버 8799 `/api/health` ok; 산출물 모두 존재. (`TRANSLATE_JAP_ML_EP=coreml` opt-in은 여전히 CoreML EP 오류 재현 — 기본 CPU 고정으로 회피.)
  - 코디네이터 독립 검증: `cargo test --workspace` 176 passed / 0 failed / 1 ignored.
  - 사용자 승인 선택: **P2/P3 먼저 수정 후 커밋**. `docs/orchestration/specs/34-builder-ml-review-cleanup.md`를 `worker_start.py`로 시작 — Builder-ML 후속 `ctx_dc8d1ff895f2`(flint-v1.1:free, `term_7cf37ffd-cfb5-49ff-b272-8091eaa4d1ea`).
- 2026-12-18: **Builder-ML P2/P3 정리 완료·검수** (`ctx_dc8d1ff895f2`, flint-v1.1:free, 핵심 등급):
  - 워커가 P2(비테스트 `expect()` 2곳 제거, 테스트 env RAII 가드)·P3(무의미 테스트 제거 + `pool_size_from_value` 순수 함수와 assertion 테스트)를 수정하고 `/tmp/orca_reports/builder_ml_p2_p3_report.md`에 전체 보고서(테스트 매트릭스, Red→Green 3건, 최종 50 passed)를 작성.
  - **자동 강제 훅 오차단 사고**: 완료 메시지 본문을 3문장 요약으로만 보내자 pi 정책 훅이 "테스트 매트릭스 누락"으로 `worker_done`을 차단 → 모델이 차단 문자열의 출처를 찾으려 루트 `/` 전체 grep을 실행(약 52분 정체). 코디네이터가 `orca terminal send --interrupt`로 중단했고 워커는 미보고 종료. 작업 산출물과 전체 보고서는 보존되어 있어 코디네이터가 직접 검증·수락.
  - 코디네이터 검증: `cargo test -p translate-jap-ml` **50 passed / 0 failed / 0 ignored**, `cargo test --workspace` **182 passed / 0 failed / 1 ignored**. 비테스트 `unwrap()/expect()` 잔존 0(`unwrap_or`만 존재), `unsafe` 없음. `docs/reviews/ml-coreml-fix-review.md` P2 2건·P3 1건 모두 해소.
  - 재발 방지로 `scripts/hooks/orca-worker-mode.ts` 규칙/차단 사유에 필수 문구 예시를 보강하고 루트 `/` 전체 검색 및 장시간 명령을 금지, `install_hooks.sh`로 동기화.
  - `METRICS.md` 행 기록(first-pass N — 훅 오차단, 코드 rework 0, 테스트 +6).
- 2026-12-18: **Reviewer-Quality 완료** (`ctx_c2349ed278eb`, nemotron-3.5-super-vl:free, `specs/35-reviewer-quality-bench.md`, `docs/reviews/quality-bench.md`, `docs/qa/quality-bench-data.md`):
  - 10페이지 품질(`--force`): OCR 정상 검출 19개 CER **0.000**(편집거리 0/192자) — 단 detector가 긴 세로 말뭉치 2건을 병합하고 표지 일러스트를 가짜검출(중복 1.5%). 번역 평균 적합성 **3.9/5**, 유창성 **3.85/5**(표본 20), 자동 검증 위반 0건. 페이지 8은 LLM 검증 실패로 번역 누락.
  - 36페이지 속도(`--force`): **성공 26 / 실패 10**(모두 `translation validation failed after 2 attempt(s)`, JapaneseRemains/ChineseMix/InvalidJson), P50 **56,263 ms**, P95 **115,305 ms**, 총 23.73분, 피크 RSS 1.94GiB/footprint 3.29GiB. **인페인팅이 약 70% 병목**.
  - 한계: 시각적 렌더 검열(잘림/겹침/인페인팅 흔적) 미수행, 서버 SSE 스모크 미실행, 단일 평가자.
- 2026-12-18: **`crates/ml` 사용자 승인 커밋·푸시** — `86d0c7e feat(ml): implement local ML pipeline with CPU-default execution provider` (`Human-Approved: user 2026-12-18`). 핵심 등급 절차(빌더 TDD → Reviewer-CodeML 코드/E2E 리뷰 → P2/P3 정리 → 코디네이터 검증 50/182 passed → 사용자 승인) 완료.
- ▶️ `36-reviewer-translation-engine-spike` 시작: `worker_start.py`로 시작 — Reviewer-EngineSpike `ctx_c10514658d92`(nemotron-3.5-super-vl:free, 탐색 등급): 무료 번역엔진 TranslateGemma 4B/12B·Qwen3 8B 단독 vs LLM 단독 vs 하이브리드 비교.
