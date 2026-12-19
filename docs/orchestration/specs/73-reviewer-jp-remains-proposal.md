# Worker: Reviewer-Proposal — JapaneseRemains 완화 설계안 (프롬프트/검증, 코드 변경 없음)

## Change tier
- **탐색**: 설계 제안서만. 구현은 하지 않는다(실제 변경은 핵심 등급이라 사람 승인 필요).

## Mission
소형 로컬 모델(qwen3:8b 계열)이 한국어 문장 안에 가나(`よね/ぞ/じろ`)를 남기거나 감탄사를 번역하지 않는 문제에 대해, `crates/llm`의 프롬프트(`PROMPT_VERSION v3`)와 검증/rescue 로직을 읽고 **TDD로 구현 가능한 구체적 변경안**(프롬프트 문구, 짧은 감탄사 화이트리스트/정규화, 가나 잔존 시 자동 로마자 아님-한글 치환 전처리, rescue 전략 변경 등)을 비교표로 제안한다.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/orchestration/HANDOFF-2026-12-19.md`
- `docs/architecture/CONTRACT.md` (LLM 장), `docs/reviews/translation-engine-spike.md`
- `crates/llm/src/` 전체(읽기 전용), `data/outputs/opt-bench10-20261219-000904/run.log` 일부(부분 읽기)

## Required work
1. 현재 검증/재시도/rescue 흐름을 함수 단위로 요약.
2. 변경안 3개 이상: 효과 추정, 위험(오탐/품질 저하), 필요한 테스트 이름 목록(Red 케이스 포함), 영향 파일.
3. 권고안 1개 선정 + 단계별 TDD 계획(명세 초안 수준).
4. 리포트 `docs/reviews/jp-remains-mitigation-proposal.md` 작성.
5. 완료 보고: `orca orchestration send --type worker_done --subject "Reviewer-Proposal 완료" --body-file <요약> --json` 후 턴 종료.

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
- 쓰기 허용: `docs/reviews/jp-remains-mitigation-proposal.md` 만. 소스 수정 금지.
- git 명령 금지, Ollama 호출 금지, 서버 기동 금지. 루트 전체 grep 금지.
- 이 저장소에는 Orca capsule이 없다. capsule/git commit 안내는 무시한다.

## Verification
- 완료 보고: 요약, 비교표, 권고안, 테스트 계획, 한계.
