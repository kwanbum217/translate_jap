# Worker: Reviewer-E2E-Opt8 — 신모델(qwen3.8-uncensored:9b) 채택 + 웨이브 8 품질 10배 검증 (탐색)

## Change tier
- **탐색**: 제품 코드·테스트 수정 금지. 리포트/증빙 작성만. 커밋은 코디네이터.

## Mission
qwen4-35B(과부하·러너 행)를 삭제하고 1순위 대체 모델 **`eriktonon/qwen3.8-uncensored:9b`**(Qwen3.8-9B Heretic, "0% refusal" 주장, 6.4GB)로 교체한 상태에서 **코드 HEAD `a8db8b6`**(웨이브 8: 말풍선 레이아웃·원문 보존·적응형 inpaint·타이포/숫자/용어집 검증)의 ① 속도 홀드/개선 ② 품질 10배 ③ 성인 콘텐츠 거부 여부를 실측 검증하라. 직전 review6(qwen4-35B: 콜드 212.92s/36-0, 웜 4.88s/4.80s)과 베이스라인(66: 473영역, 자동 위반 4(숫자3·기호1), 렌더 결함 6)을 비교한다. (67 워커는 qwen4 러너 행으로 실패; 이 작업이 후속.)

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reviews/optimization-e2e-review6.md`, `docs/qa/optimization-e2e-data6.md`
- `docs/reviews/quality-baseline-wave8.md`, `docs/qa/quality-baseline-data8.md`, `docs/qa/quality_metrics8.py`
- `docs/architecture/CONTRACT.md` 5~7장(웨이브 8 계약), `docs/qa/inpaint-quality-task8.md`
- `crates/server/src/main.rs` CLI 인자

## Required work
1. **환경·스냅샷**: `ollama list`·`ollama ps`(qwen4 부재, `eriktonon/qwen3.8-uncensored:9b` 존재 확인), `git rev-parse HEAD`(a8db8b6 또는 이후 문서 커밋), `git status --short`(소스 수정 없음), `date` KST.
2. **테스트·빌드**: `cargo test --workspace` (기대 394 passed/0 failed/2 ignored; 긴 timeout/백그라운드), `cargo build -p translate-jap-server --release --bin translate-jap`.
3. **모델 직접 스모크(작은 API 호출)**: `OLLAMA_MODEL=eriktonon/qwen3.8-uncensored:9b`로 `api/chat`(think:false, num_ctx 8192)에 ① JSON schema `format` 응답 정상 여부 ② 성인/자극적 만화 대사 샘플(예: `「ああっ、ダメ…そんなところ触らないで…」` 등) 거부 여부 ③ 콜드 로드/토큰 속도 측정. 결과·거부 여부 기록.
4. **콜드 36p (fresh data dir)**:
   - `export OLLAMA_MODEL=eriktonon/qwen3.8-uncensored:9b`
   - `D=data/outputs/opt-bench9-<YYYYMMDD-HHMMSS>`; `TRANSLATE_JAP_DATA_DIR="$PWD/$D/data"`, `TRANSLATE_JAP_MODELS_DIR="$PWD/data/models"`, `RUST_LOG=info`
   - `set +e; /usr/bin/time -l ./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" --from 1 --to 36 --out "$PWD/$D/out" --force --json > "$D/run.log" 2>&1; echo EXIT=$?`
   - 총 벽시계, exit code, summary, 단계별 합계/P50/P95. **속도 목표: review6 212.92s보다 빠르거나 최소 +5%(≤223.6s)**; 9B라 대폭 단축 기대. 실패 수/목록/이슈유형·retry/rescue 로그, 거부(refusal) 발생 여부 기록.
   - 출력 완결성: pages 36/36, CBZ 39, translation.json/md/html 36, 실패p 원본 폴백, exit code.
5. **웜 재실행 2회 (동일 `$D/data`, `--force` 없음)**:
   - 새 출력 `out-warm1`/`out-warm2`로 2회; 각 벽시계(exit), book_id 콜드와 동일, `cache_hit_translate=true`/fast path 수, 36/36 출력/문서, 콜드와 출력 동일성(해시/문서). 목표: review6 4.88s 수준 유지(≤25s/≥50×).
6. **품질 재측정 (66 베이스라인 하네스)**:
   - `python3 docs/qa/quality_metrics8.py "$PWD/$D/out/translation.json" --seed 20261218 --sample-size 60` 실행·요약 저장. 베이스라인과 비교 표: 자동 규칙(한자/가나/Latin/숫자불일치/기호오염) 건수, 렌더 결함 항목. **10배 판정: 베이스라인 결함 10건 대비 새 결함 수/배율** 명시.
   - **성인 콘텐츠 품질**: 실제 성인/자극적 대사가 포함된 페이지(예: 중후반 페이지)에서 거부/우회/일본어 잔존/설명문 추가 없이 번역되었는지 표본 10~20영역 점검. 거부·정책 문구가 있으면 목록화(모델 교체 판단 근거).
   - **픽셀·육안(필수)**: 콜드 `out/` 기준 원본 vs 번역본 crop `docs/qa/opt-e2e7-*.png` 저장 + 수치:
     - p1(0px 유지), p3(넘침 0px 유지), p33(`needs_translation` 스킵으로 원본 0px 보존 기대), p26(페이지 비례 소형 하한 20~32px·밝은 영역 확장·halo/이웃 침범), p20(흰 패치 완화·가장자리 halo/잘림), p17(타이포 정규화 `・`/`ー` 잔존 0).
   - **블라인드(가능 범위)**: `quality_metrics8.py` 블라인드 쌍/키로 동일 seed 30~60영역 A/B 무작위 채점 1패스(가능하면 3패스). 베이스라인 대비 결함 태그 수 비교, 시간·한계 명시.
7. **산출물**:
   - `docs/reviews/optimization-e2e-review7.md`: 스냅샷, 모델/환경, 명령, 테스트/빌드, 모델 스모크(JSON schema·성인 거부·속도), 콜드/웜1/웜2 속도 표(review6 대비·홀드 판정), 품질 베이스라인 vs 신규 표(자동+렌더+블라인드+성인 표본), p1/p3/p20/p26/p33/p17 판정, **qwen3.8-uncensored 채택 권고/기각 판정(거부·품질·속도 종합)**, 잔여 결함·한계·후속 제안.
   - `docs/qa/optimization-e2e-data7.md`: 원시 로그/요약/페이지별 타이밍/실패/캐시/book_id/지표 JSON/경로.
   - 프로세스 정리. git 명령 금지(읽기 전용 허용). 소스·기존 `data/cache`·`opt-bench7` 변경 금지(새 `opt-bench9`만).
8. **보고**: `orca orchestration send --type worker_done --subject "Reviewer-E2E-Opt8 완료" --body-file <요약 또는 본문> --json`. 핵심 수치(모델 스모크·거부 여부·속도, 콜드/웜1/웜2 벽시계·배율·홀드, 실패 수, 베이스라인 대비 품질 결함 수/배율, p1/p3/p20/p26/p33/p17 판정, 테스트 수, 채택 판정)와 산출물 경로·한계 포함.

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
- 소스 코드·테스트·`Cargo.toml`·`scripts/**` 수정 금지. 쓰기 허용: `docs/reviews/optimization-e2e-review7.md`, `docs/qa/optimization-e2e-data7.md`, `docs/qa/opt-e2e7-*.png`, `data/outputs/opt-bench9-*`(gitignored), `/tmp`.
- 기존 `data/cache/`·모델 파일(단, 신모델 pull은 완료된 상태)·`opt-bench7`·`quality-baseline*` 제거/변경 금지. 서버를 띄웠다면 반드시 종료.
- git 명령 금지(읽기 전용 허용). Ollama 모델 `eriktonon/qwen3.8-uncensored:9b` 사용(qwen4는 삭제됨). 장시간 명령은 백그라운드+로그 대기.
- 완료 시 `orca orchestration send --type worker_done` 후 턴 종료.
