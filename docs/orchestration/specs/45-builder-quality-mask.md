# Worker: Builder-Quality-Mask — 인페인트 마스크를 최종 영역으로 스코프 + 무마스크 오검출 제거 (TDD 필수)

## Change tier
- **일상** (`crates/server/src/pipeline.rs`): TDD 증거 + 코디네이터 검증 + 후속 E2E 확인. 커밋은 코디네이터.

## Mission
E2E 검증(`docs/reviews/optimization-e2e-review.md`)에서 드러난 **P0 품질 결함**을 고친다.
- 현재 인페인트(clean bg)는 detector raw 마스크 **전체**를 지운다. 그러나 최종 영역 목록(`group_and_order`/중복 제거/OCR 결과)은 그보다 훨씬 좁아, p1 표지 제목·p33 작가의 글 전체·p3 일부 말풍선처럼 **번역 영역이 없는 텍스트까지 지워져 내용이 유실**된다. (최악: 마스크 1,251,120px vs 영역 bbox 3,821px)
- 또한 p1 오검출 영역(bbox 내부 detector 마스크 0%)이 번역·렌더되어 장식 막대 위에 엉뚱한 번역문이 그려진다.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reviews/optimization-e2e-review.md` (4.2·4.4·6장 P0 후보), `docs/qa/optimization-e2e-data.md`
- `docs/architecture/CONTRACT.md` 6장(파이프라인 2~7단계, 캐시 키)
- `crates/server/src/pipeline.rs` (`process_page_work`, `detect_or_cache`, `clean_stage`, `clean_background`, `overlap_stages`, `CachedRegion`), `crates/core/src/hash.rs` (`clean_bg_cache_key`), `crates/ml` 공개 함수(수정 금지)

## Required changes
1. **Red 테스트 먼저** (`pipeline.rs`의 `#[cfg(test)]`, 합성 이미지/마스크/임시 디렉터리만; 모델/네트워크/실제 data 비의존):
   - **무마스크 오검출 제거**: 합성 마스크와 bbox들로 (a) bbox 내 마스크 픽셀이 0인 영역은 제거, (b) 마스크 픽셀이 1개라도 있으면 유지, (c) 경계/빈 bbox 안전 처리. (p1: bbox 마스크 커버리지 0%인 영역이 OCR/번역/렌더 대상에서 빠짐)
   - **인페인트 마스크 스코프**: 순수 헬퍼(예: `scope_mask_to_regions(mask, boxes, pad)`) 작성 후 (a) 영역 bbox(+pad) 밖의 마스크 픽셀은 0으로 제거, (b) bbox 안의 마스크 픽셀은 값 보존, (c) pad 클램프(페이지 경계), (d) 대상 영역이 없으면 빈 마스크, (e) 번역 대상이 아닌 영역(예: jp=None)은 스코프 대상에서 제외해 원문이 지워지지 않음. p33 유사 시나리오(큰 raw 마스크 + '33' 영역 1개): 스코프된 마스크는 '33' 주변만 남고 나머지 작가의 글 영역은 보존됨을 단언.
   - **빈 스코프 마스크 처리**: 스코프 결과가 빈 마스크면 LaMa 인페인트/흰색 폴백을 호출하지 않고 clean = 원본 이미지 그대로 사용(캐시 저장 시 원본 보존). 마스크가 비지 않으면 기존 LaMa/흰색 폴백 유지.
   - **캐시 키**: clean 배경 캐시 키가 **스코프된 마스크 해시**를 사용해 이전 raw 마스크 캐시와 섞이지 않음(같은 이미지+다른 영역 스코프 → 다른 키). 기존 clean 캐시 테스트 회귀 유지.
   - 기존 테스트(중첩 실행, 실패 페이지 원본 폴백, 실패 시 clean 캐시 유지 등)는 계약이 바뀐 부분만 의도적으로 갱신하고 근거 보고. 새 공개 API 추가 금지(내부 헬퍼/private 함수).
2. **구현(Green)**:
   - `process_page_work`에서 검출 결과를 upsert/OCR 전에 마스크 기반 필터로 정리한다(bbox 내 nonzero 마스크 픽셀 없음 → 제거). detect 캐시 포맷/키는 그대로 두고 페이지 처리 시 필터 적용(캐시된 페이지도 동일 적용).
   - OCR 완료 후, **번역 대상(jp Some/빈 문자열 아님)** 영역 bbox(+pad 예: 6px)로 스코프한 마스크를 만들고, 그 마스크와 해시로 `clean_stage`/`clean_background`를 호출한다. detect 마스크 파일(`cache/masks/{sha}.png`)은 계약상 유지(덮어쓰기 금지). `skip_inpaint`/취소/LaMa 실패 시 흰색 폴백/타이밍/이벤트/상태 전이 계약은 그대로 유지.
   - `clean_bg_cache_key(image_sha, scoped_mask_hash)` 형태 유지(함수 시그니처 변경 금지). `mask_hash`는 스코프된 마스크 기준으로 계산.
   - `timings`/중첩 실행/실패 페이지 폴백 로직은 건드리지 말 것. `crates/core`, `crates/ml`, 다른 파일 수정 금지.
3. **검증**:
   - `cargo test -p translate-jap-server` 전체 통과(기존 69 + 신규). `cargo test -p translate-jap-ml` 회귀도 실행 권장.
   - 실제 모델/Ollama 실행 없음(단위 테스트만; 후속 E2E에서 실제 p1/p3/p33 확인).
   - 보고: 테스트 매트릭스, 실행 명령, Red 테스트 이름/실패 메시지, 최종 통과/실패/무시 수, 변경 파일, 미해결/가정. `orca orchestration send --type worker_done`으로 제출 후 턴 종료.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- 소유 범위: `crates/server/src/pipeline.rs` 만 수정한다. 다른 크레이트, 루트 `Cargo.toml`, `docs/**` 수정 금지.
- git 명령 금지, `unsafe` 금지, 비테스트 `unwrap()/expect()` 금지, Ollama/네트워크 호출 금지.
- 공유 `target/` cargo 락 대기·빌드 지연은 정상이다.
- 완료 시 `orca orchestration send --type worker_done`으로 보고 후 턴 종료.
