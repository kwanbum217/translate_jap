# Worker: Reviewer-E2E-Opt7 — 웨이브 8 품질 10배 검증(속도 홀드 + 베이스라인 하네스 재측정) (탐색)

## Change tier
- **탐색**: 제품 코드·테스트 수정 금지. 리포트/증빙 작성만. 커밋은 코디네이터.

## Mission
웨이브 8(62 Render-Bubble, 63 Pipeline-Quality, 64 Inpaint-Quality, 65 LLM-Glossary)이 반영된 **코드 HEAD `a8db8b6`** 트리에서 ① 속도 홀드(웜 CLI ~4.8s 유지, 콜드 ≤212.9s×1.05≈223.6s), ② 품질 10배(66 베이스라인 자동/렌더 지표 대비 결함 대폭 감소), ③ 잔여 p20/p26/p33/p17 개선을 콜드+웜 실측과 픽셀·육안으로 검증하라.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reviews/optimization-e2e-review6.md`, `docs/qa/optimization-e2e-data6.md` (직전 최종: 콜드 212.92s/36-0, 웜1 4.88s/웜2 4.80s, book 재사용 fast path)
- `docs/reviews/quality-baseline-wave8.md`, `docs/qa/quality-baseline-data8.md`, `docs/qa/quality_metrics8.py` (베이스라인: 473영역, 한자/가나/Latin 0, 숫자불일치 3, 기호오염 1, 렌더결함 6 = 치명0/중대1/경미5)
- `docs/architecture/CONTRACT.md` 5~7장(웨이브 8 계약: RenderOptions/레이아웃, needs_translation, ko==jp 복원, mask pad 2px, render rev, 적응형 coarse 보정, normalize_ko_text/NumberMismatch/GlossaryMismatch/PROMPT_VERSION v4)
- `docs/qa/inpaint-quality-task8.md`, `docs/reviews/optimization-e2e-review6.md`
- `crates/server/src/main.rs` CLI 인자

## Required work
1. **스냅샷**: `git rev-parse HEAD`(a8db8b6 또는 이후 문서 커밋; 제품 소스 동일 확인), `git status --short`(소스 수정 없어야 함), `date` KST.
2. **테스트·빌드**: `cargo test --workspace` (긴 timeout/백그라운드; 기대 394 passed/0 failed/2 ignored), `cargo build -p translate-jap-server --release --bin translate-jap`.
3. **콜드 36p (fresh data dir)**:
   - `D=data/outputs/opt-bench8-<YYYYMMDD-HHMMSS>`; `TRANSLATE_JAP_DATA_DIR="$PWD/$D/data"`, `TRANSLATE_JAP_MODELS_DIR="$PWD/data/models"`, `RUST_LOG=info`
   - `set +e; /usr/bin/time -l ./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" --from 1 --to 36 --out "$PWD/$D/out" --force --json > "$D/run.log" 2>&1; echo EXIT=$?`
   - 총 벽시계, exit code, summary, 단계별 합계/P50/P95. **속도 홀드 판정: ≤223.6s(review6 212.92s +5%)**; 초과 시 초과 원인(inpaint_ms·refine 추정, translate_ms·재시도/rescue, detect/OCR)을 정량 보고.
   - 출력 완결성: pages 36/36, CBZ 39, translation.json/md/html 36, 실패p 원본 폴백, exit code. 실패 수/목록/이슈유형·retry/rescue 로그 수.
4. **웜 재실행 2회 (동일 `$D/data`, `--force` 없음)**:
   - 새 출력 `out-warm1`/`out-warm2`로 2회; 각각 벽시계(exit code), book_id가 콜드와 동일한지, `cache_hit_translate=true` 수, fast path 페이지 수/총 페이지, 출력 36/36/CBZ/문서, 콜드와 출력 동일성(webp 해시/양 문서). 목표: ~4~6s 유지(≤25s/≥50×), translate 0ms. (허용: 코드 변경으로 캐시 리비전이 바뀌어도 콜드 후 웜은 전 페이지 fast path)
5. **품질 재측정 (66 베이스라인 하네스 재사용)**:
   - `python3 docs/qa/quality_metrics8.py "$PWD/$D/out/translation.json" --seed 20261218 --sample-size 60` (스크립트 사용법 확인; 출력 JSON/요약 보존). 베이스라인과 동일 지표로 비교 표: 자동 규칙(한자/가나/Latin/숫자불일치/기호오염) 건수·영역, 렌더 결함 항목.
   - **10배 판정 지표**: 베이스라인 결함 총계(자동 4 + 렌더 6 = 10건) 대비 새 결함 수/감소 배율을 명시(예: 0~1건이면 ≥10×). 산출 불가 항목은 이유 명시.
   - **회귀/개선 픽셀·육안(필수)**: 콜드 `out/` 기준 원본 vs 번역본 crop `docs/qa/opt-e2e7-*.png`(각 ≤1MB) 저장 + 수치:
     - p1(변경 0px 유지), p3(bbox 밖 0px·넘침 유지)
     - p33: `needs_translation` 스킵으로 **원본 픽셀 완전 보존(변경 0px 기대)**·작가글 유지 확인
     - p26: 소형 말풍선 글자 크기/가독성 개선(페이지 비례 하한 20~32px, 밝은 영역 확장), bbox 밖 halo/이웃 침범/넘침 수치
     - p20: 흰 인페인트 패치 완화 여부(적응형 보정 사용 흔적/육안), 가장자리 여백/halo, 잘림 없음
     - p17 등: `normalize_ko_text` 적용 후 `・`/`ー` 잔존 0 확인 (`translation.json` 검사)
   - **번역 품질 블라인드(가능한 범위)**: `quality_metrics8.py`가 제공하는 블라인드 쌍/키를 사용해 동일 seed·동일 영역 30~60개에 대해 원문/번역(A/B 무작위, 라벨 숨김) 결함 태그(의미오류/누락/창작/용어/가독성) 채점을 **최소 1패스, 가능하면 독립 3패스** 수행(시간·분량 한계 시 표본 30개·1패스 + 한계 명시). 베이스라인 대비 결함 태그 수/비율 비교.
6. **산출물**:
   - `docs/reviews/optimization-e2e-review7.md`: 스냅샷, 명령, 테스트/빌드, 속도 표(콜드/웜1/웜2 vs review6, 홀드 판정), 품질 베이스라인 vs 신규 표(자동+렌더+블라인드), p1/p3/p20/p26/p33/p17 픽셀·육안 판정, **품질 10배 최종 판정(지표별)**, 잔여 결함·한계·후속 제안.
   - `docs/qa/optimization-e2e-data7.md`: 원시 로그/요약/페이지별 타이밍/실패/캐시/book_id/지표 JSON/경로.
   - 프로세스 정리. git 명령 금지(읽기 전용 허용). 소스·기존 `data/cache`·`opt-bench*` 변경 금지(새 `opt-bench8`만).
7. **보고**: `orca orchestration send --type worker_done --subject "Reviewer-E2E-Opt7 완료" --body-file <요약 또는 본문> --json`. 핵심 수치(콜드/웜1/웜2 벽시계·배율·홀드, 실패 수, 베이스라인 대비 품질 결함 수/배율, p1/p3/p20/p26/p33/p17 판정, 테스트 수, 10배 최종 판정)와 산출물 경로·한계 포함.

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
- 소스 코드·테스트·`Cargo.toml`·`scripts/**` 수정 금지. 쓰기 허용: `docs/reviews/optimization-e2e-review7.md`, `docs/qa/optimization-e2e-data7.md`, `docs/qa/opt-e2e7-*.png`, `data/outputs/opt-bench8-*`(gitignored), `/tmp`.
- 기존 `data/cache/`·모델 파일·`opt-bench7` 데이터·docs/reviews/quality-baseline* 제거/변경 금지. 서버를 띄웠다면 반드시 종료.
- git 명령 금지(읽기 전용 허용). Ollama qwen4-35B 사용. 장시간 명령은 백그라운드+로그 대기 가능.
- 완료 시 `orca orchestration send --type worker_done` 후 턴 종료.
