# Worker: Reviewer-E2E-Opt4 — 웨이브 5 후 콜드+웜 최종 E2E 검증 (탐색)

## Change tier
- **탐색**: 제품 코드·테스트 수정 금지. 리포트/증빙 작성만. 커밋은 코디네이터.

## Mission
웨이브 5(rescue 재번역, 완료 페이지 fast path)가 반영된 **코드 HEAD `b602ab8`** 트리에서 콜드 36페이지 + **동일 데이터 디렉터리 웜 재실행**을 연속 실측해 50배 목표(웜/재실행·inpaint·품질 결함 제거)와 콜드 개선을 독립 검증하라. 직전 E2E(`docs/reviews/optimization-e2e-review3.md`, 콜드 196.75s, translate 248.2s, 실패 5p)와 비교한다.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reviews/optimization-e2e-review3.md`, `docs/qa/optimization-e2e-data3.md`
- `docs/architecture/CONTRACT.md` 5~7장(특히 rescue·fast path 계약), `docs/reference/MODELS.md` 4장
- `docs/orchestration/README.md` 최신 로그 (53/54 변경점)
- `crates/server/src/main.rs` CLI 인자, `crates/llm/examples/retry_live_check.rs`

## Required work
1. **스냅샷**: `git rev-parse HEAD`(b602ab8 또는 그 이후 문서 커밋; 코드 트리 b602ab8 확인), `git status --short`(소스 수정 없어야 함), `date` KST.
2. **워크스페이스 테스트**: `cargo test --workspace` (긴 timeout/백그라운드+대기). 통과/실패/무시 수 기록. 실패 시 소스 수정 금지·보고.
3. **릴리스 빌드**: `cargo build -p translate-jap-server --release --bin translate-jap` (경고/에러 확인).
4. **콜드 36p E2E (fresh data dir)**:
   - `D=data/outputs/opt-bench5-<YYYYMMDD-HHMMSS>`
   - `TRANSLATE_JAP_DATA_DIR="$D/data" TRANSLATE_JAP_MODELS_DIR="$PWD/data/models" RUST_LOG=info`
   - `set +e; /usr/bin/time -l ./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" --from 1 --to 36 --out "$D/out" --force --json > "$D/run.log" 2>&1; echo EXIT=$?` (exit code 실제 캡처)
   - 총 벽시계, exit code, summary, 단계별 합계/P50/P95 → review3(콜드 196.75s, translate 248.2s, P50 8.5s/P95 13.9s, inpaint 44.1s, 성공/실패 31/5)와 비교.
   - 출력 완결성: pages 36/36, CBZ 39 엔트리, translation.json/md/html 36, 실패p 원본 폴백, exit code.
5. **웜 CLI 재실행 (동일 최종 코드·동일 `$D/data`, `--force` 없음)**:
   - **`$D/data`를 삭제/변경하지 말고 그대로 재사용**(콜드 실행 직후). 같은 입력 폴더로 새 출력 디렉터리:
     `set +e; /usr/bin/time -l ./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" --from 1 --to 36 --out "$D/out-warm" --json > "$D/run-warm.log" 2>&1; echo EXIT=$?`
   - 총 벽시계·단계별 합계(decode/detect/ocr/translate/inpaint/typeset)·`cache_hit_translate` 히트 수·exit code·성공/실패 기록. **기준선 1,423.8s 대비 배율**과 콜드 대비 배율 산출. 목표: 웜 벽시계 ≤25s(기준선 대비 ≥50배), translate 캐시 히트로 near-zero. (새 book 생성으로 fast path는 아니더라도 같은 코드의 콜드 캐시가 문맥까지 일치해야 함; 미스/연쇄 실패가 나오면 원인·페이지 목록을 수치로 보고.)
   - 같은 `$D/data`로 **동일 book fast path**를 추가 확인하고 싶으면 서버/API 또는 기존 단위테스트(`translate_book_warm_run_fast_paths_every_rendered_page` 0.05s) 결과를 인용(선택; 서버를 띄우면 반드시 종료).
   - 웜 출력 `$D/out-warm/pages` 36개/문서 완결성도 확인.
6. **품질 검증 (회귀 확인)**:
   - 실패 페이지 수/목록/이슈 유형(콜드·웜), rescue가 필요한 경우 시도 수/성공 여부(로그 `translation validation failed`, `rescue` 관련 로그). 목표 실패 0, 악화 없음.
   - p1(제목 보존·오버레이 제거), p33(작가 글 보존), p3(넘침 0·OCR r7 축약), p20(가장자리 여백), p26(가독성) 콜드/웜 출력에서 육안·수치 확인(필요 시 crop `docs/qa/opt-e2e4-*.png` 각 ≤1MB). 직전 review3의 판정(해결/부분) 대비 회귀 여부 명시.
   - 번역문 품질 quick check: rescue로 새로 성공한 페이지(있다면)의 한국어만/가나·한자 잔존 여부 표본 확인.
7. **산출물**:
   - `docs/reviews/optimization-e2e-review4.md` (한국어): 스냅샷, 실행 명령, 테스트/빌드, 콜드·웜 속도 표(기준선·review3·콜드·웜), 실패/출력 완결성, 품질·회귀, TDD 체크리스트 항목별 판정, 50배 목표 판정(웜/재실행/배치 fast path/inpaint/콜드 각각 분리), 잔여 병목·한계·제안.
   - `docs/qa/optimization-e2e-data4.md`: 원시 로그/요약/페이지별 타이밍/실패 목록/경로.
   - 프로세스 정리 확인. git 명령(커밋/체크아웃/리셋/push/add) 금지(읽기 전용 허용). 소스·기존 `data/cache`·`$D/data` 외 데이터 변경 금지.
8. **보고**: `orca orchestration send --type worker_done --subject "Reviewer-E2E-Opt4 완료" --body-file <요약파일 또는 본문> --json`. 핵심 수치(콜드/웜 총 벽시계·단계별·배율, 웜 목표 달성 여부, 테스트 결과, 실패 수/목록, 출력 36/36, 품질 회귀, fast path 단위테스트 근거)와 산출물 경로·한계 포함.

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
- 소스 코드·테스트·`Cargo.toml`·`scripts/**` 수정 금지. 쓰기 허용: `docs/reviews/optimization-e2e-review4.md`, `docs/qa/optimization-e2e-data4.md`, `docs/qa/opt-e2e4-*.png`(작게), `data/outputs/opt-bench5-*`(gitignored), `/tmp`.
- 기존 `data/cache/`·모델 파일·`opt-bench4` 데이터 제거/변경 금지. 서버를 띄웠다면 반드시 종료.
- git 명령 금지(읽기 전용 허용). Ollama 모델 qwen4-35B 사용(현재 적재). 장시간 명령은 백그라운드+로그 대기 가능하되 원자적 완료 대기.
- 완료 시 `orca orchestration send --type worker_done`으로 보고 후 턴 종료.
