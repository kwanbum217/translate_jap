# Server (`crates/server`) 정적 계약 리뷰 리포트

- **리뷰어**: Orca worker (`task_0540c8089311`)
- **리뷰 범위**: `crates/server/Cargo.toml`, `crates/server/src/{lib,store,ingest,pipeline,jobs,api,main}.rs`, `crates/server/tests/api_integration.rs`
- **기준 문서**: `AGENTS.md`, `docs/architecture/CONTRACT.md` (0, 1, 6.1–6.7), `docs/guides/TDD.md` (3, 6), `docs/planning/PLAN.md` (3.3, 6, 8), `docs/qa/TEST_MATRIX.md` server 절
- **검증 방식**: **정적 코드 리뷰 전용**. 공유 `target/` 에서 Builder-ML 과 경합하지 않도록 `cargo build` / `cargo test` / `git` 은 실행하지 않았다. 컴파일·런타임 통과 여부는 본 리포트로 단정하지 않는다.

---

## 1. 총평 (Summary)

`crates/server` 는 CONTRACT 6.1–6.7 의 SQLite 스키마, ingest(자연 정렬·숨김/`__MACOSX`·원본 바이트 보존), 파이프라인 단계·캐시 키·LLM 세마포어(1)·페이지 실패 격리, Job/SSE, Axum 0.8 `{id}`/`{*path}` 라우트, CLI `serve`/`translate`/`health`/`models` 를 대체로 충실히 구현했다. 모듈 단위·통합 테스트도 상당수 존재한다.

다만 증거 기반으로 다음이 남아 있다.

- **High 1**: multipart 업로드에 Axum 기본 본문 한도(2 MiB)가 그대로 적용됨.
- **Medium 3**: `retranslate` 입력 오류가 페이지를 `failed` 로 덮음; 디렉터리 ingest 의 숨김 필터가 조상 경로까지 검사; `serve` 가 계약의 `PageEngine::load` 실패 종료 대신 `load_deferred` 사용.
- **Low / 확인 필요** 및 **TDD·TEST_MATRIX 갭**.

비테스트 경로에 `unsafe` / `unwrap()` / `expect()` / `panic!` 은 없고, `Store`·`JobManager` 의 `MutexGuard` 는 동기 구간에서만 짧게 유지되어 `.await` 를 넘지 않는다.

---

## 2. 심각도별 발견 사항 (Findings)

### [High-1] `POST /api/books` multipart 에 Axum 기본 본문 한도(2 MiB)가 적용됨

- **위치**: `crates/server/src/api.rs:124-162`, `crates/server/src/api.rs:216-262`
- **관찰**:
  - JSON 분기는 `axum::body::to_bytes(..., usize::MAX)` 로 한도를 우회한다 (`api.rs:264`).
  - multipart 분기는 `Multipart::from_request` 만 사용하며, 라우터에 `DefaultBodyLimit::max(...)` / `disable()` 레이어가 없다.
  - Axum 0.8 문서: Multipart 는 보안상 기본 본문 한도 **2 MiB** (`DefaultBodyLimit`). 만화 CBZ/다수 이미지는 이를 쉽게 넘긴다.
- **계약**: CONTRACT 6.5 `POST /api/books` (multipart zip/이미지), PLAN 샘플 규모(수십 MB).
- **권고**: `/api/books` (또는 api 라우터)에 `DefaultBodyLimit::max(...)` (예: 512 MiB) 또는 `disable()` + `RequestBodyLimitLayer` 를 추가하고, 2 MiB 초과 multipart 통합 테스트를 넣는다.

---

### [Medium-1] `retranslate_page` 의 클라이언트 입력 오류가 페이지를 `failed` 로 덮어씀

- **위치**: `crates/server/src/pipeline.rs:434-441`, `crates/server/src/pipeline.rs:1164-1178`, `crates/server/src/pipeline.rs:1197-1203`
- **관찰**:
  - `retranslate_page` 는 실패 시 무조건 `mark_failed` 를 호출한다.
  - `mark_failed` 는 `Error::Cancelled` 만 제외한다.
  - 따라서 잘못된 `region_id`(`InvalidInput`) 또는 OCR 없는 영역 지정으로 400 이 나가도 DB `pages.status='failed'`, `error=...` 로 바뀐다.
- **계약**: CONTRACT 6.3 의 `failed` 는 **파이프라인 단계 실패**용. 6.5 `retranslate` 의 잘못된 요청은 상태 보존이 타당하다.
- **권고**: `InvalidInput` / `NotFound` 는 `mark_failed` 대상에서 제외하거나, 검증을 `mark_failed` 바깥에서 먼저 수행한다. 통합 테스트로 “400 후에도 status 유지”를 고정한다.

---

### [Medium-2] `collect_directory` 숨김/`__MACOSX` 필터가 입력 루트의 조상 경로까지 검사함

- **위치**: `crates/server/src/ingest.rs:111-119`, `crates/server/src/ingest.rs:130-133`
- **관찰**:
  - `is_hidden_or_macosx` 는 `path.components().any(...)` 로 **절대/전체 경로**의 모든 컴포넌트를 본다.
  - 입력이 `/tmp/.work/chapter` 또는 `~/.cache/manga` 처럼 조상에 `.` 접두 폴더가 있으면, 내부의 정상 이미지도 전부 스킵되어 `no valid page images found` 가 난다.
- **계약**: CONTRACT 6.2 — zip/폴더 **내부**의 `__MACOSX/`, `.` 숨김 제외.
- **권고**: `path.strip_prefix(dir)` 상대 경로 또는 `read_dir` 항목의 `file_name()` 만 검사한다. (`collect_zip` 의 `enclosed_name()` 경로는 현행이 적절.)

---

### [Medium-3] `serve` 가 모델 누락 시 `PageEngine::load` 로 종료하지 않고 `load_deferred` 사용

- **위치**: `crates/server/src/main.rs:209-218`, `crates/server/src/pipeline.rs:298-400`
- **관찰**:
  - CLI `translate` 는 `PageEngine::load` (모델 필수)를 쓴다 (`main.rs:327`).
  - `serve` 는 주석과 함께 `load_deferred` 로 기동해 health/라이브러리를 연다.
- **계약**: CONTRACT 6.5 — 시작 시 `PageEngine::load`, **모델 누락이면 명확한 에러와 함께 종료**(단 health 에서 missing 표시는 가능해야 함). 괄호 문장과 본문이 긴장 관계이나, 문면상 기동 실패가 기본이다.
- **권고**: 코디네이터와 계약을 확정한다. (A) 문서대로 `load` + 종료, 또는 (B) deferred 를 공식화하고 CONTRACT 6.5 문구를 수정. 현 구현은 (B)에 가깝다.

---

### [Low-1] CLI `--from/--to` 와 API `from`/`to` 의 역전 범위 보정 불일치

- **위치**: `crates/server/src/main.rs:587-595` (`page_range_1based`), `crates/server/src/jobs.rs:56-67` (`clamp_range`)
- **관찰** (예: 페이지 5장, from=3, to=1):
  - CLI(1-based→0-based): `to` 를 `from_idx` 이상으로만 clamp → **단일 페이지 idx=2**.
  - API(`clamp_range`): `lo > hi` 이면 **swap** → idx **1..=3**.
- **계약**: CONTRACT 6.4/6.6 모두 “범위 보정/클램프”만 명시, 역전 시 규칙은 미기술.
- **권고**: 한쪽으로 통일(swap 또는 from 우선)하고 단위·API 테스트로 고정한다. (**확인 필요**: 의도적 차이인지.)

---

### [Low-2] `render_cache_key_for` 는 기록·삭제만 하고 조회(스킵) 경로가 없음

- **위치**: `crates/server/src/pipeline.rs:866-868`, `crates/server/src/api.rs:410-435`
- **관찰**: 렌더는 항상 재실행되고, `PageOptions.force` 는 번역 캐시에만 적용된다. 렌더 키는 PATCH 무효화용으로만 쓰인다.
- **계약**: CONTRACT 6.3 `force /*번역/렌더 캐시 무시*/`.
- **권고**: 항상 재조판이 의도라면 주석으로 명시. 스킵이 필요하면 `!force` + `cache_get` + 파일 존재 검사 경로를 추가한다.

---

### [Low-3] `JobManager::cancel_all` 이 graceful shutdown 에서 호출되지 않음

- **위치**: `crates/server/src/jobs.rs:283-288`, `crates/server/src/main.rs:258-283`
- **관찰**: `cancel_all` 은 구현돼 있으나 `serve` shutdown 경로에서 호출되지 않는다. 프로세스 종료로 태스크는 끊기지만 `CancellationToken` 명시 취소·DB `Cancelled` 전이는 없다.
- **계약**: CONTRACT 6.4 (`shutdown` 등).
- **권고**: shutdown 시 `jobs.cancel_all()` 호출 후 짧은 drain 또는 상태를 `cancelled` 로 맞춘다.

---

### [Low-4 / 확인 필요] 전역 `CompressionLayer` 와 SSE

- **위치**: `crates/server/src/api.rs:159`, `crates/server/src/api.rs:344-359`
- **관찰**: 라우터 전체에 `CompressionLayer::new()` 적용. `tower-http` 기본 predicate 가 `text/event-stream` 을 제외하는지는 **본 정적 리뷰에서 미확인**.
- **권고**: 문서/소스로 확인 후, 필요하면 SSE 를 압축 레이어 밖으로 두거나 `compress_when` 에서 제외한다.

---

### [Info-1] `pipeline_window≥2` 와 `previous_context` 동시성

- **위치**: `crates/server/src/pipeline.rs:874-891`, `992-1069`
- **관찰**: 페이지 N+1 이 N 의 LLM 완료 전에 `previous_context` 를 읽으면 이전 페이지 `ko` 가 비어 있을 수 있다. 계약상 overlap 설계의 트레이드오프 — 문서화 권장.

### [Info-2] zip `entry.size()` 기반 `Vec::with_capacity`

- **위치**: `crates/server/src/ingest.rs:198`
- **관찰**: 악의적/손상 zip 헤더의 거대 `size` 는 과도한 예비 할당을 유발할 수 있다. 상한·스트리밍 제한을 검토.

---

## 3. 점검 항목별 계약 대조 요약

| 영역 | 결과 |
|---|---|
| **SQLite / Store** | 스키마·WAL·FK·CASCADE·UNIQUE, CRUD, `upsert_regions` id/`jp`/`ko`/`font_size`/`style` 보존·stale idx 삭제, cache LIKE 이스케이프 — 일치. |
| **Ingest** | 확장자·자연 정렬·원본 바이트·손상 스킵·0페이지 에러 — 일치. **Medium-2** 수정 필요. |
| **Pipeline** | 단계·캐시 키·`dilate_mask(2)`·OCR pad 4·Semaphore(1)·흰 채우기 fallback·경로 `books/.../translated\|thumbs/{idx:03}.webp` — 일치. **Medium-1**, **Low-2**. |
| **Jobs / SSE** | 상태 전이·종료 job 즉시 terminal·고아 job `JobFailed` — 일치. **Low-3**. |
| **HTTP API** | Axum 0.8 경로·`{error}`·이미지 content-type·export 경로 탈출 차단·SPA fallback·`/api/{*rest}` JSON 404 — 일치. **High-1**. POST translate 는 `202 Accepted`(계약은 상태코드 미명시). |
| **CLI** | 서브커맨드·1-based 변환·산출물·exit 0/1/2 — 대체로 일치. **Low-1**, **Medium-3**. |
| **안전성** | 비테스트 `unwrap`/`expect`/`unsafe` 없음. 락을 await 넘어 잡지 않음. |

PLAN 6 의 PDF export 등은 CONTRACT 에 없으므로 미구현을 결함으로 보지 않았다.

---

## 4. TDD / 테스트 갭

`docs/guides/TDD.md` 3·6장 및 `TEST_MATRIX.md` server 절 기준.

1. **`docs/qa/TEST_MATRIX.md` server 절(65–69행)이 여전히 `⬜`** — 이미 존재하는 테스트 이름과 요구사항 매핑이 문서에 반영되지 않음.
2. **HTTP 통합 (`api_integration.rs`) 누락**:
   - multipart `file`/`files`/`title` 및 **2 MiB 초과** 본문.
   - `POST .../rerender`, `POST .../retranslate`(잘못된 `region_id` 시 상태 유지).
   - export `cbz`/`markdown`/`html`(현재 `json` 만).
   - `image/translated`·`thumb` 200 + `image/webp`.
   - live job `cancel` 및 live SSE(종료 job SSE 만 있음).
3. **단위 누락**:
   - ingest: 조상에 `.` 폴더가 있는 경로 (`Medium-2`).
   - pipeline: 배치 부분 실패 격리, 배치 중 취소, `force:true` 캐시 무시, `rerender`/`retranslate`.
   - jobs: live 스트림·cancel→`JobCancelled`, 고아 job 구독.
   - CLI vs API 역전 범위 (`Low-1`).
4. **약한 테스트**: `api::tests::api_error_json_shape` 는 상태코드만 보고 `{ "error": ... }` 본문을 검증하지 않음.

존재하는 강점(참고): store upsert/id 보존, ingest 자연정렬·숨김·zip, pipeline 캐시/취소, jobs terminal SSE, API glossary/create/patch/export/health/job 실패 격리 등.

---

## 5. 정적 리뷰 고지

본 문서는 **소스·계약 문서의 정적 대조만** 수행했다. `cargo test -p translate-jap-server` / `cargo build` 는 실행하지 않았다. High/Medium 항목은 빌더가 수정한 뒤 코디네이터 또는 후속 리뷰어가 테스트를 돌려 확인해야 한다.
