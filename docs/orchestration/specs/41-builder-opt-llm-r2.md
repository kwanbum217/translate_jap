# Worker: Builder-Opt-LLM-R2 — LLM 검증 개선 마무리 (중단된 worker 38 이어받기, TDD 필수)

## Change tier
- **핵심**: LLM 검증 규칙/재시도 메시지/응답 파싱 변경. TDD 증거 + 코디네이터 검증 + 코드/E2E 리뷰에 더해 **사람 승인** 전에는 커밋하지 않는다.

## Mission
worker 38(`ctx_f73e30f5a106`, spec `docs/orchestration/specs/38-builder-opt-llm.md`)이 OpenRouter 무료 일일 한도(429)로 작업 도중 턴이 종료되어 **작업 트리가 컴파일 불가 상태**로 남았다. 현재 변경분을 이어받아 spec 38의 요구사항을 완성하고 `cargo test -p translate-jap-llm`을 전부 통과시켜 보고하라.

### 현재 작업 트리 상태 (반드시 먼저 `git diff crates/llm`로 확인)
- 수정 파일: `crates/llm/src/validate.rs`, `crates/llm/src/lib.rs` (아직 미커밋, 다른 워커가 건드리지 않음).
- 알려진 문제:
  1. `crates/llm/src/lib.rs` 라인 ~575: `validate_accepts_json_with_prefixed_explanation` 테스트에 세미콜론 누락 + 여분의 `}`로 **컴파일 에러** (`unexpected closing delimiter`).
  2. `validate.rs`의 `find_translations_object`: `best` 변수가 미사용이고, 첫 번째 유효 JSON 객체를 바로 반환해 `"translations"` 필드를 가진 객체를 우선하지 못함. 테스트 `extract_json_prefers_translations_object`가 기대하는 동작(다중 객체 중 `translations` 포함 객체 우선)을 구현하라.
  3. `extract_fenced_json`은 문자열 **선두**의 펜스만 처리하나, 펜스 앞에 설명이 있는 경우도 `find_translations_object` 스캐너가 처리해야 한다(테스트로 보장).
  4. spec 38의 **`build_correction_message` 구체화(문제 id/문자/텍스트 + 이슈별 구체 지시)** 가 아직 미구현(`crates/llm/src/client.rs` 원본 그대로). 이 부분은 테스트를 먼저 작성(Red)한 뒤 구현하라.

## Read first
- `AGENTS.md`
- `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/orchestration/specs/38-builder-opt-llm.md` (원래 요구사항 전문)
- `docs/architecture/CONTRACT.md` LLM 장(검증 규칙, 재시도, 시스템 프롬프트 고정)
- `docs/reviews/quality-bench.md`, `data/outputs/speed-bench-20261218-155740/run.log`의 `translation validation failed` 줄
- `crates/llm/src/validate.rs`, `crates/llm/src/client.rs`, `crates/llm/src/lib.rs`, `crates/llm/src/prompt.rs` (현재 diff 포함)

## Required work (spec 38 잔여 + 컴파일 복구)
1. 컴파일 에러(위 1)와 `find_translations_object`(위 2)를 고쳐 `cargo test -p translate-jap-llm`을 실행하고 실패 테스트 목록을 확인하라. 수정 전 실패 출력(컴파일 에러/테스트 실패)을 Red 증거로 캡처.
2. `extract_json`: 설명/펜스/문자열 내 중괄호/이스케이프를 견디는 균형 스캐너. `"translations"` 키를 가진 유효 JSON 객체를 **우선** 반환(없으면 None; 일반 JSON-only는 기존대로). 중복/미사용 코드 제거.
3. `has_japanese_kana`: 음성 가나만 검출(히라가나 U+3041~3096, 가타카나 U+30A1~30FA, U+31F0~31FF, 반각 U+FF66~FF9D). `・`(U+30FB), `ー`(U+30FC), `♪`, `♡`, `…` 등 기호는 오탐 금지. 진짜 가나/반각 가나는 계속 검출. `has_chinese_mix` 기존 규칙 유지(한자+한글 25% 이상) + 로그 실패 예 회귀 테스트.
4. `build_correction_message`(client.rs): 각 이슈의 id/문제 문자·부분을 포함하고 이슈별 구체 지시(JapaneseRemains→남은 가나를 한국어 발음/의성어로, ChineseMix→한자 금지·한글만, InvalidJson→JSON 객체 하나만) 담도록 개선. **테스트 먼저 작성(Red) → 구현(Green)**. 기존 테스트/재시도 계약(최초 + 1회 재시도, temperature 0.2→0.1, max 2 attempts) 유지.
5. 시스템 프롬프트(`prompt.rs`) 바이트 동일성은 유지(변경 필요 시 `PROMPT_VERSION`/테스트 갱신하고 보고에 명시). 공개 API/에러 타입/캐시 키/호출 옵션 변경 금지.
6. `cargo test -p translate-jap-llm` 전체 통과 확인. 외부 네트워크/Ollama 호출 금지(단위 테스트만). 다른 크레이트/파일 수정 금지.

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
  1. 구현 요약(컴파일 복구·추출 알고리즘·가나 범위·교정 메시지 변경점)
  2. 테스트 매트릭스(요구사항 ↔ 테스트 이름)
  3. Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 통과 수/실패 0/무시 수)
  4. 변경 파일 목록
  5. 실제 모델/네트워크 테스트 결과(해당 시, 미실행 시 명시)
  6. 미해결/가정/블로커
- 완료 시 `orca orchestration send --type worker_done`으로 보고하고 턴 종료.
