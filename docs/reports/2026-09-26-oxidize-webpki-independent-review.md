# Independent review of oxidize-webpki — 2026-09-26

Issue: #627 — https://github.com/bzsanti/oxidizePdf/issues/627
Base: b8e8f173c59e02a12fe1db0da051fe1d20950c20.
Reviewer: independent review_webpki agent, authorized by the user, read-only.

## Executive summary

Technical approval of the local extraction. No new defects nor loss of
algorithms, vectors or validations. Identical cryptographic logic; the consumer
uses the same explicit list for strings and revocation. Package with its own
manifest, license, documentation and fixtures. 24 fixture files verified
against the base, and code, README, license and vector correspondence with the
packaged artifact verified. Normalized manifest without path, PDF,
TLS or WebPKI dependencies.

## Findings

No new verifiable findings. The two defects from the author's report
(displaced cfg and CRLF conversion) are fixed. Publication, integration
and remote native Windows/macOS execution remain pending, not accredited by this
review. Prior limits on Python, configuration without compression and the
removed spin are not regressions of the extraction.

## Test quality (Kripteia)

Executed independently: Overall Score: 98 | Tests: 5 | Files: 1.
rsa_key_size_bounds_preserve_8192_bit_support: 90; the other four: 100.
Unwrap corresponds to fixture construction/reading and fails on errors;
the assertion ratio does not reflect the six RSA cases.

Tests cover 11 primitive combinations and three additional RSA identifiers.
Accepting tampered messages, ignoring signatures, admitting wrong keys or
removing identifiers breaks the assertions; no new mutation campaign.
Repeated: five tests + doctest with the current toolchain and 1.88, five tests +
doctest from the extracted package, 27 consumer tests, format and Clippy of the
provider with warnings denied. Everything passes.

## Security analysis (Kripteia Security)

Independent output: No security issues found.
No own unsafe/FFI, secrets or private-key operations. It preserves
RSA bounds before converting integers, DER, rejections, strict Ed25519 and absence
of successful fallback. This is not a cryptographic audit of the dependencies.

## Metrics

- Files reviewed: 40 entries, including 24 fixture files.
- New findings: 0.
- Files modified by the reviewer: 0.
