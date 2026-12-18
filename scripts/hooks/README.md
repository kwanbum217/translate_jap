# 공용 정책 훅 (pi worker-mode)

반복되는 워커 규칙을 개인 프롬프트가 아니라 저장소에 보관된 훅으로 유지하기 위한 디렉터리다.

## 파일
- `orca-worker-mode.ts` — pi 에이전트의 Orca worker-mode 확장(저장소 추적용 사본).
  - Orca `.orca/capsules/<task_id>/capsule.yaml` 이 실제로 존재할 때만 capsule 기반 규칙/`worker_done` preflight(미커밋 변경 검사 등)를 적용한다.
  - `.orca/capsules` 가 없는 이 저장소에서는 `AGENTS.md` 와 작업 명세(spec)의 규칙(TDD, 소유 범위, git 금지)만 따른다. 공유 워크스페이스의 다른 워커 변경 때문에 완료 보고가 막히지 않는다.
- 설치 위치(로컬): `~/.pi/agent/extensions/orca-worker-mode.ts`

## 설치/동기화

```bash
bash scripts/policy/install_hooks.sh
```

- git `core.hooksPath=.githooks` 설정(`pre-commit`: 명세 정책 + pi 훅 자동 동기화, `commit-msg`: 테스트 증거 + 핵심 경로 `Human-Approved:` 트레일러).
- `~/.pi/agent/extensions/orca-worker-mode.ts`를 저장소 사본으로 동기화(기존 파일은 `.bak-<timestamp>`로 백업).
- 워커 시작은 `python3 scripts/policy/worker_start.py <spec-file> ...` 래퍼 사용(명세 정책 위반 시 worker-start 거부).
- 변경 이력은 git으로 추적한다. 로컬 확장을 수정하면 이 파일에도 반영한다.
- 이미 실행 중인 워커 터미널에는 로드 시점의 확장이 남아 있으므로, 새 정책은 새로 시작하는 워커부터 적용된다.

## 저장소 모드(캡슐 없는 저장소) 자동 강제 내용
- 워커의 `git add/commit/checkout/reset/stash/rebase/merge/cherry-pick/push` 등 상태 변경 명령 차단(읽기 전용 `status/diff/log`만 허용).
- 리뷰어는 `docs/reviews/`, `docs/qa/`, `.orca/` 외 쓰기 차단. 모든 워커는 `AGENTS.md`, `docs/orchestration/`, `.githooks/`, `scripts/policy/` 수정 차단.
- 완료 보고(`worker_done` 또는 `--type status`의 완료 보고)에 테스트 매트릭스·Red→Green 증거·통과 수/실패 0이 없으면 전송 차단.
- 워커가 보고 없이 턴을 끝내려 하면 완료 보고를 보내도록 최대 2회 넛지(Server 워커 보고 누락 재발 방지).

## 훅에 넣지 않는 것 (문서/명세로 관리)
- TDD 지시·검수 프로토콜: `docs/orchestration/TDD_DISPATCH.md`
- 변경 등급/승인: `docs/orchestration/APPROVAL_TIERS.md`
- 속도·품질 지표: `docs/orchestration/METRICS.md`
- 섀도 모드/eval: `docs/orchestration/REVIEW_SHADOW.md`
- 작업 명세 템플릿: `docs/orchestration/specs/00-spec-template.md`
