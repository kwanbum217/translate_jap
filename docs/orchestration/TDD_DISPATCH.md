# 코디네이터 TDD 작업 지시·검수 프로토콜

이 문서는 **코디네이터가 모든 워커(빌더·리뷰어)에게 작업을 지시하고 완료를 검수할 때 반드시 따르는 TDD 운영 규칙**이다.
근거 문서: [`../guides/TDD.md`](../guides/TDD.md), [`../../AGENTS.md`](../../AGENTS.md) 4장·9장, [`../architecture/CONTRACT.md`](../architecture/CONTRACT.md) 0장 5~7항.
함께 적용: 변경 등급/승인 [`APPROVAL_TIERS.md`](APPROVAL_TIERS.md), 속도·품질 지표 [`METRICS.md`](METRICS.md), 섀도 모드 [`REVIEW_SHADOW.md`](REVIEW_SHADOW.md). 명세에는 `Change tier`를 적고, 완료 시 지표 1행을 기록한다.

**자동 강제**: 새 세션/머신에서 `bash scripts/policy/install_hooks.sh`를 1회 실행한다. 이후 ① 워커 시작은 `python3 scripts/policy/worker_start.py <spec-file> [orca worker-start args...]` 래퍼가 명세 정책(`Change tier`/`Read first`의 `AGENTS.md`/TDD 블록)을 검증한 뒤에만 `orca orchestration worker-start`를 실행한다. ② `.githooks/pre-commit`·`commit-msg`가 스테이징된 명세 위반, 테스트 없는 `crates/**` 변경(`TDD-Exempt:` 트레일러 예외), 사람 승인 없는 핵심 경로 변경(`Human-Approved:` 트레일러 필수)을 차단한다. ③ pi worker-mode 훅(저장소 모드)이 워커의 git 상태 변경·리뷰어 범위 밖 쓰기·증거 없는 완료 보고를 차단하고 보고 누락 시 종료를 막는다.

## 1. 코디네이터 불변 규칙

1. **모든 작업 지시는 TDD 방식으로 한다.** 새 `docs/orchestration/specs/*.md` 를 작성하거나 `orca orchestration send` 로 후속 지시를 보낼 때,
   아래 2장의 **표준 TDD 지침 블록**을 반드시 명세 본문(또는 메시지 본문)에 포함한다. TDD 문구가 없는 지시는 보내지 않는다.
2. **예외는 없다.** 기능 구현, 버그 수정, 리뷰 수정, 테스트 하드닝, 설정 변경, 문서화 외 모든 코드 변경 작업이 대상이다.
   리뷰어 지시에는 "TDD 준수 여부를 체크리스트로 검증하라"는 블록(3장)을 포함한다.
3. **테스트 없는 수정을 지시하지 않는다.** "바로 고쳐줘" 같은 지시는 금지하며, 항상 "실패 테스트 먼저 → Red 확인 → 최소 구현 → Green → Refactor"를 명시한다.
4. **완료 보고 검수 시 Red→Green 증거를 확인한다.** 실제 실행 명령, Red였던 테스트 이름과 실패 메시지(또는 컴파일 오류), 최종 통과 결과가 없으면
   완료를 수락하지 않고 `orca orchestration send` 로 보완을 지시한다. "TDD로 했다"는 서술만으로는 수락하지 않는다.
5. **코디네이터 독립 검증**: 빌더 보고 후 실제 워크스페이스에서 `cargo test -p <pkg>`(또는 `cargo test --workspace`, UI는 `trunk build --release`)를 직접 실행하고
   결과를 `docs/orchestration/README.md` 진행 로그와 `docs/qa/TEST_MATRIX.md` 에 기록한다.
6. **기존 작업을 재개·인계할 때도 TDD 규칙을 상기시킨다.** 세션 재개, 모델 교체, 작업 재할당, 후속 수정 지시 시마다 2장 블록을 다시 첨부한다.
7. **TDD 위반 발견 시 즉시 중단·수정 지시**: 구현 후 테스트를 나중에 붙였거나, `assert!(true)` 류 무의미한 테스트, 외부 상태 의존 단위 테스트,
   `unsafe`/비테스트 `unwrap()/expect()` 사용 시 해당 작업을 반려하고 테스트 우선으로 다시 지시한다.

## 2. 표준 TDD 지침 블록 (빌더용 — 지시 본문에 그대로 첨부)

```markdown
## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.
```

### 지시 명령 예시

```bash
cat > /tmp/tdd-block.md <<'EOF'
... (2장의 표준 TDD 지침 블록) ...
EOF

# 1) 새 작업 명세 파일에는 2장 블록을 본문에 포함한다.
# 2) 후속 지시/재개/모델 교체 시에는 아래처럼 기존 본문에 블록을 첨부해 보낸다.
orca orchestration send \
  --to dispatch:<dispatch_id> \
  --subject "TDD 필수: 테스트 먼저(Red 확인) 후 구현" \
  --body-file /tmp/tdd-block.md --json
```

## 3. 표준 TDD 검증 블록 (리뷰어용)

```markdown
## TDD 준수 검증 필수
`docs/guides/TDD.md` 6장 체크리스트로 다음을 반드시 확인하고 리포트에 항목별 근거를 적는다.
- [ ] CONTRACT 공개 API/에러 경로/경계값에 대응하는 테스트가 있는가?
- [ ] 구현을 그대로 베낀 무의미한 테스트가 아닌가?
- [ ] 단위/통합 테스트가 모델·네트워크·실제 `data/`에 의존하지 않는가?
- [ ] 빌더 보고에 실제 Red→Green 증거(실패 테스트 이름/메시지 + 최종 통과 수)가 있는가?
- [ ] `cargo test --workspace`(UI는 `trunk build --release`)가 통과하는가?
- [ ] 실제 모델/네트워크 E2E는 분리(`#[ignore]`/`examples/`)되어 있고 실행 결과가 기록됐는가?
리뷰/QA 문서만 수정하며 소스 코드·테스트는 수정하지 않는다.
```

## 4. worker_done 검수 체크리스트 (코디네이터)

- [ ] 지시 본문(명세/메시지)에 2장 또는 3장 TDD 블록이 첨부되어 있었는가?
- [ ] 보고에 테스트 매트릭스가 있는가?
- [ ] 보고에 **실제 실행 명령**과 **Red였던 테스트 이름/실패 메시지**가 있는가?
- [ ] 보고에 최종 `cargo test` 통과 수/실패 0/무시 수가 있는가?
- [ ] 구현 먼저·테스트 나중이라는 정황(테스트가 커버리지 없는 장식, 최초 실행부터 전부 통과 등)이 없는가?
- [ ] 코디네이터가 워크스페이스에서 직접 `cargo test` 를 실행해 통과를 확인했는가?
- [ ] 위 항목 중 하나라도 빠지면 보완 지시(2장 블록 재첨부) 후 재검수했는가?

## 5. 기록 위치

- 진행 로그·검수 결과: [`README.md`](README.md)
- 요구사항 ↔ 테스트 추적표: [`../qa/TEST_MATRIX.md`](../qa/TEST_MATRIX.md)
- 리뷰 리포트: `docs/reviews/*.md`
- 영수증: `docs/orchestration/receipts/*.json`
