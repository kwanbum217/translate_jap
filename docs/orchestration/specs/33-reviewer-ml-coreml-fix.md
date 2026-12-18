# Worker: Reviewer-CodeML — CoreML EP 수정 코드/TDD 리뷰 + 실제 모델 E2E 재검증 (읽기 전용 소스)

## Change tier
- **탐색**: 소스 코드·테스트는 수정하지 않고 리뷰 리포트(`docs/reviews/ml-coreml-fix-review.md`)와 QA 증거(`docs/qa/**`, `data/**`)만 작성한다. 머지 대상은 리포트/증빙.

## Mission
`crates/ml` CoreML EP 수정(명세 32, dispatch `ctx_3672911712b3`)이 계약·TDD·실제 모델 요구사항을 충족하는지 독립 리뷰하고, 깨끗한 새 출력 디렉터리로 실제 모델 E2E(CLI 1~3페이지)를 재실행해 이전 E2E QA에서 발견된 치명 결함이 해소됐는지 확인한다. **소스 코드·테스트는 수정하지 않는다.**

## Read first
- `AGENTS.md`
- `docs/orchestration/specs/32-builder-ml-coreml-fix.md` (빌더 지시/완료 조건)
- `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/architecture/CONTRACT.md` 4장(ML), 8장
- `docs/reference/MODELS.md` 1~4장
- `docs/reviews/e2e-pipeline-qa.md` 5~8절 (CoreML 실패/서버 정지/중복 검출 원 보고)
- `crates/ml/src/lib.rs`, `crates/ml/src/execution.rs`, `crates/ml/src/detector.rs`, `crates/ml/src/ocr.rs`, `crates/ml/src/lama.rs`, `crates/ml/src/paths.rs`, `crates/ml/src/postprocess.rs`, `crates/ml/src/error.rs`, `crates/ml/examples/coreml_repro.rs`, `crates/ml/Cargo.toml`

## Environment
- Rust: `source "$HOME/.cargo/env"`. 모델: `data/models/...` 존재. 샘플: `~/Downloads/山姫の実 好美 第3話/01.webp..36.webp` (1967×2880).
- Ollama: `http://127.0.0.1:11434`, 기본 모델 `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS` (첫 호출/로드에 시간이 걸릴 수 있음; 이미 적재됨).
- 워크스페이스에는 `crates/ml` 미커밋 변경이 있다(이전 빌더 작업 포함). 소스 파일을 **절대 수정하지 말 것**. 허용 수정 범위: `docs/reviews/**`, `docs/qa/**`, `data/**`. `rm`으로 다른 산출물 삭제 금지.
- git 상태 변경 명령 금지(읽기 전용 `git status/diff/log`만 허용).
- 장시간 프로세스는 종료하고, 서버를 띄우면 기본 포트(8787)와 겹치지 않게 `8799` 등을 쓰고 반드시 종료한다.

## Checklist (정적 리뷰)
1. **계약/근본 원인**: 모든 ONNX 세션 생성(Detector, MangaOcr encoder/decoder pool, Lama)이 `build_session`을 경유해 명시적 EP 정책(기본 CPU only, `TRANSLATE_JAP_ML_EP=cpu|coreml`, 잘못된 값은 `MlError::InvalidModel`)을 적용하는가? `with_auto_device(PreferCPU)`의 역할과 `ort` feature(`coreml`) 추가가 정당한가? 비테스트 코드에 `unwrap()/expect()/unsafe`가 없는가?
2. **TDD/테스트 품질**: 빌더가 보고한 테스트 매트릭스/Red→Green 증거가 실제 코드·실행 결과와 일치하는가? 단위 테스트가 모델/네트워크/실제 `data/`에 의존하지 않는가? `build_session_rejects_invalid_ep_selection`의 환경변수 변이가 다른 테스트와 경쟁/오염 가능성이 없는가? 실패/경계 경로 테스트가 충분한가?
3. **스냅샷**: 리뷰 기준 HEAD(`git rev-parse --short HEAD`)와 대상 파일들의 mtime/해시, 작성 시각(KST)을 리포트에 기록한다.

## Steps (모두 실제 실행 + 증거 기록)
1. `cargo test -p translate-jap-ml` 실행 → 통과 수/실패/무시 수 기록.
2. release 예제 재빌드/실행: `cargo build -p translate-jap-ml --release --example coreml_repro` 후 `./target/release/examples/coreml_repro --models-dir data/models --image "$HOME/Downloads/山姫の実 好美 第3話/01.webp"` → 출력 기록.
3. **깨끗한 CLI E2E**: 새 출력 디렉터리(예: `data/outputs/e2e-post-coreml-<시각>/`)로 release 바이너리를 다시 빌드해 1~3페이지 번역 실행:
   `cargo build -p translate-jap-server --release --bin translate-jap`
   `./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" --from 1 --to 3 --out data/outputs/e2e-post-coreml-<시각>`
   - 페이지 1·2·3 각각 결과(성공/실패, detect/ocr/inpaint/typeset ms, CoreML EP 오류 유무, 산출물 cbz/html/json/md 존재) 기록. 번역 캐시로 LLM 호출이 생략되면 `--force` 옵션 등 CLI 지원 여부를 확인해 실제 LLM 경로도 1회 확인(불가하면 그 사실을 명시).
   - 가능하면 서버 API 경로도 스모크(serve 포트 8799 → translate 또는 기존 책 1~3페이지, SSE 이벤트/실패 여부) 확인. 시간이 과도하면 CLI 결과와 사유를 기록.
4. 이전 E2E 보고의 중복 검출 이슈가 여전히 존재하는지 페이지 1 검출 영역 수/좌표로 확인(수정 범위 외 후속 후보로 기록).
5. 코드/TDD 리뷰 발견 사항을 심각도(P0/P1/P2/P3)와 파일:라인, 근거로 정리.

## TDD 준수 검증 필수
`docs/guides/TDD.md` 6장 체크리스트로 다음을 반드시 확인하고 리포트에 항목별 근거를 적는다.
- [ ] CONTRACT 공개 API/에러 경로/경계값에 대응하는 테스트가 있는가?
- [ ] 구현을 그대로 베낀 무의미한 테스트가 아닌가?
- [ ] 단위/통합 테스트가 모델·네트워크·실제 `data/`에 의존하지 않는가?
- [ ] 빌더 보고에 실제 Red→Green 증거(실패 테스트 이름/메시지 + 최종 통과 수)가 있는가?
- [ ] `cargo test --workspace`(UI는 `trunk build --release`)가 통과하는가?
- [ ] 실제 모델/네트워크 E2E는 분리(`#[ignore]`/`examples/`)되어 있고 실행 결과가 기록됐는가?
리뷰/QA 문서만 수정하며 소스 코드·테스트는 수정하지 않는다.

## Output
- `docs/reviews/ml-coreml-fix-review.md` (한국어):
  - **대조 스냅샷**: HEAD 해시, 주요 파일 mtime/해시, 작성 시각(KST)
  - 요약(통과/주의/치명 개수) 및 판정(승인 가능/수정 필요)
  - 코드 리뷰: P0~P3 발견(파일:라인/증상/근거), 확인된 계약 항목
  - TDD 검증 체크리스트 항목별 근거(빌더 보고 vs 실제)
  - 실제 모델 E2E 결과: 실행 명령 전문, 테스트 통과 수, repro 출력, CLI 페이지 1~3 로그/산출물, CoreML 오류 0건 여부, 중복 검출 관찰
  - 미해결/가정/블로커
- 완료 보고(`orca orchestration send --type status`)에 테스트 매트릭스, 실행한 명령/결과 요약, 스냅샷(HEAD/mtime), 리포트 경로를 포함해 턴을 종료한다.
