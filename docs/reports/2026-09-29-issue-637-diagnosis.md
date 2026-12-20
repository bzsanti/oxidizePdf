# #637 — coverage and recovery diagnosis

Issue: [#637](https://github.com/bzsanti/oxidizePdf/issues/637), confirmed OPEN
on 2026-09-29. Diagnosis requested by the maintainer before resuming #639.
No product, threshold or baseline changes, no PR, no publication.

## Result

The Flate rejections are justified as integrity validation, but
rejecting the whole page/document also eliminates recoverable text.
There is no evidence justifying undoing the checksum verification or accepting
silent recovery. Automatically lowering the gates is likewise not warranted.

Recommendation: keep the strict API and add an **explicit recovery
path with a structured result and diagnostics**. The caller must be
able to distinguish intact, recovered without verified integrity, and incomplete;
an exhausted or invalid empty stream remains an error, even if another part
of the document can be recovered. The maintainer authorized this path on 2026-09-29 after confirming the
corruption is in the input PDFs, not introduced by oxidize-pdf. The implementation
continues in a clone over current develop; this report keeps the
prior diagnosis.

## Controlled comparison

- Base: `b76f7382186a704f74c1beb7c48037523ebee715`.
- Candidate: that same base with the three #637 WIP product files.
  Their SHA-256 match the September 28 report.
- Two separate binaries, compiled offline from a copy in `/tmp`,
  same default configuration. Probe via public API; each PDF runs in
  a process with a 60 s timeout. Four concurrent processes per pass.
- The same 1.802 T3 PDFs are examined. Both parse 1.761; neither probe
  ends with a process error or timeout in the first comparison.
- First pass: base 1.613 extractions, candidate 1.560, reproducing the
  previous result. **54 documents move from success to error** and one changes
  from error to empty success due to prior non-deterministic behavior.
- Documents that extract in both versions keep the text length. This is not a new
  byte-equality or order check.
- Six of the 54 former successes already had empty text. The other 48
  had text somewhere in the document.

A second full pass gives base 1.614 and candidate 1.559; the only file
that changes between repetitions is `qpdf_issue-99.pdf`. The 54 rejections
reproduce with unchanged results.

The net coverage figure must not hide the non-deterministic case described
below. Full per-pass and per-document results are in
`2026-09-29-issue-637-diagnosis-evidence/`.

## What content is lost

All failed pages of those 54 documents are inspected:

- 129 pages move from success to error. The base emitted 138.865 UTF-8 bytes,
  10.437 words of at least four letters; 117 pages had text.
- Poppler finishes with code 0 for all 129 pages. There are **8.430 shared
  word occurrences** with the base, spread over 93 pages in 26
  documents. The comparison uses min(multiplicities), lowercase and alphabetic
  words of four or more characters. It measures neither visual correctness nor order.
- The affected pages of 45 documents had text in the base; in nine
  documents they were empty, though other pages could have content.
- In `preserve_027613.pdf`, the eleven rejected pages contained 658 comparable
  words, all present in Poppler. The large deterioration of the document-level
  order metric does not equate to thousands of physically transposed words:
  losing early occurrences changes the k-th pairing.
- In 21 documents, the page Contents decode correctly,
  but a Form with `/FlateDecode` and zero length triggers the error. qpdf
  confirms an empty Form in all 21. For example, the page of the fixture
  `pdfium_FRC_10_8.2.2__T8.3_original_file.pdf` invokes `/F Do` (empty Form)
  before `/FFT0 Do` (valid Form with other Forms). The base extracts 406 bytes;
  the candidate rejects the page. Poppler yields empty text for this fixture:
  it is not presented as independent corroboration of those words.
- `qpdf_overlay-no-resources.pdf` loses `Potato` due to a preceding empty Form.

## Stream integrity

The 115 failed Contents streams captured in this pass are classified
with Python zlib, independent of the Rust decoder:

| Category | Streams |
| --- | ---: |
| Wrong checksum | 83 |
| Invalid header or DEFLATE | 27 |
| Incomplete | 3 |
| Zero bytes with Flate filter | 2 |
| Complete valid zlib | 0 |

These 115 do not include the empty Forms; they are not an inventory of all
streams in the corpus nor of the documents that already failed on the base.

The 107 streams from the previous differential diagnosis are also re-examined:

- 80 finish when decoding DEFLATE without the zlib header, but none has
  a correct checksum. The recovered bytes are exactly what the base returned,
  contrasted by SHA-256. They cannot be certified as intact.
- 24 fail even with headerless DEFLATE and three remain incomplete.
- The base returned success with bytes in 105 and empty success in two.
- qpdf returns the same bytes in 53 and a shorter prefix in the other
  54 (recovery of wrong lengths). **None of the 107 streams
  extracted by qpdf is complete valid zlib**. Therefore, the observed
  delimitation differences do not explain these rejections as false positives.

Suppressing checksums in strict mode is neither tried nor recommended. Reaching
the end of DEFLATE does not guarantee integrity when the checksum disagrees.

## Prior incident: non-deterministic coverage

`qpdf_issue-99.pdf` alternates between `Ok([])` with zero pages and a Contents
error with one page. Reproduction in 30 independent processes per version:

- Base: 17 empty successes and 13 errors.
- Candidate: 14 empty successes and 16 errors.

qpdf also fails to rebuild its Root. Reader probes show that the
recovery can return an empty Pages dictionary; introducing additional
reads changes its result. The exact internal cause has not been isolated.
Its presence in both versions rules out attributing this case to #637.
The initial +1 success difference is not a candidate improvement.

Tracking blocked for lack of a specific issue for that non-deterministic
structural recovery. Owner for creating/linking it: maintenance /
bzsanti. Unblock: confirmed applicable issue OPEN. The structural
parser is not modified and metrics are not recalibrated under that finding.

## Concrete options to unblock #637

1. **Explicit recovery (recommended).** APIs that only return bytes
   keep their strict contract. A new API returns content and status,
   with per-object/page errors. Tolerant extraction can keep
   healthy streams and recovered content, without hiding omissions or failed
   integrity. Keep absolute limits, ratio and caller limits; resource
   errors never enable fallback. Do not use predictor heuristics
   as compression repair. Measure intact extraction and
   recovery separately in T3; compare order only within the declared protocol.
2. **Total rejection.** Keep the current candidate and explicitly accept
   the loss of recovery. Requires approving a protocol/gates change
   backed by the classification above. Substituting 90% with
   88% would not suffice: content, failure and evaluated-population controls
   must be kept, and the structural-incident noise resolved separately.

For the first option, verifiable closing requires RED/GREEN of corrupt,
truncated, checksum, legitimate empty, limit/ratio and mixed Forms; observable
diagnostics in the consumer; no complete success when recovery occurred;
corpus under both contracts, full QR and validation against current develop
(which already includes #638) before the PR. This diagnosis does not implement
that API nor take any recalibration as approved.

## Evidence and reproduction

The adjacent directory contains per-PDF results, pages, streams, Forms,
qpdf/zlib verification, repetitions of the unstable case, and probe sources.
`probe.rs` compiles as the `diagnose637` example with
`cargo build --locked --offline -p oxidize-pdf --example diagnose637` in an
isolated copy. Save each variant's binary before recompiling;
update the mtimes when copying sources or use separate targets. The
scripts record the exact local paths used in this session.

`coverage_runner.py BINARIO SALIDA.jsonl` reproduces the coverage pass.
The probe accepts `PDF DIRECTORIO failed` to capture failed pages and
`PDF DIRECTORIO 0,1,2` to contrast those pages on the base.
Raw bytes/auxiliary texts remain in
`/tmp/issue-637-details-20260929`; their hashes and results are durable.

The full product suite and the order gates were not re-run:
the repository code did not change. The order figures from the
September 28 report remain prior evidence, not a new run from today.
