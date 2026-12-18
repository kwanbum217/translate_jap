# Worker: Builder-LLM-SmallTsu — normalize_ko_text에서 잔존 작은 つ「っ/ッ」 정규화 (TDD 필수)

## Change tier
- **핵심** (`crates/llm/**`): 검증 전 정규화 규칙 수정. TDD 증거 + 코디네이터 검증 + 후속 모델 스크리닝 확인 + **사람 승인(`Human-Approved:`)** 전 커밋 금지.

## Mission
신규 후보 모델 2종(qwen3.5-abliterated:9b, qwen3:8b) 스크리닝에서 실패의 **대부분이 번역문에 잔존한 일본어 작은 가나 `っ`(U+3063)/`ッ`(U+30C3)** 때문이었다. 예:
- `"둘 다... 함께... 있잖아... っ♡"`, `"정말... 건강하고... っ대단한... 거... ♡"`, `"모우... っ 안 돼요 っ♡"`, `"하아아아!! 죄송해요, 요... 에... っ"`, `"도…ッ 어떻게…했ッ…!?"`, `"하ぁ"`(작은 ぁ 포함 사례)
이들은 한국어 문장에 일본어 소형 촉음/소형 가나가 장식처럼 붙은 경우로, 검증에서 `JapaneseRemains`로 거부되어 재시도·rescue 소진·페이지 실패(2/6p, 2/36p)를 유발한다. `normalize_ko_text`에서 **잔존 소형 つ(っ/ッ)** 를 제거(또는 한국어 자연 표기로 치환)하고, 실제 일본어 단어(다른 가나/한자가 남은 경우)는 계속 거부되도록 하라. 이 변경으로 후보 모델이 정상 번역을 불필요한 재시도 없이 통과하고 속도도 개선되어야 한다.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` LLM 장(`normalize_ko_text`, `JapaneseRemains`, `PROMPT_VERSION v4`)
- `crates/llm/src/validate.rs` (`normalize_ko_text`/`has_japanese_kana`/`offending_chars`, 테스트)
- 스크리닝 로그: `data/outputs/screen8-qwen35-234349/run25.log` (p26/p29 JapaneseRemains 사례), `translation.json`

## Required changes
1. **Red 테스트 먼저** (`crates/llm/**`, 네트워크 비의존):
   - 스크리닝 실제 사례가 `normalize_ko_text` 후 `has_japanese_kana`/`validate_response`에서 통과: `"둘 다... 함께... 있잖아... っ♡"`, `"정말... 건강하고... っ대단한... 거... ♡"`, `"모우... っ 안 돼요 っ♡"`, `"도…ッ 어떻게…했ッ…!?"`, `"하ぁ"`(소형 ぁ는 규칙 결정 필요: っ/ッ와 동일히 제거하거나 명시; 실제 사례 통과 목표).
   - **진짜 일본어 잔존은 계속 거부**: `"こんにちは"`, `"ママ"`, `"있잖아 こんにちは"`, `"っこんにちは"`(っ만 제거 후 こんにちは 남아 거부), `"ママ♪"`, `"カタカナ"`, 반각 가나.
   - **한자/Latin/숫자/기호 규칙 회귀 없음**: 한자 1자(`衣`), Latin 4자(`exposed`), 숫자/수사, 빈/길이/ID/JSON/거부·설명 문장, 멱등성(`f(f(x))==f(x)`).
   - `normalize_ko_text` 구현을 "소형 つ(っ U+3063, ッ U+30C3) 제거"로 명시(필요 시 소형 ぁ/ぃ/ぅ/ぇ/ぉ/ゃ/ゅ/ょ/ゎ도 동일 처리 여부 결정·테스트 표에 근거 기록). 제거 후 공백 정리(예: `".. っ!"`→`".. !"` 또는 자연스러운 trim) 규칙 결정.
2. **구현(Green)**: `validate.rs::normalize_ko_text`에 규칙 추가. 다른 가나/한자 검출은 유지(실제 일본어 단어는 거부). 교정/rescue 힌트/offending_chars 경로 회귀 확인. 공개 API/에러 타입 변경 금지. `PROMPT_VERSION` 변경 불필요(통과 번역문은 이전에 캐시에 없음; 단 근거 보고).
   `crates/llm/**` 외 수정 금지, git 금지, unsafe/비테스트 unwrap/expect 금지.
3. **검증**: `cargo test -p translate-jap-llm` 전체 통과(기존 124 + 신규/갱신, 실패 0). 오프라인으로 `data/outputs/screen8-qwen35-234349/out25/translation.json`에 있던 실패 페이지 p26/p29의 거부 ko 샘플(로그 발췌)이 새 정규화로 통과함을 테스트/스크립트로 확인. 완료 보고: 테스트 매트릭스, 명령, Red 이름/메시지, 최종 통과/실패/무시 수, 규칙 요약(제거 대상·보존 대상), 변경 파일, 미해결/한계. `orca orchestration send --type worker_done`.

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
