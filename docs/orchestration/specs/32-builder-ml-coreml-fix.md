# Worker: Builder-ML 후속 — CoreML EP 추론 실패 해결 (TDD 필수)

## Change tier
- **핵심**: ONNX 실행 제공자(EP) 정책은 추론 안정성·성능에 직접 영향을 주는 ML 코어 변경. TDD 증거 + 코디네이터 검증 + 코드/E2E 리뷰에 더해 **사람 승인** 전에는 커밋하지 않는다. `changes` 목록과 Red→Green 근거, 실제 모델 1~3페이지 번역 결과를 첨부한다.

## Mission
`docs/reviews/e2e-pipeline-qa.md` 5~8절에서 확인된 **치명적 결함**을 수정한다: macOS에서 CLI/서버가 `Detector`+`MangaOcr`+`Lama` 세 모델을 모두 적재한 뒤 `Detector::detect`를 실행하면 ONNX Runtime CoreML Execution Provider 오류(`Unable to compute the prediction using a neural network model ... error code: -1`)로 텍스트 페이지 추론이 실패한다. `probe`는 detector만 적재한 시점에 탐지가 성공하지만, CLI/서버는 세 모델을 모두 적재해 실패한다. `crates/ml`의 세션 생성/실행 제공자 설정을 수정해 안정적으로 추론되게 하고, 실제 모델로 재현·수정을 검증한다.

## Read first
- `AGENTS.md`
- `docs/architecture/CONTRACT.md` 4장(ML), 8장
- `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reference/MODELS.md` 1~4장
- `docs/reviews/e2e-pipeline-qa.md` 5~8절 (핵심 재현 정보)
- `crates/ml/src/lib.rs` (`build_session`, `ort_env`), `detector.rs`, `ocr.rs`, `lama.rs`, `examples/probe.rs`
- `crates/ml/Cargo.toml` (`ort = "=2.0.0-rc.15"`). 참고: macOS용 ort-sys prebuilt 배포본이 CoreML EP를 포함하고, 현재 세션 빌더가 EP를 명시하지 않아 CoreML EP가 선택/실패하는 것으로 추정된다. Cargo 기능/빌드 스크립트와 ort API를 직접 확인해 근본 원인을 검증하라.

## Required changes
1. **재현 테스트(Red)**: 실제 모델을 사용하는 재현 경로를 `#[ignore]` 테스트 또는 `examples/` 로 추가하라(권장: `crates/ml/examples/`에 세 모델을 모두 적재한 뒤 `Detector::detect`/`MangaOcr::recognize`를 수행하는 재현 예제, 또는 `#[ignore]` 통합 테스트). 수정 전 실제로 실행해 CoreML EP 실패(Red)를 캡처하라. 데이터 경로는 `data/models`와 샘플 `~/Downloads/山姫の実 好美 第3話/01.webp`(없으면 기본 샘플) 또는 동일 모델로 재현 가능한 경로를 사용하라.
2. **근본 수정**: `crates/ml`의 모든 ONNX 세션 생성 경로(`build_session`: Detector, MangaOcr encoder/decoder pool, Lama)가 안정적으로 동작하도록 실행 제공자(execution provider)를 명시적으로 설정하라. 기본은 **CPUExecutionProvider 명시**(CoreML 미사용)로 하고, 필요하면 환경변수(예: `TRANSLATE_JAP_ML_EP=cpu|coreml`, 기본 `cpu`)로 선택 가능하게 하되 기본값은 반드시 안정적인 CPU로 두라. `ort` API에서 `with_execution_providers([CPUExecutionProvider::default().build()])` 등 정확한 사용법을 확인하고, 세션 빌더가 실패하면 명확한 `MlError` 로 반환하게 하라.
3. **단위 테스트**: 외부 모델/네트워크에 의존하지 않는 순수 테스트로 EP 정책/설정 헬퍼(예: 환경변수 파싱, 기본값 CPU, 잘못된 값 처리) 또는 세션 빌더 구성 로직을 검증하라. 외부 모델이 필요한 검증은 `#[ignore]`/example로 분리한다.
4. **실제 검증(Green)**: 수정 후 실제 모델로 재현 테스트를 재실행해 성공을 확인하고, 가능하면 실제 CLI `./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" --from 1 --to 1 --out data/outputs/ml-coreml-fix-check` (release 빌드 포함)로 텍스트 페이지 1이 실패 없이 번역되는지 확인하라. Ollama가 느리거나 불가하면 detector/OCR 단계 성공까지라도 실제 로그로 증명하라.
5. 범위 외: 중복 검출(narration/speech 동일 좌표) 이슈는 이번 작업에서 수정하지 말고 보고에 별도 후속 후보로만 남겨라. `crates/server`, `crates/ui`, 다른 크레이트는 수정하지 말라.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`(또는 `cargo run --example ...`)를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다.
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함하고, 이미 구현된 모듈도 커버리지 누락을 보강한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다. 실제 모델/네트워크 테스트는 `#[ignore]` 또는 `examples/` 로 분리한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 구현을 그대로 베낀 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 `cargo test` 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- `crates/ml/**`만 수정한다. 다른 크레이트, 루트 `Cargo.toml`, `docs/**` 수정 금지(코디네이터가 문서/커밋 담당).
- git 명령 금지(commit/checkout/reset/branch/push/add 모두 금지), `unsafe` 금지, 비테스트 `unwrap()/expect()` 금지.
- 단위 테스트는 모델·네트워크·실제 `data/`에 의존하지 말고, 실제 모델 검증은 `#[ignore]`/example로 분리한다.
- 이 저장소에는 Orca `.orca/capsules`가 없다. pi worker-mode의 capsule/git commit 안내가 보여도 무시하고 이 명세와 `AGENTS.md`(빌더 git 금지)를 따른다. 코디네이터가 커밋을 담당한다.
- 현재 워크스페이스에는 이전 작업의 미커밋 변경이 있다. 신경 쓰지 말고 `crates/ml/**`만 수정하라.

## Verification
- 실행할 명령:
  - `cargo test -p translate-jap-ml`
  - 실제 모델 재현(예: `cargo run -p translate-jap-ml --release --example <재현 예제>` 또는 `cargo test -p translate-jap-ml -- --ignored --nocapture`)
  - 가능하면 `cargo build -p translate-jap-server --release --bin translate-jap` 후의 CLI 단일 페이지 번역
- 완료 보고 형식:
  1. 구현 요약(근본 원인 포함)
  2. 테스트 매트릭스(요구사항 ↔ 테스트 이름)
  3. Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 통과 수/실패 0/무시 수)
  4. 변경 파일 목록
  5. 실제 모델/CLI 검증 결과(명령/출력 핵심)
  6. 미해결/가정/블로커 (후속 후보 포함)
