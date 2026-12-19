# Worker: Builder-CheckGate — 한 줄 검사 게이트 + CI 워크플로

## Mission
에이전트가 스스로 검증할 한 줄 명령 `scripts/check.sh`와 동일 명령을 도는 `.github/workflows/ci.yml`을 만든다.

## Change tier
- **일상** (스크립트/CI/문서). 핵심 경로 변경 없음.

## Read first
- `AGENTS.md`
- `docs/architecture/CONTRACT.md` (관련 장)
- `docs/guides/TDD.md`
- `docs/orchestration/TDD_DISPATCH.md`

## Required changes
1. `scripts/check.sh` (bash, `set -euo pipefail`): `source "$HOME/.cargo/env"` 존재 시 로드 → `cargo fmt --all -- --check` → `cargo clippy --workspace --all-targets -- -D warnings` → `cargo test --workspace`. `--quick`(fmt+clippy만)·`--ui`(`crates/ui` trunk build 추가) 옵션. 실패 시 어느 단계인지 한 줄로 출력하고 해당 종료 코드로 종료. 현재 fmt/clippy 위반이 많으면 **소스를 고치지 말고** 위반 개수를 보고하고 `--allow-lint-debt` 플래그(경고만 출력)를 두어 기본 게이트는 test만 필수로 하되 lint는 보고한다.
2. `scripts/tests/check_sh_test.sh`: 임시 디렉터리/가짜 cargo(PATH 스텁)로 ① 단계 순서 ② 실패 단계 표시 ③ `--quick` ④ 알 수 없는 옵션 거부(종료 코드 2)를 검증. **스크립트보다 먼저 작성하고 Red 캡처.**
3. `.github/workflows/ci.yml`: push/PR에서 ubuntu+macos 매트릭스 없이 ubuntu 1개, `dtolnay/rust-toolchain@stable`, 캐시, `bash scripts/check.sh`. 모델/네트워크 의존 테스트 없음(ignore 유지).
4. `AGENTS.md`는 수정 금지. 대신 `docs/guides/CHECK_GATE.md`에 사용법·완료 보고에 `scripts/check.sh` 종료 코드를 넣는 규칙·한계(훅은 셸 편집을 못 막으므로 CI+리뷰 이중화)를 적는다.

## TDD 필수 규칙 (반드시 준수)
이 프로젝트는 **TDD(테스트 우선)** 로 구현한다. `docs/guides/TDD.md` 와 `docs/architecture/CONTRACT.md` 0장 5~7항을 반드시 따른다.
1. 각 새 동작/수정마다 **실패하는 테스트를 먼저 작성(Red 확인) → 최소 구현으로 통과(Green) → 리팩터** 순서로 진행한다. 구현을 먼저 작성하고 테스트를 나중에 추가하는 것은 금지한다.
2. Red 확인 시 `cargo test`를 실제로 실행해 실패 출력(가능하면 assertion 실패, 최소한 실패 테스트 이름/오류 메시지)을 캡처한다. (스크립트 작업은 실패하는 셸 검증을 먼저 실행해 캡처한다.)
3. 정상 경로뿐 아니라 경계값·실패·취소·빈 입력·순서 보존 등 에러 경로 테스트를 포함한다.
4. 단위/통합 테스트는 모델 파일·네트워크·실제 `data/` 디렉터리에 의존하지 않고 임시 디렉터리/순수 로직을 사용한다.
5. `unsafe` 금지, 비테스트 코드의 `unwrap()/expect()` 금지, 무의미한 테스트(`assert!(true)` 등) 금지. git 명령 금지(코디네이터가 커밋 담당).
6. 완료 보고에 **테스트 매트릭스(요구사항 ↔ 테스트 이름)** 와 **Red→Green 증거(실제 실행 명령, 실패 테스트 이름/실패 메시지, 최종 통과 결과)** 를 포함한다. 서술만으로는 인정되지 않는다.

## Constraints
- 소유 범위: `scripts/check.sh`, `scripts/tests/`, `.github/workflows/ci.yml`, `docs/guides/CHECK_GATE.md` 만 수정. `scripts/policy/**`, `scripts/hooks/**`, `.githooks/**`, `crates/**`, 루트 `Cargo.toml` 수정 금지.
- 이 저장소에는 Orca `.orca/capsules`가 없다. pi worker-mode의 capsule/git commit 안내는 무시한다. git 명령 금지, Ollama 호출·서버 기동 금지(코디네이터가 벤치 실행 중), 루트 전체 grep 금지. `target/` 공유로 cargo 락 대기는 정상이다.
- 기존 테스트의 삭제·약화(assert 제거) 금지. 새 테스트만 추가한다.
## Verification
- 완료 보고: 구현 요약, 테스트 매트릭스, Red→Green 증거(실행 명령/실패 이름·메시지/최종 통과 수·실패 0·무시 수), 변경 파일, 미해결/가정.
- 완료: `orca orchestration send --type worker_done --subject "<제목> 완료" --body-file <요약> --json` 후 턴 종료.
