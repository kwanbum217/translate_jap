# Worker: Builder-Quality-Detector — 세로 말뭉치 병합 방지·중복 검출 제거 (TDD 필수)

## Change tier
- **일상** (품질 개선, `crates/ml/src/postprocess.rs`): TDD 증거 + 코디네이터 검증 + 후속 E2E 검증. (ML 추론 경로 자체 변경은 아님; 커밋은 코디네이터)

## Mission
`docs/reviews/quality-bench.md` 품질 결함 2건을 없앤다.
1. **p3 r2/r3 세로 말뭉치 병합**: detector가 세로 일본어 텍스트의 인접 열(column) 박스를 따로 내놓는데, `postprocess.rs::should_merge`의 "side-by-side fragments" 규칙이 가로 텍스트 조각과 세로 텍스트 열을 구분하지 못해 여러 세로 열을 하나의 큰 bbox로 합쳐버려 OCR 원문이 잡음이 된다(`それは、俺は何度に...` 등). 세로 열은 합치지 않고 각각 별개 영역으로 유지해야 한다.
2. **p1 표지 중복 검출**: 같은 위치/문자열의 검출이 class만 다르게(narration/speech) 두 영역으로 남아 '그것은'이 2번 오버레이된다. class가 달라도 bbox가 실질적으로 같은 영역(고 IoU)은 하나만 유지한다.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` 4장(ML postprocess), 6장(파이프라인에서 `group_and_order` 사용처)
- `docs/reviews/quality-bench.md` (p3 r2/r3 병합, p1 중복)
- `docs/qa/quality-bench-data.md` (p1/p3 OCR 원문 덤프)
- `crates/ml/src/postprocess.rs` (전체: `should_merge`, `merge_lines`, `group_and_order`, `nms`), `crates/ml/src/detector.rs` (nms 호출 순서), `crates/server/src/pipeline.rs`의 `group_and_order` 호출부

## Required changes
1. **Red 테스트 먼저** (`crates/ml/src/postprocess.rs`의 `#[cfg(test)]`, 순수 로직만; 모델/네트워크/실제 data 비의존):
   - 세로 텍스트 인접 열: 폭이 좁고 높이가 긴(tall, 예: 40×220) 같은 class 박스 3~4개가 가로로 인접(간격 ~10px, y 범위 겹침)할 때 **병합되지 않고 개수 유지**(현재는 side-by-side 규칙으로 1개로 합쳐져 실패할 것).
   - 세로 같은 열의 세로 분절 조각(같은 x 범위, 세로 간격 작음)은 기존처럼 **병합 유지**(회귀 방지).
   - 가로 텍스트 조각(wide, 예: 200×30)이 가로로 인접한 경우 기존처럼 **병합 유지**(회귀 방지).
   - class가 다른(narration vs speech) 동일/거의 동일 bbox(예: IoU ≥ 0.8) → **1개만 유지**(높은 confidence, 동률이면 결정적 순서). bbox가 명확히 다른 class는 둘 다 유지.
   - `group_and_order` 공개 동작(노이즈 min_side<12 제거, 읽기 순서 top-to-bottom·right-to-left) 회귀 유지.
   - 기존 테스트가 새 규칙과 충돌하면 의도한 새 계약에 맞게 갱신하되 근거를 보고. 구현을 그대로 베낀 무의미 테스트 금지.
2. **구현(Green)**:
   - `should_merge`의 side-by-side 병합 규칙에 종횡비 조건을 추가: **가로형 텍스트 조각**일 때만(예: 두 박스 평균 width >= height, 또는 최소한 merge 대상 둘 다 width >= height * 0.8 등 합리적 기준) 가로 인접 병합을 허용한다. tall 세로 열(높이 > 폭)은 가로 인접 병합 금지.
   - 세로 stacked 병합 규칙은 유지하되 세로 열 끼리 잘못 합쳐지지 않도록 검토(좁은 tall 박스에서 x_ov/vgap 조건은 같은 열 분절에만 적용; 인접 열은 x_ov 낮음).
   - `group_and_order`에서 merge 전에 동일 영역 중복 제거(예: IoU >= 0.8 cross-class dedupe, 높은 confidence 우선, 동률 시 class/x/y 결정적 tie-break). 기존 `nms`는 per-class 계약 유지(수정 불필요).
   - 공개 시그니처/타입(`DetectedRegion`, `TextRegion`, `group_and_order`, `nms`) 변경 금지. `unsafe`/비테스트 `unwrap`/`expect` 금지. git 금지.
   - 소유 범위: `crates/ml/src/postprocess.rs`만 수정한다. (`detector.rs`, 다른 크레이트, `docs/**` 수정 금지.)
3. **검증**:
   - `cargo test -p translate-jap-ml` 전체 통과(현재 81개 + 신규). 가능하면 `cargo test -p translate-jap-server`도 실행(회귀 확인; 서버 코드 수정 금지).
   - 실제 모델/네트워크 실행은 필수 아님(범위 밖). 후속 E2E 검증 작업이 실제 p1/p3 개선을 확인한다.
   - 완료 보고에 테스트 매트릭스, 실행 명령, Red 실패 이름/메시지, 최종 통과/실패/무시 수, 변경 파일 목록, 미해결/가정을 포함해 `orca orchestration send --type worker_done`으로 제출.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- 소유 범위: `crates/ml/src/postprocess.rs` 만 수정한다. 다른 크레이트, 루트 `Cargo.toml`, `docs/**` 수정 금지.
- git 명령(commit/checkout/reset/branch/push/add) 금지, `unsafe` 금지, 비테스트 `unwrap()/expect()` 금지, Ollama/네트워크 호출 금지.
- 공유 `target/` cargo 락 대기·빌드 지연은 정상이다.
- 완료 시 `orca orchestration send --type worker_done`으로 보고하고 턴 종료.
