# Worker: Builder-LLM-Rescue — 재시도 고집 실패 해소: id별 초소형 재번역(rescue)으로 실패 페이지 0 목표 (TDD 필수)

## Change tier
- **핵심** (`crates/llm/**`): LLM 재시도/검증 흐름 계약 확장. TDD 증거 + 코디네이터 검증 + E2E 확인 + **사람 승인(`Human-Approved:`)** 전 커밋 금지.

## Mission
최종 E2E(`docs/reviews/optimization-e2e-review3.md` 5·6.1·8장)에서 실패 5페이지(8,11,14,16,19)가 남았다. 이 중 p8(`장买东西를...`), p11(`자, 다음这里是...♪`), p16(`相当 있는 데...`)는 부분 재번역 요청에서도 **모델이 같은 잘못된 문자열을 반복 반환**해 실패한다. p14(`祭り`/`来往`/`眺め`), p19(`効いたか`/`なんて`/`ヘ...`)도 가나/한자가 반복된다. 이미 유효한 id는 유지되고 있으므로, **3회 시도 후 남은 문제 id에 대해 페이지 컨텍스트 없는 초소형 단일 id 재번역(rescue)** 을 온도 변화와 강한 금지 지시로 수행해 병합하라. 목표: 실패 페이지 수 5 → 0~1, 추가 지연은 실패 페이지에만 소규모(초소형 프롬프트)로 한정.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` LLM 장(부분 재번역/재시도), `docs/reviews/optimization-e2e-review3.md` 5·6.1·8장
- `data/outputs/opt-bench4-20261218-193158/run.log`의 `translation validation failed` 줄들(실패 id·문자열·3회 반복 패턴)
- `data/outputs/opt-bench4-20261218-193158/out/translation.json` (실패 페이지들의 regions jp/class)
- `crates/llm/src/{client.rs,validate.rs,lib.rs,prompt.rs}`, `crates/llm/tests/llm_http_mock.rs`, `crates/llm/examples/retry_live_check.rs`

## Required changes
1. **Red 테스트 먼저** (`crates/llm/**`, 외부 네트워크 없는 mock/단위 테스트):
   - **rescue 트리거**: 페이지 3회 시도(1차 전체 + 부분 재번역 2회) 후에도 문제 id가 남으면, 각 남은 id에 대해 **단일 id 전용 최소 프롬프트**(같은 고정 시스템 프롬프트 바이트 유지 + 해당 id의 jp/class + 이전 잘못된 ko + 문제 문자/금지 지시 + "이전과 다른 새 번역" 요구; 다른 페이지/영역/previous_context 미포함; 응답 JSON은 해당 id 1개만)를 최대 2회(온도 예: 0.5 → 0.7, 서로 다르게) 시도한다. mock 테스트로 rescue 요청 payload가 해당 id만 포함하고 온도가 다른지, 그리고 성공 시 전체 translations(입력 순서)에 병합됨을 단언.
   - **rescue 성공/부분 성공/실패**: rescue 1차 성공 → Ok(전체 번역, attempts 계약 명확화); 1차 실패·2차 성공 → Ok; 2회 모두 실패 → `LlmError::Validation { attempts: 3(페이지 시도 계약 유지), issues(남은 것), raw }`; 여러 남은 id 중 일부만 rescue 성공하고 일부 실패 → 실패면 오류(부분 반환 없음; 최종 성공은 모든 id 유효일 때만).
   - **호출 상한/비용**: rescue 호출 수 상한(예: 남은 id당 2회, 페이지당 전체 rescue 8회 상한 등 합리적) 및 모든 id가 이미 유효하면 rescue 호출 0회. mock 요청 카운트로 검증.
   - **기존 흐름 회귀**: 첫 시도 성공(attempts=1), 부분 재번역 성공(attempts=2/3), 2회 연속 동일 오류 응답, InvalidJson 전체 교정 폴백, 예산 4096·온도 0.2/0.1/0.3, `TranslateOutcome.translations` 순서·계약 유지. 시스템 프롬프트(`prompt.rs`의 system prompt)는 바이트 동일 유지(변경 금지; rescue는 user 메시지에만 추가 지시).
   - 구현을 그대로 베낀 무의미 테스트 금지.
2. **구현(Green)**:
   - `client.rs`에 rescue 루프 추가: 페이지 3회 실패 후 남은 invalid id 목록에 대해 단일 id 최소 메시지(`build_rescue_messages` 등)로 번역→해당 id만 검증(기존 `validate_region` 규칙 재사용/공유)→성공 시 병합. 온도 0.5/0.7, `num_predict` 예산은 기존 floor 4096 유지(설정/config 계약 변경 금지) 또는 단일 id는 더 작아도 안전하나 기존 contract의 max(config,4096) 유지 권장. `LlmError::Validation`/`TranslateOutcome` 필드·`attempts` 의미는 기존 페이지 시도(1..=3) 유지하고 rescue는 내부 호출로 처리(보고에 명시).
   - 공개 API/에러 타입 변경 금지(내부 헬퍼 추가). `crates/llm/**` 외 수정 금지. git 금지.
3. **실제 모델 라이브 검증(권장)**: `RETRY_CHECK_PAGES=7,10,13,15,18 timeout 280 cargo run -q -p translate-jap-llm --example retry_live_check` (0-based idx; 이전 실패 5p) 또는 페이지별 분할 실행으로 rescue 포함 시도 수·성공/실패·지연을 측정하고 기록. Ollama qwen4-35B 사용(현재 적재 상태). 실행 결과가 좋으면 p8/p11/p16의 반복 문자열이 해소됐는지 구체 인용.
4. **검증**: `cargo test -p translate-jap-llm` 전체 통과(실패 0). 보고에 테스트 매트릭스, 실행 명령, Red 테스트 이름/실패 메시지, 최종 통과/실패/무시 수, 라이브 결과(페이지별 성공/실패·호출 수·시간), 변경 파일, 계약 변경 요약을 포함해 `orca orchestration send --type worker_done`으로 제출 후 턴 종료.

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
- 실제 Ollama 호출은 `examples/retry_live_check.rs`로만(측정 결과 보고, keep_alive -1 유지). 다른 워커와 CPU/모델 경합 가능성 명시.
- 완료 시 `orca orchestration send --type worker_done`으로 보고 후 턴 종료.
