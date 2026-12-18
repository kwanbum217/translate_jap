# Worker: Builder-LLM-Rescue2 — p14 간헐 실패 안정화 + 라틴/로마자 잔존 검증 추가 (TDD 필수)

## Change tier
- **핵심** (`crates/llm/**`): 검증 규칙/재시도 확장. TDD 증거 + 코디네이터 검증 + E2E 확인 + **사람 승인(`Human-Approved:`)** 전 커밋 금지.

## Mission
최종 E2E(`docs/reviews/optimization-e2e-review5.md` 5.2·5.3·7장)에서 남은 두 품질 결함을 줄인다.
1. **콜드 간헐 실패 p14 (`ChineseMix` id 9 `축제의来往을`)**: 3회 시도 후 rescue 2회(0.5/0.7)에서도 같은 한자가 남아 실패했으나, 웜1에서는 같은 페이지 rescue(`remaining=[9,20]`)로 성공했다. rescue를 **온도 0.5→0.7→0.9(최대 3회/id, 페이지 상한 12회)** 로 확장하고, 반복 실패 시 문제 문자/단어를 더 강하게 지목해 성공률을 높여라. 비용은 rescue에만 소규모로 발생.
2. **라틴/로마자 잔존 15토큰** (p20 `exposed`·로마자 의성어, p4 `kadar`, p6 `together`, p19 `effect`, p25 `hehe`, p27 `pampetly` 등): 현재 검증기가 라틴 단어를 전혀 거부하지 않는다. **ASCII 라틴 알파벳 단어 길이 ≥4**를 새 검증 이슈(예: `LatinRemains { id, text }`)로 거부하고 교정 메시지/부분 재번역/rescue 프롬프트에 포함하라. `OK`(2자), `A1`(1자), `TV` 등 짧은 표기와 숫자/기호/한글은 허용. (의도적 영문 대문자 약어 3자 이하 허용; 4자 이상은 한국어 번역 대상으로 간주.) 기존 검증(가나/한자 1자/빈/길이/거부/ID) 유지.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` LLM 장(검증·재시도·rescue·캐시 키·`PROMPT_VERSION v2`)
- `docs/reviews/optimization-e2e-review5.md` 5.2·5.3·7장
- `data/outputs/opt-bench6-20261218-202559/out/translation.json` (실제 라틴 잔존·p14 문자열)
- `crates/llm/src/{validate.rs,client.rs,prompt.rs,lib.rs}`, `crates/llm/tests/llm_http_mock.rs`, `crates/llm/examples/retry_live_check.rs`

## Required changes
1. **Red 테스트 먼저** (`crates/llm/**`, 네트워크 비의존):
   - **LatinRemains**: `"색기를 드러내서 exposed 하세요"`, `"...kadar..."`, `"together"`, `"effect"`, `"hehe"`, `"pampetly"` 등 len≥4 ASCII 단어가 검출되어 `LlmError::Validation`/issues에 포함; `"OK"`, `"A1"`, `"TV"`, 숫자 `"33"`, `♪`, `♡`, 한글+기호는 통과. 대소문자 혼합/문장부호 인접 단어 경계 처리(`exposed.`, `(hehe)`), URL/하이픈 내부 등 합리적 규칙 문서화. `ValidationIssue` 새 variant의 `Display`, `offending_chars`/교정 힌트, `issue_fix_hint` 연결 및 테스트.
   - **rescue 확장**: `RESCUE_TEMPERATURES`[0.5,0.7,0.9]에 따른 요청 수/온도, id당 최대 3회·페이지 상한 12회, 소진 시 Validation 오류 테스트. 기존 rescue 테스트(2회 성공/상한/부분성공 오류)를 새 상한에 맞게 갱신.
   - 기존 회귀(첫시도/부분재번역/한자 1자/가나/JSON/예산/캐시키/시스템 프롬프트 바이트 동일) 유지.
2. **구현(Green)**:
   - `validate.rs`: `LatinRemains` 추가(공개 enum 확장; CONTRACT/문서는 코디네이터 갱신). ASCII 알파벳 `is_ascii_alphabetic` 연속 run 길이 >=4 검출. 교정 메시지가 offending chars/단어 목록 포함하도록 `offending_chars`/`issue_fix_hint` 및 `build_correction_message`/`build_rescue_messages` 경로 갱신. 다른 검증 규칙 불변.
   - `client.rs`: rescue 온도/상한 확장; rescue 프롬프트에 LatinRemains 힌트 전달. `PROMPT_VERSION`/system prompt 바이트 변경 금지(검증 규칙 변경만으로 충분; 캐시 키 변경 불필요—단, 이전 캐시에 라틴 잔존이 있으면 재사용될 수 있으니 **PROMPT_VERSION을 v3로 올려 구 캐시를 무효화**하라; 문서/테스트 갱신).
   - `prompt.rs`의 rescue/correction 메시지에 라틴 금지 지시 추가.
   - `crates/llm/**` 외 수정 금지, git 금지.
3. **라이브 검증(권장)**: `RETRY_CHECK_PAGES=13,18 timeout 280 cargo run -q -p translate-jap-llm --example retry_live_check`로 p14 안정성(가능하면 2회 실행)과 라틴 잔존 페이지(idx 3,5,18,20,24,26 일부)에서 라틴 검증을 통과해 rescue되는지 측정. 시간 초과 시 분할/p14만 실행하고 결과·한계 기록.
4. **검증**: `cargo test -p translate-jap-llm` 전체 통과. 보고: 테스트 매트릭스, 명령, Red 이름/메시지, 최종 통과/실패/무시 수, 라이브 결과(성공/실패·시도 수·시간), 변경 파일, 계약 변경 요약(LatinRemains·rescue 3회·PROMPT_VERSION v3). `orca orchestration send --type worker_done`.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거** 를 포함한다.

## Constraints
- 소유 범위: `crates/llm/**` 만 수정한다. 다른 크레이트, 루트 `Cargo.toml`, `docs/**` 수정 금지.
- git 금지, `unsafe` 금지, 비테스트 unwrap/expect 금지. 실제 Ollama는 `examples/retry_live_check.rs`로만.
- 완료 시 `orca orchestration send --type worker_done`으로 보고 후 턴 종료.
