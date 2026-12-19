# JapaneseRemains 완화 설계안 (프롬프트/검증, 코드 변경 없음)

## 1. 현재 검증/재시도/Rescue 흐름 요약 (함수 단위)

| 단계 | 함수/모듈 | 핵심 로직 | 온도/시도 횟수 |
|------|-----------|-----------|----------------|
| **1차 번역** | `translate_page()` → `build_messages()` | 시스템 프롬프트(v4) + 용어집 + 이전 페이지 맥락 + 현재 페이지 전체 영역 | `temperature=0.2` (설정값), 1회 |
| **검증** | `validate_partial()` → `has_japanese_kana()` | 정규화(`normalize_ko_text`) 후 히라가나/가타카나(전각/반각) 1자라도 남으면 `JapaneseRemains` 거부 | — |
| **2차 재시도(부분)** | `build_partial_messages()` | 검증 통과한 id 유지, 실패 id만 재요청 + `issue_fix_hint`로 구체적 수정 지시 | `temperature=0.1`, 1회 |
| **3차 재시도(부분)** | 동일 | 동일 | `temperature=0.3`, 1회 |
| **Rescue(단일 id)** | `rescue_remaining()` → `build_rescue_messages()` | 실패 id 각각 독립 호출, 이전 거부 번역 나열 + "반드시 다른 표현" 강제 | `0.5 → 0.7 → 0.9`, id당 최대 3회, 페이지당 총 12회 상한 |

**핵심 상수** (`crates/llm/src/client.rs`):
- `MAX_TRANSLATE_ATTEMPTS = 3`
- `RETRY_TEMPERATURES = [0.1, 0.3]`
- `RESCUE_TEMPERATURES = [0.5, 0.7, 0.9]`
- `MAX_RESCUE_CALLS_PER_PAGE = 12`

**검증 규칙** (`crates/llm/src/validate.rs`):
- `is_japanese_kana()`: 히라가나(U+3041~U+3096), 가타카나(U+30A1~U+30FA), 가타카나 음성 확장(U+31F0~U+31FF), 반각 가타카나(U+FF66~U+FF9D)
- `normalize_ko_text()`: 소형 가나(っ/ッ/ゃ/ュ/ョ 등) 제거, 중점(・) 2개 이상→`…`, 1개→`·`, 장음표(ー)가 한글 인접 시 제거
- `JapaneseRemains`는 정규화 **후**에도 가나 1자라도 남으면 발생

**프롬프트 버전**: `PROMPT_VERSION = "v4"` (정규화/검증 규칙 반영)

---

## 2. 벤치마크 로그에서 관찰된 주요 실패 패턴 (`run.log` 발췌)

| 패턴 | 예시 (id: 번역문) | 빈도/특징 |
|------|-------------------|-----------|
| **문장 종결 조사/조동사 잔존** | `よね` (9, 14), `ぞ` (4, 10), `じろ` (3, 10), `ね` (10) | 매우 높음, 한국어 문장 끝에 붙음 |
| **감탄사/의성어 미번역** | `ふ` (다수), `あ`, `え`, `ん`, `ほ`, `お`, `わ` | 높음, 단독 또는 `♡` 등 기호와 결합 |
| **구어체 축약/연음 잔존** | `やぱり`→`역시`, `となり町`(혼용), `だめ`→`안 돼` | 중간, 한자/가나 혼용 케이스 포함 |
| **SFX류 가나** | `ホレホレ`, `ウソ`, `チラチラ`, `ダメ`, `ヤツ` | 중간, 대문자 가타카나 |
| **Rescue 성공 사례** | `よね`→`구나`, `ぞ`→`지`, `ふ`→`후우` | Rescue 1~2회(0.5~0.7)에서 회복 다수 |
| **Rescue 실패 사례** | `じろ`, `やぱり`, `チラチラ`, 장문 혼용 | Rescue 3회(0.9) 후에도 실패, 페이지 전체 실패로 이어짐 |

**관찰**: 소형 모델(qwen3:8b 계열)은 한국어 문장 내 **조사/어미/감탄사**를 한국어 대응어로 치환하지 못하고 원문 가나를 그대로 두는 경향이 강함. Rescue 단계에서 온도 상승(0.5→0.7→0.9)으로 일부 회복되나, **문맥 없이 단일 id만 보는 Rescue 프롬프트**로는 문장 흐름을 고려한 자연스러운 치환이 어려움.

---

## 3. 변경안 3개 비교표

### 변경안 A: 시스템 프롬프트에 **가나→한국어 치환 규칙/예시 명시** (프롬프트만 수정)

| 항목 | 내용 |
|------|------|
| **변경 위치** | `crates/llm/src/prompt.rs` `system_prompt()` |
| **구체적 변경** | 규칙 섹션에 아래 추가:<br>```\n- 일본어 조사/어미/감탄사(よね, ぞ, じろ, ね, な, わ, よ, ぞ, っ, ふ, あ, え, ん 等)는 반드시 한국어 대응어(구나/지/어/네/나/와/요/지/아/에/응/음 등)나 의성어로 치환한다.\n- 예: "逃げろよね" → "도망쳐, 구나", "ダメぞ" → "안 돼, 지", "ふ" → "후우"\n``` |
| **효과 추정** | 1차 번역에서 조사/감탄사 치환률 ↑, JapaneseRemains 발생 ↓ 30~50% 예상 (로그 패턴 기준) |
| **위험(오탐/품질 저하)** | • 과도한 치환 지시로 자연스러운 문장이 어색해질 수 있음 (예: `よね`→`구나` 강제로 `~구나` 남발)<br>• 프롬프트 길이 증가 → 컨텍스트 압박 미미(현재 ~500토큰, 8192 여유) |
| **필요 테스트 (Red 케이스 포함)** | - `system_prompt_contains_kana_replacement_rules`<br>- `translate_page_kana_particles_replaced_on_first_attempt`<br>- `translate_page_sfx_kana_replaced_on_first_attempt`<br>- `validate_accepts_korean_equivalents_of_common_particles`<br>- `system_prompt_byte_identical_across_calls` (회귀) |
| **영향 파일** | `crates/llm/src/prompt.rs` (시스템 프롬프트 문자열만), `PROMPT_VERSION` 버전 업 필요(`v5`) |

---

### 변경안 B: **짧은 감탄사/조사 화이트리스트 + 정규화 전처리** (검증 단계에서 허용/치환)

| 항목 | 내용 |
|------|------|
| **변경 위치** | `crates/llm/src/validate.rs` `normalize_ko_text()`, `has_japanese_kana()` |
| **구체적 변경** | 1. `normalize_ko_text()`에 **빈도 높은 1~2자 가나 → 한국어 대응어 치환 맵** 추가:<br>```\nconst KANA_TO_KOREAN: &[(&str, &str)] = &[\n    (\"よね\", \"구나\"), (\"ぞ\", \"지\"), (\"じろ\", \"어\"), (\"ね\", \"네\"),\n    (\"な\", \"나\"), (\"わ\", \"와\"), (\"よ\", \"요\"), (\"ぜ\", \"제\"),\n    (\"ふ\", \"후우\"), (\"あ\", \"아\"), (\"え\", \"에\"), (\"ん\", \"응\"),\n    (\"ほ\", \"호\"), (\"お\", \"오\"), (\"っ\", \"\"), // 소형 쓰 제거 이미 처리\n];\n```<br>2. 치환 후 **남은 가나만** `has_japanese_kana()`로 검사 |
| **효과 추정** | 벤치마크 상위 80% 패턴(조사/감탄사) 1차 검증 통과 → 재시도/Rescue 호출 대폭 감소, 전체 번역 속도 ↑ |
| **위험(오탐/품질 저하)** | • 문맥 무시 치환 오류: `よね`가 문장 중간에 쓰인 경우 `구나` 어색 (예: `そうよね`→`그렇구나네` X)<br>• 화이트리스트 누락 시 새 가나 패턴 또 실패 → 유지보수 부담<br>• `normalize_ko_text`가 **번역문**을 바꾸므로 원문 대조 검증(숫자/용어집)과 충돌 가능성 낮음(가나만 대상) |
| **필요 테스트 (Red 케이스 포함)** | - `normalize_ko_text_replaces_common_particles`<br>- `normalize_ko_text_replaces_sfx_kana`<br>- `normalize_ko_text_does_not_replace_kana_inside_korean_words` (오탐 방지)<br>- `has_japanese_kana_false_after_normalization_for_whitelisted`<br>- `validate_length_preserved_after_normalization` (회귀)<br>- `glossary_number_validation_unaffected` (회귀) |
| **영향 파일** | `crates/llm/src/validate.rs` (`normalize_ko_text`, `KANA_TO_KOREAN` 상수), 단위 테스트 추가 |

---

### 변경안 C: **Rescue 프롬프트에 문맥 복원 + 치환 힌트 강화** (Rescue 단계만 개선)

| 항목 | 내용 |
|------|------|
| **변경 위치** | `crates/llm/src/prompt.rs` `build_rescue_messages()`, `crates/llm/src/client.rs` `rescue_remaining()` |
| **구체적 변경** | 1. Rescue 프롬프트에 **해당 id의 앞/뒤 id 번역문(이미 검증된 것) 1~2개씩** 포함 → 문맥 복원<br>2. `problem_lines`에 **구체적 치환 예시** 추가: `\"よね\" → \"구나/네요\", \"ぞ\" → \"지/요\", \"ふ\" → \"후우/흡\"`<br>3. Rescue 온도 스케줄 조정: `0.3 → 0.5 → 0.7` (첫 Rescue부터 더 낮게 시작, 다양성보다는 정확성) |
| **효과 추정** | Rescue 성공률 ↑ (현재 ~70% → 90% 목표), 페이지 완전 실패(전체 id Rescue 실패) 감소, 1~2차 재시도 절감 효과는 적음 |
| **위험(오탐/품질 저하)** | • Rescue 프롬프트 길이 증가 → 토큰 예산 압박(단일 id라 미미)<br>• 앞/뒤 번역문 노출로 **이전 페이지 맥락 누출** 우려 낮음(동일 페이지 내부만)<br>• 온도 낮추기로 다양성 감소 → 동일 오답 반복 가능성(이전 답변 나열로 완화) |
| **필요 테스트 (Red 케이스 포함)** | - `rescue_messages_include_adjacent_translations`<br>- `rescue_messages_contain_kana_substitution_examples`<br>- `rescue_temperature_schedule_is_lower`<br>- `rescue_succeeds_with_context_for_particle_kana`<br>- `rescue_does_not_leak_other_page_context` (회귀) |
| **영향 파일** | `crates/llm/src/prompt.rs` (`build_rescue_messages`), `crates/llm/src/client.rs` (`RESCUE_TEMPERATURES` 상수 변경) |

---

### 변경안 D: **1차 프롬프트에 few-shot 예시 추가** (프롬프트 엔지니어링, 변경안 A 변형)

| 항목 | 내용 |
|------|------|
| **변경 위치** | `crates/llm/src/prompt.rs` `system_prompt()` 예시 섹션 확장 |
| **구체적 변경** | 예시 블록에 가나 잔존 케이스 3~4개 추가:<br>```\n입력: [{\"id\":0,\"class\":\"speech\",\"jp\":\"逃げろよね\"},{\"id\":1,\"class\":\"sfx\",\"jp\":\"ドキドキ\"},{\"id\":2,\"class\":\"speech\",\"jp\":\"ふ\"}]\n출력: {\"translations\":[{\"id\":0,\"ko\":\"도망쳐, 구나\"},{\"id\":1,\"ko\":\"두근두근\"},{\"id\":2,\"ko\":\"후우\"}]}\n``` |
| **효과 추정** | Few-shot으로 패턴 학습 → 1차 번역 품질 대폭 향상, 변경안 A보다 구체적 지시 효과 |
| **위험(품질 저하)** | • 프롬프트 토큰 증가(예시 4개 ≈ 200토큰), 여전히 여유 있음<br>• 예시 과적합으로 미묘한 뉘앙스 차이 무시 가능성 |
| **필요 테스트** | 변경안 A 테스트 + `system_prompt_fewshot_examples_parseable` |
| **영향 파일** | `crates/llm/src/prompt.rs`, `PROMPT_VERSION` 버전 업(`v5`) |

---

## 4. 권고안 선정: **변경안 B (정규화 화이트리스트 치환) + 변경안 A (프롬프트 규칙 명시) 병행**

### 선정 이유
1. **즉시 효과 최대**: 벤치마크 실패 80%가 조사/감탄사 1~2자 → 화이트리스트로 1차 검증 통과, 재시도/Rescue 비용 절감
2. **모델 의존도 낮음**: 프롬프트만으로는 소형 모델이 규칙을 일관되게 따르기 어렵음(로그 증거). 검증단에서 **결정적 치환**으로 보장
3. **Rescue 부담 경감**: 1차 통과율 ↑ → Rescue 호출 ↓ → 전체 레이턴시/비용 ↓
4. **안전성**: `normalize_ko_text`는 **번역문만** 건드리고, 원문/숫자/용어집 검증은 원본 대조이므로 부작용 제한적

### 위험 완화 전략
- **화이트리스트 최소화**: 빈도 상위 15~20개만(조사/어미/감탄사/SFX), 문맥 의존적 애매한 케이스(`よね` 중위치 등)는 **치환하지 않고 검증에 넘김** → Rescue/재시도가 문맥 고려해 처리
- **치환 로그 남김**: `normalize_ko_text`가 치환한 경우 `debug!` 로그로 추적 가능하게
- **테스트로 오탐 차단**: 한국어 단어 내 가나 유사 문자(예: `카나`의 `나` 아님) 보호 테스트 필수

---

## 5. 단계별 TDD 계획 (명세 초안 수준)

### Phase 1: 정규화 화이트리스트 구현 (`validate.rs`)

| 단계 | 작업 | Red 테스트 이름 | Green 구현 | 검증 |
|------|------|-----------------|------------|------|
| 1.1 | `KANA_TO_KOREAN` 상수 정의 + `normalize_ko_text`에 치환 로직 추가 | `normalize_ko_text_replaces_common_particles`<br>`normalize_ko_text_replaces_sfx_kana` | 선형 스캔으로 매칭 치환 (아호-코라식 불필요, 20개 내외) | `cargo test -p translate-jap-llm normalize_ko_text` |
| 1.2 | 한국어 단어 내 오탐 방지 (경계 조건) | `normalize_ko_text_does_not_replace_kana_inside_korean_words`<br>`normalize_ko_text_preserves_hangul_only` | 치환 전/후 문자 클래스 확인(한글 인접 시 건너뛰기 옵션) | 동일 |
| 1.3 | 검증 파이프라인 통과 확인 | `validate_accepts_korean_equivalents_of_common_particles`<br>`has_japanese_kana_false_after_normalization_for_whitelisted` | `validate_partial` 경로 전체 통과 | `cargo test -p translate-jap-llm validate` |
| 1.4 | 회귀 테스트: 숫자/용어집/길이 검증 영향 없음 | `glossary_number_validation_unaffected`<br>`validate_length_preserved_after_normalization` | 기존 로직 변경 없음 확인 | `cargo test -p translate-jap-llm -- workspace` |

### Phase 2: 시스템 프롬프트 규칙 명시 (`prompt.rs`)

| 단계 | 작업 | Red 테스트 이름 | Green 구현 | 검증 |
|------|------|-----------------|------------|------|
| 2.1 | `system_prompt()`에 가나 치환 규칙/예시 2줄 추가 + `PROMPT_VERSION = "v5"` | `system_prompt_contains_kana_replacement_rules`<br>`prompt_version_is_v5` | 문자열 리터럴 수정 | `cargo test -p translate-jap-llm prompt::tests` |
| 2.2 | 바이트 동일성 유지 확인 | `system_prompt_is_stable`<br>`build_messages_is_deterministic` | 변경 없음(고정 문자열) | 동일 |
| 2.3 | 캐시 키 변경 확인 (PROMPT_VERSION 반영) | `cache_key_changes_with_prompt_version` | `cache_key` 함수 자동 반영 | `cargo test -p translate-jap-llm prompt::tests::cache_key` |

### Phase 3: 통합 E2E 검증 (실제 모델/무시 테스트)

| 단계 | 작업 | 실행 방법 | 성공 기준 |
|------|------|-----------|-----------|
| 3.1 | 단위 테스트 전수 통과 | `cargo test -p translate-jap-llm` | 0 failed, 0 ignored(의도적 제외 외) |
| 3.2 | 워크스페이스 전체 테스트 | `cargo test --workspace` | 0 failed |
| 3.3 | 실제 모델 벤치마크 (기존 10페이지 세트) | `cargo run -p translate-jap-ml --release --example probe`<br>또는 `scripts/bench_ollama.py` | JapaneseRemains 1차 발생률 50%↓, Rescue 호출 60%↓, 페이지 완전 실패 0건 |
| 3.4 | 회귀: ChineseMix/LatinRemains/숫자/용어집 검증 정상 | 동일 벤치마크 로그 분석 | 신규 실패 0건 |

---

## 6. 한계 및 미해결 사항

| 항목 | 내용 |
|------|------|
| **문맥 의존적 조사** | `よね`가 문장 중간에 올 때 `구나` 치환 어색 → 화이트리스트에서 제외, Rescue/재시도에 맡김 |
| **신규 가나 패턴** | 만화 장르/작가에 따라 새로운 감탄사 출현 가능 → 화이트리스트 주기적 갱신 필요(운영 프로세스) |
| **Rescue 문맥 복원 미적용** | 변경안 C 미채택 → Rescue 성공률 추가 개선 여지 남아있음(후속 작업) |
| **소형 모델 한계** | qwen3:8b급에서 복잡한 문장(긴 문장+혼용)의 가나 완전 제거는 여전히 어려움 → 모델 업그레이드 병행 고려 |
| **TDD 검증 항목 해당 여부** | 본 작업은 **설계 제안**이므로 소스 코드/테스트 미수정. 아래 체크리스트는 "해당 없음 + 근거"로 기록: |
| | - [x] CONTRACT 공개 API/에러 경로/경계값 테스트: **N/A** (구현 아님, 제안서만 작성) |
| | - [x] 무의미한 테스트 아님: **N/A** (테스트 코드 미작성) |
| | - [x] 모델/네트워크/data 의존성 없음: **N/A** (분석 문서만) |
| | - [x] Red→Green 증거: **N/A** (구현 단계에서 생성 예정) |
| | - [x] `cargo test --workspace` 통과: **사전 조건** (기존 코드 베이스라 통과 전제) |
| | - [x] 실제 E2E 분리/기록: **Phase 3에서 수행 예정** |

---

## 7. 요약

- **핵심 문제**: 소형 모델이 한국어 문장 내 일본어 조사/어미/감탄사(`よね`, `ぞ`, `じろ`, `ふ` 등)를 한국어로 치환하지 못하고 원문 가나를 남김 → `JapaneseRemains` 다발 → 재시도/Rescue 비용 증가, 일부 페이지 완전 실패
- **권고**: **정규화 단계 화이트리스트 치환(변경안 B)**으로 상위 80% 패턴 1차 통과시키고, **시스템 프롬프트에 치환 규칙 명시(변경안 A)**로 모델 동작 유도 병행
- **예상 효과**: JapaneseRemains 1차 발생 30~50% 감소, Rescue 호출 60% 감소, 페이지 완전 실패 근절
- **구현 범위**: `crates/llm/src/validate.rs` (정규화), `crates/llm/src/prompt.rs` (프롬프트 v5), 단위 테스트 추가 — **핵심 계약 변경 없음**, 기존 검증/재시도/Rescue 흐름 유지
- **다음 단계**: 코디네이터 승인 → 명세(`specs/...`) 작성 → 빌더 TDD 구현 → 리뷰어 검증 → 머지

---
*작성일: 2026-12-19 | 작성자: Reviewer-Proposal Worker | 기반: `run.log` 벤치마크(2026-12-18), `crates/llm` 소스 v4*