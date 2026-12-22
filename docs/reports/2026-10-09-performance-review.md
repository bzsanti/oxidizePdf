# Performance: diagnosis and candidate for #700–#703

## Implementation of #700–#703: candidate review

Base `512d7c54309cce7b744a9d747bf849ba4de4da52` (develop, 5.4.1 tree), branch `perf/issues-700-703`, existing checkout `target/issue690-review`. The user authorized continuing and delegated the order: metrics, encoding, tracking and numbers. The root's changes and the binary controls were kept; no clones/worktrees were created. The diagnosis sections at the end are historical, predating the implementation of the improvements.

### Candidate contracts and evidence

| Issue / contract | Change and verification | State |
| --- | --- | --- |
| #700: metrics, precedence and substitution | References to standard tables and Arc to custom snapshots; each query re-resolves, with no locks during measurement. The deprecated global API still returns an independent copy. Test with a thread-local counter: RED 100 allocations, GREEN zero over 100 warmed queries. Widths, two stores, substitution, global fallback and old snapshot checked. | Demonstrated locally |
| #702: WinAnsi, escapes and UTF-16 | Direct emission into the final buffer, without an intermediate WinAnsi/UTF-16 vector. Historical oracle with full BMP, controls, escapes and supplementary characters; qpdf, Poppler bbox and per-page raster in ASCII/accents/CJK/flow. Exact custom reservation with verified multiplication. | Demonstrated locally |
| #701: characters per font/context/page | A private 128-bit bitmap avoids repeating ASCII hashing; the full HashSet remains the authority exported to the writer. Unicode outside ASCII keeps insertions. Clone shares no mutable state. Nine tracking tests and seven writer contracts, including late registration and Helvetica collision. A mutation that discards non-ASCII fails on set equality. | Demonstrated locally |
| #703: precision, sign, order and geometry | Only finite integers of magnitude ≤2^53 use decimal via integer divisions; fractions/extremes use the previous formatter. Negative zero and sanitization to zero are kept. Byte oracle for all affected operators, boundaries and 4.096 fixed f64 patterns; a mutation that loses the sign of -0 fails. | Demonstrated locally; residual cost declared |
| Integrated regression and integration | Format and Clippy all-targets/internal-testing pass; manual and automatic quality/security on affected routes. Manifests, lock and product dependencies unchanged; no C/FFI added. | Full suite approved; CI/integration pending |

### Final results

The figures are time reduction (a negative value indicates regression). They are not added across phases.

| Change/load | Median-ratio reduction | Comparison |
| --- | ---: | --- |
| #700, standard layout | 52,2% | Control 5.4.1 versus #700 |
| #700, synthetic 10.000-character custom table | 96,9% | Synthetic case; it does not represent an average font |
| #700, generation with compressed flow | 25,1% | Control 5.4.1 versus #700 |
| #702, accents/CJK/flow | 1,7–9,2% | Incremental over #700 |
| #701, accents | 17,9% compressed / 26,4% raw | Incremental over #700+#702 |
| #701, flow | 11,1% | Incremental; CJK raw inconclusive |
| #703, graphics with integers | 44,8% compressed / 72,5% raw | Incremental over the three text improvements |
| #703, fractional graphics | −0,6% compressed / −3,6% raw | Compressed inconclusive; raw regression observed |

The 95% paired interval of fractional #703 raw is [−5,4%, −1,0%]: **no absence of regression is claimed**. The candidate keeps this small cost of detecting the fast route in exchange for the savings on integers; it stays visible for the PR review, per the issue's criterion of measuring and declaring the fallback cost. The original attempt lost 7,8–9,1% and was discarded. It is not promised that any document will be faster.

The graphics loads have 8.000 affected operands per document: 100% integers in the integer load, 0% in the fractional one. The ten-page invoice has 660 affected operands, 100% integers. Rates derived from known inputs and counts of their operators, not extrapolated to arbitrary real PDFs. qpdf with no warnings, bbox/text and pixels are preserved in the four graphics pairs and six final invoice pairs (all their folios). On exclusively graphic pages Poppler emits the expected `no word list` warning; the checker accepts it only when there are no words and its number matches the rasterized pages.

Full set versus 5.4.1, µs per document:

| Case | Control | Candidate | Less time | 95% paired interval |
| --- | ---: | ---: | ---: | --- |
| default-1 | 240.6 | 210.0 | 12.7% | [8.5%, 16.7%] |
| default-10 | 1078.5 | 756.6 | 29.8% | [17.3%, 37.4%] |
| default-100 | 8877.4 | 5649.2 | 36.4% | [34.1%, 37.9%] |
| raw-1 | 89.6 | 59.6 | 33.5% | [13.5%, 37.8%] |
| raw-10 | 591.7 | 288.6 | 51.2% | [46.7%, 56.1%] |
| raw-100 | 5662.9 | 2443.8 | 56.8% | [55.3%, 60.4%] |


### Protocol and limits

compression-only consumer with independent lock and release opt3/debug1 profile, same Rust 1.96 compiler and load sources for control/candidate. Each comparison uses twelve blocks with randomized order (seed 700), three warm-ups per sample and 10.000 resamples of the paired median for a 95% bootstrap interval. Includes construction, serialization, tracking conversion/union and destruction; excludes writing and validation. The measurements do not overlap with compilation, profiles or verifications started here. Shared host: the interval describes these samples, it does not guarantee behavior on other machines.

Percentages are not added across phases. The initial #702 attempt with insufficient reservation, discarded for CJK cost, is kept; the exact reservation and longer samples replace that evidence to accept the candidate. The log `702-unit.log` corresponds to an interrupted accidental invocation of the root checkout; only `702-unit-candidate.log` validates the candidate (868 PASS). The first #703 candidate showed a 7,8–9,1% regression on fractional coordinates: bulk formatting was restored in that fallback. Its first full suite was interrupted when the candidate was invalidated, before counting results; the log is kept as `703-initial-workspace-interrupted.log`. The initial #701 type-inference failures and a control binary permission failure are assembly faults, not functional regressions. The definitive logs are distinguished by their names and commands.

Allocations measured separately with Valgrind, without using its times as a benchmark: 104 documents per process (3 warm-ups + 100 measured + 1 output), including initialization/runtime. Control: 258.051 allocations, 113.583.724 cumulative requested bytes. Combined candidate: 168.611 allocations, 108.261.014 bytes in the final measurement (34,7% fewer calls, 4,7% fewer bytes). It is not RSS nor live peak. Both keep the same 544-byte runtime block at exit, with zero Memcheck errors. #701 adds a bitmap per set and storage padding; it is not presented as a memory reduction by itself.

### Test Quality (Kripteia)

Scans over the final sources: metrics 90/55 tests; text 99/38; encoding 85/35; flow 96/52; graphics 99/158; page 96/82; new set 100/1; new allocations test 90/1. The numbers are tests recognized by the scanner, not executions. The warnings about expected constants correspond to bytes/widths oracles; the low asserts/setup ratio warning on the counter does not recognize its calls to the helper with two assertions per case. The "does not call production" warnings in ops omit the test helper that calls `serialize_ops`; that call was traced. An `unwrap` in a test expectation fails when metrics are missing, it does not silently discard the error as the warning suggests. The score is not used to accept contracts. RED/GREEN retained for the assignments and the discriminating Unicode/negative-zero mutations.

### Security Analysis (Kripteia Security)

No findings in the eight scanned product files. The scanner lists four unsafe hooks of the test allocator: all delegate pointers, layouts and sizes to System, with no access to the block and with Cell TLS counters that do not allocate; manual review completed. The new product is safe Rust, it introduces no FFI nor dependencies. ASCII shift bounded to 0–127, hex indices 0–15, decimal buffer of 16 digits bounded to 2^53, capacity overflow and lock release before measuring were reviewed. Parser/OCR/cryptography/split are out of scope: their algorithms and boundaries do not change.

### Review findings

1. **Insufficient custom reservation corrected**: `src/text/mod.rs:158` — the UTF-16 initial reservation was fixed, which generated reallocations in CJK; the final measurement and the exact oracle replace the approval of the first attempt.
2. **Grouped fractional fallback**: `src/graphics/ops.rs:228` — the first #703's per-operand formatting was fixed, which added cost to the fractional fallback; the final measurement captures the residual cost and the integer benefit.
3. **Documentation consistent with the contract**: `src/text/mod.rs:196`, `src/text/encoding.rs:516` — inherited comments were fixed claiming to omit builtin tracking and productive use of the historical escapes helper; both contradicted the kept contracts.

No confirmed product defects remain within the reviewed scope; local acceptance is demonstrated, with CI/review/integration pending. Review and fixing ran in separate steps. No code outside the scope was modified. #690 stays open: the user cannot confirm the failing version now and asked to defer that investigation.

### Candidate-review metrics

Ten product/test files reviewed, three findings fixed and one performance tradeoff declared; no pending confirmed functional defect. The review modified no code during its inspection; the fixes were made afterwards as part of the authorized implementation. Exact sources in `accepted-source-hashes.json`; comparison binaries identified in `binary-hashes.json`. Full suite: 10.434 PASS / 0 FAIL / 71 existing ignored, including 221 documentation tests. Exit 0; product sources identical to those measured. Format and Clippy all-targets/internal-testing exit 0. Pending: CI and review/integration of the PR.

---

## Initial 5.4.1 diagnosis (historical)

## Executive summary

There is indeed additional headroom. The most concrete opportunity is eliminating the full metrics copies on every width query. In generation, the character registry, text preparation and operator formatting still weigh. These are opportunities after #661, whose optimizations are already integrated; repeating that work is not proposed.

Read-only review over `target/issue690-review`, HEAD `8a92dce443e743b385aad27bebf85ed03762b09c`, tree identical to `v5.4.1`. The previous root checkout and its local changes are preserved. The following code paths are relative to `target/issue690-review/oxidize-pdf-core`. Eleven product/test files in the generation and layout scope were inspected; parser, OCR, images, cryptography and split were not exhaustively audited.

No optimization has been implemented nor any improvement percentage demonstrated. The GitHub query returns seven open issues (#294, #581, #583, #642, #662, #663, #690), none applicable to these four findings. Their implementation is recorded as blocked for lack of their own issue, per AGENTS.md.

## Contracts and evidence

| Contract | Evidence and criterion for a future fix | State |
| --- | --- | --- |
| Widths and font resolution | `measure_text_with` uses `lookup`; `flow.rs:224,249` call it per word and line, `text_block.rs:57` per word. Preserve document precedence, global fallback, same-name substitution, widths and isolation between documents. | Copy and allocations demonstrated; fix pending |
| Full character registry | `TextContext::write` registers every character; `Document::add_page` unions by name. Custom registration can come later and match Helvetica. The regression `late_custom_registration_keeps_usage_from_both_contexts_and_pages` covers late registration from text/graphics. | Route inspected and profiled; alternative representation pending |
| Operator bytes and geometry | Keep encoding, escapes, UTF-16 hexadecimal, order, decimals, rounding and non-finite handling. The existing escape tests use independent expected bytes. | Inspection and six public outputs verified; candidate and mutations pending |
| Validity of measured documents | Six PDFs, 1/10/100 pages with/without compression: qpdf exit 0, exact counts and all Poppler lines identical to the expected generator. | Demonstrated; visual comparison not included |

Independent consumer: Rust 1.96.0, release opt-level 3/debug 1, no workspace LTO, `default-features=false`, `compression`. Own lock preserved: flate2 1.1.10/miniz_oxide 0.9.1. It is not a measurement of the binary built with the workspace lock. Shared host without frequency/scheduling control.

Twelve full blocks, six cases randomized per block (seed 1009): 72 samples and 8.880 timed documents. Includes construction, serialization and destruction; three warm-ups per sample. PDF writing and validation stay outside. These measurements did not overlap with the builds or profiles started in this review.

| Pages | With compression, µs/document | Without compression, µs/document |
| --- | ---: | ---: |
| 1 | 241,0 | 106,6 |
| 10 | 1.092,1 | 657,5 |
| 100 | 8.156,9 | 5.342,0 |

Medians of the same binary, not a before/after comparison. At ten pages the output takes 9.483 bytes compressed and 27.315 uncompressed: disabling compression implies a CPU/size tradeoff, not a free improvement. These figures neither replace nor recalibrate historical series.

Callgrind run separately, 100 ten-page documents plus warm-up and representative output. It measures instructions, not CPU time. The inclusive costs overlap and are not added: `TextContext::write` 35,38% compressed / 51,87% raw; `build_show_text_op` 9,37% / 13,76%; `serialize_ops` 18,73% / 27,56%. The reused compression accounts for 31,59% inclusive of the compressed profile, but its policy was already optimized in #661; modifying its defaults without new time/size curves is not proposed.

## Findings

1. **Full metrics copies per query**: `src/text/metrics.rs:286–308` returns `FontMetrics` by value, clones the custom `Arc` content and clones the standard table. Each word processed by layout pays the copy again. The public probe, after warm-up and excluding preparation/registration, measures 1.000 allocations and 4.624.000 requested bytes in 1.000 Helvetica queries; with a synthetic 10.000-character custom table it measures 1.000 allocations and 147.472.000 bytes. Fix: borrow the standard tables and keep the custom `Arc<FontMetrics>`, resolving once per layout operation when the substitution contract allows. Do not hold global locks during layout nor introduce a cache that mixes documents. The bytes are cumulative, not RSS/peak; the instrumented counter's times are not used as a benchmark.

2. **Hash per character, repeats included**: `src/text/mod.rs:262–269` extends a `HashSet<char>` with all the text of each call. The profile confirms relevant cost in `TextContext::write` and its insertions; that inclusive cost also contains encoding and operator construction, so it does not equal the possible tracking saving. Candidate solution: a compact set for ASCII with Unicode fallback, keeping union by name and materialization when the consumer needs it. Do not suppress the standard registry: it would break the late-registration/matching-custom-name contracts. Measure repetitive text and CJK, with union tests across pages and both contexts.

3. **Intermediate buffers and excessive capacity when preparing text**: `src/text/mod.rs:150–174`, `src/text/encoding.rs:48` and `:523` first build the WinAnsi vector and then another escaped vector with capacity `4 * len`; the first grows from `Vec::new`. The custom route additionally materializes a `Vec<u16>` and formats hexadecimal per unit. `build_show_text_op` weighs 9,37% inclusive in the compressed profile. Fix: emit encoding and escapes in a single buffer, reserve per a measured policy and iterate UTF-16 directly with a hexadecimal table. Keep substitutions, control bytes, non-BMP characters and exact escapes; check capacity/overflow for large inputs. The time and live-memory saving is still unmeasured.

4. **General number formatting per operator**: `src/graphics/ops.rs:197–226,317–345` still uses `write!/writeln!` for coordinates and other values. #661 optimized object-writer numbers, not this route. `serialize_ops` accounts for 18,73% inclusive compressed and 27,56% raw, including other serialization tasks. Candidate solution: a fast route for values exactly representable at the required precision with fallback to the current formatter, or an equivalent validated formatter. Preserve rounding, extreme values, negatives/zero, non-finites and per-operator precision; do not simply substitute shortest representation. Require exact byte and geometry comparison before attributing improvement.

## Test Quality (Kripteia)

The mandatory quality-review script ran on four files: `text/mod.rs` 99/100, 37 tests; `text/encoding.rs` 85/100, 35 tests; `text/metrics.rs` 90/100, 55 tests; `graphics/ops.rs` 90/100, 15 tests. Full logs in the evidence directory: 142 tests recognized by the scanner, not 142 tests executed.

Among the warnings are expected constants and a supposed absence of production calls. The inspection of the escapes/operators tests confirms real calls and constants useful as a bytes oracle; those warnings are not turned into defects. The current functional tests do not demonstrate an absence of allocations: a future copies regression must be detected with an isolated counter and fixed population. No product mutation nor full core suite/Clippy rerun was done during this performance review. The new validation executed is the consumer build, its public probes and the six external controls; it is not presented as approval of a future candidate.

## Security Analysis (Kripteia Security)

The four analyses finished with “No security issues found”. Manual inspection: preserve capacity limits, full Unicode, escapes and numeric sanitization; avoid invalidating references when replacing metrics or holding locks during prolonged work. The probe's allocator delegates pointers/layouts to `System`, only increments atomic counters and allocates nothing inside the hooks. There are no product, dependency, recovery-policy or security-guarantee changes. The scan does not certify security of the whole repository nor of solutions not yet implemented.

## Metrics

- Product/test files inspected in scope: 11; findings: 4.
- Product files modified: 0; release checkout clean at the end.
- Evidence: [2026-10-09-performance-review-evidence](2026-10-09-performance-review-evidence/), with samples, locks, sources, compressed profiles, logs and hashes.
- Reproduction: adapt only the manifest path to the identified checkout, place `probe.rs` in `src/main.rs`, compile `--release --locked --offline --bin writer-perf-probe` and run `run.py` in a new directory. For allocations: `metrics.rs` in `src/bin/metrics.rs`, compile with `--features alloc-count --bin metrics`. Callgrind commands and quantities are in the archived profiles/logs.
- Pending for implementation: their own open issues; paired candidate/control; contracts and regressions per change; visual comparison when emission/layout is affected; final review and CI. Recommended next step: borrowed metrics/Arc first, then text preparation and tracking; formatting after demonstrating numeric equivalence.
