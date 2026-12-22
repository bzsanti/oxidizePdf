# #666: C07/F07 continuation, 2026-10-04

Issue: #666 — test(text): build normative encoding and glyph-spacing contract batteries — https://github.com/bzsanti/oxidizePdf/issues/666 (OPEN reconfirmed).

## Result

Six new contracts for the generic TrueType selector and a public diagnostic of truncated recovery. 28/28 tests pass in four targets. Product unchanged; #666, C07 and F07 remain incomplete. Nothing is integrated nor published.

## F07 contracts

`text_competing_cmap_contract_test.rs` parses an original TrueType program with five real subtables. Code 65 selects GID4/width 600 on the Unicode platform, GID2/400 on Windows BMP and GID3/700 on Windows UCS4. Macintosh selects GID1; Windows Symbol uses F041→GID2. The expectations are literal and FontTools 4.60.1 independently verifies the tables, glyph order and metrics at generation time.

The documented API priority `(3,10) > (3,1) > (0,any)` is checked over 120 orders, with degradation to BMP in 24 and to Unicode in 6. Two more orders verify that the non-preferred fallback keeps the first table, together with empty input, absence of map merging and preservation of the non-BMP GID. This covers 152 permutations; it does not establish a normative priority for all symbolic PDFs nor add a visual oracle.

The new font and provenance live in `tests/fixtures/text_contracts/symbolic/competing/`. The offline generator requires FontTools 4.60.1 and reuses only the original contour construction. Two regenerated files identical byte for byte. The earlier fonts/PDFs/oracles are not altered.

## C07 finding pending an issue

1. `extraction_cmap.rs::decode_with_cmap` discards unmapped bytes and `extraction.rs::decode_text` accepts the usable prefix. A font with explicit 1–4 byte codespaces produces `ABCD` for full input; `A` followed by any of three partial tails produces `A`, but the isolated tail produces U+FFFD. A full unmapped code also disappears after A. Two TJ strings keep the loss. The seven cases run in strict and tolerant mode: 14 results preserved.

The probe uses the public PdfReader/TextExtractor and a real CFF. It is a diagnostic, not a regression that enshrines the loss as correct. `ParseOptions::strict()` on its own does not document a universal text policy; recovery/error, isolation between strings and the distinction of intentional CID0 remain to be defined. The open issues consulted do not cover this defect; per AGENTS.md, TASKS records it as blocked, owned by maintenance/bzsanti to create/link a specific OPEN issue. No product fix is started under #666.

## Validation and quality

- Rust: boundary 9, competing 6, symbolic 8, truetype 5: 28 PASS/0 FAIL.
- Clippy of the new target, format, traceability and diff-check pass.
- Two disturbances of the font program: changing the preferred GID causes 2 failures; removing its table causes 3. Control 6/6. These are input mutations, not product-branch ones.
- Kripteia Rust 95/6 tests. Its three notices of missing production calls are false positives: the functions call the `priority` helper, which parses the program and runs both public selectors. Deliberate literal expectations; unwrap fails the test and is not used in product.
- Kripteia Python detects no tests (0 files): its 100 is not presented as coverage. Generation, independent re-reading and regeneration were really executed. Both Security analyses without alerts; they do not equal exhaustive security testing.
- Previous snapshot: 560 files; the only change is coverage.json. Product, PDFs and prior oracles identical. The corpus is not repeated; its earlier results keep their date/scope.

Reproducible evidence: `2026-10-04-issue-666-continuation-evidence/` includes probe source/log, validation command, logs, disturbance script, results, summary and final hashes. The probe compiles with rustc edition 2021 against the indicated local rlib and `-L dependency=target/debug/deps`; binaries/variants in target, no /tmp.

## Pending

F08: non-scaling Type3 FontMatrix and vectorial advance. F07: symbolic policy without ToUnicode and representation. C07: recovery issue before correction. CI/integration and the rest of the matrix remain open; this increment does not close #666.
