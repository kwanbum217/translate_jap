# Worker: Reviewer-E2E-Backend — 실제 모델/샘플 파이프라인 검증 (읽기 전용 소스)

## Change tier
- **탐색**: 제품 코드는 수정하지 않고 실제 모델/API E2E 검증 결과를 `docs/reviews/`·`docs/qa/`·`data/`에만 기록한다. 머지 대상은 리포트/증빙뿐.

## Mission
실제 ONNX 모델, Ollama, 샘플 만화로 백엔드 파이프라인(ML→OCR→LLM→Render→Server/CLI)을 검증하고 품질/성능/문제를 리포트한다. **소스 코드는 수정하지 않는다.** UI 소스/빌드는 다른 빌더가 동시에 작업 중이므로 이번 과업에서는 제외하고(뒤따르는 UI E2E에서 별도 검증), 서버 API와 CLI까지만 검증한다.

## Read first
- `AGENTS.md`
- `docs/architecture/CONTRACT.md` sections 6.5–6.8, 8
- `docs/guides/TDD.md`, `docs/qa/TEST_MATRIX.md`
- `docs/reference/MODELS.md`
- `docs/orchestration/specs/07-reviewer-e2e.md` (참고용; 단 UI 단계는 이번 범위 제외)

## Environment
- Rust: `source "$HOME/.cargo/env"`. Ollama: `http://127.0.0.1:11434`, 모델 env `OLLAMA_MODEL` 또는 기본 `richardyoung/qwen4-35b-a3b-rebel-think-uncensored:IQ3_XXS`. 첫 호출은 모델 로드로 1~2분 이상 걸릴 수 있다.
- 모델 파일 `data/models/...` 존재(확인됨). 샘플 `~/Downloads/山姫の実 好美 第3話/01.webp..36.webp`.
- 다른 워커가 서버/UI 테스트를 돌리므로 `target/` 락 대기가 있을 수 있다. 장시간 프로세스는 반드시 종료하고, 포트는 `8799` 등 기본(8787)과 겹치지 않게 사용한다.
- 소스 파일을 수정하지 않는다. 허용 수정 범위: `docs/reviews/e2e-pipeline-qa.md`, `docs/qa/**`, `data/**`(임시/산출물). `rm`으로 기존 다른 산출물 삭제 금지.
- git 명령 금지.

## Steps (실제 실행 + 증거 기록)
1. **기본 상태**: `cargo test --workspace` 결과 요약(이미 통과 중이어도 재실행 결과 기록; 실패 시 상세). `cargo build -p translate-jap-server --bin translate-jap` 등 필요한 빌드만 실행(전체 release 빌드는 시간 허용 시).
2. **ML probe**: `cargo run -p translate-jap-ml --release --example probe` 실행. `data/debug/ocr.json`, `clean.png`, `boxes.png`, `detect-mask.png`, region crop 생성/내용 확인. detector raw/grouped count, OCR 텍스트(전체/요약), OCR/Lama/detector 타이밍 기록. 산출물 복사본을 `docs/qa/ml-*.png`, `docs/qa/ml-ocr.json` 등으로 보존.
3. **Render sample**: `cargo run -p translate-jap-render --example render_sample` 결과 확인(필요 시 `docs/qa/render-sample.png` 갱신/비교; 기존 파일 보존 주의) 및 픽셀/크기 정보 기록.
4. **CLI health/models**: `cargo run -p translate-jap-server --bin translate-jap -- models` 및 `-- health` 실행 결과 기록(모델 ready, Ollama 상태). (Ollama가 미기동이면 그 사실을 명확히 기록하고 진행 가능 항목만 실행.)
5. **샘플 1~3페이지 번역**: `translate-jap translate ~/Downloads/山姫の実 好美 第3話 --to 3 --out data/outputs/e2e-sample` (CLI 인자 실제 help 확인 후 동등 명령). 출력 `pages/001..003.webp`, `translation.md/html/json`, `translated.cbz` 생성/크기 확인. OCR 원문↔번역문 품질(의미 전달, 자연스러움, 가나/한자 잔존, 길이/잘림) 기록. 가능하면 번역 이미지를 열어 시각 검증(잘림/겹침/인페인팅 흔적). 시간 허용 시 동일 명령 2회차로 캐시 hit/속도 차이 확인. 산출물 요약을 `docs/qa/e2e-*`로 복사(대용량 원본 이미지 복사는 필요한 대표 1~3장만, `data/` 밖 커밋 대상은 텍스트/대표 스크린샷만).
6. **Server API 스모크**: 임시 데이터 디렉터리(예: `TRANSLATE_JAP_DATA_DIR=$PWD/data/e2e-server-data`, `TRANSLATE_JAP_MODELS_DIR=$PWD/data/models`)로 `translate-jap serve --no-warmup --port 8799` 백그라운드 실행 후 `curl`:
   - `GET /api/health`, `GET /api/books`, `GET /api/glossary`,
   - `POST /api/books` 경로 등록(샘플 폴더 또는 상대 복사),
   - `POST /api/books/{id}/translate` → `GET /api/jobs/{id}` 및 SSE `/api/jobs/{id}/events` 종료 이벤트 확인(가능하면),
   - 내보내기 JSON/HTML 등 1개 확인.
   - 검증 후 서버 프로세스 반드시 종료. 포트/프로세스 잔류 확인.
7. **정리**: 띄운 프로세스/서버 종료, 임시 파일은 `data/` 하위에만 둔다. `git status` 금지 대신 수정 파일이 허용 범위인지 스스로 점검.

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
- `docs/reviews/e2e-pipeline-qa.md` (한국어): 실행 명령/실제 결과, 단계별 타이밍, ML/번역 품질 표(원문↔번역 샘플), 산출물 경로, 발견 이슈(심각도/증상/재현/추정 원인), 미해결/환경 제약.
- `worker_done` 보고에 치명/높음 이슈, 산출물 경로, 성능 수치, 실행하지 못한 항목을 요약한다.
