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
