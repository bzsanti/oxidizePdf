# Fixes for the 13 QR findings of #666 — 2026-10-04

## Executive summary

All 13 findings of the [QR](2026-10-04-issue-666-quality-review.md) are fixed locally. The functional fixes share resolution between consumers; the tests observe the previously missing results; compatibility of the previous enum's exhaustive matches is preserved. The general #666 matrix is not closed and no remote CI or integration is claimed.

Base: `a9c47deec7f805e73533032b9d26c7f7f4c95708`, branch `fix/issue-668-simple-encodings`, with the pre-existing WIP preserved. Issues #666, #671, #673, #674 and #676 confirmed OPEN before implementing. Evidence and commands: [corrections directory](2026-10-04-issue-666-qr-fixes-evidence/).

## Contracts and evidence

| Check | Result |
|---|---|
| Original probes converted into integration, separating CFF and the dictionary KR parent | Before: 1 PASS / 11 FAIL; after: 12 PASS. Widened to 15 contracts, all pass. |
| Cycles in inline/indirect fonts, page/Form, strict/lenient and an acyclic control | Strict returns the UseCMap error; lenient keeps child X; valid controls keep X. |
| Transformations guards | Control: 9 PASS. Injecting NaN after extraction: 9 FAIL; before the fix all nine passed. |
| GID observation | Control: 6 PASS. Replacing the resulting GID with the CID: the stream and remap contracts fail; Identity still passes. This is an injection into the test copy after calling the real consumer, not a mutated build of the product. |
| FD selection | Parser control with four real programs: PASS. Copy of `parse_fd_select` forced to FD0: FAIL. The original module is not modified for this mutation. |
| Adobe provenance | The same input altered by the QR is now rejected before writing. Original sources reproduce identical Rust and three artifacts of the CJK oracle. |
| Compatibility | The integration test compiles an exhaustive match over the four original variants; Adobe-KR is resolved through the new API. |

The vertical expectations of two old tests were corrected to the normative value of the absent DW2, `w1y=-1000`. Fonts, PDF inputs and Adobe tables were preserved: the tests previously confused the horizontal DW with the vertical advance. The independent test with W=544 and W2=-1200 already demonstrated this divergence in the QR.

## Findings

1. **Type1 and inert procedures — fixed (#674).** `oxidize-pdf-core/src/text/intrinsic_encoding.rs:35` distinguishes procedures, literal dictionaries and begin/end scopes when locating the Encoding. The real BA fixture stays BA when an unexecuted procedure is added; additional controls cover comments, strings, nesting and FontInfo. The reader remains static and does not execute arbitrary PostScript.

2. **UseCMap inheritance in the consumer — fixed (#671).** `oxidize-pdf-core/src/fonts/resolved.rs:518` and `:546` use the same resolvers as extraction, with an 8 MiB stream limit and depth 16. The nine existing UseCMap functional contracts also check Unicode and advance through ResolvedFontResource, including child shadowing, strings and nominal parents.

3. **Discarded strict errors — fixed (#671).** `oxidize-pdf-core/src/text/extraction.rs`, `cache_fonts_from_resources`, propagates the error in strict and records recovery in lenient. The inline and indirect entries and the Form resources share this boundary. The 16 scenarios of the public control pass.

4. **Inherited KR/Korea1 alias — fixed (#676).** `oxidize-pdf-core/src/text/cmap.rs:496` selects KR independently. Both the operator and the dictionary produce 一 for CID14238; the explicit ToUnicode precedence remains covered by the CJK battery.

5. **Indirect CIDSystemInfo and Registry — fixed (#676).** `oxidize-pdf-core/src/text/extraction_cmap.rs:18` centralizes dictionary resolution and indirect strings and requires the Adobe Registry. Both consumers use this helper. Indirect UniJIS extraction now yields á without the spurious space; the consumer's private/indirect registry controls still pass.

6. **Intrinsic encoding in ResolvedFontResource — fixed (#674).** `oxidize-pdf-core/src/fonts/resolved.rs` incorporates the shared FontFile/FontFile3 reader and applies ToUnicode, Differences and the intrinsic base in that order. Complete and subset PFB/CFF, with their explicit variants, are verified against the 16 frozen cases of the Type1 manifest.

7. **Consumer vertical advance — fixed (#673).** `oxidize-pdf-core/src/fonts/resolved.rs:364` uses W2/DW2 through the shared parser. Both the difference between horizontal width and vertical advance and the -1000 default are verified. The API is not changed to expose drawing displacements: `advance` still represents the advance, not the outline origin.

8. **NaN accepted by tests — fixed (#666).** `oxidize-pdf-core/tests/text_transform_contract_test.rs:39` requires finite coordinates before comparing tolerances. The mutation demonstrates that the nine guards now fail.

9. **Public exhaustive enum — fixed (#676).** `oxidize-pdf-core/src/text/cid_to_unicode.rs` keeps `CidCollection` with its four original variants. The new `AdobeCidCollection` is non-exhaustive and contains the five collections; the internal consumers use this API. The legacy method `from_ordering("KR")` returns None to avoid the wrong alias; this behavior correction and the migration are documented. Preserving the wrong KR semantics is not promised.

10. **Generation without verified provenance — fixed (#666/#676).** `tools/generate_adobe_pdf_cid_tables.py:78` and `tools/generate_text_cjk_oracles.py:52` verify the revisions and hashes pinned in `tools/adobe_cjk_source_pins.json` before generating. Three tests cover rejection without overwriting and consistency with independent provenance. Regeneration with the original files remains identical.

11. **GID/FD coverage declared without being observed — fixed (#666).** `oxidize-pdf-core/tests/text_composite_font_contract_test.rs:51` checks the consumer's CIDs and GIDs for Identity, stream and remap, complete/subset. `oxidize-pdf-core/src/text/fonts/cff/dict.rs:445` exercises a real FDSelect0/3 and the two Font DICTs. The names and F09/F10 distinguish these selection observations from outline selection by a renderer, which remains outside what these tests prove. The two mutations discriminate the paths.

12. **Documentation with stale results — fixed (#666).** `oxidize-pdf-core/tests/fixtures/text_contracts/README.md:32` links the current validation and labels the old figures as historical; the tooling README does the same. The matrix is kept partial and oracles are not replaced with product outputs.

13. **Comments on the wrong functions — fixed (#666).** `oxidize-pdf-core/src/text/extraction.rs` assigns each block to `cache_page_font`, `advance_text_pen`, `is_vertical_font`, `cids_for_codes` and `calculate_text_width_from_codes`, separating cache, mode detection, lookup and advance units.

## Joint validation

Consolidated result: **7134 PASS / 0 FAIL / 3 pre-existing skipped**, 31 targets, plus **16 Python unittests**. It is not a run of the entire workspace.

The initial aggregate run (`validation.log`) finished with 7132 PASS and two failing old vertical expectations. After correcting only those assertions, their two targets were repeated: **27/27 PASS**, in `vertical-consumer-final.log`. The other 29 targets —7107 PASS/3 skipped— correspond to the same product code, which did not change after that run. The consolidated result neither hides nor rewrites the initial log.

Library Clippy and all tests, the later Clippy of the two adjusted targets, format, traceability and diff-check pass. The Python tests and regeneration were repeated after the generator's final adjustment. Mutation evidence with separate controls in `mutations.json`.

Corpus: **72/72 differential tests**. Merges: 1695 PDFs, 276/211815, identical to the previous increment. Order: 1060 PDFs versus 1058 before; rates 0.185675 and 0.159549 versus 0.185646 and 0.159521. Both gates pass their baselines, without recalibrating them. The population changed: no per-PDF textual equivalence nor a causal ordering improvement is claimed. The logs keep diagnostics and denominators.

## Test quality (Kripteia)

Both analyses ran over the 12 affected scopes; the generator was repeated after its final adjustment. Text: **92/864 tests/48 files**; QR suite: **94/15**; composites: **100/6**; transformations: **72/9**; UseCMap: **91/10**; CID: **97/9**. The two final CJK and consumer targets are added to the inventory.

The transformations score does not increase from fixing NaN: the scanner still penalizes wrappers, although the mutations now demonstrate the guard. Python and the resolved implementation file detect zero tests; their scores do not represent coverage. The 16 Python unittests and the real consumers ran separately.

## Security analysis (Kripteia Security)

The 12 final runs emit no alerts: `No security issues found.` Manual inspection of strict errors, shared bounds, absence of PostScript execution and verification of generation inputs. No dependencies or unsafe/FFI are introduced. A clean scan is not turned into a guarantee: there was no prolonged fuzzing nor memory-pressure measurement on maximal chains.

## Metrics and pending scope

- Findings fixed: **13/13**.
- New integration regressions: **15**; two additional internal tests, plus widened guards in existing batteries and three Python tests.
- Product and tests modified only within the authorized scope; Adobe oracles and pre-existing PDFs preserved. The new derived Type1 fixture is documented separately.
- Source compatibility of the previous enum preserved; the KR semantic correction is documented.
- Pending for #666: C07/F07/F08 and the rest of the matrix, review/integration and remote CI. Fixing the FD-coverage finding is not equivalent to implementing a CFF renderer.
- No commits, PRs, merges, releases or remote issue closures.
