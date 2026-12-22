# #637 — explicit recovery review

## Executive summary

Review by the author, without delegation, over develop
`0fb6444adb05d0a57945198bc0976917f2201df3` and the WIP of
`fix/issue-637-explicit-recovery`. The exact files are identified in
`2026-09-29-issue-637-validation-evidence/source.json`.

The rejection of invalid Flate is kept in the byte APIs. The new
recovery APIs have their own results with diagnostics and distinguish
content without verified integrity, incomplete, and omitted. They do not turn
limits or predictor errors into recovery. The recovery was authorized by
the maintainer after confirming damage in the input PDFs with qpdf/zlib.

The three gates that blocked the strict implementation pass under the
explicit authorized protocol, with numeric thresholds and baselines intact. No claim
is made that it improves the integrity of damaged PDFs, nor that recovery equals
strict success. Manual review and automatic analyses completed. Isolated workspace: 9890
tests approved, zero failures and 72 skipped (exit 0). Focused feature
matrix: 52 approved. Clippy of the final harness also passes. There is no commit, PR, integration or release.

## Contracts and evidence

| Contract / origin | Producer and consumer | Counterexample and evidence | State |
| --- | --- | --- | --- |
| No fabricated empty success; #637 acceptance | inflate_bounded → strict APIs → document/extraction/Form | 18 public regressions: corrupt bytes, each truncated prefix, checksum, legitimate empty and full PDF. They pass; the prior RED is kept in the 28th's report. | Demonstrated |
| Observable recovery; maintainer's decision | decode_stream_with_recovery → RecoveredStream → RecoveredText | Wrong checksum keeps bytes with Unverified; a stored truncated DEFLATE block yields exactly ABCD with Incomplete. RED 10 failures/1 control over the API without recovery; GREEN 16 final tests. | Demonstrated |
| Do not omit limits or predictors | inflate_bounded / apply_declared_predictor → StreamRecoveryErrorKind → extraction | 16 KiB limit with 20.000-byte output; 65 MiB expansion that triggers ratio; unsupported TIFF predictor with damaged checksum. They propagate the error. The absolute cap uses the same helper exercised by the 256 MiB regression. | Demonstrated |
| Keep healthy content without hiding omissions | Contents and Form Do → per-page extraction | Exhausted Flate/empty Form followed by KEEP; Contents identity or the Form's name and reference in the diagnostic. Reusing the extractor fails again in the strict API. | Demonstrated |
| Do not invent operators when omitting a stream | Contents recovery → parser groups | Operating GHOST before the omitted stream does not join the later Tj. The operands of two verified streams do keep KEEP. | Demonstrated |
| Limits and diagnostics are observable outside the crate | public API → consumer without dev-dependencies, compression-only | The external consumer accepts explicit incomplete ABCD, rejects limit 3 and empty Flate; the byte-only route rejects even with ParseOptions::tolerant(). | Demonstrated |
| Gates compare recovery without claiming integrity | T3 and order differential → JSON/logs | 1613/1761 (91,6%), 54 documents recovered; 136 diagnostics: 105 unverified, 8 incomplete, 23 omitted. Order 0,202859 / 0,178390, 1058 PDFs compared on both routes. | Demonstrated |

The total focused suite comprises 72 tests (#637 strict/recovery,
#638, #617 and #458), all approved. The 54 documents with diagnostic and success
are exactly the 54 rejections identified in the diagnosis; no PDF was
excluded to reach the threshold. Strict extraction stays around
1560/1761, with a one-file variation due to the prior finding described below.

Mutation in a disposable copy: removing diagnostics and turning the fatal
extraction errors into omissions produces seven functional failures (9/16
controls pass), including loss of the diagnostic and false success upon limit.
The reviewed tree was not modified for that test; the mutation is not attributed
to a real product change.

Validation incident: the first workspace run reused the binary
of that mutated test in the shared target and repeated its seven failures. Its
global results are discarded. The sources keep all their hashes;
the final run uses `/tmp/issue-637-final-validation-target`, exclusive to the
candidate. The initial focused suite, the focused corpus and the external
consumer ran with the correct diagnostics, before the mutation or
with independent artifacts. The first run is not presented as green.

### Manual review

- The decoder requires StreamEnd and checksum for strict success. It checks produced
  bytes and ratio before accepting even the last block that signals error.
  Only format errors can reach recovery; limits do
  not trigger fallback or prefix return.
- At most two attempts: zlib and raw DEFLATE. The header must be valid
  to skip its two bytes; arbitrary offsets are not tried. Predefined
  dictionaries are not interpreted as payload. The expanded buffers of both
  attempts are not held simultaneously.
- The pipeline keeps each stage's limit and reuses the strict
  post-processing of #638. DecodeParms references are resolved in the document
  before entering the decoder. There are no new packages or lockfile changes.
- The recovery context lives only during the explicit per-page
  call and is dropped both when returning text and when propagating an error. The
  strict API disables it. Nested Forms calls keep the same
  context and restore the font cache when propagating errors.
- Omissions are limited to the typed error InvalidFlate. Other errors
  are not recognized by substring nor turned into success. The recovered/omitted
  stream boundaries prevent splicing operands; the later graphic
  state may remain uncertain and the result carries it diagnosed.
- The cap is per content/Form and per stage, not a global memory limit.
  Repairing Flate validating fonts, structure, operators or
  other filters is not claimed. PlainTextExtractor and the prior APIs stay strict.
- T3 stores strict success, success with recovery, errors and diagnostics per
  document. The 90% control measures availability under explicit recovery.
  Order uses the same policy and records errors/omissions; the prior baseline
  already contained implicit recovery. Its values and the ratchet are not altered.

## Findings

1. **Creating the evidence directory could silently fail**:
   `oxidize-pdf-core/tests/t3_stress.rs` — the new gate used `if let Ok` when
   creating the directory and could pass without saving the per-PDF diagnostic.
   Fixed: both creating the directory and writing the JSON are explicit
   requirements before accepting the gate. This is a test-harness change,
   not a product change. The error branch is reasoned from `expect`; no
   filesystem fault injection is claimed. The subsequent compilation/Clippy reviews the final harness; the broad
   run checks the successful path and leaves the JSON verifiable. The change
   only turns the inability to create that directory into a failure.
2. **Prior non-deterministic structural outcome in qpdf_issue-99.pdf**:
   `oxidize-pdf-core/src/parser/reader.rs:1072` — the Pages API observed in the
   probe alternates an empty dictionary and a tree with one page; the exact internal
   cause has still not been isolated. Extraction alternates empty success and error in both
   versions (30 processes per variant: base 17/13, candidate 14/16). It can
   move coverage by one document; it is neither an improvement nor a defect introduced
   by #637. Create/link a specific issue, isolate the structural recovery
   and add a deterministic regression before fixing it. Registered as blocked in
   TASKS, owner maintenance/bzsanti. Controls are not lowered because of it.

No new pending defects remain in the implemented scope.
The prior limits are an explicit part of the contract, not guarantees of
universal PDF validation. The rustdoc refinements and the migration guide
were completed during the work; behavior was not tweaked to raise
tool scores.

## Test Quality (Kripteia)

The quality-review skill's script ran over the 11 modified/new Rust
files. Real results:

| File | Tests detected | Score |
| --- | ---: | ---: |
| parser/filters.rs | 73 | 91 |
| parser/filters/recovery.rs | 0 | 100 (no inline tests) |
| parser/document.rs | 47 | 98 |
| parser/mod.rs | 17 | 91 |
| text/extraction.rs | 92 | 89 |
| text/extraction/recovery.rs | 0 | 100 (no inline tests) |
| text/mod.rs | 37 | 99 |
| issue_637_flate_errors_test.rs | 18 | 97 |
| issue_637_recovery_test.rs | 16 | 98 |
| t3_stress.rs | 4 | 81 |
| differential_order_test.rs | 7 | 93 |

The two modules without inline tests are exercised by the public regressions;
100/0 does not accredit coverage. The scanner's counts do not include imported
modules and do not match the executed tests. The new
happy-path warnings on checksums/raw do not recognize the helper that corrupts the input;
the constant-byte oracles are independent and adequate. The warnings
about multiple assertions/unwrap of fixtures do not invalidate the observed functional
failures. T3 keeps historical trend tests without strong assertions;
they are not retuned to raise the score. The new coverage test does
check ratio, absence of panics and absence of timeouts.

## Security Analysis (Kripteia Security)

The 11 Security analyses finished with `No security issues found.`. The
untrusted-data boundaries, limits, error
classification, omissions and state restoration were inspected manually. There is no new
unsafe, FFI, network, secrets, or writing of input PDFs. Corpus
inputs are read; the recovery neither rewrites nor repairs their original integrity.

The absence of automatic warnings does not accredit universal security. Encryption
support is not widened here and cryptographic primitives are not audited.

## Metrics

- Direct-scope files reviewed: 13 (11 Rust, guide and changelog).
- Confirmed findings: 2; one fixed in the evidence harness and one prior
  blocked by a separate issue.
- Product files modified during the review: 0 (excluding rustdoc).
- Test harnesses fixed during the review: 1, T3 evidence persistence.
- Documentation refinements: the per-content/Form limit contract and the scope
  of ResourceLimit for Flate; the recovery guide and the corpus protocol.
- Final validation: workspace 9890/0/72, features 52/0 and Clippy of the final harness
  approved. The only change after compiling the workspace is requiring T3
  to store evidence; it was verified with Clippy, without repeating the full corpus.
  `workspace-source.json` and `source.json` identify both versions; the product
  code is identical. No filesystem fault was injected.
