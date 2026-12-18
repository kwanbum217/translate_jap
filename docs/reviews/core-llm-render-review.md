# Core / LLM / Render 계약 정적 리뷰

## 요약

`crates/core`, `crates/llm`, `crates/render`의 공개 API·직렬화 형태·캐시 키·프롬프트/검증·렌더 조판을 CONTRACT 0–3·5장 및 PLAN/MODELS/TDD/TEST_MATRIX와 대조했다. 세 크레이트 모두 계약의 골격은 대체로 구현되어 있고, TEST_MATRIX에 적힌 단위 테스트 이름은 활성 소스에 실제로 존재한다. 다만 렌더 자동 맞춤이 `default_font_size` 상한을 무시하고, HTML 내보내기가 DESIGN_SYSTEM 토큰을 적용하지 않으며, LLM 쪽은 `translate_page` 재시도/헬스 파싱 단위 테스트 공백과 컴파일되지 않는 고아 모듈(`translate.rs`/`types.rs`/`error.rs`)이 확인됐다. 비테스트 코드의 `unwrap`/`expect`/`unsafe`는 찾지 못했다.

이 문서는 소스 정적 리뷰 결과다. 공유 작업공간 경합을 피하기 위해 `cargo` 빌드·테스트는 실행하지 않았다.

## 발견 사항 (심각도 순)

### P2 — 자동 폰트 맞춤이 `default_font_size` 상한을 쓰지 않음

- **위치:** `crates/render/src/render.rs:122-166` (`fit_font_size`), `crates/render/src/types.rs:45-58`
- **관찰:** `font_size`가 `None`일 때 이진 탐색 상한으로 `opts.max_font_size`(기본 72)를 사용한다. `opts.default_font_size`(기본 40)는 Default 값 검증에만 등장하고 조판 경로에서 참조되지 않는다. 결과적으로 짧은 대사는 계약이 의도한 40px 상한보다 크게(최대 72) 그려질 수 있다.
- **근거:** CONTRACT 5장 — «없으면 bbox에 맞는 최대 크기를 이진탐색(**default_font_size 상한**, min_font_size 하한)».
- **권고:** 자동 맞춤 상한을 `default_font_size.clamp(min_font_size, max_font_size)`로 두고, `max_font_size`는 명시 `font_size` 클램프에만 쓰도록 분리한다. `default_font_size`를 넘지 않는 회귀 테스트를 추가한다.

### P2 — `document_to_html`이 DESIGN_SYSTEM 토큰을 적용하지 않음

- **위치:** `crates/render/src/document.rs:83-105`
- **관찰:** 인라인 CSS가 `color-scheme: light dark`, 본문 `line-height: 1.5`, 표 `font-size: 14px`, `#555`/`#ddd`/`#f5f5f5` 등 임의 색을 사용한다. Action Blue(`#0066cc`), parchment(`#f5f5f7`), 17px/1.47 본문, utility card(18px + hairline) 토큰이 없다.
- **근거:** CONTRACT 7장 — «`render::document_to_html` 내보내기 문서도 같은 토큰/타이포그래피를 간단히 적용한다(white/parchment 캔버스, 17px 본문, Action Blue 링크, utility card 18px radius + hairline, 그림자/그라디언트 없음)». CONTRACT 5장은 자체 완결 HTML·escape를 요구하며 escape 자체는 구현·테스트되어 있다.
- **권고:** DESIGN_SYSTEM 요약 토큰으로 인라인 CSS를 교체하고, HTML 스냅샷/부분 문자열 테스트로 17px·액센트 색 존재와 장식 그라디언트 없음을 고정한다.

### P2 — LLM `translate_page` 재시도·헬스 파싱 단위 테스트가 활성 크레이트에 없음

- **위치:** 활성 모듈 `crates/llm/src/lib.rs:6-8`, `crates/llm/src/client.rs:337-405`; 고아 `crates/llm/src/translate.rs:135-152`
- **관찰:** TDD 3장은 «`translate_page` 재시도 1회 후 성공/실패(모의 HTTP…)», «health 파싱»을 최소선으로 둔다. 활성 `lib.rs`는 `client`/`prompt`/`validate`만 컴파일하며, `contract_tests`에는 검증·프롬프트·캐시 키와 `#[ignore]` 라이브 테스트만 있다. 재시도 temperature 0.1·교정 메시지·`LlmError::Validation { attempts: 2 }` 경로는 단위로 고정되지 않았다. `translate.rs`에 HTTP 실패 전파 테스트가 있으나 **`mod translate`가 없어 컴파일·실행되지 않는다**.
- **근거:** `docs/guides/TDD.md` §3 llm 항목; CONTRACT 3장 «실패 시 1회 재시도… Validation { attempts, issues, raw }».
- **권고:** 모의 HTTP(또는 주입 가능한 chat 계층)로 1차 실패→2차 성공/실패를 테스트하고, `/api/ps`·`/api/version` JSON fixture로 `health()` 필드를 검증한다. 고아 모듈은 통합하거나 삭제한다.

### P3 — LLM 크레이트에 컴파일되지 않는 고아 소스(`types`/`error`/`translate`)

- **위치:** `crates/llm/src/lib.rs:6-14` vs `crates/llm/src/{types,error,translate}.rs`
- **관찰:** `lib.rs`가 타입·`LlmError`·`PROMPT_VERSION`·`translate_page`를 인라인/`client`에 정의하는 한편, 동명 API를 가진 `types.rs`/`error.rs`/`translate.rs`는 모듈 트리에 없다. `translate.rs`는 `validate_response_with_jp_lengths` 등 활성 `validate.rs`에 없는 심볼을 참조해, 그대로 `mod`만 추가하면 빌드가 깨진다. `LlmError` 변형도 활성(`HttpStatus`, `EmptyContent`)과 고아(`Status`, `InvalidResponse`)가 다르다.
- **근거:** CONTRACT 0장 공개 API 일관성; TDD «추측 완료 보고 금지» / 테스트가 실제 빌드 대상이어야 함.
- **권고:** 단일 모듈 구조로 정리한다. 사용하지 않는 파일은 제거하거나, 의도한 리팩터라면 `lib.rs`를 그쪽으로 전환한 뒤 테스트를 그 경로에 둔다.

### P3 — `OllamaClient` URL 정규화가 core/`MODELS.md` 규칙보다 약함

- **위치:** `crates/llm/src/client.rs:244-251` (`normalize_base_url`)
- **관찰:** 스킴 추가만 수행한다. `0.0.0.0`/`::` → `127.0.0.1`, 포트 생략 시 `:11434` 보정은 없다. core `normalize_ollama_url`(`crates/core/src/config.rs:79-99`)과 MODELS.md §5는 이 보정을 명시한다. 서버가 `AppConfig`로 정규화한 URL을 넘기면 실사용은 안전할 수 있으나, `OllamaClient::new(env OLLAMA_HOST, …)` 직접 호출(라이브 테스트도 유사 경로)은 실패할 수 있다.
- **근거:** `docs/reference/MODELS.md` §5; CONTRACT 2장 `AppConfig::from_env` 정규화.
- **권고:** `translate_jap_core::config::normalize_ollama_url`을 재사용한다.

### P3 — 개행이 있는 정상 번역문을 `RefusalOrExplanation`으로 거부

- **위치:** `crates/llm/src/validate.rs:281-307`
- **관찰:** `is_refusal_or_explanation`이 접두사 검사 외에 **모든 `\n` 포함 문자열**을 거부한다. 계약 문구는 «`\n` 포함 **설명조** 문장»이지만, 구현은 여러 줄 대사·SFX도 동일하게 실패시킨다. 재시도 후에도 개행이 남으면 페이지 번역 전체가 Validation 실패로 끝난다.
- **근거:** CONTRACT 3장 검증 불릿 «`번역:`/`Translation:`/`설명:` 등으로 시작하거나 `\n` 포함 설명조 문장이면 RefusalOrExplanation».
- **권고:** 접두사·설명 패턴만 거부하거나, 허용 개행 규칙을 계약에 명시하고 테스트를 맞춘다. 확인 필요: 의도적 엄격 정책인지 여부.

### P3 — ChineseMix 경계가 계약 «25% 이상»과 `>`로 불일치

- **위치:** `crates/llm/src/validate.rs:261-278`, 테스트 `detect_chinese_mix` (`validate.rs:343-352`)
- **관찰:** `hanja * 100 > hangul * 25`라서 한자:한글 = 1:4(정확히 25%)는 통과한다. 계약은 «한자 수 > 한글 음절 수의 25% **이상**»으로 `>=`에 가깝게 읽힌다.
- **근거:** CONTRACT 3장 ChineseMix 규칙.
- **권고:** 계약을 `>`로 명확히 하거나 구현을 `>=`로 맞추고 경계 테스트를 추가한다. 확인 필요: 의도된 엄격도.

### P4 — core enum/JobEvent 왕복 테스트가 PageStatus·단일 이벤트에 편중

- **위치:** `crates/core/src/config.rs:270-286` (`status_roundtrip`); TEST_MATRIX 1절은 이 이름을 가리킴
- **관찰:** `PageStatus` 문자열 왕복과 `JobEvent::PageTranslated` JSON `type` 태그만 검증한다. `RegionClass`/`JobStatus` FromStr·Display, 나머지 8종 JobEvent 태그, `BBox::clamp` 음수·역전 박스 등은 단위 테스트에 없다(헬퍼 일부는 `bbox_helpers`에 있음).
- **근거:** TDD §3 core «enum 문자열 왕복, JobEvent JSON 태그»; TEST_MATRIX 1절 상태 ✅는 이름 존재 기준이며 커버리지 완전성은 아님.
- **권고:** enum 전 변형과 JobEvent 9종 serde round-trip 테이블 테스트를 보강한다.

### P4 — TEST_MATRIX LLM 라이브 항목 상태 표기 불일치

- **위치:** `docs/qa/TEST_MATRIX.md` §2(🔵 통과) vs §7(⬜)
- **관찰:** 동일 `cargo test -p translate-jap-llm -- --ignored` 시나리오가 절마다 상태가 다르다. 코드 결함은 아니나 추적 신뢰도를 떨어뜨린다.
- **근거:** TEST_MATRIX 목적(요구사항↔테스트 추적).
- **권고:** 코디네이터가 한쪽으로 맞춘다. (소스 변경 범위 밖)

## TDD / 테스트 커버리지 갭

| 영역 | 매트릭스·TDD 기대 | 활성 소스 관찰 |
|---|---|---|
| core 해시/URL/경로/BBox 기본 | `hash::tests::*`, `config::tests::*` 이름 일치 | 확인됨. JobStatus·RegionClass·JobEvent 전종은 약함 |
| llm 스키마·프롬프트·glossary·validate 변형 | `contract_tests::*`, `prompt::tests::*`, `validate::tests::*` 이름 일치 | 확인됨 |
| llm `translate_page` 재시도 | TDD §3 필수 | **활성 테스트 없음** (고아 `translate.rs`에 부분 존재) |
| llm health 파싱 | TDD §3 | `normalize_url`/`derive_processor_pct`만; JSON fixture 헬스 테스트 없음 |
| llm 라이브 | `live_translate_short_lines` (`#[ignore]`) | `lib.rs`에 존재. 매트릭스 §2/§7 상태 불일치 |
| render 조판·인코딩·CBZ·문서 escape | `render_tests::*`, `document::tests::*` 이름 일치 | 확인됨. `default_font_size` 상한·DESIGN_SYSTEM HTML은 미검증 |
| 실패/경계 | TDD §4·§6 | LLM 재시도·빈 Ollama 응답(`EmptyContent` 미사용)·렌더 NaN bbox 등은 공백 |

비테스트 production 경로에서 `unwrap`/`expect`/`unsafe`는 core/llm/render에서 발견되지 않았다(테스트·`unwrap_or`/`unwrap_or_else`만 존재).

## 계약 정합 — 양호로 확인된 항목

- **core:** `BBox` 픽셀 좌표·정규화 `new`, pad/clamp/union/intersects; 캐시 키 접두 `detect:`/`ocr:`/`translate:`/`render:`/`clean:`; `AppConfig` 경로·Ollama URL 정규화; JobEvent `#[serde(tag = "type")]` 이름.
- **llm (활성 경로):** `PROMPT_VERSION = "v1"`; chat에 `stream:false`/`think:false`/`keep_alive:-1`/`num_ctx` 고정; `translation_json_schema` shape; `system_prompt` 바이트 고정·few-shot; `match_glossary` 정렬·중복 제거; `cache_key`→`translation_cache_key`; 검증(코드펜스·id 집합·가나·한자 비율·길이·접두 거부); 실패 시 1회 재시도 temperature 0.1.
- **render:** 가로쓰기·`Wrap::WordOrGlyph`·가운데/세로 가운데; bbox clip; WebP lossless·PNG 매직; CBZ Deflated + 부모 디렉터리 생성; md/html escape·`page_number`(1-based)·`<img src="{translated_file}">`.

## 검사한 경로

- 문서: `AGENTS.md`, `docs/architecture/CONTRACT.md` §0–3·5(및 §7 HTML 토큰 문장), `docs/guides/TDD.md` §3·4·6, `docs/planning/PLAN.md` §3.3·5.2–5.4·8, `docs/reference/MODELS.md` §5, `docs/qa/TEST_MATRIX.md` core/llm/render
- 소스: `crates/core/src/{lib,types,config,error,hash}.rs`
- 소스: `crates/llm/src/{lib,client,prompt,validate}.rs` 및 고아 `translate.rs`/`types.rs`/`error.rs`, `Cargo.toml`
- 소스: `crates/render/src/{lib,render,document,export,types,error}.rs`, `crates/render/tests/render_tests.rs`, `examples/render_sample.rs`(존재만 확인), `Cargo.toml`

## 제한

- `cargo test`/`cargo build` 미실행(작업공간 공유·과제 제약). 테스트 «존재»는 소스·이름 대조로만 확인했다.
- `crates/ml`·`crates/server`·`crates/ui`·런타임 `data/`·`.env*`·사설 픽스처는 보지 않았다.
- 실제 Ollama/폰트 글리프 품질·라이브 번역 결과는 재실행하지 않았다(매트릭스·소스 주석만 참고).
- PLAN §3.3의 «정규화 좌표(0~1000)» 등 구형 서술은 CONTRACT 픽셀 좌표 규칙을 우선했다.

## 결론

확인된 결함/갭이 있다. 기능적으로 가장 영향이 큰 항목은 렌더 `default_font_size` 무시(P2)와 HTML 디자인 토큰 미적용(P2), LLM 재시도 경로의 단위 테스트 공백·고아 모듈(P2/P3)이다. 그 외 URL 정규화·개행 거부·ChineseMix 경계는 계약 문장과 구현 사이 해석 여지가 있어 위 권고대로 맞추거나 계약을 명확히 하면 된다.
