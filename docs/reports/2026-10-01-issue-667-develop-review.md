# Issue #667: document strings on integrated develop

## Executive summary

Change on develop `4a2c38a8c9b4e0629a9027b3ba6e89c1d85b3b3a`, in the branch
`fix/issue-667-document-strings` of the current repository. Seven product
files; no changes to dependencies nor to Omer's MacRoman/tracking solutions.
Normative PDFDocEncoding, malformed UTF-16 with visible replacement and
UTF-8 with BOM limited to the effective PDF 2.0 version. The manual review and
the two Kripteia analyses are completed; remote CI and integration pending.

## Contracts and evidence

- PDFDocEncoding: independent table of 256 positions (232 assigned,
  24 undefined), frozen before implementation. Metadata, ActualText,
  bookmarks and stored form values are checked through the public API.
  RED on this base: six tests pass and six fail; GREEN: 12/12.
- PDF 2.0: 18 tests pass; header/catalog version, indirect references,
  limit 64, cycles, absent/interior BOM, non-BMP, combining marks and malformed
  sequences. RED in this execution: absent APIs prevent compiling the suite;
  that result is not presented as 18 functional failures. The prior functional
  RED is preserved in the historical reports of #667.
- Consumers: inline/named/structural ActualText properties on pages
  and Forms, AcroForm names and signature metadata receive the version context.
  The signature test exercises text, not cryptographic validity. Dates and DA keep
  their own contracts; binary strings and font codes are not reinterpreted.
- Regressions: 50 additional tests from #459/#648/#649/#662/#663 pass.
  The old WinAnsi expectation of #459 is explicitly corrected to PDFDocEncoding
  (0x97 = Š); the original fixture bytes remain intact.
- Library: 6776 PASS, zero failures, three pre-existing skipped. Minimal
  compression configuration: 30/30; unstable-spi + semantic: 30 contracts + 14 SPI tests.
  Full Clippy, cargo fmt --all -- --check and diff-check pass.

## Findings

There are no new confirmed findings in the adapted diff. The three
previously fixed findings were verified: indirect Version, form name
identity and signature context. Resolution is bounded and propagates errors;
the GlyphZeroWidthStatus flow nor the author's MacRoman table are altered.
The rest of the #666 matrix is not certified by this review.

## Test quality (Kripteia)

Execution over the seven product files and three test files:
94/100, 340 tests, 10 files. The warnings about constants were reviewed:
the literal expectations come from independent contracts, not from product
tables. RED/GREEN executed on this base; the historical mutations are not
presented as repeated on this branch.

## Security analysis (Kripteia Security)

Real result: `No security issues found.` No unsafe, FFI, dependencies nor
new cryptographic changes. Iterative Version traversal, cycle detection
and maximum 64 references; table indices bounded by byte. No Unicode
recovery result certifies the validity of a PDF or of a signature.

## Metrics

- Main files reviewed: 10.
- New confirmed findings: 0.
- Product files modified by the review phase: 0.
- Final corpus: 72/72 tests. Merges 278/211815, 1695 PDFs compared and 107 skipped; flat order 0.185653 and reading-order 0.159528, 1058 compared and 744 skipped. Metrics identical to the integrated base; thresholds intact.
- Pending: remote CI and integration.
- Evidence: `2026-10-01-issue-667-develop-evidence/`, with source hashes.

Review performed with the `quality-review` skill.
