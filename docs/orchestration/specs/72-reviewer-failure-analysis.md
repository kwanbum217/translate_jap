# Worker: Reviewer-FailAnalysis — qwen3-abliterated:8b 콜드 실패 7페이지 원인 분류

## Change tier
- **탐색**: 소스·테스트 수정 금지. 리포트만 작성. 커밋은 코디네이터.

## Mission
`data/outputs/opt-bench10-20261219-000904/run.log`(qwen3-abliterated:8b 콜드 36p, done=29/failed=7, 실패 p4/10/12/16/19/20/24)를 분석해 실패 페이지별 이슈 유형(JapaneseRemains/ChineseMix/LatinRemains/NumberMismatch/rescue 12회 상한 초과 등), 재시도·rescue 횟수, 실패 id의 원문 유형(감탄사·의성어·짧은 대사 등)을 표로 분류하고, 8B 모델 한계인지 검증 규칙(`PROMPT_VERSION v3`)의 과잉 엄격성인지 판정한다.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/orchestration/HANDOFF-2026-12-19.md` (3·3-1·4장)
- `docs/architecture/CONTRACT.md` (LLM 검증 장), `crates/llm/src/` (읽기 전용)
- `data/outputs/opt-bench10-20261219-000904/run.log` (**grep/head/tail로 부분 읽기. 루트 전체 grep 금지**)

## Required work
1. run.log에서 `JapaneseRemains|ChineseMix|LatinRemains|NumberMismatch|rescue` 로그를 페이지별로 집계(스크립트는 /tmp 에 작성).
2. 실패 id의 원문/출력 표본 20건 이상 인용, 유형 분류(짧은 감탄사, 의성어, 말줄임, 혼합 문장 등).
3. 판정: 모델 한계 vs 검증 과잉. 검증 완화(예: 짧은 감탄사 가나 허용) 시 몇 페이지가 구제될지 추정(근거 로그 포함).
4. 리포트 `docs/reviews/failure-analysis-qwen3-abliterated.md` 작성.
5. 완료 보고: `orca orchestration send --type worker_done --subject "Reviewer-FailAnalysis 완료" --body-file <요약> --json` 후 턴 종료.

## TDD 준수 검증 필수
`docs/guides/TDD.md` 6장 체크리스트로 다음을 반드시 확인하고 리포트에 항목별 근거를 적는다.
- [ ] CONTRACT 공개 API/에러 경로/경계값에 대응하는 테스트가 있는가?
- [ ] 구현을 그대로 베낀 무의미한 테스트가 아닌가?
- [ ] 단위/통합 테스트가 모델·네트워크·실제 `data/`에 의존하지 않는가?
- [ ] 빌더 보고에 실제 Red→Green 증거(실패 테스트 이름/메시지 + 최종 통과 수)가 있는가?
- [ ] `cargo test --workspace`(UI는 `trunk build --release`)가 통과하는가?
- [ ] 실제 모델/네트워크 E2E는 분리(`#[ignore]`/`examples/`)되어 있고 실행 결과가 기록됐는가?
리뷰/QA 문서만 수정하며 소스 코드·테스트는 수정하지 않는다.
(이 작업은 소스 변경이 없는 분석이므로 위 항목은 "해당 없음 + 근거"로 기록해도 된다.)

## Constraints
- 쓰기 허용: `docs/reviews/failure-analysis-qwen3-abliterated.md` 만. 소스/`data/` 변경·삭제 금지.
- git 명령 금지, Ollama 호출 금지(현재 코디네이터가 벤치 실행 중), 서버 기동 금지.
- 이 저장소에는 Orca capsule이 없다. pi worker-mode의 capsule/git commit 안내는 무시한다.

## Verification
- 완료 보고: 요약, 실패 7페이지 분류표, 판정, 구제 추정, 산출물 경로, 한계.
