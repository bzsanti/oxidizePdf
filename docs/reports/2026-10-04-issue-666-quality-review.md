# Quality review of the WIP #666 — 2026-10-04

## Executive summary

Review finished; the candidate is not yet ready for integration. 13 findings identified: divergences between consumers, loss of errors, an incorrect Type1 read, test gaps, public compatibility and documentation. No corrections have been applied.

Tree reviewed: branch `fix/issue-668-simple-encodings`, HEAD `a9c47deec7f805e73533032b9d26c7f7f4c95708`, with accumulated local changes from #666 and #671–#676. The issues were confirmed OPEN on GitHub during the review. The scope covers extraction, CMaps, resolved fonts, intrinsic encoding, metrics, generated tables, batteries and contract generators. Unrelated changes from #620/#639 and OmniDocBench examples are excluded. Consumer defects that already existed are presented as gaps of the accumulated candidate, without attributing all of them to the latest increment.

Two passes were performed: contract reconstruction and counterexamples, followed by implementation, consumer and assertion inspection. The probes are independent copies; the original product, tests and fixtures remain intact. [Full evidence](2026-10-04-issue-666-qr-evidence/) and [fingerprints of the reviewed tree](2026-10-04-issue-666-qr-evidence/source-hashes.json).

## Contracts and evidence

| Contract and source | Producer → consumer / input | Evidence and status |
|---|---|---|
| Inherit Encoding/ToUnicode before resolving codes; independent UseCMap fixtures | CMap and stream dictionary → `ResolvedFontResource::from_page/decode_glyphs` | Flat control green; three inherited forms red. Demonstrated in `probe.log`. |
| Reject UseCMap cycle in strict mode; contract from #671 | Font resolution → `PdfDocument::extract_text`, `ParseOptions::strict()` | Returns text `A` successfully after losing the font error. Demonstrated. Validating the future fix is still missing. |
| KR and Korea1 are distinct collections; Adobe sample pinned CID14238→U+4E00 | Nominal parent CMap → public extractor | Operator `usecmap` produces `쑑`, expected `一`. Demonstrated. The second loop variant, dictionary, was not run after the first failure. |
| Indirect reference preserves CIDSystemInfo | PDF dictionary → extraction with UniJIS | Produces a spurious space before `á`. Demonstrated. The resolved consumer already has positive indirect-reference controls in its existing battery. |
| Static Encoding executed from the Type1 program; FontTools and MuPDF | FontFile → intrinsic reader → public extractor | Adding an unexecuted procedure changes BA→AB. Qpdf accepts the structure; FontTools gives B,A and MuPDF BA. Poppler gives AB: external disagreement recorded, no invented consensus. |
| Intrinsic base without PDF Encoding; PFB fixture with B,A | Program → `ResolvedFontResource::decode_glyphs` | Returns A,B. Demonstrated for PFB; CFF shares the fallback by inspection, but the loop stopped before executing it. |
| Vertical advance W2/DW2 in glyph units | PDF metrics → `DecodedGlyph.advance` | Vertical mode recognized, returns W=544 instead of W2=-1200. Demonstrated. |
| Finite coordinates close to the oracle | Real extractor → transformations helper | Post-extraction mutation replaces x/y with NaN; the nine tests stay green. Demonstrated over a copy of the tests. |
| GID/FD selection observable in batteries that announce it | Composite programs → six F09/F10 tests | Assertions observe text, positions and metadata, not the selected GID/FD. Demonstrated by tracing; product mutation to Identity/constant FD not executed. |
| Fixed provenance of generated inputs | Upstream directory → Adobe generator | Altered GB1 input accepted and labeled with the fixed revision. Demonstrated, without altering the originals. |
| Public enum compatibility | `CidCollection` → external consumer with exhaustive match | E0004 when adding Kr. Demonstrated; versioning/migration decision pending. |
| Ordinary regression | Six Rust targets + Python unittest | 69/69 and 13/13 green; Clippy and format pass. They do not substitute the red probes. |

The ten additional probes gave **1 PASS / 9 FAIL**, grouped into seven functional findings; they are not nine independent defects. The NaN mutation gave **9 PASS** and demonstrates a false positive. Commands and code: [probe-command.json](2026-10-04-issue-666-qr-evidence/probe-command.json), [probe.rs](2026-10-04-issue-666-qr-evidence/probe.rs), [NaN mutation](2026-10-04-issue-666-qr-evidence/transform-nan-mutation.rs). The probe log remains in the Git history.

The previous execution of the same code contributed 7117 PASS / 0 FAIL / 3 skipped and a corpus of 1695 PDFs; it is kept as prior evidence, not as a new QR run nor as validation of the missing cases. No baselines were recalibrated. It has not been tested yet that a fix eliminates the red probes.

## Findings

1. **The Type1 reader takes a definition inside an unexecuted procedure.** `oxidize-pdf-core/src/text/intrinsic_encoding.rs:35` searches for the first `/Encoding` token without considering nesting and stops at the first `def`. Inserting `/Unused { /Encoding StandardEncoding def } def` before the real definition changes the extraction from BA to AB although the executed encoding remains B,A. The probe keeps a valid program and its lengths; FontTools and MuPDF confirm the meaning, with Poppler's disagreement expressly recorded. Fix: recognize the static-definition scope, skip unexecuted bodies and reject unsupported constructions; add the original-program/inert-procedure pair. Issue #674.

2. **The resolved consumer omits UseCMap inheritance.** `oxidize-pdf-core/src/fonts/resolved.rs:502` and `:532` call the content parsers without resolving document parents. The flat fixture gives CID17/29 and AB; the inherited variants lose CIDs or Unicode, and the nominal dictionary parent decodes four codes instead of two. Fix: share the string resolver with extraction, including the stream dictionary, WMode, child precedence, cycles and bounds; run the same contracts through both APIs. Issue #671.

3. **The public API hides the strict UseCMap error.** `oxidize-pdf-core/src/text/extraction.rs:3434` and `:3468` discard `Err` when loading fonts. A cyclic ToUnicode that must be rejected ends up in `Ok` with fallback text `A`. The internal resolution tests do not protect this public boundary. Fix: propagate the error in strict mode and define explicit recovery in lenient; add per-page and Form tests that enter through the public API. Issue #671.

4. **ToUnicode inheritance still confuses Adobe-KR with Korea1.** `oxidize-pdf-core/src/text/cmap.rs:495` groups both names even though the new table already distinguishes the collections. The inherited CID14238 produces `쑑` instead of `一`. Fix: resolve `Adobe-KR-UCS2` as KR and cover parents by operator and dictionary, supplementary sequences and child precedence. Issue #676.

5. **Extraction does not resolve an indirect CIDSystemInfo.** `oxidize-pdf-core/src/text/extraction_cmap.rs:207` only accepts direct dictionary and Ordering; it also never checks Registry. A valid UniJIS with an indirect CIDSystemInfo loses the collection and adds a space to `á`. The resolved consumer's new helper does handle these conditions, leaving two distinct policies. Fix: reuse a common resolution of dictionary, Registry and Ordering, with tests for indirect references and private registry; do not apply Adobe tables solely from the Ordering name. Issue #676.

6. **ResolvedFontResource ignores the Type1 intrinsic encoding.** `oxidize-pdf-core/src/fonts/resolved.rs:394` falls back to StandardEncoding when there is no PDF Encoding, even if an embedded program exists. The frozen PFB B,A produces A,B through this API, while it passes through the text extractor. Fix: incorporate the same Type1/CFF intrinsic base and apply Differences over it, keeping ToUnicode precedence; test both consumers and both formats. The executed failure is PFB; CFF still requires the separate probe. Issue #674.

7. **DecodedGlyph.advance uses the horizontal W in vertical mode.** `oxidize-pdf-core/src/fonts/resolved.rs:343` and `:560` only consume W/DW. With Identity-V and W2=-1200 it returns 544 even while recognizing WritingMode::Vertical. Fix: share the W2/DW2 parser and return the active-axis advance in line with the public contract; explicitly distinguish advance from origin displacement if the API is extended. Add vertical controls with values distinct from W. Issue #673.

8. **The nine transformations tests accept NaN.** `oxidize-pdf-core/tests/text_transform_contract_test.rs:39` checks error with `abs() > epsilon`; with NaN the condition is false. The battery copy stays completely green after replacing both coordinates with NaN. Fix: require `is_finite()` and proximity through a positive assertion, for example `assert!(actual.is_finite() && (actual - expected).abs() <= epsilon)`; keep this mutation as a control of the guard. Issue #666.

9. **The new public variant breaks existing exhaustive matches.** `oxidize-pdf-core/src/text/cid_to_unicode.rs:14` adds Kr to a public exhaustive enum. A consumer that covered its four variants stops compiling with E0004. Restoring the semantically wrong alias is not proposed. Fix: decide and document the break and its version/migration, or keep the previous API and use a distinct internal representation with a new extensible interface. Add a compatibility consumer; adding `non_exhaustive` now also requires weighing the break. Issue #676.

10. **The generator attributes altered inputs to a fixed revision.** `tools/generate_adobe_pdf_cid_tables.py:60` computes hashes of what it receives and publishes URLs of the constant REVISION without verifying the expected hashes. Changing GB1 CID99 from U+00B7 to U+0041 is accepted and keeps the attribution. The output hash detects differences afterwards, but does not certify that the input belongs to that revision. Fix: verify inputs against a pinned inventory before generating; explicitly separate reference update from reproduction. Add a test for rejecting altered input and identical reproduction. Issue #666/#676.

11. **The composite contracts do not observe the GID/FD they announce.** `oxidize-pdf-core/tests/text_composite_font_contract_test.rs:38`, `:59` and `:71` verify ToUnicode text, positions derived from W and frozen metadata; they do not compare the GID nor the FD selection produced by the code. Ignoring that data can keep the assertions green. Fix: add GID observation through `decode_glyphs` for Identity/stream/remap and a real entry into the CFF/FD selector; where no consumer exists, mark that part pending and narrow the test name/scope. The proposed constant-selection mutation was not executed. Issue #666.

12. **The README presents historical results as current status.** `oxidize-pdf-core/tests/fixtures/text_contracts/README.md:51` and `:63` still announce 131/149 and two Type1 failures, while the current tree has 208 green contracts. Fix: label those results as historical and link the current validation with its scope; keep the oracles and do not turn green into a claim of complete support. Issue #666.

13. **Contract comments ended up attached to different functions.** `oxidize-pdf-core/src/text/extraction.rs:3485` documents the font cache over `advance_text_pen`; `:4554` describes CID decoding and Option return over `is_vertical_font`, which returns bool. Fix: move each block to its function and separately document vertical detection, pen advance and CID lookup. This avoids interpreting units and fallback policies from incorrect documentation. Issue #666.

## Test quality (Kripteia)

The official skill script, which invokes both analyses, was run over **44 scopes**: the text module, the resolved consumer, 25 Rust targets and 17 Python scopes. [Structured results](2026-10-04-issue-666-qr-evidence/kripteia-summary.json).

`src/text`: **92/100**, 862 tests in 47 files detected. The 23 contract targets sum 208 tests: transformations **72/9**, scripts **85/8**, TJ/Tz **88/4**, Type1 **88/10**, spacing **90/14** and CID **90/5** among the lowest scores. CJK gives **94/11** and the resolved consumer **96/16** in its integration suite.

The warnings about missing calls/asserts in wrappers were contrasted against the helpers: they do reach the real extractor. They are not automatically escalated to findings. The NaN guard and the missing GID/FD observation are sustained by independent evidence. The 17 Python scopes and the implementation file resolved report zero tests detected; their 100 does not certify coverage. The 13 Python tests were actually run outside the scanner and passed.

The 69 focused tests pass; Clippy with `-D warnings` and format pass. The scanner did not detect the public divergences demonstrated by the probes. Still missing: incorporate the new regressions, obtain red/green with the fixes and complete the pending contracts of the matrix.

## Security analysis (Kripteia Security)

The **44 runs** finished with `No security issues found.` They emitted no alerts for secrets, taint, dangerous functions or unsafe/FFI in the examined scopes. It is a result of static analysis, not a security guarantee; its limited Python detection is recorded above.

The inspection reviewed untrusted PDF inputs, CMap bounds and intrinsic parsing, errors/cycles, tooling paths and resource attribution. No additional vulnerability is demonstrated by this review. The loss of strict errors and the unverified provenance are described as concrete findings, without exaggerating them into exploitation. No memory-pressure tests with maximal UseCMap chains nor prolonged fuzzing were performed. No dependencies were added and no external services were modified.

## Metrics

- Files reviewed: the change's core of 11 Rust product/internal-test files, 26 Rust integration/helper files and 15 generators; complementary review of validators, metadata and documentation. The text scanner covers 47 files and is not equivalent to a full manual inspection of all of them.
- CMap resources checked by hash: 35. Protected inventory: 554 files; the large tables were reviewed through the generator, samples and provenance, not by manually reading every row.
- Total findings: **13**.
- Original product, test and fixture files modified by the review: **0**.
- New validation: **69 Rust + 13 Python PASS**; probes **1 PASS / 9 FAIL**; coordinate mutation **9 PASS**; **44 Kripteia analysis pairs**.
- Pending verifications: red/green after fixes; CFF and the second KR parent form in independent probes; GID/FD observation/mutation; resource pressure; compatibility decision; C07/F07/F08 and the rest of the matrix; CI/integration. #666 is not declared complete, nor any correction for having finished the QR.
