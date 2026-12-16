# Evidence — #905 signatures-stack migration (2026-12-16)

Recorded against branch `fix/issue-905-signatures-migration` (base `origin/develop fe85c00f`),
`oxidize-webpki` release `0.2.0` (crates.io, published 2026-12-16T08:50:21Z,
lock checksum `3333d2c2949e5ad3555e2251f29d4f49f3ae0087376e94639d8fda217b2f4e4d`).

## Dependency generation before / after

| Crate | develop before | this branch after |
|---|---|---|
| rsa | 0.9.10 (+0.10.0 attempted) | **0.10.0 only** |
| signature | 2.2.0 + 3.0.0 | 2.2.0 (ed25519 alias only) + 3.0.0 |
| digest | 0.10.7 + 0.11.3 | 0.10.7 (dalek-internal) + 0.11.3 |
| sha2 | 0.10.9 + 0.11.1 | 0.10.9 (dalek-internal) + 0.11.x |
| spki | 0.7.3 + 0.8.1 | direct: 0.8.1 (0.7.3 stays under cms/x509 0.2) |
| pkcs1 | 0.7.5 | **0.8.0 only** |
| const-oid | 0.9.6 + 0.10.2 | unchanged split (0.9 under cms, 0.10 under rsa) |
| der | 0.7.10 + 0.8.3 | unchanged split (0.7 under cms, 0.8 under spki/pkcs1) |
| crypto-bigint | 0.7.10 | 0.7.12 |
| oxidize-webpki | 0.1.1 | 0.2.0 (registry) |

Remaining 0.7-generation copies belong to `cms 0.2`/`x509-cert 0.2`, which pull no
`rsa`, `digest` or `signature` without optional features; the single-`rsa`
property required by the acceptance is therefore met even with them pinned.

## Verification commands and outcomes (x86_64-unknown-linux-gnu)

- `CC=false CXX=false cargo check --locked -p oxidize-pdf --features signatures` — pass.
- `cargo test --locked -p oxidize-pdf --features signatures` — full suite, 0 failures.
- `cargo test --lib --locked` — 7058 passed, 3 ignored, 0 failed.
- `cargo clippy --all --locked -- -D warnings` (with and without `--features signatures`) — pass.
- `python3 scripts/check_no_native_dependencies.py --no-default-features --features compression,signatures,semantic,language-detection --target x86_64-unknown-linux-gnu` — `"errors": []`.
- `python3 scripts/check_no_native_dependencies.py --product-features --target x86_64-unknown-linux-gnu --build` — `"errors": []`.
- `cargo audit --no-fetch` — 7 vulnerabilities vs the 8 in the #906 baseline
  (`docs/evidence/issue-906/cargo-audit-2026-12-15.txt`); RUSTSEC-2023-0071 no
  longer reported; the removed entry is `rsa 0.9.10`. Remaining entries are
  owned by #906 (gate + individually justified allowlist), not by this migration.

## Code-surface accounting

- `verification.rs`: one line (deprecated alias `rsa::RsaPublicKey` → `rsa::PublicKey`).
  The `pkcs1v15::VerifyingKey` / `PrehashVerifier` / `Verifier` / `Signature::try_from`
  call shapes are identical between rsa 0.9.10 and 0.10.0.
- 68 lowercase-hex digest fixture assertions across 18 test files + 1 example moved
  to `tests/common/sha_hex.rs` (digest-0.11 output has no `LowerHex`). No pinned
  constant changed.
- Signature-focused suites that previously exercised rsa 0.9 (issue_526 ×18,
  issue_627 ×4, issue_831 ×1, signature_integration ×5) pass without assertion edits.
