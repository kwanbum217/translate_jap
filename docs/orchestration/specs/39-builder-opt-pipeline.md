# Worker: Builder-Opt-Pipeline — 서버 파이프라인 중첩 실행·실패 페이지 출력 누락 방지 (TDD 필수)

## Change tier
- **일상**: `crates/server/src/pipeline.rs`·`main.rs` 파이프라인/CLI 출력 개선. TDD 증거 + 코디네이터 검증 + 리뷰어 판정. 단, `store.rs`/`api.rs`/`core`는 수정 금지(핵심 경로).

## Mission
전체 번역 파이프라인의 벽시계 시간에서 **번역(LLM)과 클린 배경(Inpaint/캐시) 직렬 실행**을 없애 두 단계를 중첩 실행하고, 페이지가 실패해도 CLI 산출물(CBZ/문서/페이지 이미지)에서 **페이지가 누락되지 않도록 원본 폴백**을 추가한다. 또한 PNG 인코딩 같은 무거운 동기 작업을 async 런타임 밖(spawn_blocking)으로 옮긴다. `docs/reviews/quality-bench.md`: 36페이지 중 10페이지가 `validation failed`로 실패해 `pages/008.webp` 등이 출력에서 빠졌다(누락 10페이지).

## Read first
- `AGENTS.md`
- `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` 6장(서버/파이프라인), 7장(CLI/출력), 8장
- `docs/reviews/quality-bench.md` (실패 페이지·누락·단계 지연)
- `crates/server/src/pipeline.rs` (`process_page_work`, `clean_background`, `render_and_save`, `translate_targets`, `translate_book_with_progress`), `crates/server/src/main.rs` (출력 산출물 루프), `crates/server/src/jobs.rs` (영향 없음 확인용)
- `crates/core/src/config.rs` (기본 `pipeline_window=2`, `force` 의미)
- 관련 테스트: `pipeline.rs` 하단 `#[cfg(test)]` (`deferred_engine`, `batch_continues_after_first_page_failure` 등)

## Required changes
1. **Red 테스트 먼저** (임시 디렉터리/닫힌 포트/가짜 캐시만 사용, 실제 모델·네트워크·Ollama 금지):
   - **실패 페이지 원본 폴백**: 페이지가 LLM/추론 실패로 `translated_path`가 없어도 CLI 산출물에 페이지 원본 이미지가 번역 결과 폴백으로 포함되고, `translation.json/md/html` 문서와 CBZ 엔트리에 해당 페이지가 들어가며, `summary.failed`와 종료 코드(2)는 유지되는지 검증하는 테스트를 작성. 테스트 대상이 파일시스템 루프이면 순수 헬퍼(예: 출력 항목 계획/폴백 경로 판정/이미지 인코딩)로 분리해 단위 테스트로 검증하고, 가능하면 `deferred_engine`+실제 임시 book/store로 파이프라인 실패 페이지 상태도 검증하라.
   - **Clean 배경/번역 중첩 및 실패 격리**: 중첩 실행 리팩터 후에도 (a) 번역 성공 시 클린 배경이 그대로 렌더에 사용되고, (b) 번역 실패 시 페이지 실패 처리·캐시/상태가 기존 계약과 동일하며, (c) 취소(`CancellationToken`) 시 `Error::Cancelled`로 종료되고 부분 상태가 남지 않는지 테스트. 가능하면 중첩 실행을 검증할 수 있도록 단계 조합을 작은 테스트 가능 단위로 분리(예: 클린 배경 future와 번역 future를 `join`하는 헬퍼; 테스트에서 지연 채널/Barrier로 순서 역전을 확인).
   - **PNG 인코딩 offload**: `clean_background`의 `encode_png_rgb` 등 동기 인코딩을 `spawn_blocking`으로 옮긴 뒤 동일 출력(파일 존재/크기/디코딩 동일)을 검증하는 테스트. 비테스트 `unwrap/expect` 금지, `unsafe` 금지.
2. **구현(Green)**:
   - `process_page_work`: OCR/상태 갱신 후 **클린 배경 생성(`clean_background`)과 번역 단계(`translate_targets`+DB 갱신)을 동시에 진행**(`tokio::try_join!` 또는 `select` 기반 취소 안전 조합). 
     - `timings.translate_ms`와 `timings.inpaint_ms`는 각 단계의 개별 소요 시간(중첩되어도 각각 실제 작업 시간), `timings.total_ms`는 벽시계 총합을 기록.
     - 이벤트 순서(`PageTranslated` → `PageRendered`)와 페이지 상태 전이(`OcrDone`→`Translated`→`Done`)는 기존 계약 유지. 클린 배경 실패(LaMa 실패 시 흰색 폴백) 동작 유지.
     - 취소 시 두 작업 모두 취소 가능해야 하며 캐시 파일 반쯤 쓰기 방지(기존 atomic write 방식 확인).
     - 번역 실패 시 클린 배경 작업이 완료돼도 페이지는 기존처럼 Failed + error 저장, 배치는 계속.
   - `main.rs` 출력 산출물: `translated_path`가 없는(또는 파일이 없는) 페이지에 대해 **원본 이미지 폴백**을 포함하라.
     - 출력 파일명은 기존 규격 `pages/{idx+1:03}.webp` 유지. 원본 이미지는 `image` 크레이트(또는 `translate_jap_render` 공개 인코더)로 WebP 인코딩(파이프라인 렌더 품질과 동등한 수준, 예: q≈90; 기존 render crate에 webp 저장 함수가 있으면 재사용; 없으면 server의 image feature 확인).
     - CBZ 엔트리 및 `translation.json/md/html` 문서에 해당 페이지를 포함(번역문 없는 페이지는 jp만/ko 빈 문자열 또는 원본 폴백 표시; 문서 스키마 `PageDocument`/`RegionDocument` 유지). 페이지 수/순서 보존 확인.
     - 페이지 실패 상태·error·`summary.failed`·종료 코드 2 계약은 변경하지 말 것. UI/DB 스키마 변경 금지(`store.rs`/`api.rs` 수정 금지).
   - `clean_background`: PNG 인코딩·파일 쓰기 등 블로킹 I/O를 `spawn_blocking`으로 오프로드해 다른 페이지의 비동기 작업이 멈추지 않게 하라(기능·캐시 경로·파일 포맷 동일). 불필요한 전체 `mask.pixels().any()` 반복 스캔 같은 미세 비용도 점검(너무 과한 리팩터는 금지).
   - 범위 밖: `crates/llm`, `crates/ml`, `crates/core`, `crates/render`, `crates/ui`, `store.rs`, `api.rs`, `jobs.rs` 수정 금지. 다른 워커가 `crates/llm`, `crates/ml`를 병렬 수정 중이므로 공개 API는 현재 시그니처 그대로 사용.
3. **검증**:
   - `cargo test -p translate-jap-server` 전체 통과(실패 0).
   - 가능하면 `cargo build -p translate-jap-server --release --bin translate-jap` 컴파일 확인(락 대기 정상).
   - 실제 모델/Ollama E2E는 이 워커가 실행하지 않는다(리뷰어가 수행). 단위 테스트 외 실제 상태 의존 테스트 금지.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- 소유 범위: `crates/server/src/pipeline.rs`, `crates/server/src/main.rs` 만 수정한다. 다른 크레이트, 루트 `Cargo.toml`, `docs/**` 수정 금지(코디네이터가 문서/커밋 담당).
- git 명령 금지(commit/checkout/reset/branch/push/add 모두 금지), `unsafe` 금지, 비테스트 `unwrap()/expect()` 금지.
- 단위 테스트는 모델·네트워크·실제 `data/`에 의존하지 말고, 실제 모델 검증은 `#[ignore]`/example로 분리한다.
- 이 저장소에는 Orca `.orca/capsules`가 없다. pi worker-mode의 capsule/git commit 안내가 보여도 무시하고 이 명세와 `AGENTS.md`(빌더 git 금지)를 따른다. 코디네이터가 커밋을 담당한다.
- 다른 워커가 병렬로 `crates/ml`, `crates/llm`을 수정 중이고, 기존 미커밋 변경이 있을 수 있다. 신경 쓰지 말고 소유 파일만 수정하라. 공유 `target/` cargo 락 대기·빌드 지연은 정상이다. Ollama/네트워크 호출 금지.

## Verification
- 실행할 명령:
  - `cargo test -p translate-jap-server`
  - `cargo build -p translate-jap-server --release --bin translate-jap` (가능하면)
- 완료 보고 형식:
  1. 구현 요약(중첩 구조·폴백 출력·offload)
  2. 테스트 매트릭스(요구사항 ↔ 테스트 이름)
  3. Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 통과 수/실패 0/무시 수)
  4. 변경 파일 목록
  5. 실제 모델/네트워크 테스트 결과(해당 시, 미실행 시 명시)
  6. 미해결/가정/블로커
