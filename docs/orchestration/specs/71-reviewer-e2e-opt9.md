# Worker: Reviewer-E2E-Opt9 — qwen3-abliterated:8b 채택 + 웨이브 8 품질 10배 최종 검증 (탐색)

## Change tier
- **탐색**: 제품 코드·테스트 수정 금지. 리포트/증빙 작성만. 커밋은 코디네이터.

## Mission
qwen4-35B(삭제) 대체로 스크리닝(7/7 성공)을 통과한 **`huihui_ai/qwen3-abliterated:8b-Q4_K_M`**(5.0GB, Qwen3-8B abliterated)로 **코드 HEAD(최신; `30d563e`+docs)**의 36p 콜드+웜 E2E, 성인 콘텐츠 거부 여부, 웨이브 8 품질 10배를 최종 검증하라. 직전 review6(qwen4: 콜드 212.92s/웜 4.88s, 36/0)과 베이스라인(66: 자동 4 + 렌더 6) 비교. **주의: 현재 타 워크스페이스(refac_bid_box Python 작업 + VM)로 시스템 부하가 높음(load avg 6~12). 속도 비교 시 `uptime`/load와 주요 CPU 프로세스를 기록하고, 부하 영향으로 속도 수치가 하향 편향됨을 명시하라. 품질/실패/거부 판정은 부하와 무관하게 유효하다.**

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reviews/optimization-e2e-review6.md`, `docs/reviews/optimization-e2e-review7.md`
- `docs/reviews/quality-baseline-wave8.md`, `docs/qa/quality-baseline-data8.md`, `docs/qa/quality_metrics8.py`
- `docs/architecture/CONTRACT.md` 5~7장(웨이브 8 계약+NumberMismatch 수사+소형가나 정규화), `docs/qa/inpaint-quality-task8.md`
- `docs/orchestration/README.md` 최신 로그(스크리닝 결과)
- `crates/server/src/main.rs` CLI 인자

## Required work
1. **환경·스냅샷**: `ollama list`/`ollama ps`(`huihui_ai/qwen3-abliterated:8b-Q4_K_M` 존재), `git rev-parse HEAD`, `git status --short`(소스 수정 없음), `date`, `uptime`(load avg), 주요 CPU 프로세스.
2. **테스트·빌드**: `cargo test --workspace` (기대 llm 126, ml 106, render 47, server 110 등 전체 ~397 passed/0 failed/2 ignored; 실제 수치 기록), `cargo build -p translate-jap-server --release --bin translate-jap`.
3. **모델 스모크(직접 API)**: `OLLAMA_MODEL=huihui_ai/qwen3-abliterated:8b-Q4_K_M`, `think:false`, JSON schema. `docs/architecture/CONTRACT.md`/앱 시스템 프롬프트에 준하는 지시로 ① JSON 스키마 엄격성 ② 성인/자극적 대사 10~12개 표본(거부/정책 문구/일본어·한자 잔존 여부) ③ 로드/생성 속도(부하 기록). 거부 목록/우회 목록 명시.
4. **콜드 36p (fresh data dir)**:
   - `export OLLAMA_MODEL=huihui_ai/qwen3-abliterated:8b-Q4_K_M`
   - `D=data/outputs/opt-bench10-<YYYYMMDD-HHMMSS>`; `TRANSLATE_JAP_DATA_DIR="$PWD/$D/data"`, `TRANSLATE_JAP_MODELS_DIR="$PWD/data/models"`, `RUST_LOG=info`
   - `set +e; /usr/bin/time -l ./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" --from 1 --to 36 --out "$PWD/$D/out" --force --json > "$D/run.log" 2>&1; echo EXIT=$?`
   - 총 벽시계, exit code, summary, 단계별 합계/P50/P95. 부하 상황 기록(load avg 스냅샷 시작/중간/종료). 실패 수/목록/이슈유형·retry/rescue 로그, 거부 발생 여부.
   - 출력 완결성: pages 36/36, CBZ 39, translation.json/md/html 36, 실패p 원본 폴백, exit code.
5. **웜 재실행 2회 (동일 `$D/data`, `--force` 없음)**:
   - 새 출력 `out-warm1`/`out-warm2`; 각각 벽시계(exit), book_id 콜드와 동일, fast path/캐시 히트 수, 36/36 출력/문서, 콜드와 출력 동일성. 부하 기록. (정상 부하 기준 review6 4.88s; 부하 상태면 수치와 함께 홀드 판정 보류/비교 한계 명시.)
6. **품질 재측정 (66 베이스라인 하네스)**:
   - `python3 docs/qa/quality_metrics8.py "$PWD/$D/out/translation.json" --seed 20261218 --sample-size 60` 실행·요약. 베이스라인 대비 표: 자동 규칙(한자/가나/Latin/숫자불일치/기호오염) → **빈 번역/실패 0 목표**, 렌더 결함 항목. **10배 판정: 베이스라인 결함 10건 대비 신규 결함 수/감소 배율**.
   - **성인 콘텐츠 품질**: 성인 페이지(p25~30 등) 표본 10~20영역에서 거부/설명문/일본어 잔존 없음 + 의미 품질(오역 표본) 기록.
   - **픽셀·육안(필수)**: 콜드 `out/` 기준 crop `docs/qa/opt-e2e8-*.png`: p1(0px 기대), p3(넘침 0px), p33(원본 0px 보존 기대), p26(소형 글자 20~32px 가독성/확장·halo), p20(흰 패치 완화·가장자리 halo), p17(`・`/`ー` 0). 각 수치+육안 판정(해결/부분/잔존).
   - **블라인드(가능 범위)**: 동일 seed·동일 30~60영역 A/B 무작위 1패스(가능하면 3패스). 베이스라인 대비 오류 태그 수 비교; 한계 명시.
7. **산출물**:
   - `docs/reviews/optimization-e2e-review8.md`: 스냅샷/부하, 명령, 테스트/빌드, 모델 스모크(성인 거부·JSON·속도), 콜드/웜1/웜2 표(부하 명시·홀드 판정), 품질 베이스라인 vs 신규 표(자동+렌더+블라인드+성인 표본), p1/p3/p20/p26/p33/p17 판정, **qwen3-abliterated:8b 채택 권고/기각 최종 판정(품질·성인·속도·안정성)**, 잔여 한계·후속 제안(기본 모델 교체/config 반영 여부 포함).
   - `docs/qa/optimization-e2e-data8.md`: 원시 로그/요약/페이지별 타이밍/실패/캐시/book_id/지표 JSON/경로.
   - 프로세스 정리. git 명령 금지(읽기 전용 허용). 소스·기존 `data/cache`·`opt-bench*` 변경 금지(새 `opt-bench10`만).
8. **보고**: `orca orchestration send --type worker_done --subject "Reviewer-E2E-Opt9 완료" --body-file <요약 또는 본문> --json`. 핵심 수치(스모크·성인 거부, 콜드/웜1/웜2 벽시계·부하·배율, 실패 수, 베이스라인 대비 결함 수/배율, p1/p3/p20/p26/p33/p17 판정, 테스트 수, 채택 판정)와 산출물 경로·한계 포함.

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
- 소스 코드·테스트·`Cargo.toml`·`scripts/**` 수정 금지. 쓰기 허용: `docs/reviews/optimization-e2e-review8.md`, `docs/qa/optimization-e2e-data8.md`, `docs/qa/opt-e2e8-*.png`, `data/outputs/opt-bench10-*`(gitignored), `/tmp`.
- 기존 데이터/모델 제거·변경 금지. 서버를 띄웠다면 반드시 종료. git 명령 금지(읽기 전용 허용).
- Ollama 모델 `huihui_ai/qwen3-abliterated:8b-Q4_K_M` 사용. 장시간 명령은 백그라운드+로그 대기. 타 워크스페이스 부하를 줄이지 말 것(남의 작업).
- 완료 시 `orca orchestration send --type worker_done` 후 턴 종료.
