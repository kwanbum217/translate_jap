# Worker: Server Contract Review (read-only)

## Mission
Review the current implementation under `crates/server/**` against the project's authoritative contract and report actionable findings. This is a static review while Builder-ML is still working. Do not change source code or run cargo builds/tests that could contend with the shared workspace/target.

## Read first
- `AGENTS.md`
- `docs/architecture/CONTRACT.md` sections 0, 1, 6.1–6.7
- `docs/guides/TDD.md` sections 3 and 6
- `docs/planning/PLAN.md` sections 3.3, 6, 8
- `docs/qa/TEST_MATRIX.md` server section

## Scope and checklist
Read `crates/server/**` only as source under review. Check:
- SQLite schema/CRUD semantics, region upsert identity preservation, cache/job behavior.
- Ingest image/CBZ support, natural ordering, hidden file filtering, raw byte preservation, invalid-page behavior.
- Pipeline stage ordering, cache/force behavior, page failure isolation, cancellation, shared LLM concurrency, path conventions, fallback behavior.
- Job status transitions/events and late SSE subscribers.
- Axum 0.8 routes, JSON/error shapes, status codes, export path safety, image content types, UI fallback.
- CLI range conversion and output behavior.
- Non-test `unwrap/expect`, unsafe, panic hazards, lock guards across await, and missing failure/edge-case tests.

Do not infer a defect without evidence. For each finding provide severity, exact file:line, observed behavior, contract citation, and a minimal recommendation. If uncertain, label it "확인 필요". Do not duplicate findings already clearly documented in code comments unless they are actual gaps.

## Deliverable
Write `docs/reviews/server-review.md` in Korean with summary, severity-ranked findings, TDD/test gaps, and a clear statement that this was static review only (no cargo tests/builds run). If no issue is found, say so and list what was inspected.

## Constraints
- Read-only for all source files; only create/edit `docs/reviews/server-review.md`.
- No git commands.
- Do not run cargo build/test; the ML builder is currently active in the shared checkout.
- Do not inspect or modify `.env*`, private fixture paths, or other excluded data.
