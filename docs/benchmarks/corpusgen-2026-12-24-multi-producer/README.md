# Text extraction evidence: corpusgen sealed run (2026-12-24-multi-producer)

Sealed scoring of the first multi-producer synthetic corpus against the product
extraction pipeline (#948 AC3/AC4). Instrument: `oxidize-pdf-corpusgen`
(commit `acf0854`, branch `rescope/synthetic-text-pdfs`, sealed run
`~/datasets/corpusgen-runs/2026-12-24-multi-producer/`). Harness: this
repository — `tools/benchmarks/corpusgen_gate.py` (schema
`oxidize-pdf-corpusgen-gate/v1`) with the exporter
`oxidize-pdf-core/examples/corpusgen_export.rs`.

The corpus answers exist **before** the PDFs do: each cell is a document
reconstructed from OmniDocBench v1.6 ground truth (transcription + layout), so
every score is measured against sealed input, never against this product's own
output. Claims are phrased only against the cells that carry them (C1/C2/C3,
`docs/corpus-model.md` in the instrument repo).

## Provenance

| Input | Identity |
| --- | --- |
| Product crate | `oxidize-pdf` 5.10.0 workspace sources at this PR's tip (library identical to develop `02f3dcc2`; the PR adds examples + tools + docs only) |
| Toolchain | rustc 1.96.0, Python 3.12.3 (standard library only) |
| Exporter binary | SHA-256 `a70467fd6e59…` (recorded by the gate in `summary.json`; envelope schema asserted) |
| Sealed artifacts | every `document.pdf` and `pagespec.json` re-hashed against its `manifest/v1` before scoring; cells with a manifest but no artifact (or the reverse) ABORT the gate — discovery cannot silently drop population |
| Corpus seal | instrument repo `docs/reports/2026-12-24-multi-producer-validation.md` |

## Protocol

- Population: **19 sealed cells** — `p0` (OmniDocBench v1.6 page 0, simplified
  Chinese, 362 GT chars) with 13 cells, `p138` (page 138, tables/figures/
  equation, 2,887 GT chars) with 6 cells.
- Profiles per cell: `strict` (`ParseOptions::strict()`) and `recovery`
  (`ParseOptions::tolerant()`), extraction
  `PlainTextExtractor::with_config(preserve_layout())`, leaf order `stream`.
- Primary metric `content_edit_dist`: normalized Levenshtein over the sorted
  whitespace-token multiset (NFC) of ground truth vs extraction — 0.0 iff the
  same content was recovered, independent of segmentation and reading order.
  Ground truth = pagespec block `text` plus table cell text parsed from the
  block `html` (tables are rendered as real PDF structure); figures and
  equations are image crops and carry no expected text by construction.
  **No typographic folding** in this contract (`fold_typography=false`,
  recorded in the summary): the corpus is machine-authored and glyph exactness
  is part of what is graded. The t7 gate's contract folds typography; the
  two records' numbers are therefore not comparable without this note.
- Secondary metric `stream_edit_dist`: positional, after whitespace folding —
  it additionally charges reading order and line segmentation, so it is a
  conservative upper bound.
- **Sensitivity controls (mechanical, every scored pair):** drop one token or
  corrupt one character of the extraction must raise the content distance,
  and swapping two adjacent tokens must move the (perfect-match) stream
  distance off zero — a mutation scoring no worse aborts the run. Recorded
  per pair in `per-cell.json` (`profiles.*.controls`). Cells whose ground
  truth carries no expected text are **unscored, never a vacuous 0.0**.
- `Edit_dist`: lower is better, 0 is exact. Unscored cells are failures to
  open under that profile (recorded with their explicit error), never zeros.

## Results

| Claim | Cells | Profile | Scored | Unscored | mean content | max content | mean stream |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| C1 writer round-trip | 8 | strict | 8 | 0 | **0.0** | 0.0 | 0.0381 |
| C2 producer robustness | 2 | strict | 2 | 0 | **0.0** | 0.0 | 0.0249 |
| C3 recovery, structural defects | 9 | strict | 2 | 7 | 0.0 (the two `missing-eof` cells) | 0.0 | 0.0 |
| C3 recovery, structural defects | 9 | recovery | 7 | 2 | **0.0** | 0.0 | 0.0071 |

Per cell: `per-cell.json` (incl. `page_errors` and one `pages_digest` per
profile — formula pinned in `gate_common.pages_digest`); exporter record
(errors verbatim, no page texts — instrument rule 1): `export-raw.json`.

Reading: every cell that opened under a profile recovered **100% of the
expected content** (content distance 0.0 on all 29 scored pairs, each with
passing mutation controls). Strict mode refuses the corrupted containers with
explicit errors (`Invalid PDF header`, `Invalid xref table`, `Unknown
keyword …`) — no partial success. The recovery profile rebuilds 7 of the 9
defect cells perfectly; the two `invalid-header` cells stay unrecoverable by
design: with the first bytes gone the product declines rather than guessing a
version. The non-zero stream means are reading order and line segmentation
(pagespec `order` is layout order; extraction follows the content stream), not
lost content — verified token-set-equal on both pages.

## AC5: next numeric targets (floors sealed from this baseline)

Future releases must not regress below (same 19 cells, same metric contract,
fold_typography=false):

- C1 strict: 8/8 scored, mean content ≤ **0.005**
- C2 strict: 2/2 scored, mean content ≤ **0.005**
- C3 recovery: ≥ **7/9** scored, mean content ≤ **0.01**
- every scored pair shows strictly positive mutation controls (a degenerate
  comparison aborts the gate, so any published record satisfies this by
  construction)
- unscored cells may never be counted as 0.0 (structural, restated as a
  floor)

## What the 0.0 does and does not establish

It establishes: seal → export → score works end to end, and the product loses
**zero tokens** on well-formed synthetic PDFs, including CID-font Chinese
(p0) and a mixed table/figure page (p138), and recovers full content through
the tolerant parser on corrupted containers (xref-corrupt, truncated,
missing-EOF).

It does **not** establish real-world extraction accuracy. This corpus is
producer-clean: embedded subsets with correct ToUnicode CMaps, no ligature or
kerning splitting, no hyphenation across lines, no `ActualText` overrides, no
rotated/OCG text, two pages only. A 0.0 here is a round-trip floor, not a
difficulty ceiling. Difficulty axes are added on the instrument side; the
in-progress `2026-12-25-gt-expansion` run (hundreds of pages, unsealed as of
this record) will be scored by this gate unchanged once the instrument repo
seals it. Reading order remains unclaimed here by design (the content metric
is order-invariant; order evidence is the OmniDocBench gate line).

## Limits of this record

- Two pages, 19 cells: this is the baseline that fixes the *next numeric
  targets* (#948 AC5), not a coverage claim; weak numbers are published as-is.
- `text-page-modern` scored fine because the #975 writer bug needs
  object-streams *without* xref-streams; `text-page-modern` sets both, so this
  run does not grade #975.
- Table cell text is compared as a flat token multiset; per-column structure
  (#948 table scope) is a later harness extension.
- The corpora themselves are not committed (derivative data, instrument rule
  1): only this record's JSONs and the gate.

## Reproduce

```sh
cargo build --release -p oxidize-pdf --example corpusgen_export
python3 -m unittest discover -s tools/benchmarks -p 'corpusgen_gate_test.py'
python3 tools/benchmarks/corpusgen_gate.py \
  ~/datasets/corpusgen-runs/2026-12-24-multi-producer \
  --out docs/benchmarks/corpusgen-2026-12-24-multi-producer
sha256sum -c docs/benchmarks/corpusgen-2026-12-24-multi-producer/SHA256SUMS
```

Related: #948 (goal), #947 (metric lineage), instrument
`oxidize-pdf-corpusgen` (sealed run + model v1).
