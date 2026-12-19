#!/usr/bin/env bash
# scripts/tests/check_sh_test.sh
#
# TDD tests for scripts/check.sh.
# Strategy: copy check.sh into a sandbox, put a fake `cargo` (PATH stub) and a
# fake `trunk` (PATH stub) first in PATH, and use a fake HOME without
# .cargo/env, so no real cargo/network/model access is needed.

set -u

TESTS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$TESTS_DIR/../.." && pwd)"
CHECK_SH="$REPO_ROOT/scripts/check.sh"

PASS=0
FAIL=0

ok() { PASS=$((PASS + 1)); printf 'ok - %s\n' "$1"; }
bad() { FAIL=$((FAIL + 1)); printf 'not ok - %s\n' "$1"; }

if [[ ! -f "$CHECK_SH" ]]; then
  echo "RED: $CHECK_SH not found (check.sh must exist before tests can run)"
  echo "red: failing tests (check.sh missing):"
  printf 'not ok - %s (check.sh not found)\n' step_order fmt_failure clippy_failure test_failure quick unknown_option allow_lint_debt ui quick_ui ui_trunk_failure help
  exit 1
fi

# ---------------------------------------------------------------------------
# sandbox + stubs
# ---------------------------------------------------------------------------

reset_env() {
  unset FAKE_FAIL_FMT FAKE_FAIL_CLIPPY FAKE_FAIL_TEST FAKE_FAIL_TRUNK
  unset FAKE_FMT_EXIT FAKE_CLIPPY_EXIT FAKE_TEST_EXIT
}

setup_sandbox() {
  TMP="$(mktemp -d "${TMPDIR:-/tmp}/check_sh_test.XXXXXXXX")"
  SB="$TMP/sandbox"
  mkdir -p "$SB/scripts" "$SB/crates/ui"
  cp "$CHECK_SH" "$SB/scripts/check.sh"

  BIN="$TMP/bin"
  mkdir -p "$BIN"

  CARGO_LOG="$TMP/cargo.log"
  TRUNK_LOG="$TMP/trunk.log"
  HOME_DIR="$TMP/home"
  mkdir -p "$HOME_DIR"

  export CARGO_LOG TRUNK_LOG

  cat > "$BIN/cargo" <<'STUB'
#!/usr/bin/env bash
echo "cargo $*" >> "$CARGO_LOG"
cmd="${1:-}"
case "$cmd" in
  fmt)
    if [[ "${FAKE_FAIL_FMT:-0}" == "1" ]]; then
      echo "Diff in src/fake.rs at line 1:" >&2
      echo "+ old line" >&2
      echo "- new line" >&2
      exit "${FAKE_FMT_EXIT:-1}"
    fi
    ;;
  clippy)
    if [[ "${FAKE_FAIL_CLIPPY:-0}" == "1" ]]; then
      echo "error: variable \`unused\` is never used" >&2
      exit "${FAKE_CLIPPY_EXIT:-1}"
    fi
    ;;
  test)
    if [[ "${FAKE_FAIL_TEST:-0}" == "1" ]]; then
      echo "test result: FAILED" >&2
      exit "${FAKE_TEST_EXIT:-1}"
    fi
    ;;
esac
exit 0
STUB

  cat > "$BIN/trunk" <<'STUB'
#!/usr/bin/env bash
echo "trunk $*" >> "$TRUNK_LOG"
if [[ "${FAKE_FAIL_TRUNK:-0}" == "1" ]]; then
  echo "trunk: build failed" >&2
  exit 1
fi
exit 0
STUB

  chmod +x "$BIN/cargo" "$BIN/trunk"
}

run_check() {
  LAST_OUT=""
  LAST_RC=0
  LAST_OUT="$(env PATH="$BIN:$PATH" HOME="$HOME_DIR" bash "$SB/scripts/check.sh" "$@" 2>&1)"
  LAST_RC=$?
}

# ---------------------------------------------------------------------------
# assertions
# ---------------------------------------------------------------------------

assert_rc_is() {
  local expected="$1"
  local desc="$2"
  if [[ "$LAST_RC" -eq "$expected" ]]; then
    ok "$desc"
  else
    bad "$desc (expected rc=$expected, got rc=$LAST_RC)"
  fi
}

assert_out_contains() {
  local needle="$1"
  local desc="$2"
  if [[ "$LAST_OUT" == *"$needle"* ]]; then
    ok "$desc"
  else
    bad "$desc (output does not contain: $needle)"
    printf 'output was:\n%s\n' "$LAST_OUT"
  fi
}

assert_out_not_contains() {
  local needle="$1"
  local desc="$2"
  if [[ "$LAST_OUT" != *"$needle"* ]]; then
    ok "$desc"
  else
    bad "$desc (output unexpectedly contains: $needle)"
  fi
}

assert_log_equals() {
  local expected="$1"
  local desc="$2"
  local actual
  actual="$(cat "$CARGO_LOG" 2>/dev/null || true)"
  if [[ "$actual" == "$expected" ]]; then
    ok "$desc"
  else
    bad "$desc (cargo log mismatch)"
    printf 'expected:\n%s\nactual:\n%s\n' "$expected" "$actual"
  fi
}

assert_log_has_line() {
  local needle="$1"
  local desc="$2"
  if grep -qF "$needle" "$CARGO_LOG"; then
    ok "$desc"
  else
    bad "$desc (cargo log missing line: $needle)"
  fi
}

assert_trunk_log_has_line() {
  local needle="$1"
  local desc="$2"
  if grep -qF "$needle" "$TRUNK_LOG"; then
    ok "$desc"
  else
    bad "$desc (trunk log missing line: $needle)"
  fi
}

# ---------------------------------------------------------------------------
# tests
# ---------------------------------------------------------------------------

test_step_order() {
  reset_env
  setup_sandbox
  run_check
  assert_rc_is 0 "step_order: default exit code 0"
  assert_log_equals "cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace" "step_order: default steps are fmt, clippy, test in order"
}

test_fmt_failure() {
  reset_env
  setup_sandbox
  export FAKE_FAIL_FMT=1 FAKE_FMT_EXIT=3
  run_check
  assert_rc_is 3 "fmt_failure: exit code 3 (step exit code propagated)"
  assert_out_contains "Diff in src/fake.rs at line 1:" "fmt_failure: step output shown"
  assert_out_contains "check.sh: step 'fmt' failed (exit code 3)" "fmt_failure: one-line step failure message"
  assert_log_equals "cargo fmt --all -- --check" "fmt_failure: only fmt step ran"
}

test_clippy_failure() {
  reset_env
  setup_sandbox
  export FAKE_FAIL_CLIPPY=1 FAKE_CLIPPY_EXIT=5
  run_check
  assert_rc_is 5 "clippy_failure: exit code 5 (step exit code propagated)"
  assert_out_contains "check.sh: step 'clippy' failed (exit code 5)" "clippy_failure: one-line step failure message"
  assert_log_equals "cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings" "clippy_failure: fmt and clippy ran, test skipped"
}

test_test_failure() {
  reset_env
  setup_sandbox
  export FAKE_FAIL_TEST=1 FAKE_TEST_EXIT=7
  run_check
  assert_rc_is 7 "test_failure: exit code 7 (step exit code propagated)"
  assert_out_contains "check.sh: step 'test' failed (exit code 7)" "test_failure: one-line step failure message"
  assert_log_equals "cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace" "test_failure: all steps ran"
}

test_quick() {
  reset_env
  setup_sandbox
  run_check --quick
  assert_rc_is 0 "quick: exit code 0"
  assert_log_equals "cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings" "quick: fmt and clippy only (test skipped)"
}

test_unknown_option() {
  reset_env
  setup_sandbox
  run_check --bogus
  assert_rc_is 2 "unknown_option: exit code 2"
  assert_out_contains "unknown option: --bogus" "unknown_option: message names the option"
}

test_allow_lint_debt() {
  reset_env
  setup_sandbox
  export FAKE_FAIL_FMT=1 FAKE_FMT_EXIT=3
  run_check --allow-lint-debt
  assert_rc_is 0 "allow_lint_debt: lint failure tolerated, gate passes via test step"
  assert_out_contains "check.sh: warning: step 'fmt' failed (exit code 3); lint violation count: 1 (lint debt allowed)" "allow_lint_debt: warning line with violation count"
  assert_out_not_contains "check.sh: step 'fmt' failed" "allow_lint_debt: no fatal step line for fmt"
  assert_log_equals "cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace" "allow_lint_debt: all steps still run"
}

test_ui() {
  reset_env
  setup_sandbox
  run_check --ui
  assert_rc_is 0 "ui: exit code 0"
  assert_trunk_log_has_line "trunk build --release" "ui: trunk build --release invoked"
  assert_log_equals "cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace" "ui: cargo steps unchanged"
}

test_quick_ui() {
  reset_env
  setup_sandbox
  run_check --quick --ui
  assert_rc_is 0 "quick_ui: exit code 0"
  assert_log_equals "cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings" "quick_ui: fmt and clippy only (test skipped)"
  assert_trunk_log_has_line "trunk build --release" "quick_ui: trunk build --release invoked"
}

test_ui_trunk_failure() {
  reset_env
  setup_sandbox
  export FAKE_FAIL_TRUNK=1
  run_check --ui
  assert_rc_is 1 "ui_trunk_failure: exit code 1"
  assert_out_contains "check.sh: step 'ui' failed (exit code 1)" "ui_trunk_failure: one-line step failure message"
  assert_log_equals "cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace" "ui_trunk_failure: cargo steps ran before ui"
}

test_help() {
  reset_env
  setup_sandbox
  run_check --help
  assert_rc_is 0 "help: exit code 0"
  assert_out_contains "Usage:" "help: usage shown"
}

# ---------------------------------------------------------------------------
# run
# ---------------------------------------------------------------------------

test_step_order
test_fmt_failure
test_clippy_failure
test_test_failure
test_quick
test_unknown_option
test_allow_lint_debt
test_ui
test_quick_ui
test_ui_trunk_failure
test_help

printf '\n%d passed, %d failed\n' "$PASS" "$FAIL"
if [[ "$FAIL" -ne 0 ]]; then
  exit 1
fi
