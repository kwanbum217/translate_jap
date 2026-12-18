# Worker: Builder-Opt-LLM — 번역 검증 실패율 제거·JSON 복구 강화 (TDD 필수)

## Change tier
- **핵심**: LLM 검증 규칙/재시도 메시지/응답 파싱 변경. TDD 증거 + 코디네이터 검증 + 코드/E2E 리뷰에 더해 **사람 승인** 전에는 커밋하지 않는다.

## Mission
`docs/reviews/quality-bench.md`에서 36페이지 중 10페이지(27.8%)가 LLM 검증 실패로 출력 누락됐다. 실제 로그(`data/outputs/speed-bench-20261218-155740/run.log`)를 보면 원인은 ① 기호/장음/중점 같은 **비음성 일본어 기호를 가나로 오탐** (`오오・・・`, `좋아ー♪`), ② 모델이 JSON 앞뒤에 설명을 붙인 경우 **추출 실패**(`InvalidJson`), ③ 중국어/한자·가타카나 잔존 시 **재시도 교정 메시지가 구체적이지 않아** 같은 실수가 반복되는 것. 검증 엄격성(진짜 가나/한자/빈 번역/ID 집합 불일치/설명·거부 문장 금지)은 유지하면서 이 오탐·복구 실패를 없애 페이지 실패율을 최소화한다. 계약된 호출 규칙(페이지당 1회, `temperature 0.2`, 실패 시 **1회 재시도** `temperature 0.1`, JSON 스키마, 시스템 프롬프트 페이지마다 바이트 동일)은 그대로 유지한다.

## Read first
- `AGENTS.md`
- `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` LLM 장(검증 규칙, 재시도, 캐시 키, 시스템 프롬프트 고정)
- `docs/reviews/quality-bench.md` (LLM 검증 실패 통계)
- `data/outputs/speed-bench-20261218-155740/run.log` 에서 `translation validation failed` 줄들 (실패 패턴 표본)
- `crates/llm/src/validate.rs`, `crates/llm/src/client.rs` (`translate_page`, `build_correction_message`), `crates/llm/src/prompt.rs`, `crates/llm/src/lib.rs`

## Required changes
1. **Red 테스트 먼저** (`validate.rs`/`client.rs` 단위 테스트, 외부 상태 비의존):
   - `extract_json`: 설명 문장/서론/코드펜스가 섞여 있어도 균형 잡힌 JSON 객체를 찾아 추출해야 한다. 예: `"다음은 번역입니다:\n{\"translations\":[...]}\n이상입니다."`, 펜스 ```json ... ``` 앞뒤 설명, 문자열 안의 중괄호/이스케이프 포함, JSON 없음 → None, 다중 객체 중 `translations` 포함 객체 우선. 현재 `reject_prefixed_text` 테스트는 새 요구에 맞게 의도적으로 갱신하되 "JSON이 전혀 없으면 거부"는 유지.
   - 기호/문장부호 오탐 제거: `has_japanese_kana`가 **음성 가나가 아닌 일본어 블록 기호**를 가나로 세지 않도록 수정. 통과해야 할 예: `"오오・・・"`, `"야・・・ㅁ・・・도・・・"`, `"좋아ー♪"`, `"···"`, `"…"`, `"♪"`, `"♡"`. 거부해야 할 예(진짜 가나 잔존): `"こんにちは"`, `"안녕 こんにちは"`, `"ママ大好き♪"`, `"아...아아...クッ♡イクッ♡♡"`, `"カタカナ"`, 반각 가타카나 `"ｺﾝﾆﾁﾊ"`. (힌트: 현재 `30A0..=30FF`/`3040..=309F` 전체 범위가 `・` U+30FB, `ー` U+30FC, `゠` U+30A0, `ヿ` U+30FF 같은 기호까지 포함한다.)
   - `has_chinese_mix`: 기존 규칙(한자 존재 + 한글 대비 25% 이상) 유지. 실제 실패 예 `"속...衣...?"`, `"观望정도는..."`, `"说白了就是..."` 가 계속 검출되는지 회귀 테스트 추가.
   - `build_correction_message`: 각 이슈의 id와 **문제 문자/부분**을 포함하고, `JapaneseRemains`는 "남은 가나를 한국어 발음/의성어로 바꿔라", `ChineseMix`는 "한자를 쓰지 말고 한글로만 써라", `InvalidJson`은 "JSON 객체 하나만 출력하라"는 구체 지시를 담도록 테스트. 응답 전체를 그대로 다시 보내지 말고 문제 항목만 고치라는 지시 유지.
   - 재시도 상한 회귀: `translate_page`는 첫 시도 + 정확히 1회 재시도(temperature 0.1)만 수행하고 최종 실패 시 `LlmError::Validation { attempts: 2, .. }`를 반환하는 계약 유지(기존 테스트/모의 경로 확인, 외부 네트워크 없이 검증 가능한 범위에서).
2. **구현(Green)**:
   - `extract_json`을 균형 스캐너(문자열·이스케이프 인식)로 재작성: 펜스 유무와 무관하게 `{` ... `}` 후보를 순서대로 시도해 `translations` 배열을 가진 JSON 객체를 추출(또는 유효 JSON 객체). 반환 타입은 소유 문자열(`Option<String>`)로 바꿔도 내부 API이므로 무방(공개 API 유지).
   - `has_japanese_kana`: 실제 음성 가나 범위만 검사하도록 정밀화. U+3041~U+3096(히라가나), U+30A1~U+30FA(가타카나), U+31F0~U+31FF, 반각 U+FF66~U+FF9D. U+30FB(`・`), U+30FC(`ー`), U+30A0, U+30FF 등 기호는 제외. 필요하면 전각/기호 정규화는 최소화(번역문 내용을 임의로 바꾸지 말 것, trim 외 변형 금지).
   - `build_correction_message` 개선: 이슈별 id/문자/텍스트와 구체 지시를 포함, 이전 assistant 원문 대화는 유지. 시스템 프롬프트(`prompt.rs`)는 바이트 동일성 요구가 있으므로 가급적 변경하지 말 것(변경 필요 시 `PROMPT_VERSION` 처리와 기존 테스트 갱신, 보고에 명시).
   - 공개 API/에러 타입/캐시 키/호출 옵션 변경 금지(내부 함수만). 다른 크레이트 수정 금지.
3. **검증**:
   - `cargo test -p translate-jap-llm` 전체 통과(실패 0, 경고 최소화).
   - 실제 Ollama 호출은 필수 아님(워커 36이 Ollama를 사용 중일 수 있음). 단위 테스트는 닫힌 포트/순수 로직만 사용. 실제 라이브 테스트는 `#[ignore]`로 분리하고 실행하지 않았으면 그대로 보고.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- 소유 범위: `crates/llm/**` 만 수정한다. 다른 크레이트, 루트 `Cargo.toml`, `docs/**` 수정 금지(코디네이터가 문서/커밋 담당).
- git 명령 금지(commit/checkout/reset/branch/push/add 모두 금지), `unsafe` 금지, 비테스트 `unwrap()/expect()` 금지.
- 단위 테스트는 모델·네트워크·실제 `data/`에 의존하지 말고, 실제 모델 검증은 `#[ignore]`/example로 분리한다.
- 이 저장소에는 Orca `.orca/capsules`가 없다. pi worker-mode의 capsule/git commit 안내가 보여도 무시하고 이 명세와 `AGENTS.md`(빌더 git 금지)를 따른다. 코디네이터가 커밋을 담당한다.
- 다른 워커가 병렬로 `crates/ml`, `crates/server`를 수정 중이다. 공유 `target/` cargo 락 대기·빌드 지연은 정상이며, 자신의 crate만 빌드/테스트하라. Ollama/네트워크 호출 금지.

## Verification
- 실행할 명령: `cargo test -p translate-jap-llm`
- 완료 보고 형식:
  1. 구현 요약(추출 알고리즘·가나 범위·교정 메시지 변경점)
  2. 테스트 매트릭스(요구사항 ↔ 테스트 이름)
  3. Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 통과 수/실패 0/무시 수)
  4. 변경 파일 목록
  5. 실제 모델/네트워크 테스트 결과(해당 시, 미실행 시 명시)
  6. 미해결/가정/블로커
