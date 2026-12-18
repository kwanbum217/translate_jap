# Worker: Reviewer-E2E-Opt5 — 캐시키 안정화·한자 검증 강화 후 콜드+웜 최종 검증 (탐색)

## Change tier
- **탐색**: 제품 코드·테스트 수정 금지. 리포트/증빙 작성만. 커밋은 코디네이터.

## Mission
웨이브 6(`cache_key` previous 제외·PROMPT_VERSION v2, 한자 1자 이상 `ChineseMix` 거부, rescue 로그)가 반영된 **코드 HEAD `07c0ba8`** 트리에서 콜드 36p와 **동일 데이터 디렉터리 웜 재실행 2회**를 실측해 ① 웜 재실행 50배 목표(≤25s, 기준선 1,423.8s) 달성, ② 콜드 실패 0 유지, ③ 검증-출력 불일치(한자 잔존) 제거, ④ 픽셀·육안 렌더 품질 회귀 없음을 독립 검증하라. 직전 review4(콜드 219.27s, 36/0, 웜 88.94s·캐시 히트 19/35, 한자 잔존 6)와 비교한다.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reviews/optimization-e2e-review4.md`, `docs/qa/optimization-e2e-data4.md`
- `docs/architecture/CONTRACT.md` 5~7장(캐시 키·검증·rescue·fast path), `docs/reference/MODELS.md`
- `docs/orchestration/README.md` 최신 로그 (56 변경점·`PROMPT_VERSION v2`)
- `crates/server/src/main.rs` CLI 인자
- 참고 시각 기준: `docs/qa/opt-e2e3-p01-compare.png`, `opt-e2e3-p03-compare.png`, `opt-e2e3-p20-compare.png`, `opt-e2e3-p26-compare.png`, `opt-e2e3-p33-bottom.png`

## Required work
1. **스냅샷**: `git rev-parse HEAD`(07c0ba8 기대), `git status --short`(소스 수정 없어야 함), `date` KST.
2. **테스트·빌드**: `cargo test --workspace` (긴 timeout/백그라운드 대기; `--no-fail-fast` 허용; 통과/실패/무시 수 기록, 간헐 실패 여부도). `cargo build -p translate-jap-server --release --bin translate-jap` (경고 0 확인).
3. **콜드 36p (fresh data dir)**:
   - `D=data/outputs/opt-bench6-<YYYYMMDD-HHMMSS>`
   - `TRANSLATE_JAP_DATA_DIR="$PWD/$D/data" TRANSLATE_JAP_MODELS_DIR="$PWD/data/models" RUST_LOG=info`
   - `set +e; /usr/bin/time -l ./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" --from 1 --to 36 --out "$PWD/$D/out" --force --json > "$D/run.log" 2>&1; echo EXIT=$?`
   - 총 벽시계, exit code, summary, 단계별 합계/P50/P95. review4 콜드(219.27s, translate 335.5s, 36/0, exit 0)와 비교 — 한자 검증 강화로 재시도/rescue가 늘어 콜드가 느려질 수 있음을 감안하고 정확히 기록.
   - 출력 완결성: pages 36/36, CBZ 39, translation.json/md/html 36, 실패p 원본 폴백(있다면), exit code.
4. **웜 재실행 2회 (동일 `$D/data`, `--force` 없음)**:
   - `$D/data`를 보존한 채 같은 입력 폴더를 새 출력 디렉터리로 **2회 연속** 실행:
     - 1회차: `--out "$D/out-warm1" --json > "$D/run-warm1.log" 2>&1`
     - 2회차: `--out "$D/out-warm2" --json > "$D/run-warm2.log" 2>&1`
   - 각각 총 벽시계(exit code 포함), 단계별 합계, `cache_hit_translate=true` 페이지 수, 번역 캐시 미스 페이지 목록, 성공/실패, **기준선 대비 배율**. 목표: 웜 벽시계 ≤25s(기준선 대비 ≥50배), translate ≈0.
   - 웜 출력 완결성: `out-warm1/pages` 36개·문서 36 등(2회차도 확인).
   - 선택: 같은 book fast path 단위테스트(`translate_book_warm_run_fast_paths_every_rendered_page`) 통과 근거 인용(실행 결과 포함).
5. **품질 검증 (텍스트 + 픽셀/육안 필수)**:
   - **한자/가나 잔존**: 콜드·웜1 `translation.json`의 `ko`에서 `[\u3040-\u30ff\u4e00-\u9fff]` 검사 — 실질 한자 잔존 **0** 목표(기호 `・`/`ー`는 별도 표기; review4 6영역 소멸 확인). 라틴 단어 잔존(`exposed` 등) 개수·목록도 보고.
   - **실패 페이지**: 콜드·웜 실패 수/목록/이슈 유형(로그의 `translation validation failed`, rescue 로그) — 콜드 0 유지, 웜0 목표.
   - **픽셀·bbox·육안 (review4에서 누락됐던 항목 반드시 수행)**:
     - p1 표지: 영역 0, 원본 대비 변경 픽셀 0(또는 최소), 제목 보존.
     - p33: 변경 픽셀/마스크 대비 비율(작가 글 보존).
     - p3: bbox 밖 글리프 수/최대 초과 px, OCR r7 축약 유지, 말풍선 넘침 여부.
     - p20: 페이지 가장자리 최소 여백/bbox 초과, 잘림 여부.
     - p26: bbox 밖 초과 및 작은 글자 가독성 판정(육안).
     - 위 페이지 원본 vs 번역본 crop을 `docs/qa/opt-e2e5-*.png`(각 ≤1MB)로 저장하고 육안 판정(해결/부분/잔존) 기록. 콜드 기준(웜은 같은 번역 캐시면 동일).
   - **rescue로 새로 성공한 페이지**(있다면) 번역문 품질 표본 확인.
6. **산출물**:
   - `docs/reviews/optimization-e2e-review5.md` (한국어): 스냅샷, 명령, 테스트/빌드, 콜드·웜1·웜2 속도 표(기준선·review4 대비), 캐시 히트율, 실패/출력 완결성, 텍스트·픽셀·육안 품질, TDD 체크리스트 항목별 판정, **50배 목표 구성요소별 판정(웜/웜2/콜드/inpaint/fast path/품질 결함)**, 잔여 병목·한계·제안.
   - `docs/qa/optimization-e2e-data5.md`: 원시 로그/요약/페이지별 타이밍/실패 목록/캐시 히트 목록/경로.
   - 프로세스 정리. git 명령(커밋/체크아웃/리셋/push/add) 금지(읽기 전용 허용). 소스·기존 `data/cache`·`opt-bench4/5` 변경 금지(새 `opt-bench6`만 작성).
7. **보고**: `orca orchestration send --type worker_done --subject "Reviewer-E2E-Opt5 완료" --body-file <요약파일 또는 본문> --json`. 핵심 수치(콜드/웜1/웜2 벽시계·배율·캐시 히트, 실패 수, 한자 잔존 수, 출력 36/36, 픽셀/육안 판정, 테스트 수, 50배 목표 판정)와 산출물 경로·한계 포함.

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
- 소스 코드·테스트·`Cargo.toml`·`scripts/**` 수정 금지. 쓰기 허용: `docs/reviews/optimization-e2e-review5.md`, `docs/qa/optimization-e2e-data5.md`, `docs/qa/opt-e2e5-*.png`(작게), `data/outputs/opt-bench6-*`(gitignored), `/tmp`.
- 기존 `data/cache/`·모델 파일·`opt-bench4/5` 데이터 제거/변경 금지. 서버를 띄웠다면 반드시 종료.
- git 명령 금지(읽기 전용 허용). Ollama qwen4-35B 사용. 장시간 명령은 백그라운드+로그 대기 가능.
- 완료 시 `orca orchestration send --type worker_done`으로 보고 후 턴 종료.
