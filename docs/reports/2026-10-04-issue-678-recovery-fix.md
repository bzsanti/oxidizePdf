# #678 — text code recovery

Issue: #678 — fix(text): preserve undecodable character boundaries during text recovery — https://github.com/bzsanti/oxidizePdf/issues/678.

## Change and contract

The silent loss reproduced during #666 is fixed. Tolerant extraction returns U+FFFD per undecodable code or incomplete tail, keeps the healthy text and does not combine bytes from distinct Tj/TJ strings. The policy applies with both ParseOptions configurations; no strict extraction exception is added. ResolvedFontResource keeps its rejection of truncated codes.

- `extraction_cmap.rs::decode_with_cmap`: a failure consumes the full code per codespace, or the partial tail, and adds U+FFFD. It could previously omit bytes or reinterpret a suffix as another character: `41814141` produced `AAA` instead of `A�A`. The existing recovery of simple maps with one-byte bfchar and a wrong two-byte codespace is kept; successful explicit mappings keep their precedence.
- `decode_via_encoding_cmap`: rejects the incomplete code for recovery before consulting mappings; it does not trim its length to turn it into a valid smaller code.
- `decode_with_cid_table`: keeps CID0 as empty and marks the final odd byte, even after CID0.
- `encoding_cmap.rs::decode_utf16be`: marks the final odd byte of the recovery for non-vendorized Uni* names. The previous test that required dropping it is explicitly changed to the #678 contract; this is not a corpus recalibration.

The walk advances at least one byte and range access is checked before indexing. The ordinary mappings path keeps its lookups; the additional codespace walk only runs after a failure. The public API nor the renderer change.

## Regression evidence

`text_recovery_boundary_contract_test.rs` contains eight public tests. Initial RED: 1 PASS/4 FAIL. The Encoding CMap alias and the UTF16 fallback were added; the latter obtained 6 PASS/1 FAIL before its correction. Final GREEN: 8/8. An additional test detected and fixed the two-byte consumption during recovery of simple fonts with a wrong codespace (7 PASS/1 FAIL before adjusting the recovery width). All partial prefixes of 2–4 byte codes are tested, unmapped code with a mapped suffix, separated Tj/TJ strings, complete codes, empty, Identity/Adobe-Japan1, CID0 and non-BMP Unicode.

The original public probe is recompiled: 14 final results in `public-probe-final.log`, with `A�` for partial tails and unmapped codes, `�` for the isolated tail and `A��` for two distinct partial strings. The full control still gives ABCD. The prior RED evidence is not altered.

## Validation

Single final execution: **7157 PASS/0 FAIL/3 pre-existing skipped, 34 targets**. Library 6800, contracts 246, other regressions 39 and differential 72.

Final results and commands: `2026-10-04-text-recovery-evidence/summary.json` and associated logs. The validation.log, final-contracts.log and corpus-final.log executions are intermediate; the complete final validation uses `final-validation.log`, after updating the UTF16 test and fixing simple-font compatibility. The intermediate aggregate is not presented as green.

Clippy, format, traceability and diff-check are executed. The prior oracles and PDFs are preserved; hashes document the scope. Neither the corpus baseline nor its threshold is modified.

## Test and security review

Kripteia of the new target: 85/8 tests; Security without alerts. The “no production code” notices are false positives of the analysis of the `recovered` helper; the real route is PdfReader→TextExtractor. “Only happy path” also fails to describe the inputs: they are truncated tails, invalid aliases and unmapped codes that recover successfully by contract. The assert/fixture proportion does not measure the loop cases. Additional scans of both decoders are kept in `kripteia-{decoder,encoding}.log`; they do not replace manual inspection nor the executed results.

## Status

The local fix is tracked in TASKS.md. #678 stays open for review/integration; #666 keeps the rest of the matrix pending. The user instruction is incorporated: upon a reproduced failure, create/link the necessary issue and fix it on the spot.

## Final corpus

```text
differential fusion gate [t3-stress]: compared=1695 skipped=107 fusions=276 candidates=211815 rate=0.001303 content_coverage=0.9728
differential order gate [t3-stress]: compared=1060 skipped=742 pop_words=594863 common=583048 misplaced=98087 misplaced_rate=0.164890 transposed=86272 transposed_rate=0.147967 fidelity_micro=0.8520 median=1.0000 p10=0.8250 docs_below_0.95=213 alignment_coverage=0.9801 content_coverage=0.9942
differential order gate [t3-stress-reading-order]: compared=1060 skipped=742 pop_words=594863 common=583048 misplaced=82512 misplaced_rate=0.138708 transposed=70697 transposed_rate=0.121254 fidelity_micro=0.8787 median=1.0000 p10=0.8657 docs_below_0.95=198 alignment_coverage=0.9801 content_coverage=0.9942
```

The order figures change relative to the prior QR (0.185675/0.159549; 594837 words), with a population of 1060 PDFs. No per-document equivalence nor general semantic improvement is claimed; the gates pass without recalibration.
