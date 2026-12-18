# Worker: Render contract review fixes

## Mission
Fix the two confirmed P2 render findings in `docs/reviews/core-llm-render-review.md`: automatic font size must be capped by `default_font_size`, and exported HTML must follow the project's Apple-inspired design system. Preserve existing public API and rendering behavior outside those contract points.

## Read first
- `AGENTS.md`
- `docs/architecture/CONTRACT.md` sections 0 and 5, plus the `document_to_html` design requirement in section 7
- `docs/guides/TDD.md`
- `docs/design/DESIGN_SYSTEM.md` sections 1–8
- `docs/reviews/core-llm-render-review.md`
- `crates/render/src/render.rs`, `types.rs`, `document.rs`, and relevant tests

## Required changes
1. For `RenderRegion.font_size == None`, choose the largest size that fits, bounded above by `default_font_size` (clamped to valid min/max); explicit font sizes may still shrink to fit and remain bounded by `max_font_size`.
2. Update `document_to_html` inline CSS to use a compact, self-contained subset of the design system: white/parchment surfaces, 17px/1.47 body typography, Action Blue links, and utility-card 18px radius + hairline. No decorative gradients or shadows; keep HTML escaping and relative image paths intact.
3. Add focused regression tests for the default-font ceiling and required HTML style tokens/forbidden style patterns.

## TDD and verification
- Add tests first and run them to capture Red output before implementation.
- Run `source "$HOME/.cargo/env" && cargo test -p translate-jap-render`; report exact result and any workspace dependency blocker.
- Include test matrix and Red→Green evidence in `worker_done`.

## Constraints
- Edit only `crates/render/**`.
- No docs edits, git commands, `unsafe`, or non-test `unwrap()/expect()`.
- Do not change unrelated behavior or public API.
