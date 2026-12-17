# Orca 오케스트레이션 운영 기록

코디네이터: 이 세션(OpenCode, `deepseek-v4.1-flash-free`). 모든 워커는 Orca `orchestration worker-start` 로 실행하며
`--environment local --worktree current --agent opencode --model <free model>` 를 사용한다.
작업 명세는 [`specs/`](specs/), 시작 영수증은 [`receipts/`](receipts/) 에 보관한다.

## 워커 로스터 (초기 계획)

| 역할 | 담당 범위 | 모델 (opencode CLI free) | 명세 |
|---|---|---|---|
| Builder-LLM | `crates/llm` | `opencode/deepseek-v4.1-flash-free` | [01-builder-llm.md](specs/01-builder-llm.md) |
| Builder-ML | `crates/ml` | `opencode/deepseek-v4.1-flash-free` | [02-builder-ml.md](specs/02-builder-ml.md) |
| Builder-Render | `crates/render` | `opencode/mimo-v2.6-flash-free` | [03-builder-render.md](specs/03-builder-render.md) |
| Builder-Server | `crates/server` | `opencode/deepseek-v4.1-flash-free` | [04-builder-server.md](specs/04-builder-server.md) |
| Builder-UI | `crates/ui` | `opencode/flint-v1.1-free` | [05-builder-ui.md](specs/05-builder-ui.md) |
| Reviewer-Code | 전체 코드 리뷰(읽기 전용) | `opencode/tidepool-alpha-free` | [06-reviewer-code.md](specs/06-reviewer-code.md) |
| Reviewer-E2E | 실제 샘플 E2E/번역 품질/비주얼 검증 | `opencode/nemotron-3.5-super-vl-free` | [07-reviewer-e2e.md](specs/07-reviewer-e2e.md) |

- 코디네이터: Phase 0 셋업(Rust/trunk/모델/폰트/문서/`crates/core`/계약), 통합 수정, 커밋·GitHub 푸시, 최종 보고.
- 모든 빌더는 같은 워크스페이스를 공유하되 **자기 크레이트만 수정**한다(소유권은 `docs/architecture/CONTRACT.md` 0장).

## 진행 로그

- 2026-12-17: Rust 1.100.1 + wasm32 타깃 + trunk 0.22.2 설치. ONNX 모델 3종/폰트 다운로드 및 SHA-256 확인.
- 2026-12-17: GitHub 원격 `https://github.com/kwanbum217/translate_jap.git` 연결, `main` 푸시 완료.
- 2026-12-17: `docs/` 구조화(planning/architecture/reference/guides/orchestration/reviews/qa), `crates/core` + 계약 문서 커밋.
- 2026-12-17: 워커 시작 (아래 표는 시작 영수증 확인 후 갱신).
