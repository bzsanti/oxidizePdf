# #666 — MuPDF incorporated into the validation flow

Issue: #666 — test(text): build normative encoding and glyph-spacing contract batteries — https://github.com/bzsanti/oxidizePdf/issues/666

A reproducible validator was implemented in tools/text_contracts/validate_readers.py,
with a case manifest and fixed requirements. No new product dependency nor change
of expectations or Rust fixes. #666 remains open.

## Contract

MuPDF compares exact text; Poppler provides a second reading with bounded
exceptions and qpdf verifies structure. The expectations come from explicit
ToUnicode or from the normative MacExpert/AGL pair, not from the readers.
PyMuPDF 1.26.5 and MuPDF 1.26.10 are pinned; Poppler/qpdf versions are recorded.

Each PDF has a SHA256 and an expectation source. The initial manifest reuses
14 durable PDFs from the research: nine thresholds, four CID maps and one
MacExpert. It does not duplicate their source programs nor depend on /tmp files.
The current contract is one page/one line: MuPDF appends LF and pdftotext LF+FF.
Full outputs are compared, without trim nor Unicode normalization.

Poppler's known limitations require exact matching of version, output, warning
and exit code per case. Recognizing the warning message is not enough. They
never allow omitting or approving a MuPDF discrepancy. A missing reader, an
unreviewed MuPDF version, a changed fixture or an unexpected failure gives
exit 1 and a report. There is no automatic recalibration nor writing of
expectations from results.

## TDD validation

First, the validator's tests failed because its implementation was missing.
Then, eight tests pass:

- Real control: known Poppler loss and exact MuPDF output.
- fi→fl expectation: fails even though Poppler matches its known limitation.
- Altered fixture hash: fails before invoking readers for that case.
- Same warning with unexpected text: not covered by the exception.
- Different Poppler version: does not inherit the historical exception.
- Missing fixture: fails without reader results for that case.
- Required tool missing: error, no silent skip.
- Unreviewed-version MuPDF: error.

Full run with real readers: exit 0, 14 exact MuPDF comparisons, 6 exact
Poppler comparisons, 8 explicit Poppler limits, 14 correct qpdf checks. Zero
unexpected discrepancies. This does not turn the eight limitations into
reader agreements nor validate the whole product matrix.

The CLI was also tested with a mutated expectation: exit 1; the report keeps
the MuPDF mismatch and the Poppler known_limitation. Run without the /tmp MuPDF
installation: exit 1 and a missing-dependency report. It does not require hiding
Python SWIG warnings; MuPDF's internal notices are recorded separately.

## Reproduction

```sh
PYTHONPATH=/tmp/issue666-pymupdf python3 tools/text_contracts/validate_readers.py \
  --output /tmp/issue666-reader-gate-report.json
PYTHONPATH=/tmp/issue666-pymupdf python3 -m unittest discover \
  -s tools/text_contracts/tests -v
```

The clean installation and the commands with an independent environment are
documented in tools/text_contracts/README.md. The tool installs nor downloads
nothing. Results and hashes in
[evidence](2026-10-01-issue-666-reader-validation-evidence/).

## Pending scope

The Rust suite remains at 58 tests with the already documented REDs. These
eight Python tests validate the new flow, they are not added as product PDF
contracts. Rust was not re-run because it did not change, nor has this flow
been integrated into CI while the general matrix is still under construction.
The corpus, the geometric comparison or the final quality review are also not
declared complete. Next step: use this validator when adding CJK CMaps,
CIDFontType0 and vertical writing, explicitly extending the schema when the
page/layout contract changes.
