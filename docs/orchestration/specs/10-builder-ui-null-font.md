# Worker: UI PATCH null semantics correction

## Mission
Fix the confirmed P2 issue from `docs/reviews/ui-review.md`: the editor's empty font-size field currently omits `font_size` from PATCH JSON, so the server cannot reset an explicit font size to automatic sizing.

## Read first
- `AGENTS.md`
- `docs/architecture/CONTRACT.md` sections 0, 6.5, and 7
- `docs/guides/TDD.md`
- `docs/reviews/ui-review.md`
- `crates/ui/src/types.rs` and `crates/ui/src/app.rs` relevant request construction and tests

## Required behavior
Represent the three PATCH cases distinctly:
1. field unchanged/not sent → omit `font_size`;
2. explicit automatic sizing → JSON `"font_size": null`;
3. explicit numeric font size → JSON number.
The viewer editor's Save action always edits the font-size field: a blank/whitespace input must send explicit null; a valid numeric value must send that number; invalid input must keep the existing validation error behavior. Check and update all `PatchRegionRequest` call sites.

## TDD and verification
- First add/adjust tests for omit, explicit null, and numeric serialization; run the focused test and record Red evidence before implementation.
- Implement the smallest maintainable fix (a tri-state representation such as `Option<Option<f32>>` is acceptable), then rerun focused tests and the full UI crate tests.
- Run `source "$HOME/.cargo/env" && cd crates/ui && trunk build --release` if the toolchain is available; report the actual result. Do not claim success without command output.
- Report test matrix entries and Red→Green evidence in `worker_done`.

## Constraints
- Edit only `crates/ui/**`.
- Do not modify docs or review findings; the coordinator owns `docs/qa/TEST_MATRIX.md` and `docs/orchestration/README.md`.
- No git commands, `unsafe`, or non-test `unwrap()/expect()`.
- Do not touch other crates or unrelated UI concerns. In particular, leave the P3 hit-target and progress-bar ARIA findings for separate decisions.
