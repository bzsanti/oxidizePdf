# #666 — Type1 intrinsic encoding and matrix traceability

## Executive summary

Batteries increment over product identical to develop
`d33e7f94b6053e26f29b0523a52b87b08013babb`; checkout
`a9c47deec7f805e73533032b9d26c7f7f4c95708`, with the previous WIP preserved.
No changes to product code or Cargo dependencies. #662/#663 stay
open so oshtivi executes their closures, per user instruction.

Ten Rust contracts and 16 PDFs are added with original Type1/PFB and
Type1C programs, complete and subsets. The programs have .notdef, space, A/B and,
only in the full version, C. A and B have different outlines and widths
400/700. The intrinsic encoding assigns 65→B and 66→A; the ASCII codes cannot
accidentally hit. The subset version keeps the outlines
and removes glyph C. The expectations do not come from the decoder.

Result of the increment: **8 PASS / 2 FAIL**, both failures from ignoring the
intrinsic encoding. Complete executed matrix available: **16 targets,
149 tests, 131 PASS / 18 FAIL / 0 skipped**. It is not the full-scope matrix
nor an approval to integrate. #666 remains open. F07 symbolic, C07/usecmap,
the remaining policies and combinations stay enumerated in coverage.json.

## Contracts and evidence

| Contract / source | Input and consumer | Current evidence |
|---|---|---|
| Real Type1/PFB and Type1C | FontTools 4.60.1 generates the programs; independent reading verifies Encoding, charstrings, outlines and widths; the PDF embeds the PFB payload without record headers | 24 regenerated files identical; hashes/PFB validated by Rust |
| Intrinsic Encoding, ISO 32000-1 §9.6.6.1 | PdfReader → TextExtractor, strict/lenient; four fonts | Expected BA, observed AB in the eight combinations; RED demonstrated |
| Differences without BaseEncoding | A single code replaced; the other must inherit from the program | Expected AA, observed AB; RED demonstrated |
| Explicit Encoding / ToUnicode | WinAnsi produces AB; ToUnicode produces XY over Differences | Both contracts GREEN in the two modes and four fonts |
| Advances independent of Unicode | Widths per code, Tfs=10; second position x=107 or 104, y=700 | Four geometric contracts GREEN; MuPDF confirms 32 origins in the 16 PDFs |
| External fixtures | MuPDF 1.26.10/PyMuPDF 1.26.5, Poppler 24.02.0, qpdf | 32 exact text matches, 16 geometries and 16 structural checks; no warnings or exceptions |
| Complete/subset outline | MuPDF raster of each mode; intrinsic control against WinAnsi | Equal when reducing glyphs; distinct when changing selection; ToUnicode keeps the Differences raster |
| Assertion discrimination | Disposable consumer under target, copy of the assertions; canonical product and fixtures immutable | Three controls pass; changing the displayed code, the Unicode target or Widths produces the predicted content/position failure |
| T0 traceability | 46 plan IDs contrasted with the manifest; oracle, strategy, closure criterion, tests and pending | Eight adversarial checks pass; 13 Python totals including the five previous CJK ones |

The mutations are **of input**, not product mutations nor a complete test
of the general T4. Each one runs the original assertions against an altered PDF
of equal length to preserve the xref. The logs verify BB against AB, ZY
against XY and x=109 against x=104; compilation errors are not counted.

The geometry uses `preserve_layout=true`. The first harness trial omitted that
option and did not expose fragments; the setup was corrected before the final result,
without modifying product or expectations. The initial programs without /space
produced FreeType warnings in MuPDF; they were replaced with programs having a
real /space before freezing hashes. The validator was not relaxed to accept warnings.

Full commands and results: `2026-10-03-issue-666-evidence/`.
`all-contracts-command.json` keeps the 16 exact targets;
`all-contracts-summary.json` records exit 101 and population. `baseline.log`
reproduces the 16 previous RED over integrated code: ten vertical, five
CJK collections and TJ/Tz. CJK discrepancies are not confused with a new
normative classification; the independent 2026-10-01 diagnosis still applies.

## Findings

1. **The program encoding never reaches extraction**:
   `oxidize-pdf-core/src/text/extraction_cmap.rs:1034` — the fallback without Encoding
   uses the byte value. The correct PFB/CFF fixtures produce AB where the
   two readers and the program encoding determine BA. Differences without
   BaseEncoding also loses the inheritance and produces AB instead of AA. Solution:
   extract the intrinsic encoding from the program with explicit bounds and
   use it as the base, preserving Differences and ToUnicode. The correction is blocked
   until a specific OPEN issue is linked; owner bzsanti/Codex. Product is not
   modified under #666 nor is this scope attributed to #662/#663.
2. **The generator included foreign files in provenance**:
   `tools/generate_text_type1_contracts.py:183` — the first version walked
   all of OUTPUT and could incorporate PDFs from another run. Fixed in this
   increment by enumerating only the generated names. Probe with
   unrelated.pdf: file preserved and excluded; the 24 canonical files
   remain identical. Review of the change and scanner were repeated.

## Test quality (Kripteia)

Rust: **88/100, 10 tests, 1 file**. The “no production code” warnings do not
follow the helpers: both call the public reader and extractor. The three
geometric tests flagged as similar neighbors select different
PDF dictionaries; the text/width mutations certify that real data
runs. Constant oracles were not replaced with product logic.
The PFB test is fixture integrity, not parser coverage of hostile
inputs; its scope is separate from the eight functional contracts.

Python: the scanner reports **100/100, 0 tests, 0 files** for generator,
validator and unittest. That output does not certify Python coverage. They were
inspected manually, and the eight new tests, the regeneration and the
external controls were executed. Logs: `type1-kripteia-{rust,python}.log`,
`coverage-kripteia.log`, `coverage-tests-kripteia.log`.

## Security analysis (Kripteia Security)

The four executed analyses report “No security issues found”. There is no
new unsafe/FFI, credentials or remote requests in the tests. FontTools
and PyMuPDF are validation tools installed under target, not product
dependencies. The original PostScript programs are inspected with the
bounded FontTools reader; no system PostScript interpreter is invoked.
The traceability CLI rejects plan paths outside the repository and target
names that escape the directory. It does not certify the normative content
of the oracles nor the security of the validation dependencies.

## Metrics

- New code reviewed: four files (Rust suite, generator, validator and
  unittest); plus the manifest, Git attributes and the 24 generated artifacts.
- Total findings: 2; one pending product finding, one generator finding fixed.
- Product files modified: 0.
- Focal Clippy with denied warnings, rustfmt and diff-check: pass.
- Pending verifications: intrinsic correction under its own issue, the rest
  of matrix/mutations/corpus/configurations, final review and CI/integration.
- No commits, PR, merge or remote closure in this increment.
