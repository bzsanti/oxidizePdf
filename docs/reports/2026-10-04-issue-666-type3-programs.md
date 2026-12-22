# #666 F08 — Type3 programs and #675 fix

## Result

Eight new contracts, 259 in 28 batteries. Final execution: 7087 PASS/0 FAIL/3 pre-existing skipped across 32 targets; library 6800, contracts 259 and consumers 28. A Type3 overflow was detected and fixed immediately under #675, confirmed OPEN. F08 becomes executable; review/CI/integration remain pending.

## Contracts

The Type3Font API keeps two distinct magnitudes: the width declared in Widths and the d0/d1 displacement. The discrepancy remains observable (prior #509 contract), while ResolvedFontResource and TextExtractor use Widths to advance. A procedure width of 900 does not replace the declared 500. ToUnicode fi keeps a single glyph advance. d0/d1, bbox and real operations are tested, zero/negative/fractional widths and both parser modes.

Eight syntactically damaged programs are rejected by the graphics consumer with glyph name/code: missing metrics, wrong arity, preceding operators, duplicated metrics and leftover operands. Extraction can keep text and positions from valid metadata even when the graphics program cannot be resolved. This does not claim that the damaged document is renderable nor conformant. Short/non-numeric Widths are also rejected by the resolver.

## Finding and fix

1. `src/fonts/type3.rs::apply_encoding_differences` validated the explicit integer but not the incremented counter before the cast to u8. After 255, another name could become code 0. #675 covers precisely these aliases. The added guard rejects values outside 0..255 before the cast. RED 6 PASS/1 FAIL; GREEN 7/7; final control 8/8 including valid 255 and explicit restarts, in both modes. The public API is not modified nor is a legal counter restart rejected.

## External contrast

Seven regenerable PDFs, structurally valid for qpdf. MuPDF 1.26.10 matches exactly in six; for Widths 125.5 it places B at 101.25 versus 101.255. The discrepancy is explained by the call with float width in [pdf-type3.c](https://github.com/ArtifexSoftware/mupdf/blob/1.26.10/source/pdf/pdf-type3.c#L161) to [pdf_add_hmtx with an int parameter](https://github.com/ArtifexSoftware/mupdf/blob/1.26.10/include/mupdf/pdf/font.h#L106). Expectation, tolerance and disagreement are preserved; a 7/7 match is not declared. qpdf verifies structure, not CharProcs semantics. The first failed external execution and the later classification remain in the logs.

## Validation and limits

Full command, exit 0, logs, scripts, results and hashes in `2026-10-04-issue-666-type3-program-evidence/`. Clippy, format, traceability and diff-check pass. Kripteia tests 99/8, product 98/4; both Security without alerts. Static-analysis results do not equal graphic conformance.

Searching for consumers of Type3Font::resolve only finds ResolvedFontResource. Therefore the library, all contractual batteries and consumers #509/#513/#573 are executed; the TextExtractor corpus is not repeated. Its earlier figures keep date and scope, and baselines are not changed. Fingerprint comparison of the previous state: only type3.rs and coverage.json change; the new target is added. A five-line product patch is kept in runtime.patch.

Next block: F07, symbolic TrueType policy without ToUnicode. #666 and #675 remain open; there is no new administrative blockage nor confirmed defect pending from this increment.
