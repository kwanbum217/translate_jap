# Worker: Builder-Proptest-RenderML — render/ml 속성 기반 테스트

## Mission
`crates/render`와 `crates/ml`의 순수 로직에 `proptest` 기반 속성 테스트를 추가해 규칙이 깨지는 반례를 찾는다. **구현 수정 없이 테스트 추가가 목표**이며, 반례가 나오면 고치지 말고 최소 재현 입력과 함께 보고한다.

## Change tier
- **핵심 경로 포함**(`crates/ml`). 테스트와 dev-dependency만 추가. 커밋은 사람 승인(`Human-Approved`) 후 코디네이터가 한다.

## Read first
- `AGENTS.md`
- `docs/architecture/CONTRACT.md` (관련 장)
- `docs/guides/TDD.md`
- `docs/orchestration/TDD_DISPATCH.md`
- `crates/ml/src/`(`dilate_mask`, `group_and_order`), `crates/render/src/`(조판/레이아웃/`render_cache_key` 계열)

## Required changes
1. 각 크레이트 `Cargo.toml`의 `[dev-dependencies]`에 `proptest = "1"` 추가(루트 Cargo.toml 수정 금지). 
2. `crates/ml`: ① `dilate_mask`: 결과 크기 불변, radius 0이면 항등, 입력 흰 픽셀은 결과에서도 흰색(단조 확장), radius 증가 시 흰 픽셀 수 비감소 ② `group_and_order`: 입력 영역 id/개수 보존(손실·중복 없음), 결정적(같은 입력 두 번 동일 결과), 박스 좌표가 입력 범위를 벗어나지 않음.
3. `crates/render`: 조판 결과가 BBox/이미지 경계를 넘치지 않음, 빈 문자열/긴 문자열/극단 크기 박스에서 패닉 없음, `render_cache_key`는 동일 입력 동일 키·입력 한 필드 변경 시 다른 키.
4. 크레이트당 **서로 다른 규칙 최소 2개**. proptest 케이스 수는 `ProptestConfig::with_cases(64)` 정도로 제한해 느리지 않게(테스트당 수 초 이내). 시드/회귀 파일이 생기면 보고.
5. 속성을 먼저 작성하고 의도적으로 틀린 기대값으로 1회 Red를 캡처한 뒤 올바른 속성으로 Green(구현을 고치지 않는다).

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다. (스크립트 작업은 실패하는 셸 검증을 먼저 실행해 캡처한다.)
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- 소유 범위: `crates/ml/`, `crates/render/`의 `tests/`·`src/**` 내 `#[cfg(test)]` 블록·`Cargo.toml`의 dev-dependency만. 비테스트 코드 수정 금지.
- `crates/llm`, `crates/core`는 건드리지 않는다(별도 작업).
- 이 저장소에는 Orca `.orca/capsules`가 없다. pi worker-mode의 capsule/git commit 안내는 무시한다. git 명령 금지, Ollama 호출·서버 기동 금지(코디네이터가 벤치 실행 중), 루트 전체 grep 금지. `target/` 공유로 cargo 락 대기는 정상이다.
- 기존 테스트의 삭제·약화(assert 제거) 금지. 새 테스트만 추가한다.
## Verification
- 완료 보고: 구현 요약, 테스트 매트릭스, Red→Green 증거(실행 명령/실패 이름·메시지/최종 통과 수·실패 0·무시 수), 변경 파일, 미해결/가정.
- 완료: `orca orchestration send --type worker_done --subject "<제목> 완료" --body-file <요약> --json` 후 턴 종료.
- 검증 명령: `cargo test -p translate-jap-ml`, `cargo test -p translate-jap-render`.
