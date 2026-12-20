# Signature preparation — author review (#646)

## Executive summary

Integration of `feature/signature-preparation` (12359b7) with develop 93e6796.
Rust 2021/MSRV 1.88, library with compression and the optional signatures feature.
Scope: incremental field preparation per participant, appearances,
DocMDP/FieldMDP policies, the CMS signing interface and release documentation.
The changes from the develop merge are not new functionality of this branch.
Author QR closed before publishing the PR: manual review, Kripteia,
regressions and workspace/corpus pass. Remote CI and integration still pending.

## Contracts and evidence

| Contract | Producer/consumer and check | Status |
| --- | --- | --- |
| Revisions keep the original bytes | create/draw/remove → parser; exact prefix and reopening | Demonstrated |
| Completing a manuscript is not a CMS signature | `/AP`, `/OxidizeCompleted`, `/Ff` and absence of `/V`; verify_signatures empty | Demonstrated |
| Combined preparation preserves the appearance | draw(false) → SignaturePreparationOptions::existing → finalize | Demonstrated structurally; synthetic CMS does not certify identity or cryptographic validity |
| Listing/removing does not affect the other participant | Two slots, remove Alice, Bob keeps name/metadata | Demonstrated |
| Valid geometry and coherent limits | Rectangle off-page, rotation 45°, the 101st field | RED three failures/6 controls; GREEN ten tests, including a flags control |
| Rotated drawing and escaped label | Four rotations; real AP/N content; escaped parentheses and backslash | Demonstrated |
| DocMDP/FieldMDP respected | Create/remove are FormStructure; completing is FormFill; P=1/2/3 and Include blocking | P=1/2/3 pass; removing DocMDP or FieldMDP separately makes the corresponding rejection assertion fail |
| Real consumer API | compression-only dependency, no dev-dependencies | The compression-only executable passes; qpdf accepts prepared/drawn/removed; Poppler renders the stroke and the label |

Mocks are not used to replace the writer/parser/permissions. The geometric fixtures
are assembled independently. The expected transformations are PDF constants
written in the test, not the result of calling the productive algorithm.
The existing real-CMS tests complement the structural control of the
new flow; the handwritten appearance is not presented as identity validation.

## Findings

1. **Creation exceeded the reading limit (corrected)**:
   `oxidize-pdf-core/src/signatures/preparation.rs:60` — creating field 101
   produced a document that list_signature_slots rejected. The limit of 100 is
   checked before creating. Fixture of 100 fields: valid listing and new
   creation rejected. RED/GREEN documented.
2. **Rotation accepted when creating and unreadable afterwards (corrected)**:
   `oxidize-pdf-core/src/signatures/preparation.rs:69` — a page at 45° allowed
   preparing a field that read_signature_slot rejected. The supported rotation is
   validated before writing. Specific RED and GREEN.
3. **Reading omitted the page limit (corrected)**:
   `oxidize-pdf-core/src/signatures/preparation.rs:175` — an external field with a
   finite rectangle but off-page passed reading and could be drawn.
   The same crop/media limit as in create is applied. An independent fixture
   with right border 9000 on a 600-wide page reproduces the defect.

4. **Completing erased other field flags (corrected)**:
   `oxidize-pdf-core/src/signatures/preparation.rs:480` — assigning Ff=1 removed
   NoExport and other pre-existing bits. ReadOnly is added with OR, keeping
   the original flags. RED returns 1 versus 5; GREEN checks NoExport
   plus ReadOnly in the reopened dictionary.

The public semantics of digitally_signed as presence of /V are kept,
with an explicit documentary warning: it does not verify CMS. There are no new
promises about PAdES, identity, consent or key management. The two example
corrections already present in the branch are kept and reviewed: the trait
import and assertions over real values instead of the Debug format.

## Test quality (Kripteia)

Signatures source: **91/100**, 122 tests, nine files detected.
New regressions: **99/100**, ten tests. Signing/permissions integration:
**96/100**, 14 tests (three interoperability ones ignored by default).
The preparation.rs file contains no internal unit tests; its tests live in
the public integration. The first isolated scan of that file detected zero
tests; that 100/100 is not used as coverage evidence. The warnings about expected
constants and test unwraps do not invalidate these oracles:
they are independent results and a failing unwrap fails the test.
The lower scores of the existing CMS/error tests are not new findings of
this feature and are not corrected during this integration.

## Security analysis (Kripteia Security)

The three scans (the signatures module and both integration files) report
**No security issues found**. Additional manual inspection: metadata limits,
finite rectangles, normalized points, stroke size, WinAnsi escaping,
read-only/completed fields, FieldMDP and DocMDP before writing revisions.
No unsafe, FFI, dependency, network or private-key operation is added.
The guard mutations are performed on a disposable copy, not on the reviewed
tree. A clean scan does not substitute those contractual controls.

## Metrics

- Change files reviewed: 11, plus the signatures consumers/shared helpers,
  IncrementalUpdate and the field parser consulted.
- Findings: four; four corrected under integration task #646.
- Product files corrected after review: one (preparation.rs).
- Final workspace with signatures and the required corpus: 9895 pass, zero failures,
  72 skipped. Merge gates (34) and order gates (38) pass; the T0–T6 corpus is
  available and executed, with no baseline recalibration.
- Focal: 46 pass, three interop ignored by default. Run explicitly
  afterwards: 3/3 pass with qpdf/OpenSSL/Poppler. Default features: 10/10.
  The external compression-only consumer passes over the final source.
- Format, diff check and Clippy workspace/all-targets with signatures pass.
- DocMDP/FieldMDP mutations: one expected failure each; the tests reject creating
  under certification and completing a locked field, respectively. Executed
  before the flags adjustment; the authorization controls unchanged, final GREEN passes.
- Pending: remote CI Windows/macOS, integration and the future release. No new
  validation is claimed in Studio or in the bindings; this review covers the Rust API.
