# Worker: Builder-ColumnSplit — tall 세로 영역을 마스크 공백으로 분할해 OCR 오염 제거 (TDD 필수)

## Change tier
- **일상** (`crates/ml/src/postprocess.rs`·`lib.rs`, `crates/server/src/pipeline.rs`): TDD 증거 + 코디네이터 검증 + E2E 확인. 커밋은 코디네이터.

## Mission
E2E 검증(`docs/reviews/optimization-e2e-review.md` 4.3·6장)에서 p3(3페이지)의 OCR 원문이 오염된 원인은 detector `blk` 박스가 **세로로 적층된 서로 다른 말풍선/텍스트 블록을 하나의 긴 tall strip**(예: 180×1475, 157×2328)으로 내놓고, OCR이 이를 224×224로 스쿼시해 읽기 때문이다. 실제 p3의 tall 영역들은 마스크의 **y-투영(row projection)** 에서 말풍선 사이에 100~324px의 빈 행 구간(zero run)을 갖는다. 이 공백으로 tall 영역을 분할해 OCR 크롭을 각 텍스트 블록 단위로 만든다.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reviews/optimization-e2e-review.md` 4.3절, `docs/qa/optimization-e2e-data.md`
- `data/outputs/opt-bench-20261218-180923/data/app.db`의 p3(=page idx 2) regions: tall boxes 예 r0 (1689,219,1846,2547), r2 (795,679,974,2154), r3 (162,210,388,526)
- `crates/ml/src/postprocess.rs` (`group_and_order`, `merge_lines`, `sort_manga_order`, 테스트), `crates/ml/src/lib.rs` (공개 re-export), `crates/server/src/pipeline.rs` (`detect_or_cache`, `process_page_work` 검출 결과 사용부)
- 참고: 다른 워커가 `crates/server/src/pipeline.rs`에 마스크 스코프/무마스크 필터를 막 추가했을 수 있으니 현재 파일 상태를 먼저 확인하고 그 변경을 보존하라.

## Required changes
1. **Red 테스트 먼저** (모델/네트워크/실제 data 비의존 합성 테스트):
   - `crates/ml/src/postprocess.rs`에 `pub fn split_tall_regions(regions: Vec<TextRegion>, mask: &GrayImage) -> Vec<TextRegion>` (lib.rs re-export) 추가 및 테스트:
     - tall strip(예: 폭 180·높이 1475) 안에 마스크가 채워진 y 밴드 2개(예: y100~500, y900~1400)와 그 사이 빈 y 구간(400px)이 있으면 **2개 영역으로 분할**되고 각 bbox가 마스크 밴드를 포함하며 순서가 유지된다.
     - 세로 분절이 3개 이상(빈 구간 여러 개) → 3개 영역.
     - 같은 tall strip 안에 마스크 빈 구간이 없거나 매우 짧으면(예: <24px) **분할하지 않음**(1개 유지).
     - 가로형/정사각형 영역(height <= width*2 등)은 마스크 공백이 있어도 분할하지 않음.
     - 페이지 경계/빈 마스크/빈 regions/작은 조각(최소 높이 미만) 처리: 마스크가 전혀 없는 조각은 버리고, 빈 결과 허용. 입력 순서/`class`/`confidence` 보존.
     - 분할 후 읽기 순서(top-to-bottom, right-to-left) 유지 테스트.
   - `crates/server/src/pipeline.rs`: 검출 결과(캐시 포함)에 `split_tall_regions`이 적용되어 OCR/영역 upsert에 분할된 영역이 사용되는지 테스트. 합성 detect 캐시+마스크(예: tall 박스 1개 + y 공백)를 기존 테스트 헬퍼(deferred engine + caches)로 구성해 OCR 원문/영역 수가 분할 개수와 일치함을 검증. (실제 모델 불필요; OCR 캐시를 분할된 bbox key로 미리 넣어둘 수 있는지 확인, 어렵다면 검출 캐시 로드 직후 공개/내부 헬퍼 단위 테스트로 대체하고 근거 보고.)
2. **구현(Green)**:
   - `split_tall_regions`: tall 판정(예: `height > width * 2.0` && `height >= 200.0`) 영역마다 bbox 내부 마스크의 row 프로파일을 계산. 행별 마스크 픽셀 수가 0(또는 폭 대비 극히 낮은 임계)인 연속 구간 중 길이 >= 임계(예: `max(24, width*0.12)` 정도; p3 실제 공백 100~324px, 말풍선 내 줄 간격은 통과)만 분할 경계로 사용. 각 하위 밴드의 bbox는 원 x 범위 + 해당 y 밴드(마스크가 존재하는 min/max y로 tight하게)로 만들고, 최소 높이 미만 조각은 드롭. 결과 전체를 기존 `sort_manga_order`로 읽기 순서 정렬.
   - `crates/ml/src/lib.rs`에서 re-export. 공개 기존 API(`group_and_order` 시그니처/동작) 변경 금지.
   - `crates/server/src/pipeline.rs`: `detect_or_cache` 또는 `process_page_work`에서 검출 캐시 로드/신규 검출 모두에 대해 `split_tall_regions(detected, &mask)` 적용(다른 워커 45의 무마스크 필터/마스크 스코프와 순서가 자연스럽게 결합되도록: 분할 → 무마스크 필터 → upsert/OCR). detect 캐시 저장 포맷/키 변경 금지.
   - `unsafe`/비테스트 unwrap/expect 금지. `crates/core`·`crates/render`·`crates/llm` 수정 금지.
3. **검증**:
   - `cargo test -p translate-jap-ml` (기존 88+신규), `cargo test -p translate-jap-server` (기존 69+신규) 전부 통과.
   - 가능하면 실제 모델 예제로 p3 확인: `cargo run -p translate-jap-ml --release --example probe -- "$HOME/Downloads/山姫の実 好美 第3話/03.webp" --models-dir data/models`(인자/동작은 examples/probe.rs 확인; 결과 OCR/영역 수 인용, 모델 로드는 ~10-20s). 어렵거나 오래 걸리면 생략하고 E2E 검증으로 넘김(보고에 명시).
   - 보고: 테스트 매트릭스, 실행 명령, Red 테스트 이름/실패 메시지, 최종 통과/실패/무시 수, 변경 파일, p3 기대 효과/한계·미해결. `orca orchestration send --type worker_done`으로 제출 후 턴 종료.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- 소유 범위: `crates/ml/src/postprocess.rs`, `crates/ml/src/lib.rs`, `crates/server/src/pipeline.rs` 만 수정한다. 다른 크레이트, 루트 `Cargo.toml`, `docs/**` 수정 금지.
- git 명령 금지, `unsafe` 금지, 비테스트 `unwrap()/expect()` 금지, Ollama/네트워크 호출 금지(실제 probe 예제 제외).
- 공유 `target/` cargo 락 대기·빌드 지연은 정상이다.
- 완료 시 `orca orchestration send --type worker_done`으로 보고 후 턴 종료.
