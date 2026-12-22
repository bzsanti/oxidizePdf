# Correction review #650 / #648

## Executive summary

Author review over fa4f944 plus the perpendicular correction. The PR's approach
is kept: reduce the TJ threshold only after a significant perpendicular
displacement. The guard now uses abs(det(M))/hypot(M.a,M.b),
in the same frame as pen_delta; the parallel shear component does not
inflate it. Exact sources: adjacent correction-evidence/source.json.

## Contracts and evidence

Prior RED: the same 4 pt horizontal and 1.05 pt vertical separation produced
alpha beta without shear and alphabeta with CTM [1 0 0.5 1 0 0]. GREEN: both return
alpha beta. Public regressions: 11 of #648 and 16 of #458 pass. Rotation,
scale, jitter, adjacent superscript, font change and line break remain
covered. Library: 6780 pass, 3 skipped. Corpus: 34 merge and 38 order
pass, with 1695/1058 PDFs compared. Thresholds/baselines unchanged.
Focused Clippy and format pass. The full workspace was not re-run.

## Findings

1. Projection discrepancy in extraction.rs fixed and covered by the
   public counterexample. Non-finite/degenerate matrices keep the existing
   fallback; the contract for invalid matrices is not expanded here.
2. TASKS and CHANGELOG updated. The executable reproduction of the issue is
   linked to the public tests; Td is measured from the line origin. Publication
   and CI are verified separately; this report accredits local validation.

No confirmed failures remain pending within the scope of this correction.

## Test quality (Kripteia)

extraction.rs: 89/100, 92 tests detected. Regression #648: 100/100, 11 tests.
The score does not prove geometry: the discriminating evidence is the RED/GREEN
with shear. The literal strings are appropriate independent oracles.

## Security analysis (Kripteia Security)

Both analyses: No security issues found. No new unsafe, FFI, network nor external
access; constant computation over the text state. It does not change the limits nor
the error handling. A non-finite division falls into the explicit fallback.

## Metrics

- Direct code files reviewed: 2.
- Product correction: vertical guard projection; no other new routes.
- Validation: 27 focused + 6780 library + 72 differential; zero failures.
- Pending: CI of the new commit; integration not executed.
