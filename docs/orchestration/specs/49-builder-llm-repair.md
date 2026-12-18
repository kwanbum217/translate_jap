# Worker: Builder-LLM-Repair — 실패 영역만 부분 재번역 병합 + translate 지연/실패 안정화 (TDD 필수)

## Change tier
- **핵심**: LLM 재시도/검증 흐름 계약 변경. TDD 증거 + 코디네이터 검증 + E2E 확인 + **사람 승인(`Human-Approved:`)** 전 커밋 금지.

## Mission
최종 E2E(`docs/reviews/optimization-e2e-review2.md`)에서 translate 합계가 379.1s(전체의 82%)로 최대 병목이고, 재시도 24회·최종 실패 5페이지(4,6,14,19,24)가 남았다. 실패 원인은 대부분 일부 id의 한자/중국어 혼입(ChineseMix)이나 가나 잔존(JapaneseRemains)인데, 현재는 **페이지 전체 JSON을 다시 생성**하므로 느리고 다른 정상 id까지 새로 틀릴 위험이 크다. **첫 시도에서 유효한 번역은 유지하고, 문제 id만 부분 재번역해 병합**하는 방식으로 재시도 비용을 줄이고 성공률을 높여라. 검증 엄격성(가나/한자/빈 번역/ID 집합/길이/거부/설명 문장 금지)은 낮추지 않는다.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` LLM 장(호출 옵션, 검증, 재시도), `docs/reviews/optimization-e2e-review2.md` 4~6·8장
- `data/outputs/opt-bench3-20261218-184752/run.log`의 `translation validation failed` 줄들(24회 재시도·최종 실패 5p의 실제 이슈/문자)
- `data/outputs/opt-bench3-20261218-184752/out/translation.json` (실패/재시도 페이지의 regions jp/class)
- `crates/llm/src/{client.rs,validate.rs,lib.rs,prompt.rs}`, `crates/llm/tests/llm_http_mock.rs`, `crates/llm/examples/retry_live_check.rs`

## Required changes
1. **Red 테스트 먼저** (`crates/llm/**`, 외부 네트워크 없는 단위/mock 테스트):
   - **부분 재번역 병합 흐름**: 페이지 3개 id 중 1개만 `ChineseMix`/`JapaneseRemains`로 실패(2개는 유효)하면, 2번째 요청은 **문제 id(들)의 원문/이전 잘못된 번역 + 간결한 규칙/교정 메시지**만 담고(정상 id 원문 반복 최소화), 응답은 문제 id만 담은 JSON `{"translations":[{"id":..,"ko":..}]}`. 병합 후 전체 id 집합/검증을 통과하면 `Ok(TranslateOutcome { translations(전체, 입력 순서), attempts: 2, .. })`. Mock 서버로 2번째 요청 payload(메시지 내용, 포함/제외 id)와 병합 결과를 단언하는 테스트 작성.
   - **재시도 2회(총 3회)**: 부분 재번역이 또 실패하면 3번째 요청(문제 id만, temp 0.3) → 성공 시 attempts=3; 3번째도 실패면 `LlmError::Validation { attempts: 3, issues(남은 문제), raw }`.
   - **InvalidJson/파싱 불가 첫 응답**: 유지할 유효 id가 없으므로 기존처럼 **전체 페이지 교정 재시도**로 폴백(부분 재번역 불가). mock 테스트로 폴백 경로 검증.
   - **MissingId/추가/중복 이슈**: 첫 응답이 JSON은 유효하나 일부 id 누락/추가/중복이면, 유효하게 파싱된 id 중 타당한 것은 유지하고 문제 id만 부분 재번역(또는 누락 id만)하도록 일관 설계; 테스트로 보장.
   - **부분 재번역 응답 검증**: 부분 응답에 요청한 id가 없거나 빈 번역/가나/한자면 실패 처리(그 id는 여전히 문제). 부분 응답에 요청하지 않은 id가 추가로 오면 무시하거나 오류 처리 일관 정의.
   - 기존 회귀 테스트(`extract_json`, 가나/한자/길이/거부/ID, budget 4096, temp 0.2/0.1/0.3, 첫 시도 성공 attempts=1)는 유지·갱신. 구현을 그대로 베낀 무의미 테스트 금지.
2. **구현(Green)**:
   - `translate_page`: 시도1 전체 페이지 → 검증 실패 시 남은 문제 id 목록으로 부분 재번역 요청 구성/검증/병합 루프(최대 3회 시도, 온도 0.2 → 0.1 → 0.3, `num_predict` floor 4096·num_ctx 상한 유지). 첫 응답에서 유효 id가 하나도 없거나(InvalidJson 등) 부분 재번역이 불가하면 전체 페이지 교정 재시도로 폴백. 최종 `TranslateOutcome.translations`는 입력 id 순서와 정확히 일치(빠진 id 없음). `TranslateOutcome.raw`/`usage` 계약은 기존 의미(마지막 응답/시도 정보) 유지, 필요 시 `usage`는 마지막 응답.
   - 공개 API/에러 타입 시그니처 유지(내부 헬퍼 추가 자유). 시스템 프롬프트(`prompt.rs`) 바이트 동일성 유지. 캐시 키 변경 금지.
   - `crates/llm/**` 외 수정 금지.
3. **실제 모델 라이브 검증(권장)**: `RETRY_CHECK_PAGES=4,6,14,19,24 timeout 280 cargo run -q -p translate-jap-llm --example retry_live_check` (기존 example 활용/확장; 필요 시 2-3회 분할)로 실패 5페이지의 시도 수·성공/실패·지연을 측정하고 이전 E2E(전체 페이지 재시도, 12~55s/시도) 대비 변화를 기록. Ollama qwen4-35B 사용 중 상태. 실행 불가 시 사유 기록.
4. **검증**: `cargo test -p translate-jap-llm` 전체 통과(실패 0). 완료 보고에 테스트 매트릭스, 실행 명령, Red 실패 이름/메시지, 최종 통과/실패/무시 수, 라이브 결과(시도 수·시간·성공/실패), 변경 파일, 계약 변경 요약(부분 재번역 병합)을 포함해 `orca orchestration send --type worker_done`으로 제출 후 턴 종료.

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
- 실제 Ollama 호출은 `examples/retry_live_check.rs`로만 사용(측정 결과 보고, keep_alive -1 유지). 다른 워커와 CPU/모델 경합 가능성 명시.
- 완료 시 `orca orchestration send --type worker_done`으로 보고 후 턴 종료.
