# Text extraction evidence: oxidize-pdf 5.9.1

This is a sealed numerical record of an OmniDocBench v1.0 extraction run against the published
`oxidize-pdf` 5.9.1 crate (tag `v5.9.1`, commit `5749b181ba6becea849db4c9b0a30abb4df5e6a3`). It is
the re-baseline measurement required by #947 and it is the record that **documents the regression
filed as #957** against the published 5.7.0 baseline (`docs/benchmarks/extraction-5.7.0/`). It is
a pre-fix record: no extraction behavior was changed to produce it.

## Results

| Population and measure | 5.9.1 | 5.7.0 published | Delta |
| --- | ---: | ---: | ---: |
| PDF pages submitted for extraction | 981 | 981 | same population |
| Extraction errors | 0 | 0 | — |
| Official text block `Edit_dist`, global | 0.5079599246659109 | 0.4757332970620679 | +0.0322 |
| Official reading order `Edit_dist`, global | 0.3271792048549392 | 0.29606391762852785 | +0.0311 |
| Native-text diagnostic `Edit_dist` (780 pages, gate v2 population) | 0.41918144282040093 | not published under this protocol | see caveat |

For `Edit_dist`, **lower is better**; 0 is exact. Official scores are the evaluator's per-page
means over the 921 pages that carry a score (60 of 981 emitted none; no score or reason is inferred
for them). For 5.7.0 comparability, see the cited 5.7.0 record.

### Per-language split of the official per-page scores

`language-split.json` records the same table computed from the committed per-page files joined to
the pinned dataset's `page_info.page_attribute.language` (only the 921 officially scored pages):

| Bucket (pages) | Text `Edit_dist` 5.9.1 | Text `Edit_dist` 5.7.0 | Order `Edit_dist` 5.9.1 | Order `Edit_dist` 5.7.0 |
| --- | ---: | ---: | ---: | ---: |
| English (275) | 0.261 | 0.220 | 0.106 | 0.076 |
| Simplified Chinese (568) | 0.575 | 0.543 | 0.361 | 0.324 |
| EN/ZH mixed (78) | 0.890 | 0.889 | 0.865 | 0.865 |

The dataset annotation is not redistributed here; the split is reproducible from the pinned corpus
plus the committed per-page files.

### Regression evidence (per page, this run vs the published 5.7.0 file)

Across the 921 common page keys: 719 pages are identical to 1e-12, 112 pages regressed (85 of them
by at least 0.05) and 90 improved. The regressed pages are not empty and the movement is mixed, so
this is behavioral, not a protocol offset. Suspects and the bracketing protocol are recorded in
issue #957.

## What the numbers do not mean

- The 780-page native-text diagnostic uses the gate v2 `native-text-v1` population. It is **not**
  comparable to the 636-page masked diagnostic in the 5.7.0 record; that older figure used a
  different selection and a similarity metric.
- OCR was disabled. Pages whose text is rendered as images or outlines are in the official
  population and score accordingly; the figures are coverage diagnostics, not a native-text-only
  product KPI.
- Zero extraction errors means the export completed, not that every page's text is correct.

## Protocol and provenance

- Runner: `tools/benchmarks/omnidocbench_gate.py`, schema `oxidize-pdf-omnidocbench-gate/v2`,
  serialization `rust-split-whitespace-v1` (vectors SHA-256
  `36fbdf6a4f1710df9eea85a2866a94564114182d5b38d56909f8c919738c71b0`).
- Crate source: oxidize-pdf at tag `v5.9.1` (`5749b181…`, clean worktree; `Cargo.lock` SHA-256
  `c3c784b0dd6415d000422545ff8c248a22aaf1648a46c9cbb5c6463f3a970010`), compiled with rustc 1.96.0 /
  cargo 1.96.0 on Linux x86_64. Exporter bundle SHA-256
  `ccaf689f4a3d1f44eecb89fc7d8f922edd1d6d8269f2a66c39345a2bc7e2873d`.
- Input: OmniDocBench v1.0, dataset revision `f5f559bddf50e36f7f9899d842d0006f13ce8afc` (clean
  checkout, 1,165 LFS files hash-verified). Annotation file SHA-256
  `2fafe9329dc92fc426b30036aee51c716b3fcdcc1d20cb964dc7670579533817`) — see `export-manifest.json`
  for the authoritative value. Corpus bytes are not stored in this repository.
- Evaluator: upstream `end2end_eval` / `quick_match`, revision
  `337cc26965893db3ef53ddc119a6d6bb5bde096f`, template config SHA-256
  `175d873d119e1ff8611228e40e198a47190303a98fe6bbfe95ee67141dae810c`.
- Extraction: `PlainTextExtractor::preserve_layout`, `LineBreakMode::PreserveAll`,
  `preserve_layout=true`, `space_threshold=0.3`, `tj_space_threshold=0.17`,
  `newline_threshold=10.0`; OCR disabled.

## Reproduce

From a clean checkout of the tag being measured (the gate archives `git HEAD` and builds the
`omnidocbench_export` example from it), with the pinned corpus and evaluator materialized via
`tools/benchmarks/fetch_omnidocbench.sh`:

```sh
RUN=/path/to/run
python3 tools/benchmarks/omnidocbench_gate.py export \
  --dataset ~/datasets/omnidocbench-v1.0-f5f559b/OmniDocBench.json \
  --dataset-root ~/datasets/omnidocbench-v1.0-f5f559b \
  --evaluator-root ~/datasets/OmniDocBench-v1.0-eval \
  --pdf-root ~/datasets/omnidocbench-v1.0-f5f559b/ori_pdfs \
  --source-root . \
  --predictions "$RUN/predictions" \
  --manifest "$RUN/export-manifest.json" \
  --dataset-revision f5f559bddf50e36f7f9899d842d0006f13ce8afc \
  --evaluator-revision 337cc26965893db3ef53ddc119a6d6bb5bde096f
python3 tools/benchmarks/omnidocbench_gate.py evaluate \
  --dataset ~/datasets/omnidocbench-v1.0-f5f559b/OmniDocBench.json \
  --predictions "$RUN/predictions" \
  --manifest "$RUN/export-manifest.json" \
  --evaluator-root ~/datasets/OmniDocBench-v1.0-eval \
  --python ~/datasets/omnidocbench-v1.0-eval-venv/bin/python \
  --output "$RUN/evaluation"
python3 tools/benchmarks/omnidocbench_gate.py summarize \
  --dataset ~/datasets/omnidocbench-v1.0-f5f559b/OmniDocBench.json \
  --evaluation-run "$RUN/evaluation/evaluation-run.json" \
  --scores "$RUN/evaluation/result/predictions_quick_match_text_block_per_page_edit.json" \
  --predictions "$RUN/predictions" \
  --evaluator-root ~/datasets/OmniDocBench-v1.0-eval \
  --manifest "$RUN/export-manifest.json" \
  --output "$RUN/summary.json"
```

**Data trap:** in the v1.0 corpus, `pdfs/` are image-only wrappers and `ori_pdfs/` are the
original page slices with the text layer, under identical basenames. Exporting against `pdfs/`
scores 1.0 everywhere. Use `--pdf-root …/ori_pdfs`.

## Audit the published numbers

From the repository root:

```sh
sha256sum -c docs/benchmarks/extraction-5.9.1/SHA256SUMS
python3 docs/benchmarks/extraction-5.9.1/verify.py
```

`verify.py` uses only the Python standard library. It checks population counts, independently
averages the committed per-page official scores, verifies the evaluator group aggregates, and
recomputes the gate's canonical seals binding summary, manifest and evaluation run.

## Public-record normalization

The gate seals runs on this machine, and its manifests record absolute local
paths. Before publication every `/home/<user>/` prefix in the committed JSON
was replaced with `$HOME/`; no other byte was altered. This binds one
path-dependent hash pair out of the audit chain: `evaluation-run.json`'s
`export_manifest_sha256` refers to the pre-normalization manifest bytes and
cannot be recomputed from the committed copy. Every other seal
(`dataset_sha256`, `predictions_sha256`, `scores_sha256`, the canonical
population and summary hashes, the identity cross-binds) is
path-independent and is recomputed by `verify.py`.

## File map

| File | Origin |
| --- | --- |
| `export-manifest.json` | gate `export` sealed manifest (identity, provenance, per-page prediction hashes); path fields normalized (see above) |
| `summary.json` | gate `summarize` output, copied without byte change |
| `evaluation-run.json` | gate `evaluate` run binding; path fields normalized (see above) |
| `official-metrics.json` | evaluator `predictions_quick_match_metric_result.json`, byte-for-byte |
| `official-text-per-page.json` | evaluator `predictions_quick_match_text_block_per_page_edit.json`, byte-for-byte (renamed) |
| `official-order-per-page.json` | evaluator `predictions_quick_match_reading_order_per_page_edit.json`, byte-for-byte (renamed) |
| `language-split.json` | derived per-language averages of the committed per-page files (method above) |

The 981 prediction Markdown files are not part of the record (same policy as the 5.7.0 record: no
extracted text, no corpus bytes). Their tree hash and every individual file hash are sealed in
`export-manifest.json`.
