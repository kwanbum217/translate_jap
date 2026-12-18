# Worker: Builder-Server 후속 — SSE 압축 확인 및 리뷰 테스트 갭 보강

## Mission
`docs/reviews/server-review.md`의 남은 Low/테스트 갭 중 코디네이터가 승인한 범위를 TDD로 마무리한다. 이미 완료된 High/Medium/Low-1/Low-3 수정(512MiB multipart, retranslate 상태 보존, hidden ancestor, shutdown cancel_all, inverted range swap)은 유지한다.

## Change tier
- **일상**: 계약 내부 회귀 테스트 보강(SSE 압축, multipart 경계, rerender/retranslate, export 등). TDD 증거 + 코디네이터 검증 + 리뷰어 판정으로 처리(사람 승인 불필요). 계약/스키마 변경이 필요하면 핵심으로 승격.

## Read first
- `AGENTS.md`
- `docs/architecture/CONTRACT.md` sections 0, 6.1–6.7
- `docs/guides/TDD.md`
- `docs/reviews/server-review.md`
- `crates/server/**` (src + tests) 및 `crates/server/Cargo.toml`

## Required work
1. **SSE + `CompressionLayer` 확인(꼭 필요)**: `crates/server/src/api.rs`의 전역 `CompressionLayer::new()`가 `text/event-stream` 응답을 압축/버퍼링하지 않는지 tower-http 소스/문서 또는 실제 통합 테스트로 확인한다. SSE가 압축 대상이 될 수 있다면 `text/event-stream`을 제외하는 predicate/레이어 구성으로 수정하고, `Accept-Encoding: gzip`을 보내도 SSE 응답에 `content-encoding`이 없거나 스트리밍이 유지됨을 검증하는 통합 테스트를 추가한다. 이미 안전함이 확인되면 그 근거와 테스트(또는 문서화 주석)를 남긴다.
2. **HTTP 통합 테스트 갭 보강** (`crates/server/tests/api_integration.rs`, 임시 디렉터리/닫힌 Ollama 포트, 모델/네트워크 비의존):
   - multipart `POST /api/books`로 2 MiB 초과 업로드(예: 큰 PNG 1장 또는 ZIP/CBZ) 성공 및 `title`/`file`/`files` 필드 동작 확인. 2MiB 초과가 실제 라우터를 통과하는지 검증한다.
   - `POST /api/pages/{id}/rerender`와 `POST /api/pages/{id}/retranslate`의 정상/오류 응답; 잘못된 `region_id` retranslate 시 400 `{error}`이며 페이지 상태가 유지되는지 HTTP 레벨에서 고정(단위 테스트가 이미 있으면 HTTP 경로도 확인).
   - 내보내기 `cbz` / `markdown` / `html` 각각 생성 + `GET /api/exports/{*path}` 다운로드/경로 탈출 차단 중 기존에 없는 것.
   - live job `cancel` → `JobCancelled`/cancelled 상태 전이(또는 기존에 검증된 경로 확인) 및 live SSE 스트림 이벤트 확인.
   - 페이지 이미지 kind(`original`/`translated`/`thumb`) content-type/404 중 기존에 없는 경계 확인.
3. **Pipeline/Jobs 단위 테스트 갭 중 실용적인 항목**:
   - 배치 부분 실패 격리(한 페이지 실패 후 다음 페이지 계속) — deferred engine/임시 store로 결정적 검증 가능한 범위.
   - `force: true`가 번역 캐시를 무시하는지 기존 mock/cache 구조로 검증 가능하면 추가.
   - `translate_targets` 취소/캐시 경계는 기존 테스트 유지·보강.
   - 불필요하게 큰 리팩터링은 하지 말고, 테스트가 실제 계약 동작을 검증하도록 한다.
4. 각 새 테스트/수정은 먼저 Red를 확인하고 최소 구현으로 Green을 만든다(특히 SSE 동작 변경 시).

## Coordinator decisions (do not change)
- `serve`의 `load_deferred` 유지(계약 문구 불일치는 코디네이터가 문서에서 정리).
- render-cache skip 알고리즘은 이번 범위 아님(현행 항상 재렌더 유지, 필요 시 주석만).
- 공개 API/DB/JSON/상태코드 형식 변경 금지.

## TDD and verification
- `source "$HOME/.cargo/env" && cargo test -p translate-jap-server` (lib/bin/integration/doc 전체)
- `source "$HOME/.cargo/env" && cargo test --workspace`
- 경고 0 확인 (`cargo check -p translate-jap-server --all-targets`).
- `worker_done` 보고에 테스트 매트릭스, Red→Green 증거, 실행 명령/실제 결과, 남은 이슈를 포함한다.

## Constraints
- `crates/server/**`만 수정한다. 다른 크레이트, 루트 Cargo.toml, `docs/**` 수정 금지.
- git 명령 금지, `unsafe` 금지, 비테스트 `unwrap()/expect()` 금지.
- 실제 모델/Ollama/네트워크 호출 금지(테스트는 임시 디렉터리 + 닫힌 포트).

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 테스트/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 컴파일 실패 테스트 이름/오류)을 캡처한다. SSE/압축 predicate 수정 전에는 압축 헤더/스트림을 검증하는 테스트가 먼저 실패해야 한다.
3. 단위/통합 테스트는 모델·네트워크·실제 `data/`에 의존하지 않고 임시 디렉터리/닫힌 포트를 사용한다.
4. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. "TDD로 했다"는 서술만으로는 인정되지 않는다.
5. 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. 공개 동작/계약을 검증한다.
6. 이 저장소에는 Orca `.orca/capsules`가 없다. pi worker-mode의 capsule/git commit 안내가 보여도 무시하고 이 명세와 `AGENTS.md`(빌더 git 금지)를 따른다. 코디네이터가 커밋을 담당한다.
