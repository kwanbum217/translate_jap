# Worker: Builder-LLM-Glossary — 한국어 타이포 정규화·숫자 보존·용어집 일관성 검증 (TDD 필수, 속도 홀드)

## Change tier
- **핵심** (`crates/llm/**`). TDD 증거 + 코디네이터 검증 + E2E 확인 + **사람 승인(`Human-Approved:`)** 전 커밋 금지.

## Mission
LLM 호출 횟수/지연을 늘리지 않고 번역 품질을 높이는 **결정론적 후처리·검증**을 추가한다(속도 홀드; 콜드 LLM 추가 호출 0, 웜 fast path 유지).
1. **한국어 타이포 정규화**: 번역문에 섞인 일본식 기호(`・` 연속, `ー` 홈문자, 중복 말줄임 등)를 자연스러운 한국어 표기로 결정론적 정규화한다(p17 `・`/`ー` 혼입 문제). 의도된 `…`, `♪`, `♡`, 따옴표, 숫자/기호는 보존. 정규화는 검증 전에 적용해 검증·저장·렌더가 같은 문자열을 쓰게 한다. 규칙은 함수 doc + 테스트 표로 고정(과도 변형 금지; 예: `・{2,}`→`…`, 한글/문장 속 `ー`→`-` 또는 제거 등 합리적 규칙; `・` 단일은 `·`/`…`? 구체 근거 제시).
2. **숫자 보존 검증 (`NumberMismatch`)**: 원문 jp에 포함된 숫자(ASCII/fullwidth digit; 예 `33`, `２`, `3人`)가 번역 ko에도 같은 값/개수로 보존되는지 검사(한국어 수사 표기 허용 범위는 명확히 규칙화). 누락/변경 시 새 `ValidationIssue::NumberMismatch { id, text }`로 거부해 교정/부분재번역/rescue가 구제하게 한다. 숫자가 없는 문장은 영향 없음.
3. **용어집 일관성 검증 (`GlossaryMismatch`)**: `PageInput.glossary`에 매칭된 항목(원문 src가 해당 jp에 포함)의 번역 dst가 ko에 포함되지 않으면 `ValidationIssue::GlossaryMismatch { id, term }`로 거부(용어집이 비어 있으면 발생 0). 교정/rescue 힌트에 필수 용어를 명시. 기존 검증(가나/한자/LatinRemains/길이/거부/ID/JSON) 유지.
4. 기존 `PROMPT_VERSION v3` contract: 검증 규칙/후처리 변경으로 기존 캐시에 비정규화 번역이 재사용될 수 있으므로 **`PROMPT_VERSION` v4**로 상향(문서/테스트 갱신; 시스템 프롬프트 바이트는 유지).

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` LLM 장(검증·교정·rescue·캐시 키·`PROMPT_VERSION`·용어집 매칭)
- `docs/reviews/optimization-e2e-review6.md` 5.2·5.3·7·8장(p17 `・`/`ー`, 번역 일관성)
- `data/outputs/opt-bench7-20261218-214213/out/translation.json` (p17 등 실제 기호 사례, 숫자 포함 문장)
- `crates/llm/src/{validate.rs,prompt.rs,client.rs,lib.rs}`, `crates/llm/tests/llm_http_mock.rs`

## Required changes
1. **Red 테스트 먼저** (네트워크 비의존):
   - `normalize_ko_text`: p17 실제 유형(`"야・・・똥・・・"`, `"좋아ー♪"`, `"우와ーー"`, `"어…"` 등) 정규화 기대값; `♪`, `♡`, `…`, `......`, 숫자, 한글, `OK/A1` 보존; 빈 문자열/기호만 안전; 멱등성(`f(f(x))==f(x)`).
   - `NumberMismatch`: jp `"3人"` ko `"세 명"`? 규칙 명확화 — 예: digit 포함 시 ko에 동일 digit 필요(수사 허용 여부는 정책으로 결정하되 회귀 테스트 표에 명시). 누락(`"3人"`→`"사람"`) 거부, 일치(`"3人"`→`"3명"`) 허용, fullwidth `３` 정규화 처리, 숫자 없는 문장 통과.
   - `GlossaryMismatch`: glossary `[{src:"美咲",dst:"미사키"}]`, jp `"美咲が来た"` ko `"미사키가 왔다"` 통과 / ko `"그녀가 왔다"` 거부(issues/교정 힌트에 `미사키` 포함); 매칭 안 된 src/빈 glossary는 미발생.
   - `PROMPT_VERSION == "v4"` 및 기존 테스트 갱신; 기존 `translate_page` mock 흐름에 정규화/검증이 통합되어 저장 ko가 정규화됨을 확인. rescue/부분재번역 힌트에 Number/Glossary 포함.
2. **구현(Green)**:
   - `validate.rs`: 정규화 헬퍼 + 새 issue variant 2개(`Display`, `offending_chars`/`issue_fix_hint`), 검증 파이프라인에 적용(정규화 후 검증). 숫자/용어집 검증은 합리적 오류만(과탐 최소화; 규칙 문서화).
   - `client.rs`/`prompt.rs`: 교정·rescue 메시지에 Number/Glossary 힌트 포함. 최종 저장 ko는 정규화된 문자열. `lib.rs`: `PROMPT_VERSION = "v4"`.
   - 시스템 프롬프트 바이트 동일 유지. 공개 API/에러 타입 시그니처 유지(enum variant 추가는 계약 갱신 예정). `crates/llm/**` 외 수정 금지, git 금지.
3. **검증**: `cargo test -p translate-jap-llm` 전체 통과(기존 119 + 신규/갱신). 오프라인으로 opt-bench7 translation.json에 정규화 규칙 적용 시 변경 영역 수/숫자·용어집 위반 수를 보고. 완료 보고: 테스트 매트릭스, 명령, Red 이름/메시지, 최종 통과/실패/무시 수, 변경 파일, 규칙 요약, 미해결/한계. `orca orchestration send --type worker_done`.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- 소유 범위: `crates/llm/**`만. 다른 크레이트/문서/루트 Cargo 금지. git 금지. Ollama 실제 호출 금지(또는 examples/retry_live_check로만 선택 실행·보고). 다른 워커가 render/ml/server 수정 중.
- 완료 시 `orca orchestration send --type worker_done` 후 턴 종료.
