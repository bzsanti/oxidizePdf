# Bracketing evidence: the 5.9.1 extraction regression is a 5.9.0→5.9.1 patch-window break

Companion evidence for issue #957 and the #947 re-baseline. It brackets the release window in
which OmniDocBench v1.0 text extraction regressed, using sealed gate runs under the protocol
documented in `docs/benchmarks/extraction-5.9.1/README.md` (schema
`oxidize-pdf-omnidocbench-gate/v2`, serialization `rust-split-whitespace-v1`, dataset revision
`f5f559bddf50e36f7f9899d842d0006f13ce8afc`, evaluator revision
`337cc26965893db3ef53ddc119a6d6bb5bde096f`, OCR disabled). The exporter example, support files,
gate script and evaluator fixture are byte-identical across all compared revisions (verified with
`git diff <tag>..HEAD` before each run), so the only variable is the Rust core.

## Method

For each tag, a clean checkout of the tag commit was passed to `omnidocbench_gate.py export`
(`git archive HEAD`, `--locked --offline`), then `evaluate` and `summarize` with the pinned
evaluator. Commands and prerequisites: `docs/benchmarks/extraction-5.9.1/README.md`.

## Results

| Run | Source commit | Text `Edit_dist` (921 pages) | Order `Edit_dist` | Per-page vs 5.7.0 published |
| --- | --- | ---: | ---: | --- |
| 5.7.0 (published baseline) | crates.io 5.7.0 | 0.4757332970620679 | 0.29606391762852785 | — |
| v5.8.0 | `64969736f13d8fad7f7a346f9183fa6d279cbed8` | 0.47573329706206785 | 0.2960639176285279 | **921/921 text and order identical** |
| v5.9.0 | `fa4680c7694700f8f90aefe6d575a8da6bcb0cae` | 0.47573329706206785 | 0.2960639176285279 | **921/921 text and order identical** |
| v5.9.1 | `5749b181ba6becea849db4c9b0a30abb4df5e6a3` | 0.507959924665911 | 0.3271792048549392 | 112 worse / 90 better / 719 identical |

## Findings

- #957's suspects (#899 band-leaf order, #910 `/Rotate 180`, #911 `preserve_run_geometry`) are
  **excluded as the release-window cause**: the sealed per-page scores at v5.8.0 and v5.9.0 are
  identical to the published 5.7.0 file on all 921 pages, text and order.
- The regression enters entirely within `v5.9.0..v5.9.1`. Eleven commits in that range touch
  `oxidize-pdf-core/src`; the behavioral one is `f6add6f7` ("fix(text): band-ordered leaves
  recover visual order for shuffled streams (#899)", merged after the v5.9.0 tag). Evidence:
  a 202-page subset export (the 112 regressed + 90 improved pages) run at `f6add6f7` produces
  the **5.9.1 bytes on 202/202 pages** and differs from v5.9.0 on all of them; `a7517f0d`
  (latest #899 follow-up) is byte-equal to `f6add6f7`, so the refactors changed nothing; and
  the #935 lexer rewrite (`fd850f54`, `8fd78b97`) contributed no byte change to this population.
- Mechanism: `PlainTextConfig::preserve_layout()` enables `with_reading_order`
  (`plaintext/extractor.rs:166`), so the sealed protocol does run the flat band-ordered leaf.
  All 112 regressed pages are byte-permutations of their v5.9.0 predictions (character multiset
  identical) — pure reordering, no content change.
- Cause buckets over the 539 reordering leaves of the 112 regressed pages: 54.9% row-pair bands
  with a stream that already follows the visual stack (banding relocates headers/footers and
  block starts), 24.9% mega-bands (a single band merges ≥40% of the leaf), 18.0% other,
  2.2% genuinely high-violation streams. The 90 improved pages show the same shape distribution
  (leaf-violation-rate median 0.034 vs 0.029 regressed): **geometry alone does not separate
  harmful from beneficial banding on this corpus**; the tradeoff is decided by ground truth.
- `regressed-pages-v5.9.0-to-v5.9.1.json` lists the regressed population with both scores per
  page, sorted by delta.

## Files

Gate manifests were normalized for publication (`/home/<user>/` → `$HOME/`,
path fields only; hashes in the records are pointer-independent).

| Path | Origin |
| --- | --- |
| `v5.8.0/v10-export-manifest.json`, `v5.8.0/v10-summary.json` | gate `export`/`summarize` artifacts; manifest path fields normalized |
| `v5.8.0/official-{text,order}-per-page.json` | evaluator per-page files, byte-for-byte (renamed) |
| `v5.9.0/…` | same, for the v5.9.0 run |
| `regressed-pages-v5.9.0-to-v5.9.1.json` | derived regression population (v5.9.0 file vs `extraction-5.9.1` official file) |
