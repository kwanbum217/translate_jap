# Worker: Builder-CLI-BookReuse — CLI 재실행 시 동일 입력 book 재사용으로 배치 fast path 실측 활성화 (TDD 필수)

## Change tier
- **일상** (`crates/server/src/{ingest.rs,main.rs,store.rs}`): CLI/ingest 캐시 경로 개선. `store.rs`는 핵심 경로이나 이 작업 범위로 한정 승인됨(`Human-Approved` 트레일러는 코디네이터). TDD 증거 + 코디네이터 검증 + E2E 확인.

## Mission
CLI `translate`는 매 실행마다 새 book을 ingest해 `book_id`/`page_id`가 바뀌므로 완료 페이지 fast path(`render_cache_key`는 page_id 포함)가 CLI 웜 재실행에서 전혀 작동하지 않는다(`docs/reviews/optimization-e2e-review5.md` 0·7.1). **동일 입력(같은 source_path + 페이지 수/내용 바이트 해시 동일)으로 재실행하면 기존 book을 재사용**하도록 ingest를 idempotent하게 만들어, 같은 book 재실행 fast path가 실제 CLI에서 작동(웜 재실행 ~수 초 이내, 50배 목표 초과 달성)하게 하라. 입력이 변경되었으면 새 book을 만들어야 한다.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` 6~7장(ingest·경로·캐시·fast path), `docs/reviews/optimization-e2e-review5.md` 0·7.1
- `crates/server/src/ingest.rs`, `crates/server/src/main.rs`(translate CLI 흐름), `crates/server/src/store.rs`(book/page 조회·생성, 수정 최소화), `crates/server/src/pipeline.rs`(fast path 조건), 기존 ingest 테스트

## Required changes
1. **Red 테스트 먼저** (temp 디렉터리; 모델/네트워크 비의존):
   - 같은 폴더를 `ingest_path`로 두 번 ingest하면 **같은 book id**가 반환되고 pages/파일이 중복 생성되지 않는다(현재는 새 book → 실패할 것).
   - 폴더 내 이미지 1장의 내용(bytes)을 바꾼 뒤 ingest하면 **새 book**이 생성된다(내용 변경 감지).
   - 페이지 수/파일명 구성이 바뀌면 새 book.
   - 같은 입력 zip/cbz를 두 번 ingest해도 같은 book 재사용(가능 범위; 폴더/단일 이미지 우선, zip은 bytes 해시/엔트리 비교로 구현 가능하면 동일 보장; 어려우면 근거 보고).
   - `source_path`가 다르면(다른 경로의 동일 내용 폴더) 새 book(또는 내용 기반 재사용 정책이면 근거 명시; 기본은 source_path 일치 시만 재사용 권장).
   - book 재사용 시 기존 pages/regions/status/cache 보존, 새 ingest로 덮어쓰지 않는다.
   - CLI/통합 수준: 같은 temp data dir로 `translate` 실행 후(모델 대신 deferred/fake 불가하면 ingest+fast path 단위로) 재실행 시 동일 book id로 fast path 조건(status=Rendered)을 만족하는지 가능한 범위에서 테스트. 최소한 ingest idempotency는 unit test로 확실히.
   - 기존 ingest 테스트(자연 정렬, zip, missing/unsupported, corrupt skip, hidden, upload) 전부 유지.
2. **구현(Green)**:
   - `ingest_path`(필요 시 `ingest_upload`)에서 candidates의 페이지 bytes 해시 목록(순서 포함)을 계산하고, `store`에서 `source_path == Some(path)`인 기존 book을 찾아(최신 것부터 또는 단일; 후보) 페이지 수와 각 저장 page 파일(bytes) 해시가 모두 일치하면 그 book을 반환(복사/생성 생략). 일치 없으면 기존처럼 새 book 생성.
   - `store.rs`에 필요한 조회 헬퍼(예: `list_books`/`find_books_by_source_path`)만 최소 추가; DB 스키마/공개 REST API/기존 함수 시그니처 변경 금지. 해시는 `translate_jap_core::hash` 또는 sha2 기존 의존 사용(새 크레이트 의존성 추가 금지).
   - `main.rs` translate 흐름은 반환된 book을 그대로 사용; `--force`는 같은 book에서 fast path를 우회해 정상 재계산(기존 동작 유지). 출력 기본 경로(`--out` 미지정 시 data/outputs/{book_id}) 계약 유지.
   - 스트리밍/큰 zip 메모리 주의(36p 샘플 ~100MB 수준; 파일별 해시 스트리밍). `unsafe`/비테스트 unwrap/expect 금지, git 금지.
3. **실측 검증(권장)**: release 빌드 후 기존 콜드 데이터 디렉터리 복사본(예: `data/outputs/opt-bench6-.../data`를 `data/outputs/opt-bench6-reuse-check/data`로 복사; 원본 불변)을 `TRANSLATE_JAP_DATA_DIR`로 사용해 같은 입력 폴더 웜 재실행을 새 out으로 실행하고 총 벽시계·`book_id` 동일 여부·fast path/캐시 히트·출력 36/36을 측정하라. (해당 데이터에 동일 source_path book이 여러 개면 최신/렌더 완료 book을 고르도록 결정·문서화; 측정 결과 보고. 프로세스 정리.)
   - 목표: 동일 book 재사용으로 웜 CLI 재실행 1~2초대(fast path 적용), 기준선 대비 수백~수천 배.
4. **검증**: `cargo test -p translate-jap-server` 전체 통과(실패 0) + `cargo test -p translate-jap-ml` 회귀. 보고: 테스트 매트릭스, 명령, Red 이름/메시지, 최종 통과/실패/무시 수, 웜 재실행 실측(book_id/시간/출력), 변경 파일, 미해결/가정. `orca orchestration send --type worker_done`으로 제출.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거** 를 포함한다.

## Constraints
- 소유 범위: `crates/server/src/ingest.rs`, `crates/server/src/main.rs`, `crates/server/src/store.rs` 만 수정한다(다른 서버 파일/api.rs/pipeline.rs는 수정 금지; `pipeline.rs` fast path는 이미 존재). 다른 크레이트, 루트 `Cargo.toml`, `docs/**` 수정 금지.
- git 금지, `unsafe` 금지, 비테스트 unwrap/expect 금지, Ollama/네트워크 호출 금지(실측 CLI 웜 재실행 예외, 시간 기록).
- 기존 `data/outputs/opt-bench6` 원본 데이터 수정 금지(복사본 사용). 다른 워커가 병렬로 `crates/llm`, `crates/render` 수정 중.
- 완료 시 `orca orchestration send --type worker_done`으로 보고 후 턴 종료.
