# Worker: Builder-Cache-FastPath — 완료 페이지·웜 실행 고속 경로로 반복 실행 50배 이상 (TDD 필수)

## Change tier
- **일상** (`crates/server/src/pipeline.rs`): 캐시/렌더 스킵 최적화. TDD 증거 + 코디네이터 검증 + E2E 확인. 커밋은 코디네이터.

## Mission
현재 `process_page_work`는 번역·clean·렌더 캐시가 모두 유효해도 매번 원본 decode → detect(마스크 PNG 로드) → OCR cache 조회 → translate cache 조회 → clean PNG 로드 → **항상 typeset**을 수행한다(`render_cache_key`를 저장만 하고 재사용 스킵이 없음). 재실행(웜 실행)에서 **이미 렌더 완료된 페이지를 전체 스킵**하고, 가능하면 새 book/폴더 재실행에서도 불필요한 이미지 decode를 줄여 **재실행 벽시계를 수십 초 이내(기준선 23.7분 대비 ≥50배)** 로 만든다. 콜드 실행과 `--force` 동작·품질·이벤트/상태 계약은 보존한다.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` 6장(파이프라인 단계·캐시 키·이벤트/상태), 7장(CLI)
- `docs/reviews/optimization-e2e-review3.md` (콜드 196.75s·translate 248s; 웜 경로 부재), `docs/qa/optimization-e2e-data3.md`
- `crates/server/src/pipeline.rs` (`process_page_work`, `process_page`, `translate_stage`, `clean_stage`, `render_and_save`, `translate_book_with_progress`, 테스트 모듈), `crates/core/src/hash.rs` (`render_cache_key`), `crates/server/src/store.rs` (읽기만; 수정 금지)

## Required changes
1. **Red 테스트 먼저** (temp 디렉터리·deferred engine·모델/네트워크 비의존):
   - **완료 페이지 전체 스킵(fast path)**: 페이지 status=Rendered, `translated_path`/`thumb_path` Some + 실파일 존재, 현재 regions에 대한 `render_cache_key_for(page.id, &regions, &font_path)` 캐시 값이 translated_path와 일치, `!opts.force`, 원본 파일 존재 → `process_page`(또는 `process_page_work`)가 **decode/detect/OCR/inpaint/typeset을 수행하지 않고** 성공 반환. deferred engine(모델 없음)에서도 캐시만으로 성공함을 단언(일반 경로라면 실패하는 조건으로 증명). 반환 `PageOutcome`의 regions(DB와 동일), `cache_hit_translate=true`, 타이밍(total_ms가 매우 작음/스킵 표시). 이벤트/상태 계약: 기존 SSE 소비자가 기대하는 이벤트가 빠지지 않도록 `PageTranslated{cache_hit:true, ms:~0}`·`PageRendered{ms:~0}` 등 최소 이벤트를 유지(또는 기존 테스트가 기대하는 이벤트 집합에 맞춰 일관 구현; 근거 보고). 배치 카운트/진행률/완료 수에 포함.
   - **force 우회**: `PageOptions { force: true }`면 fast path를 타지 않고 정상 재계산 경로 수행(모델/cache 없는 조건에서 에러가 나거나, 캐시를 두고 재계산 결과가 나오는지로 증명).
   - **무효화 조건**: (a) regions ko/bbox 편집으로 render cache key 불일치 → fast path 미적용, (b) translated/thumb 파일 삭제 → 미적용, (c) 페이지 status=Rendered 아님(예: Failed/Translated) → 미적용(특히 실패 페이지는 스킵하지 않고 재시도), (d) 빈 regions(표지처럼 0개, 예: p1)라도 status=Rendered+파일+캐시 유효면 fast path 적용, (e) skip_inpaint 등 옵션과 충돌 없음.
   - **배치 웜 실행 테스트**: 합성 book(예: 36페이지) + 미리 렌더 완료 상태/파일/캐시를 만들어 `translate_book_with_progress`(force=false)가 deferred engine으로 **전 페이지 fast-path 성공**하고 전체 시간이 매우 짧음(예: 1초 미만)을 측정. 이벤트/ProgressCallback/요약(total/done/failed) 계약 유지.
   - **선택 최적화(새 book/폴더 웜 실행)**: 새 book의 page_id 때문에 fast path가 안 타는 경우에도 detect cache+mask 파일, 모든 OCR cache, 번역 cache, clean cache가 히트하면 원본 이미지 decode/OCR 크롭을 생략할 수 있는지 검토(마스크는 `cache/masks/{sha}.png`, clean은 `cache/clean/{key}.png` 로드; DB page.width/height로 마스크 크기 검증). 구현 시 동일 출력(파일/캐시 키/이벤트)과 테스트 보장; 과도하게 복잡하거나 위험하면 구현하지 말고 근거를 보고(단계별 캐시 히트만으로도 웜 폴더 재실행 효과 측정).
2. **구현(Green)**:
   - `process_page_work` 앞단에 fast path 추가(페이지 로드 직후, 원본 decode 전). `store.list_regions(page_id)`, `render_cache_key_for`, `store.cache_get`, 파일 존재(`tokio::fs::metadata`), `page.status == PageStatus::Rendered`(타입 확인) 검사. `!opts.force`. 페이지 status/DB는 변경하지 않음(이미 Rendered). `timings` 각 단계 0 또는 실제 측정(작게), `total_ms` 측정. 캐시/이벤트/취소 계약 유지. 
   - `render_and_save`와 충돌 없게 유지(편집/재번역/rerender 경로는 기존 그대로).
   - 공개 API 시그니처 유지. `crates/server/src/pipeline.rs` 외 수정 금지(store.rs/api.rs/core 금지).
3. **실제 웜 실행 측정(가능하면 필수)**: 변경 후 release 빌드(`cargo build -p translate-jap-server --release --bin translate-jap`)를 하고, 기존 콜드 실행 데이터 디렉터리 `data/outputs/opt-bench4-20261218-193158/data`(모델은 `TRANSLATE_JAP_MODELS_DIR=$PWD/data/models`, `RUST_LOG=info`)를 재사용해 **같은 입력 폴더로 웜 재실행**을 새 출력 디렉터리(예: `data/outputs/opt-bench4-warm-check/out`)로 실행해 총 벽시계·translate 합계·페이지 이벤트를 측정하라. (새 book이 만들어져 fast path가 아닌 캐시 히트 경로가 될 수 있음; 실제 수치 그대로 보고. fast path 자체 효과는 배치 테스트로 증명.) 기존 `data/outputs/opt-bench4.../data` 파일을 삭제/변경하지 말고 새 out만 사용. 실행 후 프로세스 정리.
   - 목표: 웜 재실행 총 벽시계가 콜드 196.75s 대비 대폭 감소(가능하면 ≤25s, 기준선 1,423.8s 대비 ≥50배). 미달 시 병목 단계와 수치를 정직하게 보고.
4. **검증**: `cargo test -p translate-jap-server` (기존 90 + 신규) 및 `cargo test -p translate-jap-ml` 회귀 통과. 보고에 테스트 매트릭스, 실행 명령, Red 테스트 이름/실패 메시지, 최종 통과/실패/무시 수, 웜 실행 실측 표(총 벽시계, 단계 합계, fast-path 여부/설명), 변경 파일, 미해결/가정을 포함해 `orca orchestration send --type worker_done`으로 제출.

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
- git 명령 금지, `unsafe` 금지, 비테스트 `unwrap()/expect()` 금지. 다른 워커가 `crates/llm`을 병렬 수정 중이므로 공개 API는 현재 시그니처 그대로 사용.
- 공유 `target/` cargo 락 대기·빌드 지연은 정상이다. 기존 `data/outputs/opt-bench4.../data`와 `data/cache`는 보존(읽기/캐시 히트만), 새 출력 폴더만 생성.
- 완료 시 `orca orchestration send --type worker_done`으로 보고 후 턴 종료.
