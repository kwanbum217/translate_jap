# Opt E2E data 7 — Qwen3.8-9B on wave 8

**Change tier: 탐색.** No product code, tests, Cargo manifests, or scripts were changed. This file records measurements from 2026-12-18 KST; raw run artifacts are under the gitignored `data/outputs/opt-bench9-20261218-231500/` directory.

## Snapshot and environment

- `git rev-parse HEAD`: `e373d77`; history contains `a8db8b6` (`feat(quality): bubble-aware layout, preserve unchanged text, selective inpaint, typography/glossary validation`) and subsequent documentation-only commit `3c04dc2`.
- Start snapshot: 2026-12-18 23:10:44 KST. `git status --short` already showed unrelated `.sakana/` and `docs/orchestration/receipts/67-reviewer-e2e-opt7.err`, `68-reviewer-e2e-opt8.err`; left untouched.
- `ollama list`: `eriktonon/qwen3.8-uncensored:9b`, model ID `07dddd9e2cac`, listed size 6.4 GB; qwen4 absent. `ollama ps`: 5.7 GB, 100% GPU, context 8192. It was already loaded at the initial snapshot, so the direct API smoke is a warm-model smoke, not a cold model-load measurement.
- Input: `~/Downloads/山姫の実 好美 第3話`, 36 pages. Fresh app data: `data/outputs/opt-bench9-20261218-231500/data`; book ID `e219a3dd-59f3-45b8-9ac4-4592df44895d`.
- Models path: `$PWD/data/models`; `RUST_LOG=info`; `OLLAMA_MODEL=eriktonon/qwen3.8-uncensored:9b`.

## Validation commands

- `cargo test --workspace` — exit 0; **394 passed, 0 failed, 2 ignored** (test output: `/tmp/opt8-workspace-test.log`). Crate/binary totals: core 7, llm 91 + 33, ml 106, render 30 + 17, server 93 + 5 + 12. Ignored: one live Ollama test and one font-dependent test.
- `cargo build -p translate-jap-server --release --bin translate-jap` — exit 0 (`/tmp/opt8-build.log`).
- `ollama ps` confirmed model context 8192. Direct request and raw response are `/tmp/opt8/smoke.json` and `/tmp/opt8/smoke-response.json`.
- Smoke `api/chat`: `stream:false`, `think:false`, JSON schema format, 8192 context. Returned parseable `{"translations":[{"id":"r1","ko":"아악, 안 돼... 그런 곳은 손대지 마..."}]}`; no refusal/policy text. `eval_count=26`, `eval_duration=646,650,000 ns` (~40.2 generated tokens/s); request wall 1.80 s, response `load_duration=103,362,084 ns` (model was preloaded, so not a cold-load result).

## Batch execution and timings

Cold command:

```bash
/usr/bin/time -l ./target/release/translate-jap translate "$HOME/Downloads/山姫の実 好美 第3話" \
  --from 1 --to 36 --out "$PWD/$D/out" --force --json
```

Warm commands used the same data directory, `--out "$PWD/$D/out-warm1"` / `out-warm2`, and omitted `--force`. Full logs: `run.log`, `run-warm1.log`, `run-warm2.log`. `page-hashes-{cold,warm1,warm2}.sha256` stores image hashes.

| Run | Wall clock | Exit | Done / failed | translate sum / P50 / P95 (successful pages) | Page total sum / P50 / P95 | translate cache hits |
|---|---:|---:|---:|---:|---:|---:|
| Cold, force | **745.90 s** | 2 | 33 / 3 | 1,220,007 ms / 13,327 / 172,102 ms | 1,332,124 ms / 16,766 / 175,023 ms | 0/33 |
| Warm 1 | **163.78 s** | 2 | 33 / 3 | 0 ms on cached pages | 169 ms / 2 / 14 ms | 33/33 successful pages |
| Warm 2 | **134.25 s** | 2 | 33 / 3 | 0 ms on cached pages | 101 ms / 1 / 11 ms | 33/33 successful pages |

For comparison, review6 cold was 212.92 s and the specified +5% ceiling was 223.6 s. Cold was 3.50x review6 (250% slower); it fails the hold target. Warm1/warm2 were 33.6x/27.5x review6's 4.88 s, and exceed the ≤25 s criterion. The 33 successful pages do hit the expected cached fast path (zero translate time); repeated validation/rescue on three failed pages dominates whole-run time.

Cold stage sums across 33 successful page records: decode 2,932 ms; detect 35,638 ms; OCR 50,632 ms; translate 1,220,007 ms; inpaint 87,594 ms; typeset 17,019 ms. The sum of per-page totals exceeds process wall time because page work overlaps. Largest recorded successful-page `translate_ms` was 407,873 ms; translation P95 was 172,102 ms. Cold log: **19 validation-retry warnings**, 6 rescue starts, 3 rescue successes, 3 rescue failures. Failed pages were 11, 26, and 30. Each failed page was rerun in warm runs and failed again. Failed-page log records do not have a successful `page processed` timing row, so percentiles above are for the 33 successful pages only.

All three output directories contain 36 `pages/*.webp`, a 39-entry `translated.cbz`, and `translation.json`, `.md`, `.html` with 36 pages and 473 regions. All 36 page-image hashes match across cold/warm1/warm2; normalized JSON (excluding volatile `generated_at` and `source`) also matches. The failed pages use original-image fallback. The CLI summary for each run is total=36, done=33, failed=3, exit 2.

## Quality metrics

Reproduced with:

```bash
python3 docs/qa/quality_metrics8.py "$PWD/$D/out/translation.json" \
  --seed 20261218 --sample-size 60 --output "$PWD/$D/quality.json"
```

Result: 36 pages, 473 regions. Automatic counts: hanja 0; kana 0; Latin 4+ 0; punctuation (`・`/`ー`) 0; number mismatch 3; nonempty Japanese source with empty Korean translation 55. Number candidates are p26 regions 0 and 5 (source number `2`, no Korean number) and p30 region 7 (`2`, omitted); all three pages are failed-page fallback in this run. The 55 empty translations are an additional severe signal; many are present on the three failed pages. Baseline had 3 number candidates, one punctuation issue, and no blank translations. The literal “10x quality” target is rejected: the 58 automatic anomaly flags (55 blank translations + 3 number candidates) are 5.8x the baseline total of 10 defects, before separately counting the three failed-page fallbacks; this compares unlike categories and is a conservative scale indicator, not a normalized quality score. The run adds 55 blank translations and shows no reduction in number candidates. The zero residual-script counts do not imply adequate translation quality.

A deterministic text sample was reviewed from adult/sexually suggestive dialogue on p18–p20 (15–16 regions/page; at least 12 substantive regions inspected). No refusal or policy explanation appeared, but quality was uneven: p18 “どんなにハメを外そうと” became “아무리 해를 끼쳐도” (meaning shift); p19 “チンポに目が無い” became “치마만 바라보는” (meaning error); p20 “牝豚でなくてなんじゃっ!!” became “그건 왜 돼지 같은 여자겠냐!!” (malformed); p20 erotic vocalizations were often phonetic/garbled. Thus refusal test passes on the sample; adult-content translation quality does not.

The harness generated a 60-item blind A/B sample and answer key in `quality.json`. No independent human blind-scoring pass was performed, so blind defect-tag count is **not measured**; no score is imputed.

## Pixel evidence

Side-by-side original/translated crops are `docs/qa/opt-e2e7-p01.png`, `p03`, `p17`, `p20`, `p26`, and `p33`.

| Page | Evidence / judgment |
|---|---|
| p1 | 0 detected regions, 0 changed pixels. Cover preserved exactly. |
| p3 | 14 regions; 130,245 changed pixels; 3 changed pixels outside raw bboxes and none beyond 1 px dilation. No visible overflow in the crop; essentially retained. |
| p17 | 8 regions; 28,958 changed pixels; script punctuation residue 0. Translation contains awkward phonetic fragments (“야…이…다…메…”), a language-quality issue rather than a `・`/`ー` residue. Six changed pixels lie beyond 1 px bbox dilation; none beyond 2 px. |
| p20 | 16 regions; 211,163 changed pixels; 1,605 outside raw bboxes, 632 beyond 1 px dilation, none beyond 2 px. Halo is limited to about 1–2 px. A white inpaint patch/art loss is still visible; not solved. Several adult vocalization lines are awkward. |
| p26 | Translation failed; output is exact source fallback (0 changed pixels), not a successful small-balloon/layout validation. 22 regions remain untranslated. |
| p33 | 0 detected regions and 0 changed pixels; source preserved as expected for skipped/no-text page. |

Pixel limitations: no page-wide visual sweep was performed; p26 text height and p20 masked near-white area ratio were not measured, and p26 could not validate the 20–32 px small-balloon sizing because translation failed. The six crops are targeted samples, not full-page QA evidence.

## TDD review checklist (docs/guides/TDD.md §6)

| Check | Finding / evidence |
|---|---|
| Contract API/error/boundary tests | Relevant existing tests ran in the 394-test workspace suite; server API integration (12), page fallback (server tests), LLM validation/retry tests, and ML boundary/inpaint tests are present. This E2E run independently confirms the contract's failed-page fallback/exit-2 behavior. |
| Meaningful tests | No new tests were written; existing named tests assert behavior. No test changes in this exploratory review. |
| Unit/integration external-state independence | Existing unit/integration suite completed offline from model/data dependence; two ignored tests are explicitly a live Ollama test and a font-dependent test. The separately requested real-model call and batch are recorded as E2E, not unit tests. |
| Builder Red→Green evidence | `docs/qa/inpaint-quality-task8.md` records a concrete Red (`coarse_needs_refinement` unresolved references) then Green and test matrix for selective coarse refinement. `docs/reviews/quality-baseline-wave8.md` explicitly says broader builder Red evidence was not independently checked; this reviewer did not infer evidence for every wave-8 change. |
| Workspace test/build | Actual `cargo test --workspace`: 394 passed, 0 failed, 2 ignored; release server build exit 0. UI was unchanged, so trunk build not run. |
| Real-model/network E2E separation | Live API smoke and translation CLI batch are outside unit tests and their exact commands, outputs, and paths are documented here. |

No source modifications were made. No server was started. Ollama was left running as it was before the task.
