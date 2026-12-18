# Worker: Reviewer-E2E-Opt2 — 웨이브 3 품질 수정 후 콜드 36페이지 최종 실측 검증 (탐색)

## Change tier
- **탐색**: 제품 코드·테스트 수정 금지. 리포트/증빙 작성만. 커밋은 코디네이터.

## Mission
웨이브 3 품질 수정(마스크 스코프·무마스크 오검출 제거, tall strip 분할, LLM 출력예산 4096·재시도 2회)이 반영된 **커밋 HEAD `b9b42eb`** 트리를 콜드 36페이지 실측 E2E로 검증하라. 직전 E2E(`docs/reviews/optimization-e2e-review.md`, `data/outputs/opt-bench-20261218-180923/`) 대비 속도·실패·품질 개선과 남은 결함을 독립 확인한다.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reviews/optimization-e2e-review.md`, `docs/qa/optimization-e2e-data.md`
- `docs/architecture/CONTRACT.md` 5~7장, `docs/reference/MODELS.md` 4장
- `docs/orchestration/README.md` 최신 로그 (45/46/47 변경점·기준선)
- `crates/server/src/main.rs` CLI 인자

## Required work
1. **스냅샷**: `git rev-parse HEAD`(=b9b42eb 기대), `git status --short`(허용: untracked `.sakana/`, 빈 receipts `.err` 등; 소스 수정 없어야 함), `date` (KST).
2. **워크스페이스 테스트**: `cargo test --workspace` (긴 timeout 또는 백그라운드+대기). 통과/실패/무시 수 기록. 실패 시 소스 수정 금지·보고.
3. **릴리스 빌드**: `cargo build -p translate-jap-server --release --bin translate-jap`.
4. **실측 E2E (콜드, 캐시 오염 없이)**:
   - `TRANSLATE_JAP_DATA_DIR=data/outputs/opt-bench3-<YYYYMMDD-HHMMSS>/data`
   - `TRANSLATE_JAP_MODELS_DIR=$PWD/data/models`, `RUST_LOG=info`
   - `/usr/bin/time -l ./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" --from 1 --to 36 --out data/outputs/opt-bench3-<ts>/out --force --json > data/outputs/opt-bench3-<ts>/run.log 2>&1`
   - 총 벽시계, exit code, summary. 단계별(decode/detect/ocr/translate/inpaint/typeset/total) 합계·P50/P95·최대를 파싱해 직전 E2E(총 250.5s, inpaint 39.6s, translate 233.9s, 실패 7)와 비교 표.
   - **출력 완결성**: `out/pages/` 36개(001~036.webp), CBZ 엔트리 수/이름, `translation.json` 페이지 수 36/순서, md/html 페이지 수, 실패 페이지 존재 시 원본 폴백 여부, exit code.
5. **품질 검증 (핵심 체크리스트)**:
   - **p1**: 오검출/중복 제거로 '그것은' 오버레이가 사라졌는지(regions 수/내용), 표지 제목(원본 일본어 텍스트)이 보존되는지(원본 vs 번역본 crop/육안). `data/outputs/opt-bench3-.../out/translation.json` p1 regions 확인.
   - **p3**: tall strip 분할 결과 region 수/bbox/OCR jp 원문이 깨끗해졌는지(직전 E2E에서 r2/r3가 여러 말풍선 합쳐진 긴 문자열이었음), 번역/렌더 결과가 말풍선별로 자연스러운지(원본 vs 번역본 crop/육안; `docs/qa/opt-e2e2-*.png`로 작게 저장 가능).
   - **p33**: 마스크 스코프 후 작가의 글 본문이 보존되고 '33'만 처리되는지(원본 vs 번역본/클린배경, 직전 P0 해소 확인). `out/translation.json` p33 regions/ko 확인.
   - **LLM 실패**: 직전 실패 7페이지(15,18,19,20,23,25,26) 중 이번 성공/실패 목록과 실패 이슈 유형(InvalidJson/ChineseMix/JapaneseRemains), 총 실패 페이지 수. `run.log`에서 `translation validation failed` 줄·`[page.failed]` 근거 수집.
   - **육안**: 최소 p1·p3·p33·p20(이전 InvalidJson)·p26(이전 InvalidJson) 원본 vs 번역본 비교. 한국어 가독성/잘림/오버레이/남은 일본어/coarse 인페인팅 블러·아티팩트(특히 큰 마스크) 관찰. 필요 시 crop PNG를 `docs/qa/opt-e2e2-*.png` (각 ≤1MB)로 저장하거나 `data/outputs/...` 경로 인용.
6. **산출물**:
   - `docs/reviews/optimization-e2e-review2.md` (한국어): 스냅샷, 실행 명령, 테스트/빌드 결과, 속도 표(직전·기준선 대비), 실패/폴백/출력 완결성, p1/p3/p33/LLM/육안 검증, TDD 체크리스트 항목별 판정, 잔여 병목·남은 결함·제안.
   - `docs/qa/optimization-e2e-data2.md`: 원시 로그/요약·페이지별 타이밍·실패 목록·파일 경로.
   - 프로세스 정리 확인. git 명령(커밋/체크아웃/리셋/push/add) 금지(읽기 전용 status/diff/rev-parse만 허용). 소스·기존 data/cache 변경 금지(콜드 실행은 별도 data dir).
7. **보고**: `orca orchestration send --type worker_done --subject "Reviewer-E2E-Opt2 완료" --body-file <요약파일 또는 본문> --json`. 핵심 수치(총 벽시계, inpaint/translate 합계, 배율, 실패 수/목록, 출력 36/36, p1/p3/p33 결과, 테스트 결과)와 산출물 경로·한계 포함.

## TDD 준수 검증 필수
`docs/guides/TDD.md` 6장 체크리스트로 다음을 반드시 확인하고 리포트에 항목별 근거를 적는다.
- [ ] CONTRACT 공개 API/에러 경로/경계값에 대응하는 테스트가 있는가?
- [ ] 구현을 그대로 베낀 무의미한 테스트가 아닌가?
- [ ] 단위/통합 테스트가 모델·네트워크·실제 `data/`에 의존하지 않는가?
- [ ] 빌더 보고에 실제 Red→Green 증거(실패 테스트 이름/메시지 + 최종 통과 수)가 있는가?
- [ ] `cargo test --workspace`(UI는 `trunk build --release`)가 통과하는가?
- [ ] 실제 모델/네트워크 E2E는 분리(`#[ignore]`/`examples/`)되어 있고 실행 결과가 기록됐는가?
리뷰/QA 문서만 수정하며 소스 코드·테스트는 수정하지 않는다.

## Constraints
- 소스 코드·테스트·`Cargo.toml`·`scripts/**` 수정 금지. 쓰기 허용: `docs/reviews/optimization-e2e-review2.md`, `docs/qa/optimization-e2e-data2.md`, `docs/qa/opt-e2e2-*.png`(작게), `data/outputs/opt-bench3-*`(gitignored).
- 기존 `data/cache/`·모델 파일 제거/변경 금지. 서버를 띄웠다면 반드시 종료.
- git 명령 금지(읽기 전용 허용). Ollama는 필요 시 사용(모델 qwen4-35B, keep_alive -1). 장시간 명령은 백그라운드+로그 대기 가능.
- 완료 시 `orca orchestration send --type worker_done`으로 보고 후 턴 종료.
