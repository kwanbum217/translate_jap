# Orca 오케스트레이션 운영 기록

코디네이터: 이 세션(OpenCode, `deepseek-v4.1-flash-free`). 모든 워커는 Orca `orchestration worker-start` 로 실행하며
`--environment local --worktree current --agent opencode --model <free model>` 를 사용한다.
작업 명세는 [`specs/`](specs/), 시작 영수증은 [`receipts/`](receipts/) 에 보관한다.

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
