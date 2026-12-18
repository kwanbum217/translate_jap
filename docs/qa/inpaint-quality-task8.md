# Task 8: selective coarse LaMa refinement

## Change

- `src/lama.rs`: after the single full-page coarse inference, evaluate each 8-connected mask component against the source pixels in a 3 px unmasked boundary ring. Only the component with the highest anomaly score is refined per page, using existing window planning and the original component mask; the refined pixels are merged into the coarse result only where masked. Explicit `windowed` mode is unchanged.
- Refinement thresholds are conservative: near-white fill (`luminance > 235`) against dark boundary (`luminance < 145`) with RGB mean distance >100, or boundary/fill luminance standard-deviation difference >80 when boundary luminance <210. Components with no boundary/fill samples are skipped. Images already within 512 px need no refinement.
- `examples/lama_bench.rs`: defaults include p20; output now reports masked near-white percentage and masked-edge RGB delta, along with inference counts/timing and PNG path.

## TDD evidence and matrix

Red command: `cargo test -p translate-jap-ml coarse_quality -- --nocapture` failed before implementation with `error[E0425]: cannot find function coarse_needs_refinement in this scope` (four unresolved helper references). After implementation, the targeted and full tests passed.

| Requirement | Tests |
|---|---|
| Dark-boundary white patch is suspect; matching fill is not | `lama::tests::coarse_quality_rejects_white_fill_against_dark_boundary_but_accepts_matching_fill` |
| Empty mask and boundary-less full mask do not trigger | `lama::tests::coarse_quality_skips_empty_mask_and_components_without_boundary` |
| Only suspect component gets windowed inference; non-mask pixels remain byte-identical | `lama::tests::coarse_refines_only_suspect_cluster_and_preserves_unmasked_pixels` |
| Matching coarse fill remains exactly one call | `lama::tests::coarse_inpaint_keeps_one_inference_when_fill_matches_boundary` |
| Coarse mask coverage, output dimensions, errors, empty input | Existing `coarse_inpaint_*`, `inpaint_*`, `downscale_mask_covering_marks_any_masked_source_pixel` tests |
| Window planning, explicit mode, and masked-only preservation | Existing `plan_*`, `parse_lama_mode_values`, `windowed_inpaint_*` tests |

Final command: `cargo test -p translate-jap-ml` — **106 passed, 0 failed, 0 ignored**; doc-tests **0 passed, 0 failed**. Release example compiled and ran on the actual ONNX model.

## Actual-model measurements

Command used the cached model and cached masks via `cargo run -p translate-jap-ml --release --example lama_bench -- --models-dir data/models --out-dir data/debug/lama-quality-task8 --mode coarse ...`. Each line is adaptive coarse mode; `planned/inferred` includes the initial coarse call plus any selected window calls.

| Page | Mask coverage | Calls | infer / total ms | Masked near-white | Mask-edge RGB delta | PNG |
|---|---:|---:|---:|---:|---:|---|
| p20 | 16.68% | 2 / 2 | 2418 / 2504 | 58.671% | 22.129 | `data/debug/lama-quality-task8/20_coarse.png` |
| p01 | 7.79% | 1 / 1 | 1169 / 1227 | 52.730% | 18.964 | `data/debug/lama-quality-task8/01_coarse.png` |
| p06 | 5.72% | 1 / 1 | 1142 / 1203 | 95.945% | 3.593 | `data/debug/lama-quality-task8/06_coarse.png` |
| p33 | 22.15% | 2 / 2 | 2332 / 2415 | 87.032% | 4.215 | `data/debug/lama-quality-task8/33_coarse.png` |

p20 used exactly one targeted extra window (the earlier tuning runs used 26 then 14 calls; those thresholds were rejected). p01 and p06 had non-empty masks and stayed at the one-call coarse cost; their mean total was 1215 ms. The implementation can add one window on a suspect page; extrapolating the roughly 1.2 s additional inference against the prior 47.8 s 36-page inpaint total is about 2.5%, but the full 36-page batch was not rerun, so the cold-batch +5% target is not fully verified.

## Limitations

The bench did not generate a raw pre-change coarse PNG, so near-white percentage and edge delta are measurements of the adaptive output, not a validated before/after quality delta. These metrics also cannot distinguish intentional white balloon fill from an unwanted white patch; p20's measured 58.671% near-white masked pixels alone does not prove the defect was removed. Human visual confirmation and a raw-coarse comparison remain necessary. No server tests were run because only the ML crate changed.
