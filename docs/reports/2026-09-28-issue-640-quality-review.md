# Review of #640 — public-key encryption containment

## Executive summary

Base `089a92776dc52c6091767edd03caf3668f9a4cd6`, branch
`fix/issue-640-public-key-containment`, local #640 changes. Author's own
review, no delegation. Rust 2021, MSRV 1.88; no new dependencies or features.
The simulation is removed and the public fields are kept. Availability
changes intentionally: all handler cryptographic operations reject with
`PdfError::EncryptionError`; permissions are always denied.

The review and the local validation are complete: workspace 9829 pass /
73 skipped (including 217 approved doctests), Clippy all-targets -D warnings,
format and build pass. With signatures, 41 focused tests pass. This report
does not certify integration nor publication. Executed hashes and results are
in the homonymous validation JSON.

## Contracts and evidence

| Contract and source | Producers/consumers, counterexample and evidence | Status |
|---|---|---|
| #640: never create data that appears to protect a seed | `add_recipient`, public fields and dictionary helpers. A fake 100-byte certificate returned `Ok(())`; RED reproduces the failure. GREEN rejects invalid/real certificates, preserves prior state and generates no seed. | Demonstrated; the 16 final regressions pass with and without signatures. |
| #640: never release seeds with foreign keys | `decrypt_seed`: RED returns twenty `0xAA` bytes with key `a`; GREEN rejects keys `a`, `b` and empty, truncated and legacy recipients. | Demonstrated. |
| No alternative cryptographic entry can return success | The eight `SecurityHandler` entries via `Box<dyn SecurityHandler>`, V2/AESV2/AESV3/None methods and `CryptFilterManager` dispatch. RED fails on all eight. The explicit AES cases use CBC ciphertext valid under the old IV, so they do not conflate padding rejection with containment. GREEN passes. | Demonstrated. |
| Metadata do not equal authorization | Manually injected recipient with all permissions: `verify_permission` returns true in RED and false in GREEN. Missing indices are also denied. | Demonstrated. |
| Compatibility and extension limits | Constructors, fields, SubFilter conversions and dictionary helpers keep their signatures. It is documented that they copy metadata without validating or encrypting. This type/trait has no file-key derivation method; the local RC4 key derivation and all deterministic IVs are removed. | Inspected; metadata regressions pass. |
| Independent password/signatures | `StandardSecurityHandler`, `DocumentEncryption`, parser and exports inspected: they do not consume `PublicKeySecurityHandler`. The parser rejects filters other than Standard. The RC4 control via trait passes before and after. Identity is explicitly no-encryption and does not invoke handlers. | Control and password suites pass. With signatures: 18 CMS/certificate regressions and seven appearance tests pass. |

The mutable fields were reviewed, along with a configuration with
`seed_length = usize::MAX`: no cryptographic operation reads the length nor
allocates memory from it. There is no cryptographic fallback, seed
generation, clock, RNG, IV, primitive nor certificate/key access in the
contained methods. The remaining fields and helpers are unauthenticated
metadata; the migration documentation forbids interpreting them as
protection or silencing the error by writing an unencrypted PDF.

The old tests that expected simulated success were replaced with rejection
regressions through the public API. The three conversions/configuration
tests are kept. The standard handler, signature verification, corpus,
baselines and PAdES were not altered. The interoperable implementation
belongs to #642.

## Findings

No confirmed pending findings within the reviewed containment scope.
Preserving the raw serializers is a documented compatibility decision, not a
claim of interoperability of the legacy format. The review does not audit nor
certify other cryptographic primitives.

## Test quality (Kripteia)

Skill script executed on `public_key.rs`: 100/100, three tests, one file. On
`issue_640_public_key_containment_test.rs`: 96/100, 16 tests, one file. The
assertion-to-preparation ratio warnings correspond to the matrices and the
`assert_unsupported` helper, which checks variant and message and fails on
`Ok`. RED demonstrates real discrimination. The constant values are
independent contract oracles; `unwrap()` in preparation fails showing the
error, it does not silently discard it as the tool's heuristic wording
suggests.

Full output: validation JSON and logs `/tmp/issue-640-kripteia-{handler,tests}.log`.

## Security analysis (Kripteia Security)

Both runs completed: `No security issues found.` No secrets, unsafe/FFI nor
dangerous functions flagged in these two files. Manual review: trust
boundaries, mutable configuration, permissions, errors, partial mutations,
entry via traits/filters and the absence of seeds/IVs. A clean static
analysis does not demonstrate general product security.

## Metrics

- Files reviewed: 15 (handler, mod, new test, trait/filters, standard handler,
  object_encryption, parser/encryption_handler, error, core manifest,
  README, CLAIMS, migration, CHANGELOG and claims test).
- Total pending findings: 0 in the reviewed scope.
- Product files modified during the review phase: 0; the implementation
  and the rustdoc clarification precede the closure of this review.
- Pending verifications: none local in this scope. Multi-platform CI and
  remote integration are later steps; they are not certified here.
