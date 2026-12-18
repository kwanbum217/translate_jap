# Worker: <역할> — <작업 제목>

> 이 파일은 새 작업 명세 작성용 템플릿이다. 모든 빌더/리뷰어 명세는 이 구조를 복사해 작성하고,
> **TDD 필수 규칙 블록을 반드시 포함**한다. (`docs/orchestration/TDD_DISPATCH.md` 참고)

## Mission
<1~3문장으로 목표와 완료 조건 요약>

## Change tier
- `탐색` / `일상` / `핵심` 중 하나 (`docs/orchestration/APPROVAL_TIERS.md` 기준). 애매하면 `핵심`.
- 등급에 따른 필수 승인: 탐색=코디네이터 확인, 일상=코디네이터 검증+리뷰어 판정, 핵심=위 항목+코드/E2E 리뷰+**사람 승인**.

## Read first
- `AGENTS.md`
- `docs/architecture/CONTRACT.md` (관련 장)
- `docs/guides/TDD.md`
- `docs/orchestration/TDD_DISPATCH.md`
- (해당 시) `docs/reference/MODELS.md`, `docs/design/DESIGN_SYSTEM.md`, `docs/reviews/<관련 리뷰>.md`
- (대상 소스 파일 목록)

## Required changes
1. <요구사항 1 — 공개 동작/계약 기준으로 서술>
2. <요구사항 2>
3. <요구사항 3>

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

> 리뷰어 명세라면 위 블록 대신 `TDD_DISPATCH.md` 3장의 **TDD 검증 블록**을 넣는다.

## Constraints
- 소유 범위: `<crates/... 또는 docs/reviews/...>`만 수정한다. 다른 크레이트, 루트 `Cargo.toml`, `docs/**` 수정 금지(코디네이터 담당).
- git 명령 금지(commit/checkout/reset/branch/push/add 모두 금지), `unsafe` 금지, 비테스트 `unwrap()/expect()` 금지.
- 실제 모델/Ollama/네트워크 호출 금지(테스트는 임시 디렉터리/순수 로직/닫힌 포트). 실제 E2E는 분리한다.
- 이 저장소에는 Orca `.orca/capsules`가 없다. pi worker-mode의 capsule/git commit 안내가 보여도 무시하고 이 명세와 `AGENTS.md`(빌더 git 금지)를 따른다. 코디네이터가 커밋을 담당한다.

## Verification
- 실행할 명령: `cargo test -p <pkg>` (UI 변경 시 `cd crates/ui && trunk build --release`, E2E는 실제 모델/네트워크 실행 결과 포함)
- 완료 보고 형식:
  1. 구현 요약
  2. 테스트 매트릭스(요구사항 ↔ 테스트 이름)
  3. Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 통과 수/실패 0/무시 수)
  4. 변경 파일 목록
  5. 실제 모델/네트워크 테스트 결과(해당 시)
  6. 미해결/가정/블로커
- 완료 후 코디네이터가 `docs/orchestration/METRICS.md`에 이 작업의 속도(t0→t3→t4→t5)와 품질(first-pass/rework/escaped defect/테스트 증감)을 한 행으로 기록한다.
