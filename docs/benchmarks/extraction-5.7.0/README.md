# Text extraction evidence: oxidize-pdf 5.7.0

This is a numerical record of an existing run, not a ranking of PDF libraries. It uses the published `oxidize-pdf` 5.7.0 crate and OmniDocBench v1.0 at dataset revision `f5f559bddf50e36f7f9899d842d0006f13ce8afc`. The official evaluator revision is `337cc26965893db3ef53ddc119a6d6bb5bde096f`.

## Results

| Population and measure | Result | Denominator |
| --- | ---: | ---: |
| PDF pages submitted for extraction | 981 | 981 |
| Extraction errors | 0 | 981 |
| Official text block `Edit_dist` | 0.4757332970620679 | 921 pages with a score |
| Official reading order `Edit_dist` | 0.29606391762852785 | 921 pages with a score |
| Native-text diagnostic: mean normalized edit similarity | 0.49331489110832755 | 636 selected pages |

For the official `Edit_dist` metrics, **lower is better**: the evaluator calculates Levenshtein edits divided by the greater of reference and prediction length, then averages page scores. A value of 0 is exact under this metric. The official evaluation processed 981 pages; its per-page score files contain 921 entries. We do not infer a score or a reason for omission for the other 60 pages. The 636-page diagnostic is a separate masked population with a different metric; it must not be averaged with or compared directly to the official values.

The official 981-page population includes pages where native PDF text extraction may be inapplicable, such as text rendered as images or outlines. OCR was disabled. The run did not classify every page as native text, outlined text or OCR-required; the official figures are coverage diagnostics, not a native-text-only product KPI. Zero extraction errors means the export completed, not that every page's text was correct.

## Separate reading-speed measurement

The `pdf-reading-v1` run measured the same published 5.7.0 crate on synthetic text-only PDFs. It is **not** a timing run on OmniDocBench and is not a cross-library comparison.

| Workload | Documents per sample | Samples | Median documents/s | Median ms/document |
| --- | ---: | ---: | ---: | ---: |
| One-page invoice-like PDF | 1,000 | 20 | 5,403.2 | 0.1851 |
| Ten-page report | 100 | 20 | 912.1 | 1.0964 |

The run used an Intel Core i7-3770 at 3.40 GHz, Linux x86_64, Rust 1.96.0, release profile, on a shared host. Each sample reads input bytes before timing, validates exact text and page count in three warmups, then times fresh parsing and text extraction. It excludes disk IO and OCR. The input PDFs are fixed by SHA-256 in `reading-performance-manifest.json`; raw timings are in `reading-performance-samples.jsonl`. Process load and all sample values are retained. The reported medians describe these two workloads only.

## Protocol and provenance

- Crate: `oxidize-pdf` 5.7.0 from crates.io; Cargo lockfile SHA-256 `0d6479fd6388c20d337bdc21a564f3a0c3a247d5ab689403d4a2d1d9f4da637d`.
- Input: [OmniDocBench v1.0](https://github.com/opendatalab/OmniDocBench), pinned dataset revision above. The dataset files and their annotations are not redistributed here.
- Evaluator: upstream `end2end_eval` / `quick_match`, `Edit_dist` for text blocks and reading order, at the pinned revision above.
- Extraction: `PlainTextExtractor::preserve_layout`, `LineBreakMode::PreserveAll`, `preserve_layout=true`, `space_threshold=0.3`, `tj_space_threshold=0.17`, `newline_threshold=10.0`; OCR disabled. The published crate was compiled with Rust 1.96.0 on Linux x86_64.
- Runner binary SHA-256: `4496b642589937a1d68e0d6e1ec2d9a4df4745b2d0d026943cad720ae4564dd3`. The run's full local manifest also records dataset and prediction file hashes. The extraction runner source is not included in this repository, so these files support numerical audit, not a turnkey rerun of the extraction stage.

The JSON files in this directory are copied without changing their bytes from the 5.7.0 runs. `summary.json` contains the global official scores and category breakdowns. `official-metrics.json` is the evaluator's raw aggregate output. `official-text-per-page.json` and `official-order-per-page.json` contain all 921 emitted page scores for each metric. `export-report.json` records extraction completion. `native-subset-pages.jsonl` and `native-subset-summary.json` contain the separate 636-page diagnostic. The three `reading-performance-*` files contain the independent timing protocol, samples and summary. No input PDFs or extracted text are included.

## Audit the published numbers

From the repository root:

```sh
sha256sum -c docs/benchmarks/extraction-5.7.0/SHA256SUMS
python3 docs/benchmarks/extraction-5.7.0/verify.py
```

The script uses only the Python standard library. It checks population counts, independently averages the published per-page official scores, and recomputes the reading-speed medians from raw samples. Reproducing extraction from PDFs also requires the pinned upstream corpus, evaluator and extraction adapter; the numerical audit above does not claim to rerun that stage. The synthetic timing results support no claim about speed on the OmniDocBench corpus or relative speed against another library.
