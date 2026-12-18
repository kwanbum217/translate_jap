# TDD (Test-Driven Development) 개발 규칙

이 프로젝트는 **테스트 우선(TDD) 방식**으로 구현한다. 모든 빌더/리뷰어/코디네이터는 이 규칙을 따른다.
관련 문서: [`../architecture/CONTRACT.md`](../architecture/CONTRACT.md) 0장, [`../qa/TEST_MATRIX.md`](../qa/TEST_MATRIX.md).

## 1. 기본 사이클 (Red → Green → Refactor)

1. **Red — 실패하는 테스트를 먼저 쓴다.**
   - `CONTRACT.md` 의 각 공개 API/동작/에러 경로/경계 조건을 테스트 이름으로 표현한다.
   - 예: `validate_response_rejects_missing_id`, `group_and_order_merges_adjoining_lines`, `render_page_auto_shrinks_long_text`.
   - 테스트를 실행해 **컴파일 실패 또는 assertion 실패(Red)** 를 확인한다.
2. **Green — 테스트를 통과시키는 최소 구현을 한다.**
   - 구현 후 `cargo test -p <crate>` 가 모두 통과해야 한다.
3. **Refactor — 중복/가독성을 정리한다.** 테스트는 계속 통과해야 한다.

> 한 번에 모든 테스트를 다 쓰고 구현하는 "테스트 후행"도 허용하지 않는다. 최소한 **모듈/함수 단위로 테스트 → 구현** 순서를 지키고,
> 보고 시 어떤 테스트가 먼저 실패했는지(Red)와 통과 결과(Green)를 요약한다.

## 2. 테스트 계층

| 계층 | 위치 | 대상 | 실행 조건 |
|---|---|---|---|
| 단위 테스트 | 각 `src/*.rs` 의 `#[cfg(test)] mod tests` | 순수 로직, 파서/검증, 좌표 계산, 정렬, 캐시 키, 직렬화, 에러 경로 | 항상 (모델/네트워크 불필요) |
| 계약/통합 테스트 | `crates/<x>/tests/*.rs` | 공개 API 계약, REST 핸들러(라우터 + 임시 SQLite/디렉터리), ingest(zip/폴더), store CRUD, SSE 이벤트 형태 | 항상 |
| 실제 모델 E2E | `#[ignore]` 테스트 / `examples/*.rs` / `scripts/` | ONNX 추론, Ollama 번역, 실제 샘플 페이지 산출물 | 명시 실행 (`--ignored`, `examples`, E2E 스크립트) |
| 리뷰/QA | `docs/reviews/`, `docs/qa/` | 실제 샘플 1~3페이지 → 36페이지 배치, UI 화면, 디자인 체크리스트 | 리뷰어가 실행 |

- 단위/통합 테스트는 **외부 상태(네트워크, 모델 파일, 실제 `data/` 디렉터리)에 의존하지 않는다.** 임시 디렉터리(`tempfile` 또는 `std::env::temp_dir` + 고유 이름)를 사용한다.
- 실제 모델/네트워크 테스트는 반드시 `#[ignore]` 또는 `examples/` 로 분리한다.
- 시간/난수 의존 테스트는 결정적이어야 한다(시드 고정, 시간 주입 등).

## 3. 필수 테스트 범위 (크레이트별 최소선)

- **core** (코디네이터 완료): BBox 연산/pad/clamp/union/intersects, enum 문자열 왕복, JobEvent JSON 태그, 캐시 키 결정성/민감도, config 경로/URL 정규화.
- **llm**: 스키마 구조, `system_prompt`/`build_messages` 바이트 결정성, `match_glossary`(매칭/중복 제거/정렬), `cache_key` 결정성·민감도, `validate_response` 모든 `ValidationIssue` 변형 + 정상/코드펜스 케이스, id 순서 정렬, `translate_page` 재시도 1회 후 성공/실패(모의 HTTP 서버 또는 검증 함수 단위로 검증), health 파싱.
- **ml**: `ModelPaths::missing`, `group_and_order`(병합·읽기순서·노이즈 제거·경계), `dilate_mask`(radius 0/1/2, 경계), blk 디코딩/NMS/마스크 임계 처리(순수 함수로 분리해 테스트), `Send + Sync` 컴파일 검사. 실제 추론은 `examples/probe.rs` + `#[ignore]` 테스트.
- **render**: 실제 폰트로 한글 글리프 렌더(픽셀 변화/bbox 밖 불변), 자동 폰트 크기 축소, 줄바꿈, `thumbnail` 비율/비확대, `encode_webp`/`encode_png` 매직 바이트, `export_cbz` 재열기, `document_to_markdown`/`document_to_html` 이스케이프·1-based 페이지 번호·이미지 경로.
- **server**: store CRUD(book/page/region upsert id 보존/glossary/cache/job), ingest(폴더/단일 이미지/zip·cbz, 자연 정렬, 숨김/`__MACOSX` 제외, 실패 페이지 스킵), pipeline 캐시 키/hit·miss/실패 시 페이지 status/`force`, 취소 토큰, jobs 상태 전이/이벤트, API 라우터 통합 테스트(`tower::ServiceExt::oneshot` 로 JSON 형태/상태코드/에러 포맷/SSE/export 검증), CLI 인자 파싱(`from`/`to` 1-based 변환 등).
- **ui**: 순수 로직(라우트 파싱, 1-based↔0-based 변환, JSON 타입 역직렬화, 이미지 URL 캐시버스터 생성 등)에 대한 단위 테스트 가능 범위, 빌드(`trunk build --release`) 성공. 화면 동작은 리뷰어 E2E.

## 4. 테스트 명명/구조 규칙

- 이름은 **행동과 기대 결과**를 서술: `rejects_non_korean_hanja_mix`, `upsert_preserves_region_id_by_idx`.
- 한 테스트는 한 가지 실패 이유만 갖는다. 여러 케이스는 테이블/루프로 묶되 실패 메시지에 케이스가 드러나게 한다.
- 에러 경로(잘못된 입력, 빈 결과, 404/400/409, 취소, 경계값)를 정상 경로만큼 테스트한다.
- 구현 세부(사설 함수)보다 **공개 API/계약**을 검증한다.

## 5. 완료 기준 (Definition of Done)

빌더는 완료 보고에 다음을 포함해야 한다.

1. **테스트 매트릭스**: 구현 항목 ↔ 테스트 이름 매핑(어떤 CONTRACT 요구사항이 어떤 테스트로 검증되는지).
2. **Red→Green 증거**: 먼저 실패를 확인한 테스트 목록과 최종 `cargo test -p <crate>` 결과 요약(통과 수/실패 0/무시 수).
3. `#[ignore]`/`examples` 실행 결과(가능한 경우 실제 출력 포함).
4. 리뷰어는 테스트 누락/취약(실제로 아무것도 검증하지 않는 테스트, `assert!(true)` 류)을 지적하고, 빌더가 보완한 뒤에만 통과 처리한다.

## 6. 리뷰어 체크리스트 (TDD 준수)

- [ ] CONTRACT 의 모든 공개 API/에러 경로에 대응하는 테스트가 있는가?
- [ ] 정상 경로뿐 아니라 경계/실패/취소 경로 테스트가 있는가?
- [ ] 테스트가 구현을 그대로 베낀 무의미한 테스트가 아닌가?
- [ ] 단위/통합 테스트가 모델·네트워크·실제 데이터 디렉터리에 의존하지 않는가?
- [ ] `cargo test --workspace` 와 `trunk build --release` 가 깨끗하게 통과하는가?
- [ ] 실제 모델 E2E(`examples/probe`, `#[ignore]` 라이브 번역, 샘플 페이지 1~3장) 증거가 있는가?

## 7. 현재 진행 중인 워커에 대한 적용

이미 시작된 빌더 워커에게도 이 규칙을 소급 적용한다. 각 워커는 남은 모듈부터 테스트 우선으로 구현하고,
이미 구현한 모듈도 계약 항목별 테스트 커버리지를 점검해 누락 테스트를 추가한 뒤 완료 보고에 테스트 매트릭스를 포함한다.

## 8. 코디네이터 TDD 운영 규칙 (필수)

코디네이터는 **모든 작업 지시를 TDD 방식으로 발행**하고, **Red→Green 증거가 없는 완료 보고를 수락하지 않는다**.
세부 프로토콜과 복사용 표준 블록은 [`../orchestration/TDD_DISPATCH.md`](../orchestration/TDD_DISPATCH.md) 에 있다.

1. **지시 시 TDD 블록 필수 첨부**: 새 명세(`docs/orchestration/specs/*.md`)와 `orca orchestration send` 후속 지시(버그 수정·리뷰 수정·테스트 하드닝·세션 재개·모델 교체 포함) 모두에
   `TDD_DISPATCH.md` 2장의 표준 TDD 지침 블록을 본문에 포함한다. 리뷰어 지시에는 3장의 TDD 검증 블록을 포함한다.
2. **작업 지시 표준 형태**: "실패하는 테스트 먼저 작성 → `cargo test` 실제 실행으로 Red 확인(테스트 이름/실패 메시지 캡처) → 최소 구현으로 Green → 리팩터 →
   테스트 매트릭스 + Red→Green 증거 포함 보고". 구현 먼저/테스트 나중을 허용하는 지시는 금지한다.
3. **완료 검수 시 필수 확인**: 보고에 (a) 테스트 매트릭스, (b) 실제 실행 명령, (c) Red였던 테스트 이름과 실패 메시지, (d) 최종 통과 수/실패 0/무시 수가 모두 있어야 한다.
   하나라도 없으면 즉시 보완 지시(표준 TDD 블록 재첨부)를 보내고 재검수한다. "TDD로 했다"는 서술만으로는 수락하지 않는다.
4. **코디네이터 독립 검증**: 빌더 완료 후 코디네이터가 실제 워크스페이스에서 `cargo test -p <pkg>`(또는 `--workspace`, UI는 `trunk build --release`)를 직접 실행하고
   결과를 `docs/orchestration/README.md` 와 `docs/qa/TEST_MATRIX.md` 에 기록한다.
5. **위반 시 반려**: 테스트 후행, 무의미한 테스트(`assert!(true)` 등), 외부 상태 의존 단위 테스트, `unsafe`/비테스트 `unwrap()/expect()`, git 명령 사용이 확인되면
   작업을 반려하고 테스트 우선으로 다시 지시한다.
6. **기억/인계**: 코디네이터 세션 재개 시 `AGENTS.md` 9장, 이 8장, `docs/orchestration/TDD_DISPATCH.md` 를 먼저 확인한다.
