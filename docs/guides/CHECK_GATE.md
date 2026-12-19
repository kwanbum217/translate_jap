# Check Gate (`scripts/check.sh`)

에이전트가 스스로 검증할 한 줄 명령 `scripts/check.sh`와 동일 명령을 도는 CI
워크플로(`.github/workflows/ci.yml`)를 정의한다.

## 사용법

```bash
bash scripts/check.sh                 # 기본: fmt + clippy + test
bash scripts/check.sh --quick          # fmt + clippy만 (test 생략)
bash scripts/check.sh --ui            # 위에 더해 crates/ui trunk build 추가
bash scripts/check.sh --allow-lint-debt   # fmt/clippy 위반을 경고로만 보고
bash scripts/check.sh --quick --ui
```

옵션:

- `--quick`: `cargo test --workspace` 단계를 생략한다 (fmt + clippy만 실행).
- `--ui`: 다른 단계 이후에 `crates/ui`를 대상으로 `trunk build --release`를 실행한다.
- `--allow-lint-debt`: fmt/clippy 단계가 실패해도 스크립트가 실패하지 않고,
  위반 개수를 보고한다. `--allow-lint-debt` 사용 시 `cargo test`(단계 생략 안 함)
  만 필수로 한다.
- `-h`, `--help`: 사용법 출력 후 종료 코드 0.

## 단계 순서

1. `source "$HOME/.cargo/env"` (파일이 존재할 때만 로드)
2. `cargo fmt --all -- --check`
3. `cargo clippy --workspace --all-targets -- -D warnings`
4. `cargo test --workspace` (`--quick`이면 생략)
5. `crates/ui` trunk build (`--ui`이면, 위 단계 이후)

## 종료 코드 규칙

- 각 단계는 출력을 모두 보여준 뒤 결과를 판정한다.
- 단계 실패 시: 실패 단계와 종료 코드를 포함한 **한 줄**을 출력하고,
  해당 단계의 종료 코드로 스크립트를 종료한다. 예: `check.sh: step 'fmt' failed (exit code 3)`.
- 알 수 없는 옵션: `check.sh: unknown option: <opt>` 메시지와 함께 종료 코드 2.
- `--help`: 종료 코드 0.
- `--allow-lint-debt`에서 fmt/clippy 실패 시: 위반 개수를 포함한 경고 한 줄만 출력하고
  실행을 계속한다 (예: `check.sh: warning: step 'fmt' failed (exit code 3); lint violation count: 1 (lint debt allowed)`).

## fmt/clippy 위반 (lint debt) 처리

현재 저장소에는 fmt/clippy 위반이 많다. 소스를 직접 고치지 않고 다음을 따른다.

- 기본 모드에서는 fmt/clippy 실패 시 해당 단계의 종료 코드로 즉시 종료한다.
- `--allow-lint-debt`를 사용하면 fmt/clippy 위반은 위반 개수만 보고하고
  진행하며, 게이트는 `cargo test --workspace`만 필수로 한다.

## CI (`.github/workflows/ci.yml`)

- push / pull_request 트리거, 매트릭스 없이 `ubuntu-latest` 1개.
- `dtolnay/rust-toolchain@stable`, `Swatinem/rust-cache@v2` 캐시, `bash scripts/check.sh`.
- 모델/네트워크 의존 테스트는 기존처럼 무시(`#[ignore]`) 상태를 유지한다.

## 완료 보고에 scripts/check.sh 종료 코드를 넣는 규칙

완료 보고에는 실제 실행한 `bash scripts/check.sh`의 **종료 코드**와 결과를
명시한다. 종료 코드 0은 모든 단계 통과를 의미하고, 0이 아니면 어느 단계에서
실패했는지(위반 개수/실패 단계)를 함께 기록한다. CI 결과도 동일하게 종료 코드와
실패 단계를 기록한다.

## 한계

- git 훅(`.githooks/`)은 셸 스크립트 편집을 막을 수 없다. 따라서 lint 위반을
  방지하는 것은 CI + 리뷰 이중화로만 보장한다.
