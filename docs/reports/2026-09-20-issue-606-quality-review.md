# QR of #606 — 2026-09-20

Post-review status: finding 1 fixed at the user's request.
The original report is preserved below; validation of the fix appears
at the end.

## Executive summary

Review of the local #606 change over `6aa97a8`: signature generator,
API export, the two affected integration suites, changelog and
tracking. Additional context: Helvetica/WinAnsi metrics, PDF escaping,
signature errors, manifests and dependency tree. Rust 2021, MSRV 1.88;
the change adds no dependencies, async runtime or unsafe.

No functional defect was confirmed in fitting, watermark or preservation of
the signed bytes. One unnecessary copy of the metrics table per character was
confirmed. The 20 focal tests pass, including the three external ones
with qpdf/OpenSSL/pdftoppm, as well as format, Clippy `--all-targets -- -D warnings`
and `git diff --check`. The previous run of 6,789 library tests and the
doctest are recorded in TASKS.md; that full suite was not repeated in this QR.

## Findings

1. **The preflight clones the full metrics table for every character**:
   `oxidize-pdf-core/src/signatures/signing.rs:120` calls `measure_char`
   inside the full traversal of the text. That function calls `lookup`
   (`src/text/metrics.rs:203`), which uses `.cloned()` for Helvetica (`:303`).
   `FontMetrics` contains its own `HashMap` and derives `Clone`, so
   every character copies the table and allocates memory. With N characters,
   N full clones are performed even before a text is rejected for lack of height.
   This is avoidable work in each prevalidation and signature preparation; no
   latency has been measured and no percentage slowdown is attributed. Getting
   `get_standard_font_metrics(&Font::Helvetica)` once and measuring each character with
   `metrics.char_width_unicode(c) as f64 / 1000.0` preserves the
   WinAnsi/AFM correspondence without copying the table. Keep the width regressions for
   `W`, `i` and accented text when making that substitution.

## Test quality (Kripteia)

Executed the script `quality-review/scripts/run-kripteia.sh rust
/tmp/oxidize-606-qr` over exact copies of the four affected Rust files,
including the new test not yet tracked. Exit code 0. Actual result:

```text
Overall Score: 92 | Tests: 34 | Files: 4
src/signatures/mod.rs                                11   84
src/signatures/signing.rs                             3   93
tests/issue_540_incremental_signing_test.rs            13   95
tests/issue_606_signature_layout_test.rs                7  100
```

Worst reported results: `test_full_signature_validation_result_invalid_hash`
and `test_full_signature_validation_result_invalid_signature` (70), followed
by `test_full_signature_validation_result_modified_after_signing`,
`test_full_signature_validation_result_invalid_certificate` and
`test_full_signature_validation_result_clone` (80). All are pre-existing.
The warnings about missing production calls were contrasted: the first
four call `is_valid()`, and the last one exercises `Clone`. The low
assert/setup ratio and fixture similarity do not by themselves prove a defect.
The external tests penalized by `#[ignore]` were explicitly run
with `--include-ignored` in this QR.

The new tests check full content, widths, margins, descenders,
rejection just below the limit, explicit breaks, invalid geometry,
layout equality with/without image, centering, opacity and drawing order.
The comparison of the final bytes with those verified by OpenSSL protects
the preservation of the appearance during finalization. The certificate is
a test one: the OpenSSL run verifies CMS, not the trust of its issuer.

Mutations that must break the tests: reserve the 42% of width again
for the logo; replace the real advances with uniform width; omit a
line when the height is exhausted; shift the logo to the right; or modify bytes
of the signed range when finalizing. No mutations were executed during the QR.

Full output: `/tmp/oxidize-606-kripteia.txt`.

## Security analysis (Kripteia Security)

Actual output, code 0:

```text
=== Kripteia Security Analysis ===

No security issues found.
```

The tool reported no taint flows, secrets, unsafe/FFI or dangerous
functions. Manual inspection verified the escaping of PDF literals, the
validation prior to PDF access, finite geometry and opacity, RGB dimensions
with checked multiplication, the pixel limit, restoration of the graphics
state after drawing the watermark and coverage of the resources by ByteRange.
The `expect` when encoding text is protected by the prior validation and
the normalization only introduces WinAnsi characters. The API receives no keys.
The result is a static, focused review, not a proof of the absence of
vulnerabilities across the whole library.

## Metrics

- Change files reviewed: 6, plus implementation dependencies consulted.
- Total findings: 1.
- Code files modified during the QR: 0.
- Only the tracking and this report were updated; release not reactivated.

## Later correction of finding 1

`SignatureAppearance::layout` obtains a single static reference via
`get_standard_font_metrics(&Font::Helvetica)` and reuses
`char_width_unicode(c) / 1000.0`. No `measure_char` call remains
in the calculation. The table is borrowed and the Unicode/WinAnsi query does not
clone maps or allocate memory per glyph.

The 20 tests of #606 and incremental signing pass, including the three
external-interoperability ones. The width checks of `W`,
`i` and accented text, the full fitting and the coverage of the appearance by the signature
are preserved. Format and `git diff --check` pass. The new run of both analyzers
ends with code 0: Kripteia 92/100 (34 tests, 4 files), new regressions
100/100, and Security `No security issues found.`. Full output:
`/tmp/oxidize-606-kripteia-after-fix.txt`.

Clippy `--locked -p oxidize-pdf --all-targets -- -D warnings` also passes.
Pending findings from this QR: 0. Integration and release remain pending.
