# Review of #603 / #641 — 2026-09-28

## Executive summary

Base main/v5.1.5 fb4042fd; scope: documentary diff, rustdoc, guard and synthetic evidence
artifacts. Contract inspection across signing, certificates,
writer encryption, filters, OCR and preservation. No changes to implementation,
API, dependencies, algorithms, production data or baselines.
The documentary fix is proposed directly to main to correct the public
5.1.5 page without promoting the develop fixes nor publishing a new version.
It is a documentation exception to the template's develop route, not a release.

## Contracts and evidence

- README/use cases/inventory/rustdoc: basic capabilities and PAdES extension interfaces
  consistent; two guards pass. A mutation that restores «2x faster than PDFSharp»
  makes the new guard fail. Relative document links checked.
- Signatures: 35 consumer tests pass (18 #526, 10 #540, 7 #606); three
  external interoperabilities skipped due to their usual configuration. Five
  signature doctests pass (including the newly executed example), two examples
  historically ignored. No execution is attributed to the skipped tests.
- AES-256: DocumentEncryption::handler selects aes_256_r5; no R6
  writer is claimed. Finalize: validate_cms_container only checks the DER envelope;
  it is explicitly documented that it does not validate SignedData, signature nor trust.
- Certificates: the results require revocation/trust evidence of the appropriate kind;
  `Ok` does not equal a valid signature. The cryptographic implementation is preserved.
- Monitoring: synthetic historical evidence from 2026-09-27, identified
  as such; not presented as new proof nor as production adoption.
- Archived probe: artificial inputs, no real secrets/certificates nor
  private content. Original record preserved, no new execution attributed.

## Findings

No pending findings in the final change. During preparation the
over-claim about R6 writing was fixed and the completion DER check was bounded;
those implementations are not modified. Known defects #637–#640 remain
explicit and separate from the documentary closure.

## Test quality (Kripteia)

Real execution with the skill's script; the original log remains in the
Git history.
86/100 across 13 tests in two files; documentary guard 100/100 (two tests).
The low-ratio and similar-neighborhood notices affect pre-existing tests
with explicit fixtures. The automatic claim «does not call any production
code» is incorrect: they invoke is_valid and other result methods. The score is
not extrapolated to the whole library. The doctest is not counted by
the analyzer and was executed with cargo.

## Security analysis (Kripteia Security)

Real output: «No security issues found». Scope: signatures module and guard
copied for analysis; not a full cryptographic audit. Manual inspection:
no executable product change, secret, FFI, authorization or persistence.

## Metrics

- Files reviewed: 14 (documents, rustdoc, guard and evidence).
- Pending findings from the change: 0.
- Product files modified during the review: 0.
- Remote verification pending: PR CI and integration; the local validation
  described above does not equal publication nor closure.
