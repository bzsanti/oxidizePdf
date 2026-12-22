# Issue #638 — author review

## Executive summary

Issue: [#638](https://github.com/bzsanti/oxidizePdf/issues/638). Base
`b76f7382186a704f74c1beb7c48037523ebee715`, branch
`fix/issue-638-predictor-errors`, isolated checkout `/tmp/oxidize-issue-638`.
Rust 2021, MSRV 1.88, library; default features compression/external-images.
There is no dependency on the pending local changes of #637.

The implementation returns explicit predictor errors on both stream APIs,
preserves valid identity/PNG and validates types, dimensions and
arithmetic before processing the rows. No TIFF nor tacit recovery is added.
Author QR closed: manual review, Kripteia and the final workspace/corpus pass.
No PR has been created; remote CI and integration remain pending.

## Contracts and evidence

| Contract | Input/consumer | Evidence | Status |
| --- | --- | --- | --- |
| A predictor error is not equivalent to decoded bytes | Flate/LZW, ordinary/bounded APIs, three modes | RED of truncated rows, filters 5/255 and unsupported values; GREEN with structured errors | Demonstrated |
| Parameters without reinterpretation by casts/defaults | Predictor, Columns, Colors, BitsPerComponent | Negative values, zero, wrong types, i64::MAX and a value that would truncate to Predictor=1 | Demonstrated |
| Safe arithmetic before rows | PNG pixel/row sizes | checked arithmetic and extreme inputs; no allocation based only on geometry | Demonstrated on the local platform; the usize conversion on 32 bits reviewed, not executed |
| PNG keeps correct samples | None/Sub/Up/Average/Paeth; predictors 10–15 | Expected values written manually; packed 1/2/4 bpc and RGB 16 bpc | Demonstrated |
| Resolved DecodeParms preserve #514 | PdfDocument, direct dictionary and references/arrays | Six existing tests and a new control of valid/invalid rows | Demonstrated |
| Real external consumer | Path dependency, default-features=false, compression | Independent executable checks [42] and StreamDecodeError on both APIs | Demonstrated |
| The bounded limit is not relaxed when removing PNG filter bytes | decode_stream_with_limit | Expanded four-byte input with limit three returns an error | Demonstrated |
| Identity in a valid Form does not lose text | TextExtractor, indirect reference to Predictor=1 | RED of a regression introduced during implementation; GREEN demands HELLO | Demonstrated |

RED over the unaltered base and the exact final suite: **11 failures and seven
valid controls**. GREEN over the final implementation: **18/18**, plus **6/6**
of #514. The same tests distinguish the original defects from the valid
semantics that must be preserved, including null and identity in Forms. The
specific REDs of the two regressions detected during the QR are also kept.

The test does not copy the predictor implementation to produce the expected
result. The zlib encoder prepares validly compressed data; the expected
samples are independent constants. LZW uses a fixture of nine-bit literal
codes and a valid control in addition to the malformed case.
Reintroducing the catch that returns untransformed bytes makes the row, filter and LZW
regressions fail: the observed RED demonstrates it.

## Findings

1. **Predictor error discarded (fixed)**:
   `oxidize-pdf-core/src/parser/filters.rs:1777` — the ordinary path returned
   the previous buffer when PNG failed. Both routes now use
   `apply_declared_predictor` and propagate `StreamDecodeError`. A three-byte row with
   Columns=1 is no longer returned as supposedly decoded content.
2. **Predictors and types accepted without validation (fixed)**:
   `oxidize-pdf-core/src/parser/filters.rs:1793` and `:1828` — a cast could
   turn 4294967297 into 1; wrong types were ignored and unknown
   values returned identity. i64 is kept until validation, a non-integer type is
   rejected, and the supported alternatives 1/10–15 are enumerated.
3. **Pixel geometry unprotected (fixed)**:
   `oxidize-pdf-core/src/parser/filters.rs:1844` — signed values were
   converted directly to usize and `bpc * colors` did not check overflow.
   Positive representable dimensions, depths 1/2/4/8/16 and checked
   operations precede the loop. The output size is bounded by data.len():
   row_bytes < row_size and num_rows = data.len()/row_size.
4. **DecodeParms widening broke a valid consumer (fixed during the QR)**:
   `oxidize-pdf-core/src/text/extraction.rs:2575` consumes the decoder without resolving
   its references through PdfDocument. Rejecting references globally in
   get_filter_params made its `.ok()?` suppress the Form (RED: empty versus
   HELLO). That widening of #638 was withdrawn, without changing the consumer or the
   general resolution. `get_filter_params` keeps its previous contract;
   PdfDocument still resolves the #514 parameters. The public control
   remains to detect that compatibility regression.

5. **Legitimate null values rejected (fixed during the QR)**:
   `oxidize-pdf-core/src/parser/filters.rs:1795` — the first validator treated
   null as an invalid type. A PDF dictionary must interpret it as an absent
   entry: defaults 1/1/1/8 apply for Predictor/Columns/Colors/BPC.
   Specific RED and GREEN through both APIs and three modes. The
   oracles that classified null as invalid were also corrected. Primary source:
   [Adobe PDF Reference 1.6, 3.2.6 and table 3.7](https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/pdfreference1.6.pdf#page=57).

No new uncorrected findings remain within the #638 implementation.
The Flate recovery and the consumers that silence its errors stay
under #637; this review does not present them as corrected. The old heuristic
helpers and their permissive tests remain on that path, outside the predictor
changes following a valid decompression.

## Test quality (Kripteia)

`run-kripteia.sh rust oxidize-pdf-core/src/parser/filters.rs`: 91/100,
77 tests detected. `run-kripteia.sh rust
oxidize-pdf-core/tests/issue_638_predictor_errors_test.rs`: 98/100, 18 tests.
The exclusive cfg configurations explain why the scanner's count is not
the number of unit tests executed.

The warnings about a low assertion-to-setup ratio in PDF fixtures and about
expected constants do not invalidate their oracle: the exact bytes or text
and the error variant are checked. The helpers do not replace productive code.
The existing permissive Flate-recovery tests do not evidence the correction of #638;
the new tests exercise their real public APIs.

## Security analysis (Kripteia Security)

Both analyzed files: **No security issues found.** Manual review of
casts, multiplication/addition, division by zero, indices, allocations and hidden
errors. No unsafe, FFI, network, new permissions or dependencies are introduced.
The existing decompression limits are kept; correcting the
resource-recovery paths covered by #637 is not claimed.

## Metrics

- Modified files reviewed: filters.rs, the #638 test, CHANGELOG,
  predictor-decoding.md and TASKS.md; the PdfDocument/TextExtractor consumers and
  the #514 tests were additionally inspected.
- Documented findings: five, all corrected.
- Product files modified during the authorized correction after the QR: one.
- Final workspace: 9847 pass, zero failures, 73 skipped; exit 0.
  T0–T6 corpus available, merge/order differentials pass. T3: 1613/1761
  (91.6%) exceeds 90%; no changes to baselines or thresholds.
- Pending verification: CI of the future PR against develop.
- Logs: `/tmp/issue-638-{red,red-final,qr-form-red,green-final,clippy-final,consumer-final,kripteia-filters-final,kripteia-tests-final,workspace-final}.log`.

## CI correction of PR #645 — 2026-09-28

1. **Fixed, CI blocker:** in
   `oxidize-pdf-core/tests/issue_638_predictor_errors_test.rs:200`, the two
   comparisons with `[]` did not compile with `internal-testing,unstable-spi,semantic`.
   `serde_json` introduces another implementation of `PartialEq` and Rust cannot
   infer the type of the empty array (E0282/E0283). RED evidence: run
   36471334187, job 109094052597. They are replaced with `.is_empty()`, keeping
   `.unwrap()` so that any decoder error still makes the test fail.
   The productive code does not change and the empty-output oracle is not weakened.

Format and Clippy of the test with the three features and `-D warnings`: pass.
GREEN: 18 #638 regressions and 6 DecodeParms #514 pass with the exact
feature combination that failed. Kripteia: 98/100, 18 tests; Security: no findings.
Manual review of the diff: only the two assertions; the helpers still call
the real parser. The scanner's warnings about wrappers and constants keep
the evaluation already documented. The compilation with semantic was missing in the
original local validation; it is now explicitly verified.
Logs: `/tmp/issue-638-ci-fix-{tests,clippy,kripteia}.log`.
Full CI of the new commit pending publication and execution.
