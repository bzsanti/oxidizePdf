# Quality review — fixes #619, #616, #615, #617 and #618

## Executive summary

Review of the changes from `e1792e83dbf0fdb42f65742fbc705dc8de906e25`
(develop with #611/#612/#614 integrated) to `e28e4f5`, excluding #620,
which the user develops in another session. Rust edition 2021, MSRV 1.88;
validation with Rust/Cargo 1.96.0. Manifests and Cargo.lock unchanged.
Five production files and seven test files are reviewed, with the same
public APIs. The implementation task is authorized; the QR inspects its diff
and the resulting fixes are verified separately before closing the QR.

**QR completed before publishing the PR.** All code, corpus and
local benchmark checks finish correctly. The three findings
introduced during implementation were fixed; a pre-existing defect
unrelated to the callbacks route is recorded, blocked for lack of an issue. It does not prevent integrating
these fixes and it is not presented as resolved.

## Findings

1. **Delimiter included in an inline image when crossing a stream (fixed,
   #618)**: `oxidize-pdf-core/src/parser/content.rs:1230` — the virtual LF before
   an `EI` located at the start of the next stream was kept as data.
   The test reproduced `abc\n` instead of `abc`; the fix removes only that
   delimiter. The exact bytes test passes and the visitor result is
   contrasted with the batch parser at the lexical boundaries of the mixed program.
2. **Repeated prefix search in the recovery (fixed, #617)**:
   `oxidize-pdf-core/src/parser/content.rs:1181` — each error restarted the
   linear search of its next boundary, with quadratic cost for a page
   with errors in all of its streams. `partition_point` over sorted
   boundaries is now used; it keeps the same recovery frontier without re-walking
   the earlier streams. No measured time improvement is claimed for this
   change; the algorithmic cause is removed under the recovery regressions.
3. **Temporary vector per text operation (fixed, #618)**:
   `oxidize-pdf-core/src/streaming/text_streamer.rs:114` — the first refactoring
   returned a Vec for an operation that produces at most one chunk, adding
   allocations to the batch API. It now returns `Option<TextChunk>` and shares
   the state transition without that collection. Cumulative allocations before
   the first callback drop from 447 to 159 bytes in the dedicated test.
4. **Full batch-buffer flush (pre-existing, blocked for lack of
   issue)**: `oxidize-pdf-core/src/streaming/text_streamer.rs:212` — the
   `check_buffer_size` loop does not update `total_size` after removing an element.
   With limit 5 and chunks AAAA/BBBB, the buffer ends up empty when BBBB would fit.
   The method matches the base byte for byte; #618 bypasses that buffer in the
   callbacks route, but does not fix the batch API. Proposed fix:
   deduct the size of each removed chunk and test the retention of the most
   recent ones. Registered in TASKS.md: maintenance must create/link an issue
   before implementing. It is not a regression introduced by these changes.

## Test Quality (Kripteia)

Real run of `run-kripteia.sh rust <scope>`: **91/100, 360 tests, 12 files**.
The scope files were byte-contrasted against the reviewed code.
The warnings that #616 helpers supposedly do not call production
are false positives: `round_trip` imports, generates, reopens and checks FOOTER and
the original bytes. The expected constants are independent oracles.
The allocations test does cover one error: it requires propagating OperationCancelled.
The warnings about pre-existing smoke tests prove no defect in the new code.

Documented TDD:

- #619: seven fixtures fail with strict parsing before the change; they pass with
  computed lengths/offsets. Mutating to independent parsing makes the exact
  TJ assertion fail. The original suites pass 7+5+7 tests.
- #616: two RED failures and one green control; then all three pass. qpdf validates
  both regenerated PDFs. The imported content is preserved.
- #615: RED reproduces Right.Left; GREEN covers the two operators, the public facade,
  font changes, backspace, the 0,7 em limit and explicit spaces. Removing
  the TJ suppression makes the dedicated test fail.
- #617: three RED failures and one control; GREEN keeps text before/after the error,
  discards incomplete operands and preserves operands across valid streams.
  The strict content parser still rejects malformed input.
- #618: RED measures 2.706 → 9.696.385 requested bytes before the callback as the
  queue grows; the final GREEN measures **159 → 159**, with one and with several streams.
  Cancellation stops delivery; the full case checks the text and position
  of 10.001 chunks. These are cumulative allocations, not RSS nor live-memory peak.
  The RED/GREEN cycle of finding 1 and the lexical-boundary equivalence are added.

## Security Analysis (Kripteia Security)

The real run flags three unsafe methods of the #618 test allocator:
`alloc`, `dealloc` and `realloc`. The contract was verified: all delegate pointer,
layout and alignment to System unchanged; the counters are per-thread Cell and use
try_with for TLS destruction. The wrapper allocates no memory while counting.
No production unsafe, network, credentials, FFI or dependencies are added.

The stream_text API still receives the full decompressed buffers; the
fix avoids the additional materialization of all tokens/operations/chunks.
It implies neither incremental reading of the PDF file nor constant total memory. A
large operand or an inline image requires memory until its operation completes.

## Final local validation

| Check | Result |
|---|---|
| Focused regressions (12 suites) | 63 tests pass |
| T2 / T3 / T4 / T5 / T6 | 23 / 22 / 25 / 26 / 23 pass |
| Merge differential / order | 34 / 38 pass |
| Library | 6.791 pass, 3 ignored |
| Clippy all-targets, warnings denied | passes |
| Format and diff-check | pass |
| qpdf over the two footer cases | passes |

T4/T5 skip precision for lack of local ground truth; their early returns
are not counted as validated precision. Corpus: 484/1.802/130/2.907/161 PDFs.
Merges: 285/211.815, 1.695 compared and 107 skipped by eligibility.
Order: micro fidelity 0,8404 and transposition rate 0,159631 with reordering.
Baselines were not re-recorded even though the gate suggested doing so.

The corpus suites started during the QR; after its fixes, the affected
recovery/streaming suites, the full library and Clippy were re-run
over the final code. T2/T3 do not use TextStreamer; the final QR fixes
change the incremental visitor and replace a boundary search with its
equivalent binary search. The commands and their results are kept in JSON.

## Local OmniDocBench

The final code HEAD `e28e4f54eb69057bafc4d8e67c8bd3680f2b26db` was exported
with a clean recompile of the package, independent of the integrated base.
The **981 normalized predictions match the develop base byte for byte**,
as do identity, populations and score hashes. The gate comparison passes.

| Error (lower is better) | Integrated base | Fixes |
|---|---:|---:|
| Global text | 0,473116863 | 0,473116863 |
| Native text | 0,378039828 | 0,378039828 |
| Reading order | 0,292288468 | 0,292288468 |

Dataset `f5f559bddf50e36f7f9899d842d0006f13ce8afc`, evaluator
`337cc26965893db3ef53ddc119a6d6bb5bde096f`, OCR disabled,
`end2end_eval / quick_match`, historical normalization explicit in Rust
`split_whitespace().collect::<Vec<_>>().join(" ")`. This validation does not change #620.
921 scorable pages, 780 native, 60 non-scorable of text; the same
Invalid Filter failure in `jiaocaineedrop_chap10.pdf_8.md`, keeping the empty prediction.

The full official evaluation ran once over those identical inputs;
the candidate manifests record the reuse and their hashes. Two
duplicate attempts were canceled once equality was checked. The base's first attempt
failed when saving because result/ was missing in the temporary runner; the
directory was created and it was repeated without altering predictions, configuration or limits.
The valid attempt ends exit 0 in 440,6 s and uses the official 30 s fallback
for `newspaper_0b1bb8d03b4287eb95f67b68c2cf9f92_1.jpg`. No failed
attempt is hidden, and no independent scores are attributed to the canceled runs.

Durable evidence: [commands, hashes, TDD and results](2026-09-24-fixes-615-619-validation.json).
Full logs and artifacts: `/tmp/oxidize-fixes-validation` and
`/tmp/oxidize-{615,616,617,618,619}-*.log`.

## Metrics

- Rust files reviewed: 12 (5 production, 7 tests).
- Findings from this review: 4; 3 fixed and 1 pre-existing blocked.
- Code modified by the read-only inspection: 0; the subsequently
  authorized fixes are recorded in the commits of their issues.
