# General and TDD plan: PDF encodings, fonts and spacing

Issue: #666 — test(text): build normative encoding and glyph-spacing contract batteries — https://github.com/bzsanti/oxidizePdf/issues/666

Owner: Codex / maintenance. Original priority P1. State verified
on 2026-11-21: implementation, QR and CI completed; PR #681 integrated into
`develop` and `main` (`9c3f4b57`). User authorization: 2026-10-01. Characterization
base: develop `48d8b8f8bbf08b2976fd739e6c2462c9552a3cc6`.
PR #664: `70f28714e2ef7115c0f0898d47a3af6cae3de953`;
PR #665: `c7031f7645d947de03264485c8e38c4452feebe3`.

## State at close of work — 2026-10-05 (historical)

All 46/46 rows of fonts, encodings, CMaps, repertoires, strings and
spacing/outputs are validated, in sequence and with QR resolved. T4 and T5
completed; no implementation phases or pending findings remain.

Validated code: `a2562e2aea63417276c68897c949f7b4f1a4b3a1`. CI: 29 checks
approved and two scheduled jobs skipped in the PR; native matrix 12/12 approved
(Linux/Windows/macOS, default/minimal/SPI, MSRV 1.88). Full local suite:
10.367 PASS/0 FAIL/71 pre-existing ignored; quick contracts with no ignores.
Manual corpus 37382367497 approved, including the T2/T3 overnight job and
content. Evidence and acceptance: `../reports/2026-10-05-t5-review.md` and its
directory.

[PR #681](https://github.com/bzsanti/oxidizePdf/pull/681) was pending
integration when this close-out was written; it was merged afterwards. Merge and
release were out of scope for this task. The entries below keep their historical
context.

## Current base at close — 2026-10-01

Continue from develop `d33e7f94b6053e26f29b0523a52b87b08013babb`.
Omer's PRs #664/#665 were integrated preserving authorship and history;
#669 (#667 documentation) and #670 (#668 simple encodings) are also
merged, with 17 checks approved and two scheduled jobs skipped per PR.
#667/#668 are closed; #666 remains open. The current relay and the validation
limits are at the top of TASKS.md.

Do not reintroduce the alternative candidate or reuse historical clones/paths.
Entries from later increments document history, not current states.
Recharacterize the pending local batteries on the integrated base before
attributing current failures to TJ/Tz, vertical or CJK. Each fix requires an
applicable open issue; do not change oracles or thresholds. Do not use /tmp or
worktrees.

## Objective and contract separation

Update 2026-10-03: current characterization of 16 targets and 149 contracts:
131 PASS/18 FAIL/0 skipped. The Type1 increment adds ten contracts (8/2) and
16 PDFs with full/subset PFB/Type1C programs; intrinsic encoding
and Differences without BaseEncoding stay RED with full external contrast.
Report: `../reports/2026-10-03-issue-666-type1-review.md`.
The 46 coverage.json rows declare oracles, strategy, closure and pending items;
`tools/text_contracts/validate_coverage.py` and eight adversarial tests check
their traceability, without certifying support. The figures above are historical.
Next battery block: TrueType symbolic/alternative cmaps and CMap usecmap;
intrinsic/vertical/TJ-Tz fixes require creating/linking specific issues.
#662/#663 will be closed by oshtivi; they are not Codex's.

Permanent batteries defined before improving the PRs. Verify separately:
font code → glyph/CID/GID; code → Unicode; geometric displacements;
separator synthesis; reading order; document strings. Decoding
Unicode does not demonstrate shaping or bidirectional order. A round trip is not
an oracle. Do not interpret Identity codes as Unicode without evidence. A missing
width does not equal zero. Recovery must stay differentiated from normative
interpretation and its uncertainty must have an explicit policy.

## Full font matrix

| ID | Family / exact fonts | Variants that must be covered |
|---|---|---|
| F01 | Helvetica, Helvetica-Bold, Helvetica-Oblique, Helvetica-BoldOblique | Standard14 not embedded; implicit and explicit metrics |
| F02 | Times-Roman, Times-Bold, Times-Italic, Times-BoldItalic | Same; proportional widths and style changes |
| F03 | Courier, Courier-Bold, Courier-Oblique, Courier-BoldOblique | Same; monospaced |
| F04 | Symbol | Built-in encoding, symbols and Greek; do not assume Latin-1 |
| F05 | ZapfDingbats | Built-in encoding and aNNN names |
| F06 | Embedded Type1 / Type1C CFF simple | Full/subset; own encoding; reassigned names |
| F07 | Simple TrueType | Full/subset; symbolic/non-symbolic; font cmap |
| F08 | Type3 | Real CharProcs, non-trivial FontMatrix and controlled Widths |
| F09 | Type0 + CIDFontType0 | CFF CID, collections and H/V writing |
| F10 | Type0 + CIDFontType2 | CIDToGIDMap identity/stream, full/subset, H/V |

The Standard14 are listed individually in the executable manifest. For
embedded fonts fix the files, version, license and checksum; use redistributable
candidates such as Liberation and Noto only after verifying that data. The
commercial name does not determine the PDF subtype: check the actual dictionary
and program.
Do not claim that a fixture with an invented BaseFont and no program validates
embedding.

## Full encoding and selection matrix

| ID | Route | Coverage and oracle |
|---|---|---|
| E01 | StandardEncoding | 256 positions; assigned/undefined; Annex D |
| E02 | WinAnsiEncoding | 256 positions; bullet in gaps, NBSP and soft hyphen |
| E03 | MacRomanEncoding PDF | 256 positions; currency 0xDB; separate from Mac OS Roman |
| E04 | MacExpertEncoding | 256 positions; expert names and Unicode/PUA policy |
| E05 | Symbol built-in | 256 positions; symbol names and Unicode |
| E06 | ZapfDingbats built-in | 256 positions; Adobe table of aNNN names |
| E07 | Own encoding without Encoding | Cases legally valid per subtype; embedded program |
| E08 | BaseEncoding + Differences | Counters/reassignments, composite names, limits and precedence |
| E09 | ToUnicode | bfchar/bfrange, multiple destinations, UTF-16BE/surrogates, partial and precedence |

Do not treat invalid combinations as if they were normative contracts. Six
tables of 256 positions are 1536 inventory entries, not 1536 approved
product tests. Keep original names and Unicode sequences. For
undefined positions, the table marks absence; decide per route whether an
error, replacement or diagnosis is required before demanding an invented output.
Do not impose the current tolerance by accident. Pending cases do not count as
PASS.

## CMap / CID matrix

| ID | Collection | CMaps / variations |
|---|---|---|
| C01 | Identity | Identity-H, Identity-V; non-Unicode CIDs; with/without ToUnicode |
| C02 | Adobe-GB1 | GB-EUC-H/V, GBK-EUC-H/V, GBKp-EUC-H, UniGB-UCS2-H/V, UniGB-UTF16-H/V |
| C03 | Adobe-CNS1 | B5pc-H/V, ETen-B5-H/V, UniCNS-UCS2-H/V, UniCNS-UTF16-H/V |
| C04 | Adobe-Japan1 | 90ms-RKSJ-H/V, 90pv-RKSJ-H/V, UniJIS-UCS2-H/V, UniJIS-UTF16-H/V |
| C05 | Adobe-Korea1 | KSC-EUC-H/V, KSCms-UHC-H/V, UniKS-UCS2-H/V, UniKS-UTF16-H/V |
| C06 | Adobe-KR | Distinct collection; resolve CMaps from a fixed official revision; not an alias of Korea1 |
| C07 | Embedded CMap | 1–4 bytes, codespacerange, cidchar/cidrange, usecmap, WMode, notdef |
| C08 | Own collection | Registry/Ordering/Supplement, with/without ToUnicode and no recoverable Unicode |

Validate Registry/Ordering compatibility and Supplement limits. Identity-H/V
does not guarantee Unicode content. UCS-2 and UTF-16 need distinct cases outside
the BMP. External reference: adobe-type-tools/cmap-resources, revision fixed
before building each fixture; do not generate expectations from tables sold
by oxidize-pdf. Contrast unknown names, cyclic/incomplete maps and
truncated tails; establish an explicit policy per mode.

## Repertoires and document strings

| ID | Repertoire | Examples / property |
|---|---|---|
| U01 | Western Latin | Spanish, Portuguese, French, German; ordinal indicators, currency signs and punctuation |
| U02 | Extended Latin | Polish, Czech, Turkish, Vietnamese |
| U03 | Greek / Cyrillic | Accents and mixing of scripts and numerals |
| U04 | Arabic / Hebrew | Marks and mixed digits; decoding separate from bidi/order |
| U05 | Devanagari / Thai | Mark sequences; do not attribute shaping to decoding |
| U06 | CJK | The four families; horizontal and vertical |
| U07 | Additional Unicode | Non-BMP, combining marks, multi-character ligatures; no implicit normalization |
| D01 | PDFDocEncoding | 256 positions with table D.2; metadata, bookmarks, forms |
| D02 | UTF-16BE with BOM | Empty, non-BMP, truncated and invalid sequences per contract |
| D03 | UTF-8 PDF 2.0 | BOM/version and applicable string types; not applied to Tj/TJ by default |

## Spacing and geometry matrix

| ID | Dimension | Paired positive and negative cases |
|---|---|---|
| S01 | Metrics | Explicit zero / non-zero / missing / invalid; Widths and W/DW |
| S02 | TJ | Uniform/non-uniform; adjustment smaller/equal/larger than threshold; sign; outlier |
| S03 | Separation evidence | Literal space, ToUnicode space, adjustment only, word without spaces |
| S04 | Eligibility | A single adjustment versus two/majority; leading/trailing kern; one/many glyphs per string |
| S05 | State | Tfs, Tz, Tc, Tw; defaults and changes during text |
| S06 | Transformations | Tm, CTM, rotation, scale, shear and composition; units verified |
| S07 | Boundaries | Consecutive Tj/TJ, font change, BT/ET, q/Q, nested Forms |
| S08 | Policy | Strict/lenient, resolvable/damaged descendant, simple and vertical controls |
| S09 | Outputs | Plain text, fragments, preserve_layout and consumers promising the same contract |

Each case declares the expected literal text and geometry computed externally
when the test makes a position claim. Avoid quantity assertions
as a substitute for content. First block: twelve Latin Standard14 fonts,
Width missing/zero/non-zero, adjustments 0.3/0.6/1 em, space/no space,
strict/lenient, Tc/Tw and outliers; geometry control separately with declared
widths. Symbol and ZapfDingbats keep their own codes, they do not reuse Latin
letters as an oracle. Vertical and the recovery policy are not assumed
implemented because they appear in the inventory.

## Oracles, fixtures and states

- Standard: PDF 32000-1:2008 chapter 9 and Annex D; for D03, PDF 2.0 and errata.
  Official copy located in adobe/dc-acrobat-sdk-docs/docs/pdfstandards;
  keep the PDF's SHA-256. Do not redistribute the full normative document.
- Names → Unicode: Adobe AGL/aglfn revision
  `4036a9ca80a62f64f9de4f7321a9a045ad0ecfd6`, including ZapfDingbats tables.
- Additional independent reference: PDFBox 3.0.5 commit
  `804cc824f1a19bcce85a3d0d60a8f10e98188e52`; keep attribution/license.
  Verify Latin tables against Annex D, including its notes; register
  explicitly the Unicode policy for duplicated spaces and soft hyphen.
- Synthetic PDFs: correct lengths/xref, hex strings to test all
  bytes without accidental escaping. Each deliberate anomaly must be isolated.
  qpdf validates syntax/structure, it does not replace the font's semantic oracle.
- State per row: planned / oracle-ready / executable / validated / failing /
  unsupported / policy-pending. Record revision, configuration, case and command.
  A valid manifest does not accredit product support for its rows.

## TDD sequence and deliverables

### T0 — Infrastructure and references

RED: make the verifier fail by deleting a row, duplicating a code or altering a
font's hash. GREEN: offline generator, immutable 256-row TSVs per
table, provenance/licenses and a traceable matrix. REFACTOR: one test fixture
reader and a shared assembler, without dependency on product converters.
The integrity test validates infrastructure only, not the decoder.

### T1 — First executable block, before fixing product

RED: walk through the public API the defined Standard/WinAnsi/MacRoman codes;
add encoding/code/name/expected/actual diagnostics without stopping at the first
byte. Test ToUnicode over Differences over BaseEncoding, multiple sequences
and non-BMP. Add the Standard14/widths/TJ matrix and independent geometry.
Run without product changes against the base and each PR separately.

GREEN of the harness: the controls and the oracle reader work; product
failures stay red. Do not ignore them or change expectations to turn
the suite green. The initial RED is not an artifact ready to merge into main.
Keep it in the working clone with a durable patch and reproducible commands.

REFACTOR: test utilities only, preserving cases and results. Publish
the local report of the first block and the exact next action; #666 remains open.

### T2 — Remaining coverage of simple fonts and strings

RED: Symbol/Zapf built-in and MacExpert with an appropriate font; Type1/TrueType/CFF embedding,
valid Type3; PDFDocEncoding and UTF-16BE. Do not use an invalid
fixture to declare a decoding failure. GREEN: complete support under
related defect issues, after freezing batteries/oracles. REFACTOR:
centralize shared normative tables without mixing Mac OS/PDF.

### T3 — CMaps, scripts and extended geometry

RED per pending C/U/S row; pairs with only one variable changed. Test code
limits, maps with usecmap, CID≠GID≠Unicode, vertical and composite transformation.
GREEN under appropriate issues preserving non-C constraints; REFACTOR without losing
precedences, limits or fixture identity. D03 separated by version.

### T4 — Discrimination and corpus

Minimal mutations over copies: remove the metrics/space/mode guard, force
MacRoman 0xDB=Euro, skip Differences/ToUnicode, omit scale or invert sign.
Each mutation must fail on the expected assertion, not on compilation or setup.
Negative tracking tests must reach the guard (>=3 glyphs and 2 adjustments).

Run the existing differential corpus plus separate metrics for substitution and
lost content with fixed population and policies. Keep per-PDF/page/case
diagnostics, not just averages; any new metric has its own identity.
Do not recalibrate historical thresholds or normalize differences outside the
contract.

### T5 — Integration and maintenance

Fast deterministic suite in normal CI, heavy corpus with explicit and
scheduled execution. New tests will carry no ignore nor host-font
dependencies. Verify default, minimum supported configuration and SPI if the route is
affected; Linux/Windows/macOS and MSRV. Quality/security QR and mutations before
merging. The issue closes only with the matrix completed or explicitly agreed
exclusions, reproducible results and integrated code. A plan/inventory or the
first block are not sufficient closing criteria.

## Tracking and limits of this activation

First authorized delivery: complete plan and real start of T0/T1, with RED of
the base/#664/#665 and evidence. No PRs are merged and no release is started.
MacRoman fixes are linked to #662; recovery fixes to #663. Other defects
that appear are recorded as blocked for fixing until an applicable
issue is created/linked; owner bzsanti/Codex, unblock on confirmed OPEN issue.

The tables may reveal inherited defects beyond the Euro case. Do not silently
widen a narrow issue or declare the 14 fonts validated by
testing only Helvetica. Preserve all original local changes.


## Second increment — 2026-10-01

Nine additional tests implemented: complete Symbol/Zapf tables with
built-in encoding, ToUnicode precedence over both, Differences counter
reset, three Type3 contracts with real CharProcs and two bfrange variants.
Annexes D.5/D.6 fully cross-checked by the generator (189/188 assignments).
Total: 30 tests, 958 assigned codes and the 216 prior spacing combinations.
The new Type3/precedence/range tests pass; Symbol/Zapf remain RED.
Details in `docs/reports/2026-10-01-issue-666-step2.md`.

Next increment: references/licenses and redistributable programs for
Type1/CFF/TrueType and MacExpert; PDFDocEncoding/UTF-16BE strings. The policy for
undefined positions is still pending: neither the current recovery nor an
arbitrary output has been imposed as normative. The full matrix remains open.


## Third increment — 2026-10-01

Ten new tests: complete PDFDocEncoding table via two public routes (232
defined positions; 24 undefined inventoried), valid UTF-16BE and empty inputs,
and four tests with SourceSans3 3.052 complete embedded CFF/OpenType. OFL
license and official hash kept. Total 40 tests. Metadata and ActualText reveal
38 PDFDocEncoding discrepancies per route; embedded font and UTF-16BE pass.
Report: `docs/reports/2026-10-01-issue-666-step3.md`.

Next block: TrueType and subsets, Type1/MacExpert, bookmark and form routes,
policy for malformed UTF-16/undefined positions. CJK, vertical,
extended mutations and corpus still pending. Do not close #666 on this milestone.


## Fourth increment — 2026-10-01

Nine new tests: simple TrueType full/subset, WinAnsi selection and
ToUnicode precedence, space/advance; PDFDocEncoding and UTF-16BE in bookmarks and
AcroForm V values. Total 49 tests. Reproducible subset with seven glyphs,
renamed per OFL; identical external raster comparison for AéB.
Report: `docs/reports/2026-10-01-issue-666-step4.md`.

F07 remains partial: these tests do not claim coverage of symbolic TrueType
fonts nor alternative cmaps. Forms cover reading the stored value,
not filling/appearances. Next block: Type1/MacExpert, CMaps/CID and pending
policies, followed by extended mutations and corpus.


## Fifth increment — 2026-10-01

Nine new tests (58 total): embedded CIDFontType2, CIDToGIDMap stream,
Identity-H and horizontal CMaps cidchar/cidrange with 1–4 byte codes;
synthetic Type1C with MacExpert names and ToUnicode for 165 codes.
MacExpert fully cross-checked with Annex D.4. Fallback without ToUnicode
for /fi yields W: additional RED. The inferred PUA policy is still pending.

External raster comparison: cidchar/cidrange/Identity-H equal, swapped GIDs
different. Poppler warns/omits text with ToUnicode of long
codes: external verification of that text is incomplete, without hiding the limit.
Report: `docs/reports/2026-10-01-issue-666-step5.md`.
Next block: CJK collections and fixed official CMaps, CIDFontType0,
vertical and malformed-code controls; Type1 PFB still pending.


Later update — Poppler discrepancy resolved: Poppler 24.02.0 numeric limits
explain the warnings/text loss. MuPDF 1.26.10 confirms the original
fixtures; nine minimal cases verify the thresholds. Expectations
and fixtures are kept. Report: docs/reports/2026-10-01-issue-666-poppler-discrepancy.md.


## Independent reader flow — 2026-10-01

Incorporated tools/text_contracts: pinned MuPDF/PyMuPDF for the main extraction
contrast; Poppler secondary with exact per-case/version exceptions;
qpdf structural. Initial manifest of 14 PDFs with hashes and external expectations,
without trim or normalization. Eight adversarial tests validate the flow. Missing
readers, altered fixtures or unexpected disagreements produce exit 1.
The accepted report keeps the Poppler limits, it does not turn them into agreements.

It does not replace the 58 Rust tests nor certify the full matrix. New CJK cases,
CIDFontType0/vertical must incorporate an independent
reference/expectation; for multi-page/layout the schema will be
explicitly extended. CI integration and
corpus are left for T5. Report: docs/reports/2026-10-01-issue-666-reader-validation.md.


## Sixth increment — vertical writing — 2026-10-01

Nine new tests, eleven scenarios: Identity-V/WMode 1, DW2, W2 array/range,
DW2 fallback, TJ ±300, Tz 50/200 and Tc. Total 67 Rust tests. All nine are RED
on the base and both PRs due to horizontal advance; negative TJ also synthesizes
a space.

The external validator incorporates the eleven PDFs (25 total) and an optional
glyph origin computed from metrics, compared with MuPDF's get_texttrace in nine.
The Rust tests' pen origin is not confused with the glyph's origin0 nor
with rawdict's layout origin. The two Tz cases do not claim external validation
of their glyph offsets. Ten validator tests pass, including a geometry mutation
with correct text. Report: docs/reports/2026-10-01-issue-666-step6.md.

The vertical fix requires its own open issue before modifying product.
Next block: official CJK collections/CMaps and CIDFontType0; Type1 PFB,
malformed policies, extended mutations, corpus and CI remain pending.


## Seventh increment — CIDFontType0 — 2026-10-01

Six new tests, total 73: real CFF CID program with ROS/FDArray/FDSelect,
Identity-H, embedded Encoding that remaps CIDs, ToUnicode and widths per CID;
vertical W2 control. Five pass and the vertical one reproduces the already known
RED. CIDs 17/29 distinct from GIDs 1/2 and different outlines allow raster
contrast.

Four new external fixtures: text matches in MuPDF/Poppler and geometry in MuPDF;
equivalent maps produce the same raster, reversed order changes it. Validator:
29 PDFs, 13 geometries; no new exceptions. Original font reproducible,
without host-font dependency. Official CJK collections, multiple FD and
Type1 PFB remain pending. Report: docs/reports/2026-10-01-issue-666-step7.md.

## Eighth increment — official CJK CMaps — 2026-10-01

35 CMaps / 117 samples traceable to fixed revisions of cmap-resources and
mapping-resources-pdf. Seven new tests; 80 total. Five collections RED,
including Adobe-KR separate from Korea1; explicit ToUnicode precedence passes.
Five generator tests and reproducible regeneration pass. qpdf validates 117
PDFs; 86 exact matches in each reader. The 31 MuPDF disagreements are
kept pending classification, without altering expectations nor admitting them
as gate exceptions. Exhaustive coverage nor CJK typography is claimed.
Report: docs/reports/2026-10-01-issue-666-step8.md.

## Ninth increment — transformations and boundaries — 2026-10-01

Nine geometry contracts pass in the three revisions: Tm/CTM, rotation,
shear, composition, BT/ET, q/Q, fonts and nested Forms. MuPDF confirms
22 origins in nine structurally valid PDFs. Total inventoried 89 tests.
Report: docs/reports/2026-10-01-issue-666-step9.md. CJK discrepancies explained
by historical tables, missing resources and new codes; oracles kept.

## Tenth increment — scripts and PDF 2.0 — 2026-10-01

Eight Unicode repertoire tests pass; five documentary UTF-8 contracts give
3 PASS/2 RED. Total 102 tests inventoried, new tests executed in the
three revisions. Six UTF-8 metadata confirmed with MuPDF/qpdf. PDFDocEncoding/UTF-8
fixes linked to #667 OPEN. Malformed policy and remaining routes
pending. Report: docs/reports/2026-10-01-issue-666-step10.md.

## First documentary GREEN — #667 — 2026-10-01

Complete PDFDocEncoding and UTF-16 recovery without silent tail loss,
with explicit U+FFFD policy. Two additional tests, 104 total inventoried.
Documentary suite RED 6/6, GREEN 12/0; 58 objects and 22 consumers pass.
Versioned UTF-8, mutations, revision/corpus/CI pending. Product change only in
an isolated clone; durable patch. Report: docs/reports/2026-10-01-issue-667-document-strings.md.

## UTF-8 with version context — #667 — 2026-10-01

Eleven PDF 2.0 contracts pass; 110 tests inventoried. Header and
catalog versions, pre-2.0 controls and invalid entries covered. Metadata, ActualText,
bookmarks and AcroForm value per public object. Final library 6776 PASS,
3 pre-existing skipped; focused Clippy/format pass. Mutations, QR,
corpus, CI and remaining routes pending. Report: docs/reports/2026-10-01-issue-667-utf8.md.

## Structural ActualText and mutations — #667 — 2026-10-01

Three new contracts, 113 inventoried. Page/Form with ParentTree and inline
override pass; four PDFs valid for qpdf. Six documentary mutations
produce the expected assertion failure; restoration 26/26, isolated target.
Report: docs/reports/2026-10-01-issue-667-structured-mutations.md. Mutations
of other families, QR/corpus/CI and the rest of the matrix remain pending.

## Documentary review corrections — #667 — 2026-10-01

Indirect version bounded, AcroForm names and signature metadata with version
context. Four additional tests, 117 inventoried. Thirty documentary
contracts and two consumers pass; library 6776 PASS/3 skipped.
Kripteia 94/340/10 and Security with no alerts; re-inspection with no newly
confirmed findings. Corpus/configurations/CI and the rest of the matrix remain
pending. Report: docs/reports/2026-10-01-issue-667-review-fixes.md.

### #662 progress: MacRoman PDF

Corrected PDF table in an isolated candidate with RED/GREEN: 208 assigned and
48 undefined, precedences and currency/euro mutation. Two new contracts;
119 tests inventoried, without claiming the full matrix passes. Report
`../reports/2026-10-01-issue-662-macroman.md`. Revision/corpus/CI pending.

## Simple encodings GREEN — #668

Six centralized PDF tables: 1123 assigned and 413 undefined with U+FFFD
recovery. MacExpert keeps AGL PUA; ToUnicode can supply semantic text.
Twelve Latin Standard14 × three encodings × both modes; Symbol/Zapf selection,
Differences (188 Zapf names), negative controls and AFM/origin metrics.
Ten additional contracts: 129 total. Full suite 112 PASS/17 RED/0 skipped.
QR corrected three findings, five mutations discriminate contracts. Library
6776/0/3; focused Clippy/format pass. Corpus/configurations/CI pending.
Report: `../reports/2026-10-01-issue-668-quality-review.md`.

## Type0 recovery — #663

Eight new contracts (137 inventoried): mode, descendant, em limits,
ToUnicode spaces, sequences, multiple/truncated codes and vertical exclusion.
RED 6/2, GREEN 8/0; the original lenient RED passes. Four mutations detected,
library 6776/0/3. The spacing battery only keeps the TJ/Tz failure.
Unknown metrics are not repaired: the policy limits space synthesis.
Corpus/configurations/CI pending. Report `../reports/2026-10-01-issue-663-recovery.md`.

## F07/C07 — increment 2026-10-03

F07 incorporates eight GREEN contracts with eight full/subset glyf and
cmap 0/4/12 symbolic/non-symbolic, 12 PDFs confirmed by both readers. C07 adds
ten contracts: four GREEN/six RED of inheritance and widths; two notdef probes
stay exploratory due to external discrepancy. Regeneration of 35 files identical,
three input mutations detected and three GREEN controls. Total re-run:
167 tests, 143 PASS/24 FAIL/0 skipped, 18 targets. Per-row coverage updated;
the matrix is not declared finished. Report and limits:
`../reports/2026-10-03-issue-666-symbolic-usecmap-review.md`.
Next: resolve the notdef oracle and cycle/truncation policies; link
specific issues before fixing product. #662/#663 belong to oshtivi.


## CJK continuation and consumer — 2026-10-04

Under #676 OPEN the three relay regressions are fixed: KR is an independent
collection, CID0 keeps explicit omission in the fallback and the
ResolvedFontResource consumer resolves code→CID→Unicode before returning text. The
#513 UniJIS fixture now declares Japan1 and W for CID194; code 00E1 is not CID225.
The fixed fixture RED reveals absent Unicode, avoiding hiding it by changing
only the CID assertion. The existing 117 Adobe samples also verify the
consumer with/without ToUnicode, code origin, CID, GID and width.

CID0 policy: it contributes no text in the fallback, but keeps its advance and
admits explicit ToUnicode. An additional RED test detected a spurious space when
all codes are .notdef; empty output is preserved at both fallback levels.
Truncated renderer codes produce an error; unmapped ones keep their code,
lack CID/Unicode and use DW. A private registry does not activate Adobe tables;
CIDSystemInfo and its strings may be indirect.

The offline regeneration and provenance hashes match. Evidence and current
commands in docs/reports/2026-10-04-issue-666-evidence/. The final validation is
recorded in TASKS.md on completion; do not transfer intermediate results to the
final tree. Full matrix, remaining policies, revision/CI and integration remain
pending; do not close #666 nor #676 on this increment.
