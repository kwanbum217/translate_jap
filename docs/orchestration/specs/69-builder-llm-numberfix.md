# Worker: Builder-LLM-NumberFix — NumberMismatch 과탐 수정(한국어 수사 허용) (TDD 필수, 속도/품질 홀드)

## Change tier
- **핵심** (`crates/llm/**`): 검증 규칙 수정. TDD 증거 + 코디네이터 검증 + 후속 모델 스크리닝 확인 + **사람 승인(`Human-Approved:`)** 전 커밋 금지.

## Mission
웨이브 8에서 추가한 `NumberMismatch` 검증이 정상 한국어 번역을 과탐해 실제 실패를 유발한다.
- 실제 실패: p26 `2人とも...一緒に...` → `두 사람 모두... 같이...` (jp `2`가 한국어 고유어 수사 `두`로 정상 번역됐는데 숫자 없음으로 거부 → rescue 6회 실패 → 페이지 실패)
- p30: `ボウズ2人の母ちゃん` → `두 명의 아이의 엄마` (같은 원인)
`NumberMismatch`를 **한국어 수사(고유어/한자어 수사) 허용**으로 수정해 과탐을 없애되, 숫자가 실제로 누락/변경된 경우는 계속 거부하라. 다른 검증(가나/한자/LatinRemains/길이/거부/ID/JSON)과 속도(추가 LLM 호출 0)는 유지한다.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` LLM 장(NumberMismatch 규칙)
- `docs/reviews/optimization-e2e-review7.md` (p26/p30 NumberMismatch 실패 근거)
- `data/outputs/opt-bench9-20261218-231500/run.log`의 `NumberMismatch` 로그
- `crates/llm/src/validate.rs` (number/validation 로직·테스트), `crates/llm/src/client.rs`/`prompt.rs`(교정/rescue 힌트), `crates/llm/tests/llm_http_mock.rs`

## Required changes
1. **Red 테스트 먼저** (`crates/llm/**`, 네트워크 비의존):
   - 실패 회귀: jp `"2人とも...一緒に...いるわ...ッ♡"` / ko `"두 사람 모두... 같이... 있는 거야... 아아♡"` → **NumberMismatch 없음**. jp `"鬼頭家の嫁でボウズ2人の母ちゃんの......ッ!"` / ko `"귀두가의 아내이자 두 명의 아이의 엄마인......!"` → **NumberMismatch 없음**.
   - 실제 위반 유지: jp `"3人"` ko `"사람"` → NumberMismatch; jp `"2人"` ko `"세 사람"`(값 불일치) → NumberMismatch; jp `"12"` ko `"스물"`? 규칙에 맞게 명시(예: 0~99는 한국어 수사 값 일치 허용 → `12`/`열두`/`스물`?? 값 12는 열둘/십이; `스물`=20은 불일치로 거부), 다중 숫자/단위(`3年`→`3년`/`삼 년` 허용, `3年`→`년` 거부), 소수/기호/전각(`２`/`２人`), 숫자 없는 문장은 항상 통과.
   - 기존 `NumberMismatch` 테스트를 새 규칙에 맞게 갱신하고, 가나/한자/Latin/ID/빈/길이 회귀 테스트 유지.
2. **구현(Green)**:
   - `validate.rs`: jp 숫자 시퀀스별로 (a) ko에 동일 ASCII 숫자 시퀀스 포함 또는 (b) 해당 정수값(0..=99 범위)을 표현하는 한국어 수사(고유어: 하나/한·둘/두·셋/세·넷/네·다섯·여섯·일곱·여덟·아홉·열… 및 한자어: 영/공·일·이·삼·사·오·육/륙·칠·팔·구·십·백·천…, 조합 예: 열한, 스물, 서른, 마흔, 쉰, 예순, 일흔, 여든, 아흔, 십이/열둘 등 합리적 범위)가 ko에 포함되면 통과. **값이 다른 수사만 있으면 거부**(예: 2→세). 100 이상은 동일 숫자 시퀀스 요구(또는 명시한 규칙대로). 구현은 과도하게 복잡하지 말고 단위 테스트 표로 문서화; 함수 doc에 허용 범위 명시.
   - `offending_chars`/교정 힌트/부분재번역/rescue가 NumberMismatch에서도 유지되도록 기존 경로 회귀 확인. 공개 API/에러 타입 변경 최소(내부 헬퍼). `PROMPT_VERSION`은 변경 불필요(검증 완화, 캐시 무효화 불필요; 단 이전에 거부돼 캐시에 없는 페이지만 재시도).
   - `crates/llm/**` 외 수정 금지, git 금지, `unsafe`/비테스트 unwrap/expect 금지.
3. **검증**: `cargo test -p translate-jap-llm` 전체 통과(기존 124 + 신규/갱신, 실패 0). 오프라인으로 opt-bench9 `translation.json`의 p26/p30 원문·ko에 새 규칙 적용 시 NumberMismatch 0이 되는지 확인(스크립트 또는 테스트 케이스). 완료 보고: 테스트 매트릭스, 명령, Red 이름/메시지, 최종 통과/실패/무시 수, 규칙 요약(수사 매핑 범위/값 불일치 처리), 변경 파일, 미해결/한계. `orca orchestration send --type worker_done`.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- 소유 범위: `crates/llm/**` 만 수정한다. 다른 크레이트, 루트 `Cargo.toml`, `docs/**` 수정 금지.
- git 명령 금지, `unsafe` 금지, 비테스트 unwrap/expect 금지. Ollama/네트워크 호출 금지(단위 테스트만).
- 완료 시 `orca orchestration send --type worker_done` 후 턴 종료.
