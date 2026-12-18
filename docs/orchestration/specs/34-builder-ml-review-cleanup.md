# Worker: Builder-ML 후속 — 리뷰 P2/P3 정리 (TDD 필수)

## Change tier
- **핵심**: `crates/ml` 추론 코드(OCR decoder pool)와 테스트 정리. 코드 리뷰(`docs/reviews/ml-coreml-fix-review.md`)의 P2 2건·P3 1건을 수정한다. TDD 증거 + 코디네이터 검증 후, 이미 받은 사용자 승인(2026-12-18, P2/P3 선수정 후 커밋)에 따라 `Human-Approved:` 트레일러로 커밋한다.

## Mission
`docs/reviews/ml-coreml-fix-review.md` 3장의 발견 사항을 수정해 `crates/ml`을 규칙(비테스트 `unwrap()/expect()` 금지, 무의미 테스트 금지)에 완전히 맞춘다. 추론 동작/EP 정책은 바꾸지 않는다. **`crates/ml/**`만 수정한다.**

## Read first
- `AGENTS.md`
- `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reviews/ml-coreml-fix-review.md` 3~4장 (P2/P3 발견)
- `crates/ml/src/ocr.rs`, `crates/ml/src/lib.rs`, `crates/ml/src/execution.rs`

## Required changes
1. **P2 — 비테스트 `expect()` 제거 (`crates/ml/src/ocr.rs:94-100`)**:
   - `PooledDecoder`의 `Deref`/`DerefMut` 구현에서 `self.session.as_ref().expect(...)`/`as_mut().expect(...)`를 제거한다.
   - `PooledDecoder`에 `fn session_mut(&mut self) -> Result<&mut Session>` 같은 fallible 접근자를 추가하고(세션이 없으면 `MlError::Inference(...)` 반환), `recognize`에서 `decoder.session_mut()?`로 사용하도록 바꾼다. 비테스트 코드에 `unwrap()`/`expect()`가 남지 않게 한다.
2. **P3 — 무의미 테스트 교체 + 풀 크기 파싱 검증 (`crates/ml/src/ocr.rs`)**:
   - 환경변수 파싱을 순수 함수 `fn pool_size_from_value(value: Option<&str>) -> usize`로 분리(현재 의미 유지: 미설정/공백/파싱 실패/0 → 기본 4, 양의 정수 → 그 값).
   - `pool_size_default`의 assertion 없는 호출을 제거하고, 실제 값을 검증하는 단위 테스트(미설정 기본값, 유효값/공백 트림, 0/음수/비숫자 → 기본값)로 대체한다. `pool_size_from_env()`는 이 헬퍼를 호출하도록 유지.
3. **P2 — 테스트 env 복원 (`crates/ml/src/lib.rs` 테스트 `build_session_rejects_invalid_ep_selection`)**:
   - `TRANSLATE_JAP_ML_EP`를 설정한 뒤 테스트가 panic하더라도 원래 값(미설정 포함)으로 복원되도록 RAII guard 또는 동등한 안전 장치를 사용한다. 다른 테스트와의 환경변수 오염을 막는다.
4. **동작 불변**: 기본 CPU EP/`PreferCPU`/환경변수 선택/`MlError` 계약은 그대로 유지한다. 새 의존성 추가·공개 API 변경 금지.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- `crates/ml/**`만 수정한다. 다른 크레이트, 루트 `Cargo.toml`, `docs/**` 수정 금지(코디네이터가 문서/커밋 담당).
- git 상태 변경 금지(commit/add/checkout/reset/branch/push 모두 금지). 읽기 전용 git status/diff/log만 허용.
- `unsafe` 금지, 비테스트 `unwrap()/expect()` 금지. 주석/포맷은 기존 스타일 유지.
- 이 저장소에는 Orca `.orca/capsules`가 없다. worker-mode 훅의 안내와 무관하게 이 명세와 `AGENTS.md`를 따른다.
- 완료 후 반드시 `orca orchestration send --type status --subject "Builder-ML: 리뷰 P2/P3 정리 완료" --body-file <파일>`로 보고한다(훅이 증거 누락을 차단함).

## Verification
- 실행할 명령:
  - `cargo test -p translate-jap-ml`
  - `grep -rn "unwrap()\|expect(" crates/ml/src | grep -v "cfg(test)"` 등으로 비테스트 `expect/unwrap` 잔존 확인(테스트 모듈 제외 기준을 보고에 명시)
  - `cargo test --workspace` (가능하면; 최소 `cargo test -p translate-jap-ml`)
- 완료 보고 형식:
  1. 구현 요약(P2/P3 항목별)
  2. 테스트 매트릭스(요구사항 ↔ 테스트 이름)
  3. Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 통과 수/실패 0/무시 수)
  4. 변경 파일 목록
  5. 미해결/가정/블로커
- 완료 후 코디네이터가 `docs/orchestration/METRICS.md`에 이 작업의 지표 행을 기록한다.
