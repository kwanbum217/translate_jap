# Worker: Builder-Pipeline-Quality — 원문 보존 스킵·마스크 패딩 최소화·동일 번역 픽셀 복원 (TDD 필수, 속도 홀드)

## Change tier
- **일상** (`crates/server/src/pipeline.rs`). TDD 증거 + 코디네이터 검증 + E2E 확인. 커밋은 코디네이터.

## Mission
속도를 홀드(웜 fast path/캐시 계약 유지, LLM 호출 증가 0)하면서 서버 파이프라인의 결정론적 품질 결함을 줄인다.
1. **원문 그대로/번역 불필요 영역 보존**: `jp`가 가나·한자·라틴 문자를 하나도 포함하지 않고 숫자/기호만 있는 영역(예: `33`, `♪`, `…`)은 번역 대상·인페인트 마스크·렌더에서 제외해 **원본 픽셀을 그대로 보존**한다(p33 `33` 서체/작가글 원본 유지).
2. **번역문이 원문과 동일한 영역 복원**: 번역 후 `ko.trim() == jp.trim()`(또는 공백/기호만 다름)인 영역은 렌더하지 않고, clean_bg에 이미 지워진 부분이 있으면 **원본 페이지의 해당 bbox 픽셀을 복원**해 원본을 유지한다. (SFX 사운드 문자·숫자/기호 라벨의 왜곡 방지)
3. **마스크 패딩 축소 + 오염 최소화**: 인페인트 마스크 스코프 bbox 패딩 6px을 축소(예: 2px)하거나, 영역 bbox 주변 마스크 확산을 줄여 흰 패치/과도 삭제를 줄인다. 기존 글리프 마스크 보존·빈 스코프 스킵·캐시 키 계약은 유지(마스크가 바뀌면 clean 캐시 키도 자동 변경됨).
4. **속도 홀드**: LLM 호출/외부 요청 추가 금지, fast path·캐시 키·force/편집/실패 페이지 무효화 계약 유지. 웜 CLI 4.8s 유지.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reviews/optimization-e2e-review6.md` 5.4·7·8장, `docs/qa/optimization-e2e-data6.md`
- `docs/architecture/CONTRACT.md` 6~7장(OCR 정규화·마스크 스코프·clean 캐시·번역·렌더·fast path)
- `data/outputs/opt-bench7-20261218-214213/out/translation.json` (p33/p20/p26 등 실제 regions)
- `crates/server/src/pipeline.rs` (`process_page_work`, `normalize_ocr_text`, `scope_mask_to_regions`, `clean_stage`, `render_and_save`), 테스트 모듈

## Required changes
1. **Red 테스트 먼저** (합성 이미지/임시 디렉터리; 모델/네트워크 비의존):
   - `needs_translation(jp)` 순수 헬퍼: `33`, `123`, `♪`, `…`, `!?`, `ーー`는 false(스킵), `はっ`, `東京`, `abc`, `A1`은 true. 스킵된 영역은 OCR/번역/마스크 스코프/렌더 대상에서 빠지고 원본 픽셀이 보존됨을 파이프라인 테스트로 확인(가능 범위).
   - `ko == jp` 영역 복원: 번역 후 동일 문자열(공백/기호 차이 포함) 영역은 렌더되지 않고, clean_bg 대신 원본 픽셀로 복원되어 출력에 원본이 남는 테스트(합성 이미지+캐시/deferred 엔진 또는 헬퍼 단위).
   - 마스크 패딩 축소: 스코프 마스크가 bbox+2px만 보존, 기존 테스트 기대값 갱신 + 클램프/빈 마스크/캐시 키 분리 테스트.
   - fast path/force/편집 무효화/실패 페이지 폴백/이벤트 순서/타이밍 기존 테스트 유지·갱신.
   - 구현을 베낀 무의미 테스트 금지.
2. **구현(Green)**:
   - `normalize_ocr_text`/region 처리 단계에서 `needs_translation` false인 영역은 `jp=None`(또는 제외)으로 만들어 번역 대상·마스크 스코프·렌더에서 제외. 이로 인해 `p33`처럼 영역이 없어지면 clean 미실행·원본 출력.
   - translate 완료 후 regions 중 ko==jp(정규화 비교) 영역은 `RenderRegion`에서 제외하고, `clean_bg`에 원본 해당 bbox를 복원(원본 이미지 디코드 결과 보관 필요; 디코드 이미 존재). 복원 픽셀은 `page_bg`/`clean_bg`의 mask 영역에만 덮어쓰기(합성 테스트로 보장).
   - 마스크 스코프 pad 6→2px(상수/헬퍼), 기존 `scope_mask_to_regions` 문서/테스트 갱신. 캐시 키가 마스크 해시 기반이므로 자동 무효화; `render_cache_key` 리비전 필요 여부 검토.
   - `pipeline.rs` 외 수정 금지(다른 워커가 `crates/render`, `crates/ml`, `crates/llm` 수정 중; 공개 API 변경 없이 현재 시그니처 사용).
3. **검증**: `cargo test -p translate-jap-server` 전체 통과(기존 106 + 신규/갱신; 빌드가 다른 워커와 경합하면 락 대기 정상). 가능하면 `cargo test -p translate-jap-ml` 회귀. 오프라인으로 opt-bench7 translation.json에서 스킵 대상 영역 수/문자 절감을 보고. 완료 보고: 테스트 매트릭스, 명령, Red 이름/메시지, 최종 통과/실패/무시 수, 변경 파일, 속도 영향(LLM 호출 0), 미해결/가정. `orca orchestration send --type worker_done`.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- 소유 범위: `crates/server/src/pipeline.rs`만. 다른 크레이트/문서/루트 Cargo 금지. git 금지. 공유 target 락 대기 정상.
- 완료 시 `orca orchestration send --type worker_done` 후 턴 종료.
