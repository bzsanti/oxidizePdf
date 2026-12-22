# #666 — symbolic TrueType and UseCMap inheritance

Issue: https://github.com/bzsanti/oxidizePdf/issues/666 (OPEN). Battery increment; the issue is not finished. Product unchanged, identical to develop d33e7f94; checkout a9c47dee. Evidence in `2026-10-03-issue-666-evidence/`.

## Result

18 targets, 167 tests: **143 PASS / 24 FAIL / 0 skipped**, exit 101 expected from characterization. Exact command and results: `expanded-contracts-command.json`, `expanded-contracts-summary.json`, `expanded-contracts.log`. The 18 previous failures are preserved; six new UseCMap ones are reproduced.

- F07: eight new contracts GREEN. Eight original glyf programs, full/subset, with Windows Symbol (3,0,4), Macintosh (1,0,0), Unicode BMP (3,1,4) and UCS4 (3,10,12) cmaps. They verify GID, metrics, private codes, non-BMP mapping, non-symbolic WinAnsi, multi-scalar ToUnicode and advance per source glyph. Twelve PDFs: 24 matching texts MuPDF/Poppler, 12 valid qpdf structures. Unicode is not inferred from symbolic codes without ToUnicode.
- C07: ten new contracts, four PASS and six FAIL. Nine extraction/geometry cases and one integrity case over eleven PDFs with hash-pinned CID-keyed CFF. The cases test Encoding and ToUnicode inheritance, two levels, substitution in the child, Identity-H per operator/dictionary and explicit precedence over notdef. The GREEN contracts walk strict/lenient; the RED ones stop at the first strict assertion, so this execution does not certify the lenient outcome of those cases.
- Two additional PDFs notdef-char/notdef-range are exploratory: they are only included in integrity and external comparison, without a normative Rust extraction assertion until the discrepancy is resolved.

## Product findings

1. P1 — `oxidize-pdf-core/src/text/extraction_cmap.rs:218`: the Encoding stream is parsed without resolving its UseCMap entry. `encoding_cmap.rs:76` keeps the operator name but does not inherit the map. `encoding-parent`, `named-operator` and `named-dictionary` place the second glyph at x=105 instead of x=104, despite W[17]=400 at 10 pt.
2. P1 — `oxidize-pdf-core/src/text/extraction_cmap.rs:343`: `parse_tounicode_stream` ignores the document and parses only the child's bytes. `unicode-parent` and `both-chain` lose all text; `unicode-shadow` loses the inherited character. The plain control and local CID substitution pass.

Fix blocked until a specific OPEN issue is created/linked; owner bzsanti/Codex. #666 authorizes the batteries; product is not modified under an entry without an applicable issue. Do not attribute these defects to #662/#663.

## References and reader limits

Inheritance semantics: ISO 32000-1, 9.7.5, table 120 (UseCMap), and [Adobe Technical Note 5014](https://pdfa.org/norm-refs/5014.CIDFont_Spec.pdf). Text expectations declared explicitly in ToUnicode; positions computed from W and size 10 pt, without consulting product tables.

`usecmap-readers.json` remains **rejected**: 15 matches, seven discrepancies, 11 valid qpdf structures, zero exceptions added. MuPDF confirms the text and geometry of the nine cases asserted by Rust. Poppler disagrees on three ToUnicode inheritances (empty/partial text, unknown collection notice in two), and adds a space in two Identity-H cases. MuPDF omits the glyph and advance in the two notdef probes, with a notice; Poppler matches its exploratory expectation. The validator is not tuned to hide these results.

The first encoding-shadow probe shared one CID between two codes with different Unicode, introducing an additional MuPDF discrepancy. Before freezing contracts that problem was separated: the child swaps both CIDs, keeps an unambiguous ToUnicode and verifies x=107. The initial output is preserved in `usecmap-readers-initial.json`; it does not constitute validation of the final bytes.

## Review and controls

- Independent regeneration in target: 22 symbolic and 13 usecmap files byte-for-byte identical (`symbolic-usecmap-reproducibility.json`). Explicit enumeration of generated files, without incorporating unrelated files into provenance.
- Three input mutations detected by the planned assertions and three GREEN controls: fi→fj, symbolic width 700→900, CID17 width 400→900. Consumer under target, without touching the original fonts/product/fixtures. Script and result: `symbolic-usecmap-mutations.py/.json`. This verifies input discrimination, not coverage of product mutations.
- Focused Clippy and format pass; 13 Python unittests pass; inventory of 46 rows valid.
- Kripteia: symbolic 96/8 tests; UseCMap 91/10. The «no production code» alerts are false positives due to helpers: verify_platform calls TrueTypeFont, check calls PdfReader/TextExtractor. Literals are deliberate oracles. Security without alerts.
- Kripteia Python does not recognize tests in the generators/helper (0 tests/0 files); that does not equal coverage. Manual inspection: no downloads, command execution nor parsing of external inputs in the generators; deterministic outputs chosen by the operator, pinned FontTools version, CFF font with verified hash. The mutation script runs cargo only as a local validation tool.

Pending: selection among competing cmaps and the policy without ToUnicode; resolve notdef, cycles and truncated codes; corrective issues, rest of the matrix, integration/CI. Neither F07/C07 nor #666 are marked complete.
