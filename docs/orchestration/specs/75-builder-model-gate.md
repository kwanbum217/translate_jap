# Worker: Builder-ModelGate — 번역 모델 후보 한 줄 게이트 스크립트

## Mission
모델 후보를 고정 기준으로 판정하는 `scripts/model_gate.sh`와 결과 판독기 `scripts/model_gate_report.py`를 만든다. (실행 자체는 코디네이터가 하며, 워커는 Ollama를 호출하지 않는다.)

## Change tier
- **탐색/일상** (스크립트·문서만).

## Read first
- `AGENTS.md`
- `docs/architecture/CONTRACT.md` (관련 장)
- `docs/guides/TDD.md`
- `docs/orchestration/TDD_DISPATCH.md`
- `docs/orchestration/HANDOFF-2026-12-19.md`, `data/outputs/opt-bench10-20261219-000904/run.log`(부분 읽기), `crates/server/src/main.rs` CLI 인자

## Required changes
1. `scripts/model_gate.sh <ollama-model> [--from N --to M] [--out DIR]`: 36p 샘플(기본 `~/Downloads/山姫の実 好美 第3話`, 1..36)을 `OLLAMA_MODEL`로 콜드 실행(`--force --json`, fresh data dir, `TRANSLATE_JAP_MODELS_DIR`=`data/models`), `uptime` 시작/종료 기록, `/usr/bin/time -l` 벽시계, 종료 후 판독기 호출.
2. `scripts/model_gate_report.py <run.log> <translation.json>`: `batch finished ... done=N failed=M` 파싱, 실패 id 이슈 유형 집계(JapaneseRemains/ChineseMix/LatinRemains/NumberMismatch), `ko`가 원문(`jp`)과 동일하거나 가나 비율 높은 **미번역 비율**, 판정 JSON(`{"model","done","failed","untranslated_ratio","pass"}`) 출력. 통과 기준: failed==0 그리고 미번역 비율 < 0.02. 입력이 없거나 깨지면 종료 코드 2.
3. 판독기 단위 테스트 `scripts/tests/test_model_gate_report.py`(unittest, 합성 로그/JSON 픽스처만 사용, 실제 `data/` 의존 금지). **구현 전에 작성하고 Red 캡처.** 경계: failed 0/untranslated 경계값, 빈 로그, 깨진 JSON, 한자/가나 혼합.
4. 판독기를 `data/outputs/opt-bench10-20261219-000904/`의 실제 run.log에 읽기 전용으로 돌려 29/7 판정(fail)이 나오는지 확인하고 결과를 보고(파일 쓰기 금지).
5. `docs/guides/MODEL_GATE.md`에 사용법과 판정 기준, 한계(소표본 스크리닝 오판 사례)를 적는다.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다. (스크립트 작업은 실패하는 셸 검증을 먼저 실행해 캡처한다.)
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- 소유 범위: `scripts/model_gate.sh`, `scripts/model_gate_report.py`, `scripts/tests/`, `docs/guides/MODEL_GATE.md` 만 수정. 나머지 수정 금지.
- 이 저장소에는 Orca `.orca/capsules`가 없다. pi worker-mode의 capsule/git commit 안내는 무시한다. git 명령 금지, Ollama 호출·서버 기동 금지(코디네이터가 벤치 실행 중), 루트 전체 grep 금지. `target/` 공유로 cargo 락 대기는 정상이다.
- 기존 테스트의 삭제·약화(assert 제거) 금지. 새 테스트만 추가한다.
## Verification
- 완료 보고: 구현 요약, 테스트 매트릭스, Red→Green 증거(실행 명령/실패 이름·메시지/최종 통과 수·실패 0·무시 수), 변경 파일, 미해결/가정.
- 완료: `orca orchestration send --type worker_done --subject "<제목> 완료" --body-file <요약> --json` 후 턴 종료.
