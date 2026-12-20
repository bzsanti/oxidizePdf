# Review #642 — recipient path over the rsa 0.10 chain

Date: 2026-12-16 · Branch: `feat/recipient-encryption` · Base `develop 20c5789c` (includes #905/#914)
Reviewed code: `oxidize-pdf-core/src/encryption/recipient.rs` (524 lines), plus the touched
points in `parser/encryption_handler.rs`, `parser/reader.rs` and `writer/pdf_writer/mod.rs`.

Replaces the cryptographic part of `2026-09-29-issue-642-review.md`, which reviewed `recipient.rs`
against `rsa 0.9.10`: that code no longer exists (port `ecd584a6`).

## What was verified by running

| Check | Result |
|---|---|
| `cargo test --features "signatures,recipient-encryption" --lib bound_tests` | 3 pass |
| `cargo test --test recipient_encryption_test` | 9 pass, including the independent pyHanko fixtures and the two keys |
| `cargo test --lib encryption::` | 287 pass |
| `cargo tree --edges normal,build -i cc` with the feature | empty: no C compiler in the product graph |
| `cargo audit --no-fetch` over the lock | RUSTSEC-2023-0071 absent. RUSTSEC-2026-0620 (`curve25519-dalek 4.1.3` via `ed25519-dalek`, inside `oxidize-webpki 0.2`) and others remain, recorded in #906 |

## Properties confirmed in the design

- **Recovery with blinding**: `key.decrypt_blinded(&mut SysRng, Oaep::<Sha256>::new(), …)` (`:405`), not `decrypt`.
- **No oracle in the error text**: the OAEP failure (`:410`) and the CBC unpadding failure (`:430`) produce the same message, `"recipient key recovery failed"`. Verified with a new test that mutates the 256-byte `enc_key` and the 32-byte content and compares messages. None mentions "padding".
- **Limits before parsing**: `MAX_DER = 65536` per container and per certificate (`:83`, `:449`), private key ≤ 16 KiB, modulus 2048–4096 bits **measured over the DER before** building the integer (`:381`), `MAX_RECIPIENTS = 32` on write and on read. New tests: `oversized_certificate_and_private_key_are_rejected_before_parsing`, `oversized_container_and_recipient_count_are_bounded_on_read`.
- **Closed profile**: `envelope()` rejects version ≠ V0, `originatorInfo`, `unprotectedAttrs`, `content_type ≠ data`, `CFM ≠ AESV3`, IV ≠ 16 bytes, ciphertext ≠ 32 bytes, an `rid` that is not issuer/serial, and compares the OAEP parameters (hash, MGF1, `p_source`) field by field against SHA-256/MGF1-SHA-256/empty label.
- **Sensitive material handling**: seed, CEK, payload buffer and CSPRNG output in `Zeroizing`. The IV does not: it is not a secret.
- **Certificate/key coherence** is demanded (`key.to_public_key() != public`, `:390`) and the `enc_key` size equals the modulus (`:401`). Detected by the `retain-old-key` mutation of December 16.
- **File key derived from the content**: `SHA-256(seed ‖ all containers)`, so altering the recipient set changes the key and the document does not open.

## Findings

1. **Resolved by this review**: the documentation text still claimed the advisory was unfixed. Corrected in the module rustdoc and in `docs/CLAIMS.md`.
2. **Missing bound coverage** (fixed here): `MAX_DER`, the private-key cap, `MAX_RECIPIENTS` on read, and the uniformity of the failure message had no test at all. Three tests were added in the module, the only place they are constructible: `RecipientState` and `unlock` are `pub(crate)`, so **the public API cannot place a valid CMS container with a corrupted wrapped key**. Consequence: that property is not verifiable by an external consumer; it is covered as a unit test.
3. **Reused error messages**: `der_err` ("invalid DER structure") is applied to failures that are not DER — for example the AES cipher initialization at `:194-195`. No security impact (lengths are already validated), but it confuses debugging. Minor.
4. **Dead branch**: at `:434`, `payload[20..24].try_into().map_err(der_err)` is infallible because `payload.len() == 24` is checked right before. Harmless.
5. **Not verified here**: absence of timing side channels. That rsa 0.10 declares constant-time mitigations and that `decrypt_blinded` is used is the mitigation documented upstream, but **nothing was measured**: without timing instrumentation or secret-variable analysis, this does not constitute the "conclusive independent assessment" #642 asks for.
6. **Profile limits, confirmed as real**: `encryptedContent` carries no MAC; bit 13 of the `P` field explicitly allows the absence of a PDF MAC; there is no chain validation nor revocation (`suitable()` checks validity and KeyUsage when present, and says so); permission enforcement depends on the reader.

## Status of #642 criterion 8

Partially: the focused pass is done and its test gaps are closed. What is missing is the part that
defines "acceptance": an **independent** assessment of the private-key path that this review cannot
substitute, plus deciding whether the crate exposes `RecipientState` so a consumer can audit that
behavior from outside.

Meanwhile: supported use remains unapproved, the PR stays in draft, and the capability is not
declared in the README.
