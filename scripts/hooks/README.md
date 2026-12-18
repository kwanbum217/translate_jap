# 공용 정책 훅 (pi worker-mode)

반복되는 워커 규칙을 개인 프롬프트가 아니라 저장소에 보관된 훅으로 유지하기 위한 디렉터리다.

## 파일
- `orca-worker-mode.ts` — pi 에이전트의 Orca worker-mode 확장(저장소 추적용 사본).
  - Orca `.orca/capsules/<task_id>/capsule.yaml` 이 실제로 존재할 때만 capsule 기반 규칙/`worker_done` preflight(미커밋 변경 검사 등)를 적용한다.
  - `.orca/capsules` 가 없는 이 저장소에서는 `AGENTS.md` 와 작업 명세(spec)의 규칙(TDD, 소유 범위, git 금지)만 따른다. 공유 워크스페이스의 다른 워커 변경 때문에 완료 보고가 막히지 않는다.
- 설치 위치(로컬): `~/.pi/agent/extensions/orca-worker-mode.ts`

## 설치/동기화

```bash
mkdir -p ~/.pi/agent/extensions
cp scripts/hooks/orca-worker-mode.ts ~/.pi/agent/extensions/orca-worker-mode.ts
```

- 변경 이력은 git으로 추적한다. 로컬 확장을 수정하면 이 파일에도 반영한다.
- 이미 실행 중인 워커 터미널에는 로드 시점의 확장이 남아 있으므로, 새 정책은 새로 시작하는 워커부터 적용된다.

## 훅에 넣지 않는 것 (문서/명세로 관리)
- TDD 지시·검수 프로토콜: `docs/orchestration/TDD_DISPATCH.md`
- 변경 등급/승인: `docs/orchestration/APPROVAL_TIERS.md`
- 속도·품질 지표: `docs/orchestration/METRICS.md`
- 섀도 모드/eval: `docs/orchestration/REVIEW_SHADOW.md`
- 작업 명세 템플릿: `docs/orchestration/specs/00-spec-template.md`
