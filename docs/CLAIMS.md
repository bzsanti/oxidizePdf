# Public-claim inventory

Release-review record for [#603](https://github.com/bzsanti/oxidizePdf/issues/603).
Checked on **2026-09-28** against published **5.1.5**, source revision
[`fb4042fd5239b0951979770bab4945c2614a0db8`](https://github.com/bzsanti/oxidizePdf/tree/fb4042fd5239b0951979770bab4945c2614a0db8).
All rows use that date and revision unless explicitly qualified. Evidence names
below resolve under `oxidize-pdf-core/`; source and tests establish only the
stated operation, not an entire standard, service or audited security guarantee.
This is a bounded claims inventory, not an exhaustive codebase audit.
The unreleased #950 P1/P2 JPX decoder work (checked 2026-12-29) updates the
JPX row below; all 5.1.5 measurements and reproductions keep their original
date and revision.

The **5.3.0 release candidate** adds version-aware document strings (#667),
complete simple-font encodings (#662/#668), expanded font/Unicode/geometry
contracts (#666), bounded lenient Type0 tracking recovery (#663), and recovery
of missing tagged-page StructParents keys (#677). Explicit Flate recovery keeps
its opt-in diagnostics and limits; #680 adds documentation and regressions.
See the [5.3.0 changelog](../CHANGELOG.md) and the
[release review](reports/2026-10-06-release-5.3.0-review.md).
These changes do not establish new benchmark results or broader standards
certification. Certificate-recipient encryption #642 / PR #658 remains excluded.

The **5.2.0 release** adds the following verified changes to that
historical inventory. Measurements and 5.1.5 reproductions below keep their
original version and date; they are not new measurements of 5.2.0.

| 5.2.0 change | Evidence | Limits / migration |
|---|---|---|
| Strict Flate/predictor errors and explicit bounded recovery (#637/#638) | `issue_637_flate_errors_test.rs`, `issue_637_recovery_test.rs`, `issue_638_predictor_errors_test.rs`; [Flate guide](flate-decoding.md), [predictor guide](predictor-decoding.md) | Strict APIs now reject malformed input; recovery is opt-in and returns diagnostics/incompleteness, not verified success. TIFF predictor 2 remains unsupported. |
| Optional build identification and incremental metadata preservation (#639/#653/#654/#655) | `issue_639_build_identification_test.rs`; [review](reports/2026-09-29-issue-639-final-review.md) | Build fields remain enabled by default; opt-out does not sanitize Producer/Creator or existing PDFs. Encrypted incremental input is rejected. |
| Participant signature preparation (#646) | `signature_preparation_test.rs`; [contract](signatures.md) | Handwritten appearances are not cryptographic signatures; external CMS and detailed verification remain separate steps. |
| Tagged split, outline links and reconstructive metadata (#621/#633/#634) | Public regression tests for those issues | Preservation remains operation-specific; no arbitrary lossless-editing claim. |
| TJ baseline/tracking spacing (#648/#649) | `issue_648_tj_boundary_baseline_shift_test.rs`, `issue_649_tj_zero_width_kerning_test.rs` | Verified zero-width glyph advances only; ambiguous inputs retain ordinary spacing. |

Certificate-recipient implementation #642 / draft PR #658 is excluded from
5.2.0. Its green functional CI does not resolve its RSA security acceptance.
PAdES remains outside the library scope as documented under #641.

| Claim / classification | Public source | Checked at | Version / source revision | Verification evidence | Limit |
|---|---|---|---|---|---|
| Candidate certificate recipient encryption implements a bounded Adobe.PubSec profile; security acceptance is pending. | [Profile](recipient-encryption.md); `RecipientEncryption`; writer/reader | 2026-09-29 | Unmerged candidate #642 | `recipient_encryption_test.rs`; external Rust consumer; pyHanko 0.29.1 bidirectional fixtures/oracle; focused review | RSA-OAEP SHA-256, AES-256-CBC, encrypted metadata. The dependency finding that blocked this (RUSTSEC-2023-0071 on `rsa 0.9.10`) is cleared by #905: the graph resolves a single `rsa 0.10.0` and recovery uses `decrypt_blinded`. The **independent** security assessment required before supported use is still missing, so it remains not approved. Re-checked 2026-12-16, see [review](reports/2026-12-16-issue-642-security-review.md). No MAC/authenticated integrity, mixed crypt filters, ECC, legacy RSA transport or incremental encryption. Legacy handler stays unsupported (#640). |
| PDF/A conformance validation is available for eight levels. **Basic functionality.** | [README](../README.md); [use cases](IDEAL_USE_CASES.md) | 2026-09-28 | 5.1.5 / fb4042fd | `src/pdfa/validator.rs`; [consumer tests](../oxidize-pdf-core/tests/pdfa_integration_test.rs) and validator coverage tests | No claim of PDF/A authoring, remediation or certification. Validation implements checks; this is not independent certification of complete standards coverage. |
| Signature detection, PKCS#7 verification and certificate validation are available; an incremental-signature preparation API is public. **Basic functionality.** | [README](../README.md); [use cases](IDEAL_USE_CASES.md); [contract](signatures.md); signatures rustdoc | 2026-09-28 | 5.1.5 / fb4042fd | [Real CMS/PDF and negative tests](../oxidize-pdf-core/tests/issue_526_signature_validation_test.rs): altered bytes/attributes, missing intermediate, revoked certificate, requested time and explicit anchors | No managed keys, certificate issuance, hosted signing service or legal/compliance assurance. Interpret detailed results, errors, warnings, trust and revocation. An `Ok` result alone is insufficient. |
| Prepare covered bytes and embed external CMS. **Caller-supplied/extension functionality.** | [Signature contract](signatures.md); signatures rustdoc | 2026-09-28 | 5.1.5 / fb4042fd | [Signing consumer tests](../oxidize-pdf-core/tests/issue_540_incremental_signing_test.rs); [appearance tests](../oxidize-pdf-core/tests/issue_606_signature_layout_test.rs); `src/signatures/signing.rs` | Preparation is not a completed cryptographic signature. Finalize checks only the outer DER SEQUENCE envelope and capacity, not CMS SignedData, actual signature validity or trust. External signer and subsequent verification are required. |
| PAdES is outside the scope of oxidize-pdf. **Independent external extensions.** | [README](../README.md); [use cases](IDEAL_USE_CASES.md); [contract](signatures.md); signatures rustdoc | 2026-09-28 | Scope decision clarified on 2026-09-29 under #641 | [Extension documentation task](https://github.com/bzsanti/oxidizePdf/issues/641); neutral prepare/bytes/finalize interface | No complete PAdES profile or certification inferred from dictionary entries or CMS embedding. Anyone can implement it as an independent external extension using the existing signing interfaces, without incorporating it into this library; profile implementation and validation remain the extension author’s responsibility. |
| Password encryption is separate from recipient encryption. **Basic functionality with per-revision limits.** | [README](../README.md); encryption APIs | 2026-09-28 | 5.1.5 / fb4042fd | [Writer tests](../oxidize-pdf-core/tests/encryption_write_test.rs); [R5 reader tests](../oxidize-pdf-core/tests/encryption_r5_real_pdf_test.rs); [R6 reader tests](../oxidize-pdf-core/tests/encryption_r6_real_pdf_test.rs); `src/writer/pdf_writer/mod.rs` | The document writer selects AES-256 R5 (`src/document/encryption.rs`); R6 reading does not imply R6 writing. No certificate-based recipient encryption support. |
| Certificate-based recipient encryption is unsupported. **False-success implementation needing correction in 5.1.5.** | [README](../README.md); [use cases](IDEAL_USE_CASES.md); `PublicKeySecurityHandler` | 2026-09-28 | 5.1.5 / fb4042fd | [Public API reproduction #640](https://github.com/bzsanti/oxidizePdf/issues/640); [probe and log](reports/2026-09-28-adoption-probe/) | Invalid certificates and unrelated keys can appear successful; do not use this handler to protect data. #640 tracks containment; #642 tracks real recipient encryption. No unreleased local containment is represented as shipped. |
| Flate/predictor decoding has known error-semantics defects. **False-success implementation needing correction.** | [README](../README.md); parser filter APIs | 2026-09-28 | 5.1.5 / fb4042fd | Public API reproductions [#637](https://github.com/bzsanti/oxidizePdf/issues/637), [#638](https://github.com/bzsanti/oxidizePdf/issues/638); [probe and log](reports/2026-09-28-adoption-probe/) | Corrupt Flate can return empty success; invalid predictor can return undecoded bytes in the ordinary strict path. Bounded controls reject those reproducers; this does not certify all malformed inputs. |
| Generated PDFs include a build/feature marker. **Implemented behavior with privacy limitation.** | [README](../README.md); writer output | 2026-09-28 | 5.1.5 / fb4042fd | [Public output reproduction #639](https://github.com/bzsanti/oxidizePdf/issues/639); [probe and log](reports/2026-09-28-adoption-probe/) | No opt-out in this version; do not promise anonymous producer output. #639 tracks caller control. |
| Incremental OCR preserves the base revision and adds supplied text layers. **Basic update plus external recognition.** | [Use cases](IDEAL_USE_CASES.md); OCR APIs | 2026-09-28 | 5.1.5 / fb4042fd | `src/writer/incremental_ocr_layer.rs`; [OCR interoperability tests](../oxidize-pdf-core/tests/issue_542_incremental_ocr_test.rs); incremental OCR unit tests | OCR provider results and page rendering are external inputs. No built-in rasterizer or universal recognition accuracy. Historical scan-discarding criticism does not describe this incremental path. |
| Existing-document operations have operation-specific preservation limits. **Basic functionality.** | [README](../README.md); [use cases](IDEAL_USE_CASES.md) | 2026-09-28 | 5.1.5 / fb4042fd | Operations implementations and [preservation contract](../oxidize-pdf-core/src/operations/mod.rs); incremental-signing consumer tests | Reconstruction is not lossless. Inspect each operation's preservation report; do not infer arbitrary PDF editing, JavaScript execution or preservation of every structure. |
| JPEG 2000 (`/JPXDecode`) Part-1 core decoding is implemented. **Basic functionality with explicit limits.** | Parser filter API | 2026-12-29 | unreleased / 4fe4687e (#950 P1+P2) | `oxidize-pdf-core/src/parser/filter_impls/jpx/`; [adversarial and pinned-digest tests](../oxidize-pdf-core/tests/jpx_adversarial_test.rs); [fixture manifest](../oxidize-pdf-core/tests/fixtures/issue950/manifest.json); [P1/P2 gate record](../dev-tools/jpx/README.md); [direct fuzz target](../fuzz/fuzz_targets/jpx_decode.rs) | Pure-Rust decoder for raw J2K and JP2-wrapped streams: reversible 5/3 and irreversible 9/7, LRCP/RLCP/RPCL/PCRL/CPRL, POC, PPM/PPT, implied-ROI RGN, sub-sampling replication and multi-tile/tile-part codestreams, under bounded output/allocation/work budgets. T.803 C.6/C.7 gate streams bit-exact (`p0_03`, `p0_07`, `p0_09`, `p0_10`, `p0_15`) or within C.7 tolerances (`p1_02`, `p1_04`, `p1_06`); `p0_06` is pinned byte-exact to the OpenJPEG 2.5.0 dev-side adjudicator only (no native dependency). LAZY selective arithmetic bypass (T.800 D.6) blocks `p1_03`/`p1_05`; Part-15 `cblksty` bits 6/7, Part-2 `Rsiz` high bit and `Srgn != 0` ROI remain explicit `Unsupported`. No general JPX/JBIG2 standards certification. |
| oxidize-pdf is a library, not a managed enterprise document service. **Scope boundary.** | [Use cases](IDEAL_USE_CASES.md) | 2026-09-28 | 5.1.5 / fb4042fd | Operation-level APIs above; no managed-service delivery is part of this repository's contract | No phone support, PDF/UA compliance, archival certification or managed workflows. |
| Generation performance is measured on two synthetic workloads. **Measured, bounded comparison.** | [README](../README.md); [use cases](IDEAL_USE_CASES.md); [measurement report](reports/2026-09-28-generation-performance.md) | 2026-09-28 | oxidize-pdf 5.1.5 from registry; versions of other engines in report | oxidize-stats pdf-generation-v1: 20 samples per engine/case, raw timings, locked registry dependencies, CPU/toolchain/source hashes, independent qpdf and exact-text checks | Shared-host text-only generation with adapter defaults; comparison includes pdf_oxide 0.3.78 and three other engines, all with higher median throughput here; one-page uncertainty intervals overlap for oxidize-pdf/pdf_oxide. No PDFSharp comparison, zero-leak, ROI, deployment-size or general-throughput claim. Reproduction archive is linked from the measurement report. |

Release review must update affected rows before publishing capability changes:
source, checked date, release/commit, behavior-level evidence and limits. Mark
unverified operations unsupported rather than inferring support from an export,
a placeholder or the word “implements”. Updating this inventory does not close
#637–#640 or implement #642. Bindings require their own result-contract checks.

Adoption monitoring is implemented and validated in oxidize-stats under the
[monitoring contract](ADOPTION_MONITORING_CONTRACT.md). Its acceptance evidence
is summarized in [the closure report](reports/2026-09-28-issue-603-acceptance.md).
An actual baseline must be collected before calibration; synthetic acceptance
records are not production adoption observations.
