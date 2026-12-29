# Text extraction evidence: oxidize-pdf 5.10.0 on OmniDocBench v1.6

Sealed record of the OmniDocBench **v1.6** end2end text extraction run against the published
`oxidize-pdf` 5.10.0 crate. This is the foundational v1.6 baseline required by #947: v1.6 is the
public headline metric from the next release onward, and the non-regression gate migrates to it on
the release after the switch (AC4).

## Population: the PDF-available subset (981 pages), not the full 1,651

OmniDocBench v1.6 publishes **images only** — its distribution contains no source PDFs, and 670 of
its 1,651 pages (book/PPT screenshots and the three hard subsets) have no published PDF anywhere a
native extractor could read them. Measuring those pages would require caller-supplied OCR over the
rendered images, which is the `OcrProvider` seam (#903), not this crate. The maintainer decision
of 2026-12-23 is therefore:

> The v1.6 headline population is the **deterministic PDF-available subset**: pages whose
> `<image-stem>.pdf` slice resolves against the same `ori_pdfs` corpus the v1.0 record uses —
> **981 pages, exactly the v1.0 population under v1.6 re-annotation.** Every kept page resolves
> through its single-page slice (`<image-stem>.pdf`); the image-only remainder is tracked by
> `oxidize-pdf-corpusgen`, not by this record.

The subset is derived by `tools/benchmarks/omnidocbench_gate.py v16-subset` and re-derived and
byte-verified inside `export --benchmark v1.6`; the manifest seals `source_annotation_sha256`
(full v1.6 annotation `a45cd84b…`), `source_pages: 1651`, `derived_pages: 981`. Corpus bytes are
not stored in this repository.

## Results (headline v1.6, PDF-available subset)

| Population and measure | 5.10.0 v1.6 | 5.10.0 v1.0 | Note |
| --- | ---: | ---: | --- |
| Pages submitted for extraction | 981 | 981 | subset rule above |
| Extraction errors | 0 | 0 | — |
| Text block `Edit_dist`, global (921 scored pages) | 0.4919018598454114 | 0.4757332970620679 | denominators identical |
| Reading order `Edit_dist`, global (973 scored pages) | 0.38107815361642217 | 0.29606391762852785 | **v1.6 scores order on 973 pages, not 921** |
| Native-text diagnostic `Edit_dist` (780 pages, gate v2 population) | 0.40018597588908456 | 0.3811292325343247 | same rule, re-annotated GT |

For `Edit_dist`, **lower is better**; 0 is exact. The v1.6 and v1.0 columns are **not** a
regression signal against each other: 446 of the 981 shared pages carry re-annotated ground-truth
text in v1.6 (verified page-by-page against the v1.0 annotation), the v1.6 evaluator's matching
code changed (timeout-bounded quick_match, merge-fallback search), and the official reading-order
denominator widened to 973 pages. They are two pinned measurements of the same crate.

### Per-language split of the official per-page scores

`language-split.json` records the per-metric buckets computed from the committed per-page files
joined to the subset annotation's `page_info.page_attribute.language`:

| Bucket | Text `Edit_dist` (921) | Order `Edit_dist` (973) |
| --- | ---: | ---: |
| English (275 / 288) | 0.253 | 0.184 |
| Simplified Chinese (568 / 606) | 0.553 | 0.412 |
| EN/ZH mixed (78 / 79) | 0.886 | 0.864 |

Buckets sum to each metric's own denominator. Traditional-Chinese and `other` language pages exist
in the full v1.6 but not in the PDF-available subset.

## What the numbers do not mean

- **This is not the leaderboard v1.6 figure.** Public leaderboard rows run the full 1,651 pages
  including image-only ones, through OCR pipelines. The population here is 981 PDF-available pages,
  OCR disabled; comparisons with leaderboard `Overall` must not imply otherwise (AC5).
- The 670 excluded pages are not "passed" or "failed" here; they are out of the measured population
  for a native extractor.
- The 780-page native-text diagnostic uses the gate v2 `native-text-v1` exclusion rule (drops
  `note` sources and `fuzzy_scan` special issues, 141 pages) over the subset. It is a coverage
  diagnostic, not a product KPI.
- One page (`newspaper_0b1bb8d0…_1.jpg`) exceeded the v1.6 quick-match page timeout (420 s) and
  fell back to the evaluator's chunked matcher, exactly once in 981. The fallback is part of the
  official v1.6 configuration and is recorded in the evaluator output; it is a determinism caveat
  to weigh when the gate migrates to v1.6 (AC4).

## Protocol and provenance

- Crate source: oxidize-pdf at commit `e3e1755bb4159665f0fd38c4320c8d0254e4f463` (branch
  `bench/issue-947-v16-gate`, the v1.6 gate tooling commit). Its crate paths are **byte-identical
  to tag `v5.10.0`**: `git diff --stat v5.10.0..e3e1755b -- . ':(exclude)tools/benchmarks'` is
  empty, so the measured binary is exactly the published 5.10.0. The tag itself could not be
  checked out because the sealed gate there cannot speak v1.6; this is the documented exception to
  the tag-only rule, bounded to tooling. `Cargo.lock` SHA-256
  `66c174e1d7de1f99e2e6490864c1aca5364e3c69a59a6aacd7c303a5f5510b8e` (the tag's), rustc 1.96.0 /
  cargo 1.96.0 (LLVM 22.1.2), Linux x86_64. Exporter bundle SHA-256
  `b7a30dc6c4c3f9ceabed038f8e96b9d79ab111b2f77f5121bf99f6abe626120f` (the tag's exporter example).
- Runner: `tools/benchmarks/omnidocbench_gate.py`, schema `oxidize-pdf-omnidocbench-gate/v2`,
  serialization `rust-split-whitespace-v1` (vectors SHA-256
  `36fbdf6a4f1710df9eea85a2866a94564114182d5b38d56909f8c919738c71b0`), protocol
  `OmniDocBench-v1.6/end2end_eval/quick_match/text`, config template
  `tools/benchmarks/fixtures/omnidocbench-v1.6-official.yaml` (committed; `verify.py` re-hashes it
  against the manifest).
- Input: OmniDocBench **v1.6** dataset revision `aa1ee96d106dbe53d0ae59474d75c6e6d9b53fec` (clean
  materialized checkout, 1,658 LFS files hash-verified), full annotation SHA-256
  `a45cd84b04ad8b793e775089640e6b681209abea33ead54c1828ddca35fae496`; measured subset
  (`v16-subset` rule) SHA-256 `a99a99f93f0d939487a03fec16714820ea03e22781697a0a20ac66b536ecc864`.
  Source PDFs: the v1.0 `ori_pdfs` single-page slices at revision
  `f5f559bddf50e36f7f9899d842d0006f13ce8afc` (the only published source PDFs for these documents).
- Evaluator: upstream `end2end_eval` / `quick_match`, revision
  `66489b1cba746369d3312e8238248143e086d130` (the v1.6 main branch; there is no upstream v1_6
  tag), Python 3.10.20 venv from that checkout's pinned dependencies.
- Extraction: `PlainTextExtractor::preserve_layout`, `LineBreakMode::PreserveAll`,
  `preserve_layout=true`, `space_threshold=0.3`, `tj_space_threshold=0.17`,
  `newline_threshold=10.0`, `leaf_order=stream`; OCR disabled.

## Reproduce

With the v1.0 and v1.6 corpora plus the v1.6 evaluator materialized via
`tools/benchmarks/fetch_omnidocbench.sh` (v1.6 dataset `--dataset v1.6`, evaluator
`--evaluator v1.6`), from a clean checkout of `e3e1755b` (or any tree whose crate paths match tag
`v5.10.0`):

```sh
RUN=/path/to/run
python3 tools/benchmarks/omnidocbench_gate.py v16-subset \
  --dataset ~/datasets/omnidocbench-v1.6-aa1ee96/OmniDocBench.json \
  --pdf-root ~/datasets/omnidocbench-v1.0-f5f559b/ori_pdfs \
  --output "$RUN/v16-subset.json"          # must print 981 kept of 1651
python3 tools/benchmarks/omnidocbench_gate.py export --benchmark v1.6 \
  --dataset "$RUN/v16-subset.json" \
  --dataset-root ~/datasets/omnidocbench-v1.6-aa1ee96 \
  --evaluator-root ~/datasets/OmniDocBench-v1.6-eval \
  --pdf-root ~/datasets/omnidocbench-v1.0-f5f559b/ori_pdfs \
  --source-root . \
  --predictions "$RUN/predictions" --manifest "$RUN/export-manifest.json" \
  --dataset-revision aa1ee96d106dbe53d0ae59474d75c6e6d9b53fec \
  --evaluator-revision 66489b1cba746369d3312e8238248143e086d130
python3 tools/benchmarks/omnidocbench_gate.py evaluate --dataset "$RUN/v16-subset.json" \
  --evaluator-root ~/datasets/OmniDocBench-v1.6-eval --manifest "$RUN/export-manifest.json" \
  --output "$RUN/evaluation" --predictions "$RUN/predictions" \
  --python ~/datasets/omnidocbench-v1.6-eval-venv/bin/python
python3 tools/benchmarks/omnidocbench_gate.py summarize --dataset "$RUN/v16-subset.json" \
  --evaluator-root ~/datasets/OmniDocBench-v1.6-eval \
  --evaluation-run "$RUN/evaluation/evaluation-run.json" --manifest "$RUN/export-manifest.json" \
  --output "$RUN/summary.json" --predictions "$RUN/predictions" \
  --scores "$RUN/evaluation/result/predictions_quick_match_text_block_per_page_edit.json"
```

The export re-derives the subset from the pinned annotation and `--pdf-root` and fails if
`--dataset` differs by any byte, so the population cannot silently drift.

**Data traps:** (1) the v1.0 corpus `pdfs/` wrappers score 1.0 — only `ori_pdfs/` carry the text
layer; (2) `--dataset-root` must remain the clean v1.6 checkout while `--dataset` is the derived
subset outside it; (3) the v1.6 evaluator lives on `main` at `66489b1c` — the `v1_0` branch is the
wrong tool.

## Audit the published numbers

From the repository root:

```sh
sha256sum -c docs/benchmarks/extraction-5.10.0-v1.6/SHA256SUMS
python3 docs/benchmarks/extraction-5.10.0-v1.6/verify.py
```

`verify.py` (stdlib only) checks the population and subset provenance, independently averages both
per-page files against the evaluator aggregates and the summary, re-hashes the committed v1.6
config fixture against the manifest identity, and recomputes the canonical seals.

## Public-record normalization

Same policy as the v1.0 records: every `/home/<user>/` prefix in the committed JSON was replaced
with `$HOME/`; no other byte altered. This binds one path-dependent hash pair out of the audit
chain (`evaluation-run.json`'s `export_manifest_sha256` refers to pre-normalization bytes). Every
other seal is path-independent and recomputed by `verify.py`.

## File map

| File | Origin |
| --- | --- |
| `export-manifest.json` | gate `export --benchmark v1.6` sealed manifest; path fields normalized |
| `summary.json` | gate `summarize` output, byte-for-byte |
| `evaluation-run.json` | gate `evaluate` run binding; path fields normalized |
| `official-metrics.json` | evaluator `predictions_quick_match_metric_result.json`, byte-for-byte |
| `official-text-per-page.json` | evaluator `predictions_quick_match_text_block_per_page_edit.json` (921), byte-for-byte |
| `official-order-per-page.json` | evaluator `predictions_quick_match_reading_order_per_page_edit.json` (973), byte-for-byte |
| `language-split.json` | derived per-language averages of the committed per-page files (method above) |

The 981 prediction Markdown files are not part of the record (no extracted text, no corpus bytes,
no annotation redistribution — including the derived subset, which is reproducible from the two
pinned corpus revisions by the sealed rule; its hash is in the manifest).
