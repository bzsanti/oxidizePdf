# Review correction #651 / #649

## Executive summary

Author's review over 857c780 plus the detector redesign. The tracking discount requires zero widths verifiable per source code (Type1/TrueType) or CID (Type0). The presence of a Unicode space does not activate it. The public pipeline and the excess comparison against tj_space_threshold are preserved. The exact source is identified in the manifest adjacent to the evidence directory.

## Contracts and evidence

RED over the previous detector: 6 failures / 7 controls; metric defects, Tc, absence of a literal space, larger gap, and CIDs different from codes and Unicode. Final GREEN: 16 #649 regressions and 16 #458 pass. The three original positive fixtures now declare zero Widths; they check the exact content. The controls use regular Helvetica or positive Widths and keep I as I. Type0 uses both Identity-H and a code->CID CMap with W indexed by CID, distinct from Unicode. The test without a literal space returns Test; the larger gap AB CD E. Library: 6780 pass/3 skipped. Corpus: 34 fusion and 38 order pass; baselines unchanged. Focused Clippy passes. The full workspace was not repeated.

The detector requires single-glyph strings alternating with positive advances, at least two repeated adjustments, and a strict majority within 0.05 em of the minimum. One larger gap does not invalidate that majority: only its excess generates a space. Non-zero Tc/Tw, absent/positive metrics, a single adjustment, ambiguous advances, multi-glyph strings, and leading/trailing kerns keep the ordinary rule. These are documented deliberate limitations, not a universal guarantee of linguistic reconstruction. Tracking inference remains a heuristic, now conditioned by real metrics.

## Findings

1. Normal-word fusion fixed: the width of every glyph is verified before inferring tracking. Includes a control with positive Widths.
2. Word without a literal space and real gap with an outlier fixed; a Unicode space nor a 90%-of-all-adjustments cluster are no longer demanded.
3. Misleading fixtures fixed with real Widths/W and a non-identity CMap; the public options document the exception. TASKS and CHANGELOG updated.
4. The issue's executable reproduction links to these tests and the real command; the historical proposal is marked as replaced.

No confirmed pending defects within this scope. Support is not extended to vertical writing nor are advances inferred from unknown fonts.

## Test quality (Kripteia)

extraction.rs: 89/100, 92 tests detected. #649 regression: 96/100, 16 tests. The happy-path notices do not substitute the metric controls nor RED/GREEN; the output literals are independent oracles. The product was not modified to raise the score. Three assertions were strengthened to exact equality at the end; the 32 regressions were repeated over those assertions.

## Security analysis (Kripteia Security)

Both analyses: No security issues found. No new unsafe, FFI, network or secrets. Discount limited to explicit metrics; fallback on uncertainty. The adjustment vector, the sorting, and the extra Unicode decoding are removed. Two linear traversals; Type0 reuses the existing code/CID resolution. Output limits remain in append_bounded; no global memory budget nor a general PDF validation is asserted.

## Metrics

- Direct code files reviewed: 2.
- Validation: 32 focused + 6780 library + 72 differential; zero failures.
- Final validation of the stricter tests: 32/32; product identical across the corpus.
- Pending: CI of the new commit; integration not executed.
