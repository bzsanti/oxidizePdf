# Quality review — issue #627

## Executive summary

Final review of the change over develop `410358d8`. WebPKI keeps chains,
anchors, validity, restrictions, key usage and revocation; a private adapter
replaces ring with RustCrypto/Dalek primitives. There are no new public APIs nor
home-grown arithmetic cryptography. The effective algorithm set is preserved,
with RSA of 2048–8192 bits and PSS with coupled salt/digest; Ed25519 uses strict
verification. The two WebPKI invocation points use the adapter's explicit list,
even if development dependencies activate webpki/ring separately.

QR of the core completed; #627 stays open for integration/publication and the
final pin of the binding. The Linux wheel and the rebuilt sdist test the candidate
with a path override, not the published packages. The multiplatform CI
is prepared but has not run remotely in this review.

## Findings

1. **Cryptographic vectors susceptible to EOL conversion — corrected**:
   `oxidize-pdf-core/tests/fixtures/signatures/provider_627/.gitattributes:2`.
   Some random signatures lack NUL and Git detected them as text;
   a CRLF conversion could invalidate them on Windows. `.sig`, `.spki`
   and `message.bin` are marked binary. The index matches byte for byte the 24
   fixture files and the checkout with `core.autocrlf=true` keeps all
   the cryptographic vectors.
2. **The Python wrapper confuses successful execution with a valid signature — external,
    pending issue**: `oxidize-python/src/parser.rs:1913`, commit `81a74e6b`.
    `.is_ok()` is assigned to `valid`, ignoring the result booleans.
    `signed_rsa_altered.pdf` returns `valid=True` both in the prior environment
    and with the candidate wheel. Solution: define the public result contract
    and propagate integrity, signature and certificates, with valid,
    altered and untrusted controls. The only open binding issues consulted
    are #198 and #150, unrelated to the defect; it is recorded blocked in TASKS.md,
    owner bzsanti. The wrapper is not modified under this core correction.

3. **The configuration without compression does not compile as a real dependency —
    pre-existing, pending issue**: `oxidize-pdf-core/src/compression.rs:7`.
    `flate2` is declared optional but unconditional imports and a
    cfg-less call to `try_standard_zlib_decode` exist. The isolated consumer with
    only signatures fails with 19 errors; the internal tests can hide
    the problem by enabling flate2 as a dev-dependency. The minimal compilable
    matrix keeps `compression,signatures`. Correcting the feature contract and
    testing it from an external consumer requires a specific issue;
    it is recorded blocked in TASKS.md. #627 does not modify those imports.

## Test quality (Kripteia)

Actual output, signatures module:

```text
Overall Score: 91 | Tests: 127 | Files: 10
crypto_provider_tests.rs: Tests 5, Score 98
```

Actual output, focused scope (provider, certificate and new integration):

```text
Overall Score: 93 | Tests: 22 | Files: 3
certificate.rs: Tests 13, Score 89
crypto_provider_tests.rs: Tests 5, Score 98
issue_627_certificate_provider_test.rs: Tests 4, Score 100
```

Worst results: pre-existing tests of certificate state aggregation
(expired/untrusted), 70. The «no production code» warning is a false positive:
they call the contractual method `is_valid`. Those tests are not used as a proof of
cryptography. The new coverage uses eleven OpenSSL vectors, valid wrong keys,
altered messages/signatures, malformed DER, absent RSA parameters,
limits 2047/2048 and 8192/8193, wrong PSS salt and Ed25519 identity.
The four integration regressions exercise the public API with a valid CRL,
altered CRL, altered certificate, revocation and malformed entries.

Kripteia Python reports `Tests: 0 | Files: 0` for unittest; its score 100 is not
interpreted as coverage. 11 gate tests and 3 of the installed binding were really
executed, the latter also after rebuilding the sdist. A
mutation returning an empty list from the gate causes five failures and four
errors in the ten existing tests when the mutation is run; it does not survive.

Validation: 6,821 library tests pass (3 ignored); 27 of chains/signatures,
3 of external interoperability and Clippy all-targets pass. Format and diff check
pass. The gate passed in 20 feature/target combinations; the maximum
product compilation with CC/CXX=false passes on Linux. An isolated consumer, without
dev-dependencies and with CC/CXX=false, accepts the valid chain and rejects the revoked
one; CI incorporates that test. It is a graph inventory for
the remaining targets, not local execution of Windows/macOS/aarch64 binaries.

## Security analysis (Kripteia Security)

Actual output in Rust and Python, both full and focused scope:

```text
=== Kripteia Security Analysis ===
No security issues found.
```

Manual review: no new unsafe/FFI in the adapter; DER is decoded by
maintained libraries, RSA size bounded before BigUint, signature length
bounded, PSS with exact parameters and strict Ed25519. All verification
errors propagate as InvalidSignature; there is no success fallback.
The gate also rejects unknown crates by sources/native files and
`links`, not only the ring/cc names. The exclusions of C data are by hash;
the Rayon/PyO3 markers are by version and exact values. The platform
interfaces and the Windows import archives were reviewed separately.

The consulted RustSec base keeps RUSTSEC-2023-0071 for `rsa` 0.9.10 (leak
through timings of private operations). This adapter only verifies with public
data; it contains no private-key operation. The dependency is not presented
as free of advisories. Ed25519-Dalek 2.2.0 and Curve25519-Dalek 4.1.3 include the
fixes for RUSTSEC-2022-0093 and RUSTSEC-2024-0344. Primary sources and limits
in `docs/architecture/no-native-dependencies.md`.

The automated result did not detect the external wrapper defect; the manual
reproduction of finding 2 prevails. No formal audit of the primitives
nor compliance of the already-published wheels is claimed.

## Metrics

- Files of the change reviewed: 42, including 24 fixture files.
- Total findings: 3 (one corrected, two pre-existing blocked).
- Files modified during the final review pass: 0.
- No changes to corpora, benchmarks or baselines.
- Evidence and hashes: `2026-09-25-issue-627-validation.json`.
