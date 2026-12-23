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
  identical to the published 5.7.0 file on all 921 pages.
- The regression enters entirely within `v5.9.0..v5.9.1`. Eleven commits in that range touch
  `oxidize-pdf-core/src`; five change extraction behavior by construction: `f6add6f7`,
  `680a2452`, `a7517f0d` (#899 follow-ups, landing **after** the v5.9.0 tag) and `fd850f54`,
  `8fd78b97` (#935 lexer encoding-char recovery). The rest are comments, rustfmt and doc strings.
- Between v5.9.0 and v5.9.1: 112 pages worse, 90 better, 719 identical (text); 79 pages worse on
  reading order. `regressed-pages-v5.9.0-to-v5.9.1.json` lists the regressed population with both
  scores per page, sorted by delta.

## Files

| Path | Origin |
| --- | --- |
| `v5.8.0/v10-export-manifest.json`, `v5.8.0/v10-summary.json` | gate `export`/`summarize` artifacts, byte-for-byte |
| `v5.8.0/official-{text,order}-per-page.json` | evaluator per-page files, byte-for-byte (renamed) |
| `v5.9.0/…` | same, for the v5.9.0 run |
| `regressed-pages-v5.9.0-to-v5.9.1.json` | derived regression population (v5.9.0 file vs `extraction-5.9.1` official file) |
