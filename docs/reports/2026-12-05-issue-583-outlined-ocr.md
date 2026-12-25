# Issue #583: outlined Chinese text recovery research

## Acceptance evidence

| Criterion | Status | Evidence and limit |
| --- | --- | --- |
| Reproduce outlined-text classification on the representative page | Demonstrated | The original `yanbaor2_yanbaoPPT_2432.pdf` has one page. `PdfDocument::extract_text()` returns only `"3"`. Its decoded page content has one `BT`, one `Tj`, no `TJ`, and thousands of path operators (`m=1465`, `l=8958`, `c=7159`). These counts establish that ordinary PDF text extraction cannot recover the visible Chinese body. They are not a general outlined-text detector. |
| Define an opt-in API and failure behavior | Defined below | The API is a proposal; no recovery API is implemented by this research change. |
| Add a fixture and regression test if recovery is implemented | Not applicable yet | No recovery implementation is added. The research-only corpus files remain outside the repository. |
| Measure quality and performance separately from native extraction | Demonstrated on one page | OCRia-nano-1 recovered text from the page image, with the single-page measurements below. This is not an OmniDocBench protocol run. |
| Keep native extraction and the pinned OmniDocBench protocol unchanged | Demonstrated | No product code or benchmark configuration changes in this branch. |

## Reproduction and exploratory OCR

The original PDF came from the [Quivr OmniDocBench `ori_pdfs` mirror](https://huggingface.co/datasets/Quivr/OmniDocBench/blob/main/ori_pdfs/yanbaor2_yanbaoPPT_2432.pdf). The matching [page image](https://huggingface.co/datasets/opendatalab/OmniDocBench/blob/main/images/yanbaor2_yanbaoPPT_2432.jpg) is 1654 × 2339 pixels and has SHA-256 `863ef0dd4fa01f6f10356e3f5539765070dba848dc82d7c0734e42dda164178a`. The image in the Quivr mirror has the same hash. The current [annotation JSON](https://huggingface.co/datasets/opendatalab/OmniDocBench/blob/main/OmniDocBench.json) and Quivr mirror give the same 378-character normalized reference for this page.

The isolated experiment used `@llamaindex/liteparse-wasm` 2.22.0 and `OcriaNano.fromUrl({ scripts: ['latin', 'cjk'], layout: false })`. It ran outside the repository, using the official OCRia-nano-1 models. [LiteParse documents](https://github.com/run-llama/liteparse/blob/main/packages/wasm/README.md) this WASM path as local inference without ONNX Runtime. No LiteParse, PDFium, ONNX Runtime, model, or C/C++ source was added to the product or its fixtures.

On a generated PNG containing `HI`, OCRia-nano-1 returned exactly `HI` and a positioned text item with confidence 0.994. A temporary adapter mapped its item coordinates to `OcrProvider` image pixels. `PdfOcrConverter` then processed one image-only PDF page and the output PDF extracted as `HI` (`processed=1`, `ocr=1`). This proves the basic positioned-result boundary, not the Chinese-page quality.

For `yanbaor2_yanbaoPPT_2432.jpg`, the model returned 529 raw characters in 22 positioned items. Against the 378-character reference, Unicode NFKC + lowercase + removed whitespace and punctuation yields 373 prediction characters and Levenshtein distance 144: **character error rate 0.381**. The OCR omits part of the title and misrecognizes several body words. The native PDF path returned only `3`; its official text similarity error of 1.0 was recorded in the issue. The exploratory character error rate and the official metric use different protocols and must not be compared as if identical.

One timed run measured 1,445 ms to fetch/prepare the model and 4,787 ms to parse the image. These are one-process wall-clock observations, not a throughput estimate; the model load includes network work.

## Proposed opt-in boundary

Expose a separate recovery operation taking **explicit page indices**, a caller-supplied page rasterizer, an `OcrProvider`, DPI and resource limits. A `RenderedPage` should carry image bytes, pixel dimensions and the page-to-image transform. The operation returns recognized text, positions and provenance; it does not rewrite native extraction or trigger automatically from a path-count heuristic. A classifier may report candidate pages, but vector artwork and outlined text are not reliably distinguishable by operator counts alone.

The requested operation must fail explicitly if rendering, OCR, limits or coordinate validation fail. It must not report the native page number as recovered body text. Accept a confidence threshold only when the provider supplies calibrated confidence; a provider with unknown confidence must require the caller to opt into that uncertainty. Text-only results may serve RAG extraction, but a searchable-PDF operation requires positioned words and must reject unpositioned output. This matches the current `PdfOcrConverter` guard.

The renderer remains caller-supplied so the core crate keeps its no-native-dependency contract. OCRia-nano-1 is one possible external implementation of the OCR side; it is not the OpenAI/Anthropic VLM endpoint handled by #294. A production adapter would need to define its own engine identity without misreporting `OcrEngine::Mock`, which the temporary proof used only to satisfy the existing trait.

## Remaining work before a recovery feature

1. Implement and review the renderer boundary and coordinate transform on real pages, with size and timeout limits.
2. Provide an opt-in adapter or integration example for a positioned OCR engine, then add a small distributable fixture and a regression that fails when the recovered text layer is absent.
3. Measure multiple outlined and non-outlined pages under a separate protocol, including false positives, OCR quality and warm-model latency. Keep the pinned native OmniDocBench run unchanged.
