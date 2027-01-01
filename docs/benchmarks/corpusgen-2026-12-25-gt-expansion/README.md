# Text extraction evidence: corpusgen gt-expansion sealed run (2026-12-25)

Sealed scoring of the expanded multi-producer synthetic corpus against the
product extraction pipeline. Instrument: `oxidize-pdf-corpusgen` sealed run
`2026-12-25-gt-expansion` (`defect_results.tsv` final at 2026-12-28 20:29,
10,791 cells; 15,697 defect result rows). Harness: this repository —
`tools/benchmarks/corpusgen_gate.py` (schema `oxidize-pdf-corpusgen-gate/v1`)
with `oxidize-pdf-core/examples/corpusgen_export.rs`.

## Provenance

| Input | Identity |
| --- | --- |
| Product crate | `oxidize-pdf` 5.11.0 (`crate_version` in `export-raw.json`, repository commit `3c4df334`) |
| Toolchain | rustc 1.96.0, Python 3.12 (standard library only) |
| Exporter binary | SHA-256 `5905322fd17e70949e218552e61177e9175fb24b751b42bd0a0bb0d2140841b8` (recorded in `summary.json`, envelope schema asserted) |
| Sealed artifacts | every `document.pdf` and `pagespec.json` re-hashed against its `manifest/v1` before scoring; cells with a manifest but no artifact (or the reverse) ABORT the gate |
| Defect log | `defect_results.tsv` from the instrument defect-sealing wave (session closed 2026-12-28) |
| Run asset | none: validated locally before release, no GitHub release asset (3.6 GB compressed exceeds the 2 GiB asset cap; CI does not download or score sealed corpora) |

## Protocol

- Population: **10,791 sealed cells** across 983 page directories:
  1,962 C1, 981 C2 and 7,848 C3 cells by manifest claim.
- Profiles per cell: `strict` (`ParseOptions::strict()`) and `recovery`
  (`ParseOptions::tolerant()`), extraction
  `PlainTextExtractor::with_config(preserve_layout())`, leaf order `stream`.
- Primary metric `content_edit_dist`: normalized Levenshtein over the sorted
  whitespace-token multiset (NFC) of pagespec text (blocks with expected
  `text`, plus table cell text parsed from block `html`) vs extracted text —
  0.0 iff the same content was recovered independent of segmentation and
  reading order. Ground truth = `pagespec.json` block text plus table cell
  text; figures and equations are image crops and carry no expected text by
  construction. **No typographic folding** (`fold_typography=false`).
- Secondary metric `stream_edit_dist`: positional, after whitespace folding —
  charges reading order and line segmentation in addition to content.
- Sensitivity controls: per-pair drop/corrupt/swap checks abort on a dead
  comparison. On perfect content pairs (`clean_content == 0.0`) mutations are
  applied to the extraction; on imperfect pairs a mutation can legitimately
  move a wrong extraction closer to ground truth, so drop/corrupt sensitivity
  is proved on the canonical `(expected, expected)` pair with the same record
  shape. Levenshtein uses Myers bit-parallel, verified exact against the
  previous two-row DP (unit tests in `edit_metrics_test.py`).
- Records contain no corpus text: `pages_digest` per profile is the only page
  lineage value (`export-raw.json`, `per-cell.json`, `summary.json`).
- Only `summary.json`, `README.md` and `SHA256SUMS` are tracked in git: the
  per-cell derived files exceed the 500,000-byte tracked-artifact limit and are
  kept locally, pinned by SHA-256 (`519117796c5658da89774b47eff9292258bee1d3531e5b0c88b563f459c75258`
  for `export-raw.json`, `2999058d29aef0fae99f5589e59e67129a645fac69cc23b88e79df1986251dfe`
  for `per-cell.json`).

## Results

Scored pairs by claim and profile (`summary.json`):

| Claim | Cells | Profile | Scored | Unscored | Mean content | Max content | Mean stream |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| C1 | 1,962 | strict / recovery | 1,962 | 0 | 0.00094145 | 0.63500931 | 0.22006376 |
| C2 | 981 | strict / recovery | 981 | 0 | 0.00137162 | 0.63500931 | 0.22442806 |
| C3 | 7,848 | strict | 1,962 | 5,886 | 0.00115653 | 0.63500931 | 0.22224591 |
| C3 | 7,848 | recovery | 5,886 | 1,962 | 0.00115653 | 0.63500931 | 0.22224591 |

13,656 of 13,734 scoreable profile pairs achieve exact content recovery
(0.0); the remaining 78 imperfect pairs are concentrated in the defect-sealing
cells (max content distance 0.63500931). Unscored C3 pairs have no expected
text in their pagespec and are never counted as vacuous 0.0.

## Limits of this record

- Synthetic machine-authored documents reconstructed from OmniDocBench v1.6
  ground truth; not a claim about scanned enterprise PDFs or OCR-enabled
  extraction.
- `stream_edit_dist` is a conservative upper bound that charges layout
  segmentation and order; only `content_edit_dist` is the primary content
  claim.
- Reading order is not claimed here; it belongs to the OmniDocBench gate line
  (`omnidocbench_gate.py`).
- No typographic folding: glyph-exact differences count as content errors,
  unlike the CUAD/T7 record.

## Reproduce

```sh
python3 tools/benchmarks/corpusgen_gate.py \
  ~/datasets/corpusgen-runs/2026-12-25-gt-expansion \
  --out target/corpusgen-baseline-local
sha256sum -c docs/benchmarks/corpusgen-2026-12-25-gt-expansion/SHA256SUMS
sha256sum -c <(printf '%s  %s\n' \
  2999058d29aef0fae99f5589e59e67129a645fac69cc23b88e79df1986251dfe \
  target/corpusgen-baseline-local/per-cell.json)
```

## Detecting improvements and regressions

To measure a later product build on the **same sealed population**, run the gate
over the same run root into a new local directory, then diff both records with
`tools/benchmarks/corpusgen_compare.py`:

```sh
python3 tools/benchmarks/corpusgen_gate.py \
  ~/datasets/corpusgen-runs/2026-12-25-gt-expansion --out target/corpusgen-candidate
python3 tools/benchmarks/corpusgen_compare.py \
  --baseline target/corpusgen-baseline-local \
  --candidate target/corpusgen-candidate \
  --out target/corpusgen-comparison.json
```

The comparison verifies `(page, cell, artifact_sha256)` population identity and
`fold_typography` before reporting aggregate deltas and improved/regressed cells
by profile. It measures deltas only; release floors remain checked by
`floors_gate.py`.
