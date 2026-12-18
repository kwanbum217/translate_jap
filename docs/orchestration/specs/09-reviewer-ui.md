# Worker: UI Contract and Design Review (read-only)

## Mission
Review `crates/ui/**` against the UI contract, Apple-inspired design system, and API contracts. This is a static review while Builder-ML is still working. Do not change source code or run cargo builds/tests that could contend with the shared workspace/target.

## Read first
- `AGENTS.md`
- `docs/architecture/CONTRACT.md` sections 0, 6.5, 7, and 8
- `docs/guides/TDD.md` sections 3, 4, and 6
- `docs/design/DESIGN_SYSTEM.md` sections 1–8, especially the Do/Don't checklist
- `docs/qa/TEST_MATRIX.md` UI section

## Scope and checklist
Read `crates/ui/**` only as source under review. Check:
- API JSON types, route parsing, field names, 0-based/1-based conversion, and endpoint paths against CONTRACT.
- UI flows for library, viewer/editing, progress/SSE, glossary, retry/cancel, and exports; error/loading/empty states and accessibility/keyboard/touch affordances.
- CSS tokens, one Action Blue accent, required typography and surfaces, no forbidden gradients/weight 500/shadows on UI, and shadow only on comic images.
- Responsive layout and interactive states without depending on hover-only styling.
- Test gaps for API deserialization, route/range parsing, progress and boundary cases.

Do not infer a defect without evidence. For each finding provide severity, exact file:line, observed behavior, design/contract citation, and a minimal recommendation. If uncertain, label it "확인 필요".

## Deliverable
Write `docs/reviews/ui-review.md` in Korean with summary, severity-ranked findings, design checklist results, and TDD/test gaps. State clearly that this was static review only (no cargo tests/builds run). If no issue is found, say so and list what was inspected.

## Constraints
- Read-only for all source files; only create/edit `docs/reviews/ui-review.md`.
- No git commands.
- Do not run cargo build/test; the ML builder is currently active in the shared checkout.
- Do not inspect or modify `.env*`, private fixture paths, or other excluded data.
