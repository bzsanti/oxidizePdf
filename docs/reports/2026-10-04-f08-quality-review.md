# QR F08 — Type3, 2026-10-04

## Executive summary

Review finished with **six findings**; F08 is not ready for acceptance/integration. Scope: Type3 contracts and resolvers, CharProcs interpretation, metrics, tests and cross-check scripts of the two F08 increments. HEAD `a9c47deec7f805e73533032b9d26c7f7f4c95708`, branch `fix/issue-668-simple-encodings`, WIP preserved. Rust2021/MSRV1.88; default configuration compression/external-images. Issues#666/#675 confirmed OPEN.

The new #675 guard prevents direct-counter wrap and keeps255/legal restarts. The four product problems described below sit on routes already present before that guard; the QR of the F08 behavior discovers them, it does not attribute them to the five lines of the last patch. Two additional findings affect the strength of tests/evidence. No corrections were applied during this QR.

## Contracts and evidence

| Contract | Consumer and adversarial case | Evidence / status |
|---|---|---|
| The indirect form of an Encoding keeps its meaning | Type3Font/ResolvedFontResource; Differences `[65 /B]` direct vs reference | Demonstrated: direct B, indirect A; TextExtractor keeps BB in both. Both modes |
| A missing CharProc does not invent metadata from another encoding | ResolvedFontResource; code65→fi, Widths500, absent program | Demonstrated: glyph=None, but decode_glyphs returns A/advance0; Widths null is also accepted there |
| Metrics delivered to consumers are finite or an explicit error | Finite decimal matrix10^307; d0 with decimal10^40 | Demonstrated: advance=inf and procedure_width=(inf,0), respectively, strict mode too |
| Effective per-font resource limit |128 codes share one2048-operation program | Demonstrated:13,971 PDF bytes,20,971,520 bytes of retained vector capacity,128 distinct buffers |
| Operation preservation, not just count | Throwaway copy changes rectangle/fill to moveto/stroke | Demonstrated: control8/8 and perturbation8/8; it does not prove a product-branch mutation |
| External discrepancy limited to the known one | Copy of the script changes fractional width125.5→250.5 | Demonstrated: B moves to102.5 against the expected101.255, the script exits0 |
| #675 guard and normal contracts | Five existing targets, including #509/#513/#573 |46/46 PASS; Clippy and format pass. It does not neutralize the earlier counterexamples |

Reproducible evidence in `2026-10-04-f08-qr-evidence/`: probe source/log, measured capacities, controls/perturbations, test results, Clippy, format and the six Kripteia scans. Auxiliary binaries and PDFs in target. No corpus is recalibrated; the corpus is not rerun for this review without product changes.

## Findings

1. **An indirect Encoding loses its overrides and can bypass rejections.** `oxidize-pdf-core/src/fonts/type3.rs:251` and `:266`: BaseEncoding is read as a direct name and Differences as a direct array; their references are not resolved. The indirect-diffs probe resolves code65 as A instead of B while TextExtractor returns BB. An indirect BaseEncoding `/BogusEncoding` is treated as StandardEncoding instead of receiving the rejection its direct equivalent gets. Fix: pass the document into name resolution, resolve BaseEncoding/Differences and their elements, and distinguish absent from wrong type/failed reference. Add direct/indirect pairs valid and invalid, plus unresolved references; the #675 guard must also be reachable through that route.

2. **A missing program erases metadata and skips validations.** `oxidize-pdf-core/src/fonts/type3.rs:100`, `:119` and `oxidize-pdf-core/src/fonts/resolved.rs:178`: codes without CharProc are skipped before reading their widths; the resolver then rebuilds both names and widths exclusively from available glyphs. For code65→fi and Widths500 it delivers Unicode A and advance0. Replacing Widths with null in that position also produces no error. This differs from the documented glyph=None behavior that allows fallback: success is being fabricated with foreign metadata. Fix: validate and preserve encoding/Widths per code regardless of the program; expose the missing drawing without silently substituting Unicode/advance, or return an explicitly unresolved result if that is the agreed policy. Tests with CharProc present/absent and Widths valid/invalid.

3. **Infinities are delivered as valid metrics.** `oxidize-pdf-core/src/parser/content.rs:586`, `:1008` and `oxidize-pdf-core/src/fonts/resolved.rs:179`: parse::<f32> accepts a large decimal as infinite, and the FontMatrix/Widths products do not check finiteness either. The probes use finite decimal numbers, with no exponential notation nor Rust-object injection:10^40 in d0 yields procedure_width inf and10^307 in FontMatrix yields advance inf. Fix: check representability/finiteness when parsing operands and after normalizing metrics, with a contextual error in the API that validates the program; define explicit recovery for tolerant extraction. Add controls of acceptable large finite values and overflows, without silently turning them into zero.

4. **The per-CharProc limit does not prevent memory amplification via aliases.** `oxidize-pdf-core/src/fonts/type3.rs:95`, `:108`, `:114`: each code is decoded/parsed and retains another vector, even when all point to the same program. With1/32/128 aliases, the retained operation capacity grows163,840/5,242,880/20,971,520 bytes; the PDFs weigh13,080/13,298/13,971 bytes. It is not an RSS estimate nor a memory peak: only the live capacity of those vectors, excluding other costs. The code space is limited to256, but there is no cumulative operation/memory budget per font;8MiB per stream does not limit that amplification. Fix: a cumulative budget verified before expanding/retaining each program, and reuse of the parsed shared CharProcs where the API allows, preserving compatibility. Test repeated aliases and distinct programs against the global limit.

5. **The operation-preservation contract only checks their quantity.** `oxidize-pdf-core/tests/text_type3_program_boundary_contract_test.rs:57`: `operations.len()==2` does not verify Rectangle/Fill nor their operands/order. The battery copy that changes `0 0 400 600 re f` to `1 1 m S` still passes8/8. It is a fixture perturbation demonstrating the absence of an operations oracle, not a executed parser mutation. Fix: compare expected variants and operands in order and separate the drawing oracle from the advance one; add a perturbation that fails on that specific assertion.

6. **The external fractional case excludes any deviation, not only the documented one.** `docs/reports/2026-10-04-issue-666-type3-program-evidence/readers.py:14`: the condition omits every assertion when name=fractional. A copy with width250.5 and expectation101.255 exits correctly even when MuPDF places B at102.5; the same false flag would hide any other drift. Fix: keep the mathematical expectation and separately require the specific result of the known discrepancy101.25 for the pinned version, failing on other results or unreviewed version changes. This does not demand accepting the quantization as a product oracle nor widening tolerances.

## Test quality (Kripteia)

Real executions: Type3 product98/4 tests; Resolved100/0 tests detected; content parser88/93; FontMatrix battery96/10; program battery99/8; Python script100/0 tests detected. The100/0 results do not demonstrate coverage. The helpers-without-product-call warnings are verified false positives: the helpers invoke PdfReader/TextExtractor. The assert-ratio warnings are judged by what they observe; in finding5 a concrete weakness does exist, even though the score is high.

The46 focused tests and Clippy pass. The new probes have not become regressions of the reviewed tree; they are read-only reproductions. Operation control/perturbation8/8 and the external script exit0 document two false negatives. The direct #675 guard keeps the prior RED/GREEN and the existing positive controls pass in this review.

## Security analysis (Kripteia Security)

Both analyses were executed across the six stated scopes, with no Security alerts. Manual inspection detected resource amplification and infinity propagation the scanner did not flag. No new unsafe/FFI, secrets, network nor external execution in the Type3 fix; the evidence scripts run local tools via argument lists. Decoded sizes are limited per stream, but this does not solve the cumulative font budget of finding4. The process was not subjected to real memory exhaustion.

## Metrics

- Files reviewed:16, with consumer/parser regions delimited in summary.json; it is not a full-repository review.
- Total findings:6.
- Product/tests/oracle files modified by the review:0; fingerprints verified at closure.
- Pending verifications: fixes and their regressions; aggregated limits under load after the fix; review of other affected subtypes if the shared tokenizer changes. CI and integration are not part of this QR.

The next implementation must link the defects to specific issues before fixing, creating the missing ones without turning that step into waiting on the user. #666 covers the two evidence improvements; the resolver/resource defects need their issues delimited. This review neither activates nor leaves a half-done fix.

## Corrective tracking

The six historical findings above were fixed and validated locally under #679/#666; see [fixes and evidence](2026-10-04-f08-fixes.md). CI/integration pending. This report keeps the reproductions of the reviewed candidate.
