# Worker: Reviewer-Quality-Baseline — 웨이브 8 전 품질 결함 베이스라인 측정 하네스 (탐색)

## Change tier
- **탐색**: 제품 코드·테스트 수정 금지. 리포트/증빙 작성만. 커밋은 코디네이터.

## Mission
속도 홀드 상태에서 "품질 10배"를 증명할 **베이스라인 품질 지표**를 현재 최종 출력(`review6`, `data/outputs/opt-bench7-20261218-214213/out/`)에 대해 정량화하라. 웨이브 8(62~65 품질 개선) 완료 후 같은 하네스로 재측정해 비교할 수 있도록 재현 가능한 절차·스크립트·표를 남긴다. 소스 수정 금지.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reviews/optimization-e2e-review6.md`, `docs/qa/optimization-e2e-data6.md`
- `docs/reviews/quality-bench.md`, `docs/qa/quality-bench-data.md` (초기 품질 벤치)
- `data/outputs/opt-bench7-20261218-214213/out/translation.json` 및 `pages/*.webp`
- `~/Downloads/山姫の実 好美 第3話/01..36.webp` (원본)

## Required work
1. **지표 정의(고정)**: 나중에 같은 기준으로 재측정할 수 있게 `docs/qa/quality-baseline-data8.md`에 정의를 명시:
   - **자동 규칙**: 한자/가나/LatinRemains(4자+)/숫자 불일치/용어집 불일치 후보 수(영역 단위; glossary는 책 내 고유명사 빈도로 proxy 목록 작성 가능).
   - **렌더 결함(자동+육안)**: 페이지·영역별 (a) bbox 밖 글리프/최대 halo px, (b) 말풍선 넘침, (c) 테두리/페이지 잘림, (d) 흰 인페인트 패치/아트 손실 비율(원본 대비 마스크/영역), (e) 최소 글자 높이(px)·판독성(육안), (f) 서체/기울기/장식 왜곡(숫자/작가글), (g) 기호 오염(`・`/`ー`). 페이지별 카운트 합계.
   - **번역 품질 블라인드 표본**: 36페이지에서 계층 샘플 60영역(짧은 대사/긴 설명/세로열/SFX/작가글/표지)을 무작위 순서·원문/번역 라벨 숨김으로 채점(1~3 결함 태그: 의미오류/누락/창작/용어불일치/가독성). 가능하면 3회 독립 패스(또는 다른 워커/모델 판정을 별도 파일로)로 일치도 보고. 판정자 편향·한계 명시.
2. **측정·산출**:
   - 자동 스크립트는 `docs/qa/`에 남겨 재사용 가능하게(예: `quality_metrics8.py`; 입력 경로 인자; 기존 `data/outputs/opt-bench7...`만 읽기). 산출 JSON/MD 요약을 `docs/qa/quality-baseline-data8.md`에 기록.
   - **베이스라인 결함 총계 표**(페이지별 + 전체): 예상 잔여(p20 흰 패치, p26 소형 글자, p33 서체, p17 기호 등)를 정확히 세고, 치명/중대/경미 등급별 수를 집계. 이 수치가 웨이브 8 후 10배 개선 판정의 분모가 된다.
   - **개선 우선순위 제안**: 결함 기여도 상위 항목 5개(예상 해결 난이도/속도 영향 포함). 62~65 워커 결과와 매핑.
3. **산출물**: `docs/reviews/quality-baseline-wave8.md`(한국어 요약·표·방법·한계·재현 명령), `docs/qa/quality-baseline-data8.md`(정의/원시 수치/영역 목록), `docs/qa/quality_metrics8.py`(재사용 스크립트), 필요 시 crop `docs/qa/opt-base8-*.png`(각 ≤1MB). 기존 산출물/코드/문서 삭제·변경 금지. git 명령 금지(읽기 전용 status/rev-parse 허용). 서버 프로세스 정리.
4. **보고**: `orca orchestration send --type worker_done --subject "Reviewer-Quality-Baseline 완료" --body-file <요약 또는 본문> --json`. 핵심 수치(자동 위반 수, 렌더 결함 총계/등급, 블라인드 표본 요약, 상위 우선순위)와 산출물 경로·한계 포함.

## TDD 준수 검증 필수
`docs/guides/TDD.md` 6장 체크리스트로 다음을 반드시 확인하고 리포트에 항목별 근거를 적는다.
- [ ] CONTRACT 공개 API/에러 경로/경계값에 대응하는 테스트가 있는가?
- [ ] 구현을 그대로 베낀 무의미한 테스트가 아닌가?
- [ ] 단위/통합 테스트가 모델·네트워크·실제 `data/`에 의존하지 않는가?
- [ ] 빌더 보고에 실제 Red→Green 증거(실패 테스트 이름/메시지 + 최종 통과 수)가 있는가?
- [ ] `cargo test --workspace`(UI는 `trunk build --release`)가 통과하는가?
- [ ] 실제 모델/네트워크 E2E는 분리(`#[ignore]`/`examples/`)되어 있고 실행 결과가 기록됐는가?
리뷰/QA 문서만 수정하며 소스 코드·테스트는 수정하지 않는다. 측정 대상은 커밋된 현재 트리(`28bd32a` 이후 문서 커밋)이며, 병렬 워커가 다른 크레이트를 수정 중일 수 있으므로 이 작업에서는 `cargo test --workspace`를 새로 실행하지 말고 `docs/reviews/optimization-e2e-review6.md`의 377 passed 결과를 인용한다.

## Constraints
- 소스 코드·테스트·`Cargo.toml`·`scripts/**` 수정 금지. 쓰기 허용: `docs/reviews/quality-baseline-wave8.md`, `docs/qa/quality-baseline-data8.md`, `docs/qa/quality_metrics8.py`, `docs/qa/opt-base8-*.png`, `/tmp`.
- 기존 `data/outputs/opt-bench*`·`data/cache`·모델 변경 금지. git 금지. 완료 시 `orca orchestration send --type worker_done` 후 턴 종료.
