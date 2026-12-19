#!/usr/bin/env bash
# scripts/check.sh — workspace check gate.
#
# Steps (in order):
#   1. cargo fmt --all -- --check
#   2. cargo clippy --workspace --all-targets -- -D warnings
#   3. cargo test --workspace
#
# Options:
#   --quick             run fmt + clippy only (skip cargo test)
#   --ui                also build crates/ui with trunk (after the other steps)
#   --allow-lint-debt  report fmt/clippy violations without failing (lint is warning-only)
#   -h, --help          show help
#
# On a step failure, prints one line naming the failed step and exits with
# that step's exit code. With --allow-lint-debt, fmt/clippy failures are
# reported (violation count) and the run continues; only `cargo test`
# (when not --quick) remains mandatory.

set -euo pipefail

SCRIPT_NAME="$(basename "$0")"

usage() {
  cat <<'EOF'
Usage: bash scripts/check.sh [--quick] [--ui] [--allow-lint-debt]

Runs check gate steps in order:
  1. cargo fmt --all -- --check
  2. cargo clippy --workspace --all-targets -- -D warnings
  3. cargo test --workspace

Options:
  --quick             run fmt + clippy only (skip cargo test)
  --ui                also build crates/ui with trunk (after the other steps)
  --allow-lint-debt  report fmt/clippy violations without failing (lint is warning-only)
  -h, --help          show this help
EOF
}

quick=false
ui=false
allow_lint_debt=false

while [[ $# -gt 0 ]]; do
  case "$1" in
    --quick) quick=true; shift ;;
    --ui) ui=true; shift ;;
    --allow-lint-debt) allow_lint_debt=true; shift ;;
    -h|--help) usage; exit 0 ;;
    *)
      echo "$SCRIPT_NAME: unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

if [[ -f "$HOME/.cargo/env" ]]; then
  # shellcheck source=/dev/null
  source "$HOME/.cargo/env"
fi

# count_violations <step-name> <captured step output>
# Returns the number of lint violations reported for the step.
count_violations() {
  local name="$1"
  local out="$2"
  case "$name" in
    fmt)
      printf '%s\n' "$out" | grep -c '^Diff in' || true
      ;;
    clippy)
      printf '%s\n' "$out" | grep -cE '^(error|warning):' || true
      ;;
    *)
      printf '0\n'
      ;;
  esac
}

# run_step <step-name> <command...>
# Runs the command, prints its output, and on failure either reports a
# warning (with violation count) and continues (--allow-lint-debt for
# fmt/clippy) or prints one line naming the failed step and exits with
# the step's exit code.
run_step() {
  local name="$1"
  shift
  local rc=0
  local out=""
  out="$("$@" 2>&1)" || rc=$?
  if [[ -n "$out" ]]; then
    printf '%s\n' "$out"
  fi
  if (( rc != 0 )); then
    if [[ "$allow_lint_debt" == true && ( "$name" == "fmt" || "$name" == "clippy" ) ]]; then
      local n
      n="$(count_violations "$name" "$out")"
      echo "$SCRIPT_NAME: warning: step '$name' failed (exit code $rc); lint violation count: $n (lint debt allowed)"
      return 0
    fi
    echo "$SCRIPT_NAME: step '$name' failed (exit code $rc)"
    exit "$rc"
  fi
  return 0
}

run_step "fmt" cargo fmt --all -- --check
run_step "clippy" cargo clippy --workspace --all-targets -- -D warnings
if [[ "$quick" != true ]]; then
  run_step "test" cargo test --workspace
fi
if [[ "$ui" == true ]]; then
  run_step "ui" bash -c 'cd "$1" && exec trunk build --release' bash "$REPO_ROOT/crates/ui"
fi
