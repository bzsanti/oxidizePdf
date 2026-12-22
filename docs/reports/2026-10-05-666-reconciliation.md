# #666 — reconciliation of pending items and closure of F01–F06

## Executive summary

#666 confirmed OPEN on 2026-10-05. The local review of F01–F06 and of the shared contract E07 is closed. Existing implementations are not redone and new results are not attributed to historical reports. One gap in the Standard14 tests is fixed; no product file changes in this increment. The matrix moves from 18 to 25 locally validated rows, out of 46. 21 rows remain to be closed; they are matrix contracts, not 21 new phases nor 21 pending implementations.

## Contracts and evidence

F01–F05: `text_standard14_metrics_contract_test` covers 224 PDFs, 14 fonts with implicit/explicit widths and 196 font changes with return; `text_spacing_contract_test` covers absence/zero/non-zero and recovery; `text_encoding_contract_test` covers the complete tables, including Symbol and Zapf. External AFM sources and reading/mutation tests: `2026-10-03-issue-666-standard14-output-review.md` and contiguous evidence. The Zapf geometries with explicit ToUnicode do not replace the embedded encoding contract, which is verified separately. Fonts, PDFs and oracles remain identical.

F06/E07: `text_type1_intrinsic_contract_test` keeps 16 PDFs of complete/subset PFB/CFF, reassigned names, four precedences and advances; the embedded/expert tests complement the variants. The two initially red tests from the Type1 report were corrected under #674. The later inert-procedure and resolved-consumer findings were fixed and validated in `2026-10-04-issue-666-qr-fixes.md`; `text_qr_regression_contract_test` tests the 16 cases per resolved consumer and the inert procedure. The reader remains static/bounded: it does not execute computed PostScript. That pre-existing limitation is not presented as support for a full interpreter. The TrueType policies already closed in F07 do not block F06.

Current validation: **79 PASS/0 FAIL/0 ignored**, seven targets. Clippy with denied warnings and format pass. The corpus is not repeated: the product is identical to the one validated by F10 (7248/0/3, corpus included). Evidence of this increment in `2026-10-05-666-reconciliation-evidence/`; hashes and comparison with the F10 snapshot included. The external controls and six Standard14/Type1 input mutations are prior evidence, not new executions.

## Findings

1. **Standard14 accepted NaN coordinates:** `oxidize-pdf-core/tests/text_standard14_metrics_contract_test.rs:55`. The predicate `abs()>tolerance` does not detect NaN. Finiteness of x/y is now demanded before the tolerance. Probe over copies of the real test: both controls pass; NaN passed before and fails after with a coordinate diagnostic. It is a defect of the test guard; no NaN produced by the extractor was observed.
2. **Historical states presented as current pending:** `oxidize-pdf-core/tests/fixtures/text_contracts/coverage.json`. F01–F06/E07 still included RED or already-corrected work and mixed local closure with global CI. Only the seven contrasted rows are updated, keeping the historical reports and the integration pendings explicit.

## Pending items, in closure order

The next action is E08/E09. The following rows stay open until their own reconciliation and validation; this list distinguishes work to review from demonstrably absent implementation. It is not promised that code must be added for every row.

| Rows | Existing evidence | Verifiable action to close |
|---|---|---|
| E08, E09 | Differences and precedence; wrap corrected; CMap recovery | Review invalid names and malformed Unicode targets, including surrogates; contrast both consumers and set tests/policy where missing. |
| C01 | F09/F10 H/V with/without ToUnicode; non-Unicode codes and queues | Reconcile these tests with the Identity row and close its specific review; the ToUnicode-absence pending already has evidence. |
| C02–C06 | 117 Adobe samples, five collections, KR inheritance and corrected consumers | Contrast per family H/V, revision/supplement and bounds; complete only demonstrated gaps and run the QR of these rows. |
| C07 | UseCMap, notdef, 1–4 bytes and recovery #678 | Reconcile bounds, cycles, priority and strict/lenient errors per consumer; keep the documented MuPDF discrepancies without counting them as matches. |
| C08 | F09/F10 private recovery; indirect Registry corrected | Resolve Registry/Ordering/Supplement compatibility between CMap and font and test their bounds; the already-closed Unicode recovery is not enough. |
| U06 | CJK samples and recovery policies | Link the closure to C02–C06 and verify the H/V repertoire; do not attribute shaping to decoding. |
| U07 | Non-BMP, ligatures and valid combining marks | Reconcile invalid cases of E09, preserve sequences without normalization and close the contract QR. |
| S01 | Standard14/Type3/CID, zero/non-zero/absent | Contrast invalid metrics per subtype and consumer against the existing corrections; add only combinations without a discriminating test. |
| S02, S05 | TJ/Tz and vertical #672/#673; state changes | Review coverage of signs, scales, outliers and text-state transitions with observable geometric values. |
| S03, S04 | Tracking and recovery with space and threshold controls | Contrast literal/ToUnicode/implicit spaces, initial/final adjustments and eligibility; demonstrate access to each pending guard. |
| S06 | Rotation, shear, scale and Forms; NaN guard corrected | Reconcile font/transformation combinations and external validation of the advance; close the review without assuming an unbounded Cartesian product. |
| S07 | 196 Standard14 changes, BT/ET, q/Q and nested Forms | Contrast resource and state isolation/restoration across operators/Forms; complete the concrete cases that are missing. |
| S08 | Program/map bounds F07–F10 and recovery | Consolidate a policy table per mode/API, without confusing renderer errors with valid metadata extraction. |
| S09 | Per-page/document APIs and font subtypes | Complete output equivalence with mixed Forms and shadowed resources; compare content and positions, not only quantities. |

After the local closure of these rows: a transversal review and discriminating controls; the final corpus with substitution and lost-content metrics per the plan, plus merges/order; verify the real scope of those metrics before taking them for granted. Only then does CI start, including supported configurations, MSRV and platforms. Later integration requires its own scope/authorization; no merge or release is done in this work. There is no F11 and no new numbering is introduced.

## Test quality (Kripteia)

Both analyses repeated in Standard14, Type1 and the intrinsic reader. Standard14: 100/100, 7 tests; Type1: 88/100, 10 tests; intrinsic reader: 94/100, 7 tests. Exact results in the three logs; the helpers reach the real extractor and the constants are deliberate oracles. The NaN probe contributes a discrimination the scanner does not guarantee. The external evidence and historical mutations keep their date and scope.

## Security analysis (Kripteia Security)

No automatic alerts in the three scopes. The 512KiB limit of the Type1 reader is kept, parsing without PostScript execution and the existing CFF bounds controls. No product or dependency changes; probe copies under target, without altering frozen programs or fonts.

## Metrics

Seven rows reconciled; 79 tests pass. Two findings corrected (test guard and tracking). Review of three main targets and the intrinsic reader, common consumers and five historical reports. CI/integration remain globally pending. E08/E09 not started in this increment.
