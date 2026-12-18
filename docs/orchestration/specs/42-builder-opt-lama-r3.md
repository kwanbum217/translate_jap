# Worker: Builder-Opt-Lama-R3 (follow-up 37r2) — LaMa 실측 100배 고속화: 전면 다운스케일/CoreML/스레드 실험 + 채택 (TDD 필수)

## Change tier
- **핵심**: ML 추론 경로(LaMa) 변경. TDD 증거 + 코디네이터 검증 + 코드/E2E 리뷰 + **사람 승인(`Human-Approved:`)** 전 커밋 금지.

## Mission
worker 37r2가 마스크 클러스터 타깃 창(`plan_inpaint_windows`)으로 `crates/ml/src/lama.rs`를 개선했지만, 실제 캐시 마스크가 페이지 전역에 넓게 분산(중앙값 7.8%, 최대 22% 커버리지; 40개 그리드 타일 중 35~40개 커버)해 실측 12~22초/페이지로 **목표(≤2초, 가능하면 ≤1초) 미달**했다. 이제 실제 페이지 마스크 기준으로 **페이지당 ≤2초(목표 ≤1초)를 달성**하고 품질을 유지하는 방식을 실험·구현·벤치하라. 현재 작업 트리에는 37r2의 `lama.rs` 변경과 `examples/lama_bench.rs`가 있다(미커밋).

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` 4장(ML), `docs/reference/MODELS.md` (LaMa 512×512 고정 입력)
- `docs/reviews/quality-bench.md` (inpaint 40~84초/페이지)
- `crates/ml/src/lama.rs` (현재 구현), `crates/ml/examples/lama_bench.rs`, `crates/ml/src/lib.rs` (`build_session`), `crates/ml/src/execution.rs` (EP 정책), `crates/ml/Cargo.toml` (`coreml` feature 활성)
- 실제 마스크 통계: `data/cache/masks/*.png` (36개, 1960~1983×2880, 커버리지 0~22%, 중앙값 7.8%)

## Required work
1. **실측 기준 먼저**: 벤치 예제가 임의의 같은 크기 캐시 마스크를 쓰지 말고, **페이지별 실제 detector 마스크**로 측정하도록 개선하라(예: `Detector`로 페이지 이미지에서 mask를 얻거나, `translate_jap_core::hash`의 image sha로 `data/cache/masks/{sha}.png`를 찾아 사용; 파이프라인과 동일한 전처리 경로 확인). 3개 이상 페이지에서 기존 클러스터 방식 대비 실측 ms/창 수를 기록.
2. **후보 실험(수치 측정 후 채택)**:
   - **A. 전면(coarse) 단일 추론**: 페이지+마스크를 512×512(비율 유지, 남는 영역 reflect/edge pad)로 다운스케일 → LaMa 1회 추론 → 원본 크기로 업샘플 → **원본 마스크 픽셀만** 합성(비마스크는 원본 그대로). 예상: 1회 추론 ~0.8~1.2초 → 기준선 대비 40~80배. 인코딩/리사이즈 비용 포함 실측. 마스크 리사이즈 규칙(any mask pixel → nonzero)과 좌표 매핑 순수 로직 테스트 필수.
   - **B. CoreML EP (LaMa 한정)**: `TRANSLATE_JAP_ML_EP=coreml`은 OCR에서 문제가 있었지만 LaMa만 CoreML로 돌리는 선택지(세션 빌더 파라미터 또는 별도 env 예: `TRANSLATE_JAP_LAMA_EP`)를 실험하라. 세션 빌드(컴파일) 시간 cold/warm 분리 측정, 15창 추론 시간, 출력 동일성(CPU 결과와 픽셀/PSNR/오류 여부) 확인. CoreML이 크래시하거나 품질 문제가 있으면 채택하지 말고 근거 기록. OCR의 EP 정책/기본 CPU 동작은 건드리지 말 것(기본 동작 유지, 회귀 테스트).
   - **C. 스레드/병렬 튜닝**: ORT 세션 intra_threads 변경 또는 창 병렬 추론(세션 복제 등)이 효과적이면 실측. 과도한 복잡도는 금지.
   - A와 B를 조합(A+CoreML)할 수도 있다. **품질 대비 최선**을 채택하되, 목표 ≤2초 달성 여부를 정직하게 보고.
3. **품질 검증**: 채택 방식의 결과를 기존 고해상도 클러스터/타일링 결과와 비교하라. 최소 2페이지에서 before/after PNG를 `data/debug/`에 저장하고 경로를 보고(코디네이터가 열어 시각 확인). 마스크 외 픽셀 완전 보존(테스트로 보장), 경계 이음새/블러/왜곡 여부를 관찰해 보고. 품질 저하가 뚜렷하면(예: 굵은 선/배경 패턴 소실) 2단계(coarse + 고해상도 보정) 또는 1024 해상도(2×2 창, ~4초) 대안을 제시하고, **기본 동작은 품질 허용 범위 내에서 가장 빠른 것**으로 결정하되 근거를 명확히.
4. **TDD**: 새 매핑/리사이즈/선택 로직은 실패 테스트 먼저(Red) → 최소 구현(Green). 기존 64개 단위 테스트 및 공개 동작(`Lama::inpaint`, 크기 불일치/빈 이미지 에러, 비마스크 보존, `Send+Sync`, 기본 EP CPU) 유지. 새 공개 API를 추가하지 말거나 최소화(내부/설정 env). `unsafe`/비테스트 unwrap/expect 금지. git 금지.
5. **소유 범위**: `crates/ml/src/lama.rs`, `crates/ml/examples/lama_bench.rs`, 필요 시 `crates/ml/src/lib.rs`, `crates/ml/src/execution.rs`, `crates/ml/Cargo.toml`(feature 변경 필요 시에만). 다른 크레이트/`docs/**` 수정 금지(코디네이터가 문서/커밋).
6. **보고**: (a) 테스트 매트릭스, (b) 실제 실행 명령, (c) Red 테스트 이름/실패 메시지, (d) 최종 `cargo test -p translate-jap-ml` 통과 수/실패/무시, (e) 페이지별 실측 표(방식별 ms, 창 수, 예상 배율; 3페이지 이상), (f) 품질 비교 요약과 이미지 경로, (g) CoreML 실험 결과(성공/실패·빌드시간·추론시간), (h) 미해결/한계. 완료 시 `orca orchestration send --type worker_done`으로 제출.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- git 명령 금지, `unsafe` 금지, 비테스트 `unwrap()/expect()` 금지. 다른 크레이트·문서 수정 금지.
- 실제 모델 벤치는 `examples/lama_bench.rs` release 실행만 사용(단위 테스트는 모델 비의존). Ollama 호출 금지.
- 완료 시 `orca orchestration send --type worker_done`으로 보고 후 턴 종료.
