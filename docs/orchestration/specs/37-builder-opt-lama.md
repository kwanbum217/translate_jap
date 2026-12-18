# Worker: Builder-Opt-Lama — LaMa 인페인팅 마스크 클러스터 타깃 고속화 (TDD 필수)

## Change tier
- **핵심**: ML 추론 경로(LaMa) 변경. TDD 증거 + 코디네이터 검증 + 코드/E2E 리뷰에 더해 **사람 승인** 전에는 커밋하지 않는다.

## Mission
`docs/reviews/quality-bench.md` 측정에서 전체 파이프라인 시간의 약 70~85%를 차지하는 LaMa 인페인팅(페이지당 40~84초, 512×512 타일 25~40회 추론)을 **마스크 클러스터 타깃 추론**으로 바꿔 페이지당 1초대(≥30~80배)로 줄인다. 공개 동작(`Lama::inpaint(&self, image, mask)`)과 품질 계약(마스크 외 픽셀 원본 보존, 출력 크기 동일, 빈 마스크/크기 불일치/빈 이미지 에러 처리, 페이지 전체 마스크 커버리지)은 그대로 유지한다.

## Read first
- `AGENTS.md`
- `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` 4장(ML), 8장
- `docs/reference/MODELS.md` (LaMa I/O)
- `docs/reviews/quality-bench.md` (inpaint_ms 기준선: 페이지별 40~84초, 총 시간의 ~70~85%)
- `docs/reviews/ml-coreml-fix-review.md` (EP 정책: 기본 CPU 명시 유지)
- `crates/ml/src/lama.rs` (현재 전체 구현), `crates/ml/src/lib.rs` (`build_session`, EP 정책), `crates/ml/examples/*` (기존 예제 패턴)
- 대상 데이터: `data/models/lama/lama-manga.onnx`, 샘플 페이지 `~/Downloads/山姫の実 好美 第3話/*.webp` (1967×2880), 기존 마스크 캐시 `data/cache/masks/*.png` (36개, 동일 크기)

## Current bottleneck (근거)
- 현재 `Lama::inpaint`는 512/OVERLAP=128 스트라이드로 페이지 전체(1969×2880 → 약 30~40개 창)를 훑고, 마스크가 걸린 타일마다 512×512 추론을 한다.
- 벤치 로그(`data/outputs/speed-bench-20261218-155740/run.log`): `inpaint_ms` 40,819~83,710ms/페이지, 36페이지 총 23.7분 중 대부분.

## Required changes
1. **Red 테스트 먼저**: `lama.rs`에 추론 창 계획 순수 로직(예: `plan_inpaint_windows`)을 분리하고, 외부 모델에 의존하지 않는 단위 테스트를 먼저 작성해 실패를 확인하라.
   - 빈 마스크 → 창 0개(추론 0회), 원본과 동일한 출력 복제 반환.
   - 작은 마스크 영역 1개 → 512 창 **1개**만 계획(페이지 전체 타일링 금지), 창이 마스크 bbox와 주변 컨텍스트 여백을 포함.
   - 떨어진 작은 영역 2개 → 창 2개 이하(가능하면 1~2개), 마스크 모든 픽셀이 최소 1개 창에 포함.
   - 512보다 큰 클러스터(넓거나 높음) → 해당 클러스터 영역만 커버하는 다중 창(OVERLAP 블렌딩) 폴백, 마스크 모든 픽셀 커버.
   - 페이지 경계 근처 마스크 → reflect padding으로 512 입력을 채우고 크기 초과 없이 매핑, 출력 크기 = 입력 크기.
   - 기존 계약 에러 유지: image/mask 크기 불일치, 빈 이미지.
2. **구현(Green)**:
   - 마스크의 연결 요소/근접 bbox를 클러스터링(예: 마스크 팽창 또는 여백 확장 bbox union-find; 여백 예: 32~64px)하고, 클러스터별로 필요한 512 창만 계획·추론.
   - 단일 창에 들어가는 클러스터는 1회 추론 후 **마스크 픽셀만** 결과를 복사(비마스크는 원본 유지). 여러 클러스터가 한 창에 겹치면 창 공유 가능.
   - 큰 클러스터는 클러스터 bbox(+여백) 범위만 기존 stride/overlap 블렌딩으로 처리(페이지 전체를 다시 훑지 말 것).
   - `infer_tile` 입출력 계약 유지. 세션 Mutex/EP 정책(기본 CPU) 유지. `unsafe`/비테스트 `unwrap`/`expect` 금지.
   - 품질 보존: 마스크 경계 자연스러움을 위해 클러스터 창에 충분한 컨텍스트(가능하면 ≥32~64px) 포함. 결과 누락 픽셀이 없도록(마스크 픽셀 중 acc_w==0 없음) 보장하고 테스트로 검증.
3. **벤치 예제(실제 모델, 분리)**: `crates/ml/examples/lama_bench.rs` 추가(또는 기존 예제 확장 금지, 신규 파일).
   - CLI 인자: 페이지 이미지 경로(기본 `$HOME/Downloads/山姫の実 好美 第3話/01.webp`), 마스크 PNG 경로(지정 없으면 `data/cache/masks/`에서 페이지와 동일 크기의 첫 마스크 사용).
   - 출력: 이미지 크기, 마스크 픽셀 수, 계획된 추론 창 수, 추론 총 ms, 전체 inpaint ms, 출력 저장 경로(예: `/tmp/lama_bench_out.png`).
   - release로 실제 실행: `cargo run -p translate-jap-ml --release --example lama_bench -- ...` 로 수정 후 실측치를 보고(가능하면 서로 다른 마스크 2개 이상 페이지). 마스크가 실제 페이지와 정렬된 경우를 원하면 `Detector::detect`로 페이지의 마스크를 만들어 사용해도 좋다(모델은 `data/models/`). 기준선 수치는 `docs/reviews/quality-bench.md`/로그의 페이지별 inpaint_ms를 인용.
   - 목표: 전형 페이지에서 추론 창 수 ≤ 기존의 1/5, inpaint_ms ≤ 2초(가능하면 1초 미만). 미달 시 원인과 수치를 정직하게 보고.
4. **문서 금지**: `docs/**` 수정 금지(코디네이터가 반영). `crates/ml/src/lama.rs`와 `crates/ml/examples/lama_bench.rs` 외 파일 수정 금지(다른 워커가 병렬로 crates/llm, crates/server를 수정 중이며, 사용자가 병렬 편집 중일 수 있으므로 자신의 파일만 다룬다).

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- 소유 범위: `crates/ml/src/lama.rs`, `crates/ml/examples/lama_bench.rs` 만 수정한다. 다른 크레이트, 루트 `Cargo.toml`, `docs/**`, `crates/ml/src/lib.rs`·`execution` 등 다른 파일은 수정 금지.
- git 명령 금지(commit/checkout/reset/branch/push/add 모두 금지), `unsafe` 금지, 비테스트 `unwrap()/expect()` 금지.
- 단위 테스트는 모델·네트워크·실제 `data/`에 의존하지 말고, 실제 모델 벤치는 `examples/lama_bench.rs`(release)로 분리한다.
- 이 저장소에는 Orca `.orca/capsules`가 없다. pi worker-mode의 capsule/git commit 안내가 보여도 무시하고 이 명세와 `AGENTS.md`(빌더 git 금지)를 따른다. 코디네이터가 커밋을 담당한다.
- 다른 워커가 병렬로 `crates/llm`, `crates/server`를 수정 중이다. 공유 `target/` cargo 락 대기·빌드 지연은 정상이며, 자신의 crate만 빌드/테스트하라. Ollama 호출 금지(실제 모델은 LaMa ONNX만 실행, CPU 경합 시 시간 변동 가능성 보고에 명시).

## Verification
- 실행할 명령:
  - `cargo test -p translate-jap-ml`
  - `cargo run -p translate-jap-ml --release --example lama_bench -- <이미지> <마스크>` (실제 모델 E2E 벤치, 결과 인용)
- 완료 보고 형식:
  1. 구현 요약(알고리즘·창 계획·폴백 포함)
  2. 테스트 매트릭스(요구사항 ↔ 테스트 이름)
  3. Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 통과 수/실패 0/무시 수)
  4. 변경 파일 목록
  5. 실제 모델 벤치 결과(이미지/마스크 크기, 마스크 픽셀, 창 수, 추론 ms, 총 ms, 기준선 대비 배율, 출력 경로)
  6. 미해결/가정/블로커
