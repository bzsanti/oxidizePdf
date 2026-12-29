# Text extraction evidence: oxidize-pdf 5.10.0

This is a sealed numerical record of an OmniDocBench v1.0 extraction run against the published
`oxidize-pdf` 5.10.0 crate (tag `v5.10.0`, commit `10ab34b7d75bced299339613c2c38a4307ac5c93`). It is
the release record required by #947: it re-grabs the extraction evidence against the exact tag so
the non-regression baseline tracks a published version, after the #957 recovery shipped together
with the 5.10.0 API removals (#931).

## Results: the tag reproduces the published baseline exactly

| Population and measure | 5.10.0 | 5.7.0 published | Delta |
| --- | ---: | ---: | ---: |
| PDF pages submitted for extraction | 981 | 981 | same population |
| Extraction errors | 0 | 0 | — |
| Official text block `Edit_dist`, global | 0.4757332970620679 | 0.4757332970620679 | none |
| Official reading order `Edit_dist`, global | 0.29606391762852785 | 0.29606391762852785 | none |
| Native-text diagnostic `Edit_dist` (780 pages, gate v2 population)¹ | 0.3811292325343247 | 0.3811292325343247 | none |

For `Edit_dist`, **lower is better**; 0 is exact. Official scores are the evaluator's per-page
means over the 921 pages that carry a score (60 of 981 emitted none; no score or reason is inferred
for them).

¹ The 5.7.0 tag was never re-run under the gate v2 protocol, so the baseline native-text figure is
the one from `docs/benchmarks/fix-957-confirmation/`, whose per-page outputs are identical to the
5.7.0 baseline; under the same protocol 5.9.1 measured 0.41918144282040093.

The stronger claim is per page, not aggregate: this run's `official-text-per-page.json` and
`official-order-per-page.json` are **byte-for-byte identical to the confirmation run of the #957
fix** (`docs/benchmarks/fix-957-confirmation/`, 921/921 pages in both measures), which in turn is
per-page identical to the published 5.7.0 baseline. The 5.10.0 release content beyond the K3 fix
(Group-1 API removals, docs, tooling) therefore changes no extraction output on this corpus.

Counts match the sealed 5.9.1 and confirmation records exactly (981 submitted, 0 failures, 921
scored, 780 native-text population), so every comparison here is population-identical.

### Per-language split of the official per-page scores

`language-split.json` records the same table computed from the committed per-page files joined to
the pinned dataset's `page_info.page_attribute.language` (only the 921 pages carrying an official
score):

| Bucket (pages) | Text `Edit_dist` 5.10.0 | Text `Edit_dist` 5.7.0 published | Order `Edit_dist` 5.10.0 | Order `Edit_dist` 5.7.0 published |
| --- | ---: | ---: | ---: | ---: |
| English (275) | 0.220 | 0.220 | 0.076 | 0.076 |
| Simplified Chinese (568) | 0.543 | 0.543 | 0.324 | 0.324 |
| EN/ZH mixed (78) | 0.889 | 0.889 | 0.865 | 0.865 |

The dataset annotation is not redistributed here; the split is reproducible from the pinned corpus
plus the committed per-page files.

## Protocol and provenance

- Crate source: oxidize-pdf at tag `v5.10.0` (`10ab34b7…`, clean detached worktree; `Cargo.lock`
  SHA-256 `66c174e1d7de1f99e2e6490864c1aca5364e3c69a59a6aacd7c303a5f5510b8e`), compiled with
  rustc 1.96.0 / cargo 1.96.0 (LLVM 22.1.2) on Linux x86_64. Exporter bundle SHA-256
  `b7a30dc6c4c3f9ceabed038f8e96b9d79ab111b2f77f5121bf99f6abe626120f`.
- Runner: `tools/benchmarks/omnidocbench_gate.py`, schema `oxidize-pdf-omnidocbench-gate/v2`,
  serialization `rust-split-whitespace-v1` (vectors SHA-256
  `36fbdf6a4f1710df9eea85a2866a94564114182d5b38d56909f8c919738c71b0`).
- Input: OmniDocBench v1.0, dataset revision `f5f559bddf50e36f7f9899d842d0006f13ce8afc` (clean
  checkout, 1,165 LFS files hash-verified). Annotation file SHA-256
  `2fafe9329dc92fc426b30036aee51c716b3fcdcc1d20cb964dc7670579533817` — see `export-manifest.json`
  for the authoritative value. Corpus bytes are not stored in this repository.
- Evaluator: upstream `end2end_eval` / `quick_match`, revision
  `337cc26965893db3ef53ddc119a6d6bb5bde096f`, template config SHA-256
  `175d873d119e1ff8611228e40e198a47190303a98fe6bbfe95ee67141dae810c`.
- Extraction: `PlainTextExtractor::preserve_layout`, `LineBreakMode::PreserveAll`,
  `preserve_layout=true`, `space_threshold=0.3`, `tj_space_threshold=0.17`,
  `newline_threshold=10.0`, `leaf_order=stream` (the K3 default from #957, recorded in
  `identity.extraction_config`); OCR disabled.

## What the numbers do not mean

- The 780-page native-text diagnostic uses the gate v2 `native-text-v1` population. It is **not**
  comparable to the 636-page masked diagnostic in the 5.7.0 record; that older figure used a
  different selection and a similarity metric.
- OCR was disabled. Pages whose text is rendered as images or outlines are in the official
  population and score accordingly; the figures are coverage diagnostics, not a native-text-only
  product KPI.
- Zero extraction errors means the export completed, not that every page's text is correct.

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

The gate records `git HEAD` as provenance at run time; reproduce from a detached checkout of the
tag itself, not from a tree-identical branch commit, or `provenance.git_sha` will name a commit
that is not the tag.

## Audit the published numbers

From the repository root:

```sh
sha256sum -c docs/benchmarks/extraction-5.10.0/SHA256SUMS
python3 docs/benchmarks/extraction-5.10.0/verify.py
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

The 981 prediction Markdown files are not part of the record (same policy as the earlier records:
no extracted text, no corpus bytes). Their tree hash and every individual file hash are sealed in
`export-manifest.json`.
