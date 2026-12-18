# Worker: Server contract review fixes

## Mission
Fix the confirmed server findings in `docs/reviews/server-review.md` with focused TDD changes. Preserve public API/DB/JSON compatibility unless the contract explicitly requires otherwise.

## Read first
- `AGENTS.md`
- `docs/architecture/CONTRACT.md` sections 0, 6.1–6.7
- `docs/guides/TDD.md`
- `docs/reviews/server-review.md`
- `crates/server/src/{api,ingest,pipeline,jobs,main}.rs` and `crates/server/tests/`

## Required fixes
1. Multipart `POST /api/books`: configure a deliberate body-size limit appropriate for CBZ/multi-image uploads (do not silently retain Axum's 2 MiB default). Add an integration test with a payload over 2 MiB, using temporary files/directories and no real models/network.
2. `retranslate_page`: invalid `region_id`/missing OCR input errors must return the appropriate error without changing an otherwise valid page to `failed`. Add a regression test for status preservation; genuine pipeline failures must still be recorded.
3. Directory ingest: hidden/`__MACOSX` filtering must apply to entries inside the input root, not hidden names in its ancestor path. Add a test with a hidden ancestor directory and valid images.
4. Graceful shutdown: invoke the existing job cancellation mechanism so running jobs receive cancellation. Add or update a focused test if practical.
5. Resolve the CLI/API inverted-range inconsistency with one documented, consistent clamp/swap rule and tests. Do not change unrelated range semantics.

## Contract decision already made by coordinator
Keep the existing deferred server startup (`load_deferred`) for now: health/library/glossary should remain available when models are missing, and translation jobs should report clear per-page errors. Do not change that behavior or edit the contract in this task; flag the contract wording mismatch in your report for coordinator follow-up.

## Out of scope for this task
Do not implement a new render-cache skip algorithm, change compression/SSE behavior without a demonstrated defect, or alter the pipeline overlap design. Record those review items as remaining follow-ups if still relevant.

## TDD and verification
- Add failing regression tests first and capture Red output before each implementation group.
- Run `source "$HOME/.cargo/env" && cargo test -p translate-jap-server`; report exact results and any dependency blockers.
- Include test matrix, Red→Green evidence, and remaining issues in `worker_done`.

## Constraints
- Edit only `crates/server/**`.
- No docs edits, git commands, `unsafe`, or non-test `unwrap()/expect()`.
- Other workers may edit `crates/llm` and `crates/render`; do not modify those crates.
