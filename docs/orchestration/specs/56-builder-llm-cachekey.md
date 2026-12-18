# Worker: Builder-LLM-CacheKey — 번역 캐시 키 안정화(웜 재실행 50배) + 한자 잔존 검증 강화 (TDD 필수)

## Change tier
- **핵심** (`crates/llm/**`): 번역 캐시 키 계약·검증 규칙 변경. TDD 증거 + 코디네이터 검증 + E2E 확인 + **사람 승인(`Human-Approved:`)** 전 커밋 금지.

## Mission
최종 E2E(`docs/reviews/optimization-e2e-review4.md` 4.3·7.1·9·10장)에 따르면:
1. **웜 재실행 50배 미달(88.94s, 기준선 대비 16배)의 주원인**은 `llm::cache_key`가 직전 페이지 한국어 문맥(`input.previous`) 해시를 포함해 실행마다/중첩(window) 타이밍에 따라 키가 흔들리는 것입니다(웜 캐시 히트 19/35, 16 미스 → 재번역·연쇄 실패). **캐시 키를 안정화**(직전 문맥 제외)해 동일 입력의 웜 재실행에서 모든 페이지가 캐시 히트(translate≈0)하도록 하라. `previous` 문맥은 프롬프트 품질을 위해 그대로 유지하되 **캐시 키에서만 제외**한다.
2. **검증을 통과한 번역문에 한자 잔존 6영역**이 있었다(p6 `going给出的情况下`, p14 `人来人往`, p19 `效`, p22 `想起来`, p30 `俩` 등). 현재 `has_chinese_mix`는 한자 수가 한글의 25% 이상일 때만 잡아 긴 문장 속 한자 단어를 통과시킨다. 계약을 **한자(CJK Unified) 1자 이상이면 `ChineseMix` 거부**로 강화하라(가나 잔존 규칙·공백/기호/숫자/라틴 처리는 유지).

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` LLM 장(캐시 키, 검증 규칙, rescue)
- `docs/reviews/optimization-e2e-review4.md` 4.3·7.1·9·10장, `docs/qa/optimization-e2e-data4.md`
- `data/outputs/opt-bench5-20261218-200700/out/translation.json` (한자 잔존 영역 실제 문자열)
- `crates/llm/src/prompt.rs` (`cache_key`, `PROMPT_VERSION`, system prompt), `crates/llm/src/validate.rs` (`has_chinese_mix`, `is_cjk_unified`, 검증 테스트), `crates/llm/src/client.rs` (rescue 로깅 위치), `crates/llm/tests/llm_http_mock.rs`, `crates/llm/examples/retry_live_check.rs`

## Required changes
1. **Red 테스트 먼저** (`crates/llm/**`, 네트워크 비의존):
   - **cache_key 안정성**: 동일 regions(id/jp/class)·glossary·model인데 `previous`만 다른 두 `PageInput`의 `cache_key`가 **동일**해야 한다(현재는 달라 실패할 것). 반대로 model/regions jp/class/id/glossary/PROMPT_VERSION이 다르면 키가 달라야 한다(기존 결정성 테스트 유지·갱신). `previous`는 프롬프트 메시지에는 계속 포함되는지 회귀 확인(`build_messages` 테스트).
   - **한자 검증 강화**: review4 실제 잔존 문자열 예 `"올해는 아버지인 키토 씨가 일 때문에 못 데려going给出的情况下... 그래서 이번엔 대신 데려줄 수 있을까... 인데..."`, `"이렇게 거리 위에 서서 축제의人来人往을 바라보는 것도"`, `"암퇘지가效했나♪"`, `"키도 집의 아내, 머리 짧아진 애俩의 엄마...!"`, `"…想起来하니까 화가 나네…"` 가 모두 `ChineseMix`로 거부되어야 한다(현재 통과 → Red). 순수 한글 문장(숫자/라틴 `33`, `A1`, `♪`, `♡`, `…`, `・・・`, `ー` 포함)은 계속 허용. 기존 `has_chinese_mix` 25% 임계 테스트는 새 계약(한자 ≥1자 거부)에 맞게 갱신하고 근거 보고.
   - **rescue 로깅**: rescue 시작/성공/실패 시 `tracing` 로그(예: `info!(page?=없음, id, attempt, calls, "llm rescue ...")` — llm crate는 page_idx를 모르므로 id/attempt/성공여부만)를 남기도록 테스트 가능한 구조(로그 자체 검증은 선택; 코드/문서화로). 로그 추가가 기존 동작/성능을 바꾸지 않도록.
   - 기존 테스트(인용/부분재번역/rescue/예산/온도/추출/가나) 회귀 유지.
2. **구현(Green)**:
   - `prompt.rs::cache_key`: `context_hash`(previous) 의존 제거. `translation_cache_key` 시그니처/형식은 유지하되 context 재료를 고정값(예: 빈 문자열)으로 넘기거나 함수 인자를 제거(공개 API 최소 변경; `translate_jap_core::translation_cache_key` 시그니처는 유지하려면 빈/고정 상수 해시 전달). 캐시 키 충돌 없음(regions/glossary/model/prompt 포함 유지). `PROMPT_VERSION`/system prompt 바이트 변경 금지.
   - `validate.rs::has_chinese_mix`: `hanja >= 1`이면 true(한글 유무 무관). `offending_chars`/교정 메시지가 한자 목록을 그대로 뽑도록 유지. 기존 길이/가나/빈/거부/ID 규칙 변경 금지.
   - `client.rs`: rescue 로그 추가(과도한 스팸 금지: rescue 호출당 1줄 수준).
   - 공개 API/에러 타입 시그니처 유지(내부 변경만). `crates/llm/**` 외 수정 금지, git 금지.
3. **라이브 검증(권장, 시간 허용 시)**: `RETRY_CHECK_PAGES=<관련 idx> timeout 280 cargo run -q -p translate-jap-llm --example retry_live_check` (예: residual 페이지 0-based 5,13,18,21,29 또는 일부)로 강화된 한자 검증에서도 rescue 포함 성공하는지·지연을 측정 기록. 오래 걸리면 분할 실행/생략 사유 명시.
4. **검증**: `cargo test -p translate-jap-llm` 전체 통과(실패 0). 보고에 테스트 매트릭스, 실행 명령, Red 테스트 이름/실패 메시지, 최종 통과/실패/무시 수, 라이브 결과(해당 시), 변경 파일, 계약 변경 요약(cache_key previous 제외·한자 1자 거부·rescue 로그)을 포함해 `orca orchestration send --type worker_done`으로 제출 후 턴 종료.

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
- git 명령 금지, `unsafe` 금지, 비테스트 `unwrap()/expect()` 금지. 실제 Ollama는 `examples/retry_live_check.rs`로만(실행 시 시간·결과 기록).
- 완료 시 `orca orchestration send --type worker_done`으로 보고 후 턴 종료.
