# Worker: Builder-LLM-R4 — 출력 잘림(InvalidJson) 수정 + 검증 실패 재시도 강화 (TDD 필수)

## Change tier
- **핵심** (`crates/llm/**`): LLM 호출 옵션·검증 재시도 계약 변경. TDD 증거 + 코디네이터 검증 + E2E 확인 + **사람 승인(`Human-Approved:`)** 전 커밋 금지.

## Mission
최적화 후 36페이지 E2E(`data/outputs/opt-bench-20261218-180923/`)에서 LLM 검증 실패 7페이지(ChineseMix 4, InvalidJson 2, JapaneseRemains 1)가 남았다. 원인은 ① `num_predict=1024`가 큰 페이지(11~19영역, JP 340~513자)의 JSON 출력을 **중간 절단**해 균형 JSON 객체를 찾지 못함(InvalidJson p20/p26), ② 재시도 1회(temperature 0.1)가 같은 응답을 반복해 ChineseMix/JapaneseRemains가 그대로 남음. 출력 예산을 늘리고 재시도 전략을 강화해 **페이지 실패 수를 줄인다**.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` LLM 장(호출 옵션, 검증, 재시도), `docs/reviews/optimization-e2e-review.md` 3.3·4.1·6장
- `data/outputs/opt-bench-20261218-180923/run.log`의 `translation validation failed` 줄(실패 패턴: p15/18/19/20/23/25/26)
- `data/outputs/opt-bench-20261218-180923/out/translation.json` (실패 페이지 15,18,19,20,23,25,26의 regions jp/class 재현 입력)
- `crates/llm/src/{client.rs,validate.rs,lib.rs,prompt.rs}`, `crates/llm/tests/llm_http_mock.rs`

## Required changes
1. **Red 테스트 먼저** (외부 네트워크 없이 단위/HTTP mock 테스트):
   - **출력 예산**: `translate_page` 요청 payload의 `options.num_predict`가 4096 이상(상수 `DEFAULT_NUM_PREDICT=4096` 등)이어야 하며 `num_ctx=8192`는 유지. 기존 mock 테스트로 payload 검증 추가.
   - **재시도 계약**: 최초 + 최대 2회 재시도(총 3회 시도, `LlmError::Validation { attempts: 3, .. }`). 1차 재시도 temperature 0.1, 2차 재시도 temperature 0.3(다를 것). mock 테스트로 요청 순서/온도/교정 메시지 전달 확인, 최종 실패 시 attempts=3 확인. 기존 `translate_page_retry_success_...`/`retry_failure_...` 테스트를 새 계약에 맞게 갱신.
   - **교정 메시지 강화**: `build_correction_message`가 각 이슈 id/텍스트와 함께 **문제 문자 목록**을 포함하도록 테스트 추가(예: ChineseMix `"어떻든也好美......"` → `也, 好, 美`; JapaneseRemains `"ママ 최고♪"` → `マ, マ`; InvalidJson → "JSON 객체 하나만"). 이슈별 구체 지시: 한자/중국어 문자는 반드시 한국어 한글로만, 가나는 한국어 발음/의성어로, 이전 응답을 재사용하지 말 것.
   - `extract_json`/`has_japanese_kana`/`has_chinese_mix` 기존 회귀 테스트 유지.
2. **구현(Green)**:
   - `crates/llm/src/client.rs`: `DEFAULT_NUM_PREDICT`를 4096으로 상향(필요 시 입력 크기 기반 동적 상한도 가능하나 최소 1024 보장·`num_ctx` 초과 금지; 단순 상수 4096 권장). 재시도 루프를 최대 2회 재시도로 확장: attempt 1 temp 0.2(기본), retry1 temp 0.1, retry2 temp 0.3; 매 실패마다 최신 raw 응답과 이슈 목록으로 교정 메시지 구성(이전 대화 누적). 최종 실패 시 `LlmError::Validation { attempts: 3, issues, raw }`.
   - `crates/llm/src/validate.rs`: 문제 문자 목록 추출 헬퍼(공개 API 변경 없이 내부 또는 공개는 최소) 및 교정 메시지에 사용. 기존 검증 규칙(가나/한자/길이/거부/ID 집합) 유지.
   - 시스템 프롬프트(`prompt.rs`)는 바이트 동일성 유지(변경 금지). 캐시 키/공개 타입 시그니처 변경 금지. `crates/llm/**` 외 수정 금지.
3. **실제 모델 검증(선택이지만 강력 권장)**: 기존 실패 페이지 15,18,19,20,23,25,26의 입력을 새 동작으로 실제 Ollama(qwen4 모델, `localhost:11434`)에 재시도하는 `#[ignore]` 테스트 또는 `crates/llm/examples/retry_live_check.rs`를 추가해 실행하라(예: `data/outputs/opt-bench-20261218-180923/out/translation.json`에서 페이지별 regions를 읽어 `translate_page` 호출; 모델 로드로 수 분 걸릴 수 있으니 시간 초과 주의, 결과를 JSON/텍스트로 출력). 7페이지 중 몇 페이지가 성공/실패(및 시도 횟수·이슈 유형)로 바뀌었는지 기록. 실행이 불가/과도하게 느리면 미실행 사유를 기록(단위 테스트만으로도 완료 가능하나 E2E 재검증은 후속 작업에서 수행).
4. **검증**: `cargo test -p translate-jap-llm` 전체 통과(기존 58+11 → 신규 포함, 실패 0, ignored는 live만). 완료 보고에 테스트 매트릭스, 실행 명령, Red 실패 이름/메시지, 최종 통과/실패/무시 수, 실제 모델 결과(해당 시), 변경 파일, 계약 변경 요약(num_predict·재시도)을 포함해 `orca orchestration send --type worker_done`으로 제출.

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
- git 명령 금지, `unsafe` 금지, 비테스트 `unwrap()/expect()` 금지.
- 실제 Ollama 호출은 `#[ignore]`/example로만 분리하고, 실행 시 프로세스/모델 정리(`ollama stop` 불필요, keep_alive -1 정책 유지)와 소요 시간을 보고. 다른 작업(동시 워커)과 CPU/모델 경합 가능성 명시.
- 완료 시 `orca orchestration send --type worker_done`으로 보고 후 턴 종료.
