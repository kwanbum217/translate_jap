# Worker: Builder-Proptest-LLM — llm 검증기/캐시 키 속성 기반 테스트

## Mission
`crates/llm`의 `validate_response*`, `validate_length`, `cache_key`에 `proptest` 속성 테스트를 추가한다. 구현 수정 없이 테스트 추가만 하며, 반례는 최소 재현과 함께 보고한다.

## Change tier
- **핵심**(`crates/llm` 검증). 테스트와 dev-dependency만 추가. 커밋은 사람 승인 후 코디네이터가 한다.

## Read first
- `AGENTS.md`
- `docs/architecture/CONTRACT.md` (관련 장)
- `docs/guides/TDD.md`
- `docs/orchestration/TDD_DISPATCH.md`
- `crates/llm/src/`(validate 모듈, `PROMPT_VERSION v3`), `crates/llm/tests/`, CONTRACT LLM 장

## Required changes
1. `crates/llm/Cargo.toml` dev-dependency에 `proptest = "1"` 추가.
2. 규칙(서로 다른 것 최소 4개): ① 요청 id 집합과 응답 id 집합이 다르면(누락/중복/추가 어느 것이든) 반드시 거부 ② 모든 id가 유효한 한국어 번역이고 id 집합이 일치하면 이슈 없음 ③ 번역에 가나(히라가나/가타카나)가 하나라도 포함되면 JapaneseRemains 계열 이슈 ④ `validate_length`: 빈 번역은 항상 이슈, 원문 대비 과다 길이는 이슈(경계값 포함) ⑤ `cache_key`: 같은 입력 같은 키, 모델명 또는 입력 텍스트 변경 시 다른 키.
3. 생성기는 id 0..20 범위, 한글/가나/한자/ASCII 혼합 문자열 전략을 사용. `ProptestConfig::with_cases(128)`.
4. 속성 먼저 작성, 의도적으로 틀린 기대값으로 Red 캡처 후 Green. 구현이 규칙을 어기는 반례가 나오면 고치지 말고 보고(이것이 핵심 산출물).

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다. (스크립트 작업은 실패하는 셸 검증을 먼저 실행해 캡처한다.)
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- 소유 범위: `crates/llm/tests/`(새 파일 `proptest_validate.rs` 권장), `crates/llm/Cargo.toml` dev-dependency만. `src/` 수정 금지.
- 이 저장소에는 Orca `.orca/capsules`가 없다. pi worker-mode의 capsule/git commit 안내는 무시한다. git 명령 금지, Ollama 호출·서버 기동 금지(코디네이터가 벤치 실행 중), 루트 전체 grep 금지. `target/` 공유로 cargo 락 대기는 정상이다.
- 기존 테스트의 삭제·약화(assert 제거) 금지. 새 테스트만 추가한다.
## Verification
- 완료 보고: 구현 요약, 테스트 매트릭스, Red→Green 증거(실행 명령/실패 이름·메시지/최종 통과 수·실패 0·무시 수), 변경 파일, 미해결/가정.
- 완료: `orca orchestration send --type worker_done --subject "<제목> 완료" --body-file <요약> --json` 후 턴 종료.
- 검증 명령: `cargo test -p translate-jap-llm`.
