# Worker: Reviewer-E2E-Opt3 — 웨이브 4 품질 수정 후 콜드 36페이지 최종 검증 (탐색)

## Change tier
- **탐색**: 제품 코드·테스트 수정 금지. 리포트/증빙 작성만. 커밋은 코디네이터.

## Mission
웨이브 4 수정(부분 재번역 병합, 렌더 fit/가독성/경계, OCR 정규화·기호 전용 제외, split bbox x 타이트화)이 반영된 **커밋 HEAD `cca4a67`** 트리를 콜드 36페이지 실측 E2E로 검증하라. 직전 E2E(`docs/reviews/optimization-e2e-review2.md`, `data/outputs/opt-bench3-20261218-184752/`) 대비 속도(특히 translate)·실패·렌더 품질·OCR 잡음 개선과 남은 결함을 독립 확인한다.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reviews/optimization-e2e-review2.md`, `docs/qa/optimization-e2e-data2.md`
- `docs/architecture/CONTRACT.md` 5~7장, `docs/reference/MODELS.md` 4장
- `docs/orchestration/README.md` 최신 로그 (49/50/51 변경점·기준선)
- `crates/server/src/main.rs` CLI 인자

## Required work
1. **스냅샷**: `git rev-parse HEAD`(cca4a67 기대), `git status --short`(소스 수정 없어야 함; untracked `.sakana/` 등만), `date` KST.
2. **워크스페이스 테스트**: `cargo test --workspace` (긴 timeout/백그라운드+대기). 통과/실패/무시 수 기록. 실패 시 소스 수정 금지·보고.
3. **릴리스 빌드**: `cargo build -p translate-jap-server --release --bin translate-jap`.
4. **실측 E2E (콜드, 캐시 오염 없이)**:
   - `TRANSLATE_JAP_DATA_DIR=data/outputs/opt-bench4-<YYYYMMDD-HHMMSS>/data`
   - `TRANSLATE_JAP_MODELS_DIR=$PWD/data/models`, `RUST_LOG=info`
   - `/usr/bin/time -l ./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" --from 1 --to 36 --out data/outputs/opt-bench4-<ts>/out --force --json > data/outputs/opt-bench4-<ts>/run.log 2>&1`
   - 총 벽시계, exit code, summary. 단계별 합계·P50·P95·최대 파싱 → 직전 E2E(총 290.6s, inpaint 41.3s, translate 379.1s, 성공/실패 31/5, translate P50 11.9s/P95 25.3s)와 비교 표.
   - **출력 완결성**: `out/pages/` 36개, CBZ 엔트리 수/이름, `translation.json` 페이지 36/순서, md/html 36섹션, 실패p 원본 폴백, exit code.
5. **품질 검증 (웨이브 4 개선 확인)**:
   - **translate 속도/실패**: 이전 실패 5p(1-based 4,6,14,19,24)의 이번 성공/실패와 시도 수·소요, 전체 실패 페이지 목록·이슈 유형, `run.log`의 `translation validation failed` 횟수/이슈 분포(직전 24회). 부분 재번역(first 시도 유효 id 유지) 동작 근거 확인.
   - **OCR 정규화**: p3 r7(이전 199자 `ー` 반복) jp가 축약됐는지, 기호 전용 영역(`・・・・・・・・`, `......` 등)이 regions에서 제외됐는지, 전체 jp 문자 수 변화(직전 6570자) 확인. `translation.json` p3 regions 목록/문자열 인용.
   - **p3/p20/p26 렌더 품질(직전 결함)**: 말풍선 경계 넘침(p3), 작은 글자 가독성(p26), 페이지 가장자리 잘림(p20)이 실제 번역본에서 개선됐는지 육안 확인(원본 vs 번역본 crop; `docs/qa/opt-e2e3-*.png` 각 ≤1MB 저장 가능). OCR 원문/bbox가 바뀐 p3는 regions 수도 기록.
   - **회귀**: p1(제목 보존·오버레이 제거), p33(작가 글 보존·'33'만 처리) 직전 P0 해소 유지 확인. 실패 페이지는 원본 폴백 완결성 확인.
   - **육안 요약**: 최소 p1·p3·p20·p26·p33을 표로 `해결/부분/잔존` 판정 + 근거(픽셀/스크린샷 경로).
6. **산출물**:
   - `docs/reviews/optimization-e2e-review3.md` (한국어): 스냅샷, 실행 명령, 테스트/빌드 결과, 속도 표(기준선·직전·이번), 실패/폴백/출력 완결성, p3/p20/p26/p1/p33/LLM/OCR 검증, TDD 체크리스트 항목별 판정, 잔여 병목·한계·후속 제안.
   - `docs/qa/optimization-e2e-data3.md`: 원시 로그/요약/페이지별 타이밍/실패 목록/파일 경로.
   - 프로세스 정리 확인. git 명령(커밋/체크아웃/리셋/push/add) 금지(읽기 전용 허용). 소스·기존 data/cache 변경 금지(콜드 실행은 별도 data dir).
7. **보고**: `orca orchestration send --type worker_done --subject "Reviewer-E2E-Opt3 완료" --body-file <요약파일 또는 본문> --json`. 핵심 수치(총 벽시계, inpaint/translate 합계·P50/P95, 배율, 실패 수/목록/이슈, 출력 36/36, OCR 절감, p3/p20/p26/p1/p33 판정, 테스트 수)와 산출물 경로·한계 포함.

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
- 소스 코드·테스트·`Cargo.toml`·`scripts/**` 수정 금지. 쓰기 허용: `docs/reviews/optimization-e2e-review3.md`, `docs/qa/optimization-e2e-data3.md`, `docs/qa/opt-e2e3-*.png`(작게), `data/outputs/opt-bench4-*`(gitignored).
- 기존 `data/cache/`·모델 파일 제거/변경 금지. 서버를 띄웠다면 반드시 종료.
- git 명령 금지(읽기 전용 허용). Ollama 사용 시 모델 qwen4-35B, keep_alive -1. 장시간 명령은 백그라운드+로그 대기 가능.
- 완료 시 `orca orchestration send --type worker_done`으로 보고 후 턴 종료.
