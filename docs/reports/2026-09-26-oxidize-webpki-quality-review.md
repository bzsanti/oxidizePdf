# oxidize-webpki extraction review — 2026-09-26

Issue: #627 — https://github.com/bzsanti/oxidizePdf/issues/627
Base: b8e8f173c59e02a12fe1db0da051fe1d20950c20; local change not published.

## Executive summary

The adapter was extracted into a crate with version, MIT license, MSRV 1.88,
documentation and its own vectors. It does not depend on PDF, TLS nor WebPKI: it
implements rustls-pki-types' public trait over existing RustCrypto primitives.
The consumer passes the same explicit list to WebPKI for chains and CRLs. The 24
fixture files were preserved byte for byte. The cryptographic logic did not
change and no dependency versions were added to the lock.

The author's manual review and the automated analysis were completed. The
independent review requested by the handover was completed later and approved the
extraction with no new findings; see the independent-review.md report.

## Findings

1. **cfg attribute displaced during the extraction, fixed**:
   `oxidize-pdf-core/src/signatures/mod.rs:31` — when the module was removed, its
   cfg attribute had been kept, and it then hid detection without signatures.
   The attribute was also removed. The final diff eliminates both lines and
   `cargo check --locked --offline -p oxidize-pdf` passes with default features.
2. **Signed-bytes conversion on Windows, fixed**:
   `.gitattributes:24` — cms_content.bin was being converted LF→CRLF. A checkout
   with core.autocrlf=true and the same mutation in the fixture reproduced exactly
   the two CI hash_valid failures (16 pass, 2 fail). The binary attributes now
   preserve the message and the cryptographic encodings. Checkout with CRLF
   verified identical; the 18 #526 tests pass again. No native Windows execution
   after the change is claimed.

## Test quality (Kripteia)

Real output: Overall Score: 98 | Tests: 5 | Files: 1.
Worst result: rsa_key_size_bounds_preserve_8192_bit_support, 90/100; assert/setup
ratio 18%. The cases explicitly check acceptance/rejection for 1024, 2047, 2048,
4096, 8192 and 8193 bits. The unwraps are fixture construction/reading and fail
the test; they do not silence product errors. The rest: 100/100.

The 11 primitive algorithms verify OpenSSL signatures and reject wrong message,
signature or key; the three RSA identifiers without parameters, the weak Ed25519
key and the PSS salt policy are checked. Removing verification or admitting any
message would make the negative assertions fail; a new general mutation campaign
was not performed. The Windows bytes change did have RED/GREEN executed. Full logs
in the validation JSON.

## Security analysis (Kripteia Security)

Real output: No security issues found.

Manual inspection: the new source forbids unsafe; no FFI nor private-key
operations. DER and sizes are validated before converting RSA integers, errors
return InvalidSignature, no successful fallback. The dependencies keep their
bounds and previously recorded notices (including rsa for private operations; it
is not presented as notice-free). Packaging warns about the yanked spin 0.9.8, a
prior finding blocked in TASKS.md, not updated here.

## Validation

- Provider: five tests and the doctest pass, also under Rust 1.88.
- Self-contained package: cargo package verifies compilation; tests from the
  extracted package pass and require no consumer files.
- Consumer: 27 signature/certificate tests; the external consumer accepts the
  trusted chain and rejects the revoked one without dev-dependencies nor C/C++
  compilers.
- Gate: 11 policy tests; provider and product graphs on five targets; Linux
  builds of provider and maximum product with CC/CXX=false.
- Format and Clippy of the crate and the consumer pass.
- Python: direct wheel and from sdist compiled with CC/CXX=false; four
  smoke tests per wheel. The sdist includes both crates. Snapshot only with
  path; it does not accredit published versions nor fix the pre-existing boolean.

## Metrics

- Source files reviewed: 5 (crate lib/tests, core certificate/mod,
  crate manifest), plus manifests, lock, CI, attributes and documents.
- Total findings: 2, both fixed before the report.
- Changes during the Kripteia analysis: 0.
