# #668 review over the integrated contributions

## Executive summary

Branch `fix/issue-668-simple-encodings` of the current repository, base develop
`4a2c38a8c9b4e0629a9027b3ba6e89c1d85b3b3a`. Change independent of #667/#669.
Five centralized PDF tables: Standard, WinAnsi, MacExpert, Symbol and
ZapfDingbats. Omer's MacRoman function is identical byte for byte to HEAD;
the tracking algorithm and the operating-system codecs do not change.
The corpus review detected and corrected an undue widening of the recovery
policy. No confirmed unresolved findings remain in this diff.

## Contracts and evidence

- Frozen independent oracles: six tables of 256 positions (MacRoman
  as regression). The five corrected sum 915 assignments and 365 undefined positions.
  U+FFFD replacement, intact neighbors, PUA/sequences and an explicit
  NBSP/soft-hyphen policy; no normalization of expectations toward the product.
- RED executed: 13 PASS/14 FAIL in 27 contracts; initial GREEN: 27/27 plus 46 regressions
  of #523/#648/#649/#662/#663. Twelve Latin Standard14 in both modes; the 165
  MacExpert entries use a real, redistributable Type1C, not just a name.
- Embedded selection: only appropriate Type1, with no embedded program nor
  explicit encoding; valid subset prefixes. Controls of names, subtypes,
  Differences and ToUnicode. The exclusion of embedded programs was
  checked by inspection; it does not certify their intrinsic encoding. The 188 Zapf name
  reassignments are verified through the public API.
- Metrics: source codes and AFM widths are kept. The next glyph's source
  test detects the width loss from embedded markers.
- Mutations executed on this branch: embedded selection disabled,
  unknown Differences returns the base code and the Symbol AFM marker ignored.
  All three fail by assertion; restoration verified and 28 contracts/regressions
  pass afterwards. Historical mutations are not presented as new executions.
- Library: 6776 PASS, zero failures, three prior skipped. Minimal configuration:
  29/29 after the correction; unstable-spi + semantic: 29 contracts + 14 SPI tests. Focal Clippy,
  full format and diff-check pass.

## Findings

1. **Custom recovery too wide (corrected)**: the unconditional
   replacement of unknown Differences removed Type3 text and text from fonts
   with unknown intrinsic encoding. MuPDF 1.26.10 confirmed the recovered
   text before the change. Two public tests failed by assertion before
   bounding U+FFFD to known encodings outside Type3; the final 29
   and the 46 regressions pass. The known-fallback mutation fails
   by assertion again. The historical recovery is preserved, without declaring it
   normative.

Selection, precedences, glyph loss through unknown
Differences and encoding consumption by the metrics were verified. The
problems corrected in the historical candidate have RED/GREEN or discriminating
mutations here. The complete intrinsic coverage of embedded fonts and the other
families of #666 remain outside this partial closure.

## Test quality (Kripteia)

97/100, 92 tests, six files detected by the analyzer. Four product files and
three test files were provided; the data module does not count as a file
with tests. The helpers assemble PDFs and call the real public APIs. The
constants and the unwraps in tests were inspected: they are external oracles
and explicit failures, not substitutes for production code.

## Security analysis (Kripteia Security)

Real result: `No security issues found.` No new dependencies, unsafe or FFI.
Indexing by u8 into length-256 arrays; Zapf resolution over static data and a
Unicode output bounded by the input. The tables avoid temporary Strings per
byte; Differences keeps its existing resolution.

## Metrics

- Main files inspected: 7.
- Confirmed findings: 1, corrected and verified.
- Product files modified by the later correction: 1.
- Pending: remote CI and integration.
- Evidence and hashes: `2026-10-01-issue-668-develop-evidence/`.

Skill: quality-review.

## Corpus diagnosis and final validation

The first run passed the historical thresholds but lost four comparable PDFs
(1058 → 1054). It was investigated before publishing: pdfium_type3,
poppler_type3 and the two pdf-signature-sample-2sigs use custom names
(`/mya`, `/achar`, `/a65`). The same policy affected the maps of two large
documents. The normative expectations of the five tables remain intact.

After bounding the policy, 72/72 tests pass (34 merges and 38 order,
the latter instrumented with one diagnostic line per document).
The four PDFs and the maps are recovered; 1058 compared, 744 skipped and
594837 reference words in both modes. Flat order: 110427/594837
(0.185642), versus the base's 110433/594837; reading-order: 94887/594837
(0.159518), versus 94893. Identical transpositions: 97716/82176. Merges:
278/211815, 1695 compared and 107 skipped, same as the base. No recalibration.

The residual changes include Greek letters of Symbol, confirmed by MuPDF,
and fragments of corrupt PDFs (`tjet`, `tdatene`); the MuPDF warnings are
kept and that recovery is not presented as an exact oracle. The merge
alphabetical coverage goes from 0.9732 to 0.9731; that difference is not hidden.
`corpus-diagnosis.json` records the 16 initially affected documents and their
final changes. Three diagnostic lines were interleaved with stderr and
excluded from the JSON analysis, without affecting metrics nor the 16 investigated cases.

Final code: hashes in `source.json`; MacRoman identical to develop. Library
6776/0/3, minimal configuration 29/29, SPI 43/43, regressions 75/75 and Clippy
pass after the correction. MuPDF is a pinned external validation dependency,
installed under target; it adds no C/FFI dependencies to the product.
