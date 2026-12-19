# Worker: Reviewer-Research-HF — Hugging Face/커뮤니티 일→한 번역 uncensored 후보와 벤치 근거 조사

## Change tier
- **탐색**: 조사 리포트만 작성. 소스·테스트 수정 금지. 커밋은 코디네이터.

## Mission
Hugging Face와 커뮤니티(레딧/디스코드 요약, 번역 리더보드)에서 일본어→한국어 번역 품질이 검증됐고 uncensored/abliterated 또는 NSFW 번역에 강한 모델(GGUF를 Ollama로 import 가능한 것 포함)을 조사한다. Gemma/Qwen/Llama/Mistral 외에 번역 특화 파인튜닝도 포함한다.

## Read first
- `AGENTS.md`, `docs/guides/TDD.md`, `docs/orchestration/TDD_DISPATCH.md`
- `docs/reference/MODELS.md` (Ollama 설정), `docs/guides/MODEL_GATE.md`
- `docs/orchestration/HANDOFF-2026-12-19.md` 2·3-1장

## 배경(이미 확인된 사실, 재조사 불필요)
- 용도: 일본어 성인 만화 대사를 한국어로 번역하는 **로컬 Ollama 모델**. 정책 거부가 없어야 하고(abliterated/uncensored 계열), JSON 스키마 출력(`format`)과 id 집합 정확 일치를 지켜야 한다. ctx 8192, 페이지당 1회 호출, Apple Silicon Mac(GPU 메모리 약 24~32GB 가정, 모델 파일은 ~16GB 이하 선호).
- 게이트 결과(36페이지): qwen3:8b 31/5(오역·가나 잔존 다수), qwen3-abliterated:8b 29/7(가나 잔존), qwen3.5-abliterated:9b·qwen3.8-uncensored:9b 탈락, **translategemma:4b 33/3(JSON 오류 중심, 번역 가장 자연스러우나 노골 표현 오역/순화)**, hunyuan-mt-abliterated 33/3(중국어 출력·MissingId 다수, 탈락). 현재 `huihui_ai/gemma-4-abliterated:e4b`를 코디네이터가 평가 중이므로 **이 모델은 후보에서 제외**한다.

## Required work
1. 웹 검색/문서 열람 도구가 있으면 사용해 근거 URL을 남긴다. 도구가 없으면 그 사실과 "지식 기반 추정"임을 리포트 첫머리에 명시한다(추측을 사실처럼 쓰지 않는다).
2. 후보 5~8개를 표로 정리: Ollama 태그(정확한 `ollama pull` 이름) 또는 HF GGUF 경로, 파라미터/양자화/파일 크기, uncensored 방식(abliterated/fine-tune), 일→한 번역 품질 근거(벤치·커뮤니티 평가·모델 카드 인용과 URL), JSON/구조화 출력 호환성, 위험(한국어 출력 불안정·중국어 혼입·성인 표현 순화).
3. 우선순위 Top 3와 이유, 그리고 코디네이터가 같은 게이트(`scripts/model_gate.sh <model>`)로 돌릴 **pull 명령 목록**을 제시한다.
4. 리포트: `docs/reviews/uncensored-candidates-hf.md`. 완료 보고: `orca orchestration send --type worker_done --subject "Researcher-HF — Hugging Face/커뮤니티 일→한 번역 uncensored 후보와 벤치 근거 조사 완료" --body-file <요약> --json` 후 턴 종료.

## TDD 준수 검증 필수
`docs/guides/TDD.md` 6장 체크리스트 항목은 이 작업(조사·문서)에서 "해당 없음 + 근거"로 리포트 끝에 기록한다. 리포트 문서만 수정하며 소스 코드·테스트는 수정하지 않는다.

## Constraints
- 쓰기 허용: `docs/reviews/uncensored-candidates-hf.md` 만. git 명령 금지, Ollama 호출/모델 pull 금지(코디네이터가 수행), 서버 기동 금지, 루트 전체 grep 금지.
- 프로젝트 내부 정보(경로, 사용자 정보)를 외부 검색어에 넣지 않는다. 일반적인 모델/번역 질의만 사용한다.
- 이 저장소에는 Orca capsule이 없다. capsule/git commit 안내는 무시한다.

## Verification
- 완료 보고: 요약, 후보 표(근거 URL), Top 3, pull 명령 목록, 한계(근거 없는 항목 표시).
