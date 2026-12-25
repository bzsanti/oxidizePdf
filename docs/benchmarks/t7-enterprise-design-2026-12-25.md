# T7 enterprise harness: AC3 design contract (2026-12-25)

Design record for the #948 AC3 evaluation harness, frozen against issue
scope, the license audit of 2026-12-23
(`docs/benchmarks/enterprise-corpora-licenses-2026-12-23.md`) and the
claim discipline in `test-corpus/t7-enterprise/README.md`. All metric
definitions below are harness contracts: the baseline record (AC4) and its
targets (AC5) may not silently reinterpret them.

## Scope decisions (2026-12-25)

1. **Native surface = CUAD.** Consistent with the tier README: among the
   pinned corpora only CUAD carries text-level gold over real PDF
   containers (EDGAR contracts). (Amended 2026-12-25 after download audit:
   the FinTabNet.c pin turned out to carry no PDF container — see Corpora.)
   CORD/SROIE/PubTables-1M stay in the tier as **seam-layer**
   (image-container) evidence and produce no parser-only claim.
2. **Invoices.** Maintainer decision 2026-12-25: invoice evidence must not
   be dropped. Facts from this session's primary-source verification:
   - CORD v2 and SROIE are already pinned (`7f0115a4…`, `bffe40c2…`): the
     invoice *type* is covered at the seam layer today.
   - No public invoice corpus met the tier bar (exists + scripted download
     + license) for a **native PDF** claim: InvoiceCI unverifiable to exist;
     DocILE requires an access form (violates AC2); FATURA (Zenodo
     `10371464`, CC BY-4.0, verified) is 20,000 template-generated jpgs —
     adds synthetic seam volume, no parser evidence; VRDU/OpenInvoice/
     RECAVID/InvoiceCatcher had no verifiable primary artifact this session.
   - Therefore the **native-PDF invoice claim is deferred to the corpusgen
     instrument** (synthetic invoice-form cells: real PDF containers, sealed
     ground truth, no redistribution constraint). This repo publishes the
     contract need; the instrument repo (owned separately) implements cells.
     Until such cells are sealed, the record states: *invoices are graded at
     the seam layer only*.

## Corpora and populations

| Corpus | Gold artifact | Population for AC4 |
| --- | --- | --- |
| CUAD v1 (`theatticusproject/cuad` @ `a3c393f5…`) | `CUAD_v1/CUAD_v1.json` (verified layout): `{version, data: [510]}`; per contract, `paragraphs.qas` — one QA per category (category = id suffix after `__`), `answers: [{text, answer_start}]` with clause snippets into the contract text; the text itself ships as `CUAD_v1/full_contract_txt/**/*.txt`; PDFs under `CUAD_v1/full_contract_pdf/**` (510 EDGAR contracts; PDF and TXT share the filename stem) | every contract whose stem has both a PDF and a JSON entry |
| FinTabNet.c (`bsmock/FinTabNet.c` @ `e5673a90…`) | — | **excluded from the native baseline (verified 2026-12-25, see below)** |

**FinTabNet.c finding (2026-12-25, post-download audit).** The tier
README's claim that `FinTabNet.c-PDF_Annotations.tar.gz` contains PDF pages
is false as pinned: the tarball holds 77,437 table-annotation JSONs
(`cells[]` with `pdf_bbox`/`pdf_text_content`) and **no PDF container**;
`FinTabNet.c-Structure.tar.gz` carries the image+XML structure split.
Neither publishes the original PDFs, so no native parser surface can be
built from this pin. The corpora stay in the tier as table-structure gold
for seam-layer or instrument-synthetic PDF consumption, and the native
**financial-tables claim joins invoices as deferred**: it needs table-form
cells from the corpusgen instrument (same disposition as decision 2 above).

## Profiles

Same two product profiles as the corpusgen gate: `strict`
(`ParseOptions::strict()`) and `recovery` (`ParseOptions::tolerant()`),
extraction `PlainTextExtractor::with_config(preserve_layout())`, leaf order
`stream`. Failures to open are data (error strings recorded), never zeros.

## Metric contracts

Common preprocessing: Unicode NFC, then whitespace collapse; text is
compared as token sequences (codepoint tokens split on whitespace), which
removes byte-offset sensitivity — CUAD spans live in the CUAD authors' own
text rendering of the PDF, not in our extraction.

### CUAD — clause-span coverage F1 (per category, per document)

For each gold clause span (category, text):

- `coverage(clause)` = length of the **longest contiguous token run** of
  the clause that appears contiguously in the page-concatenated extraction,
  divided by clause token count. Fragments under 3 tokens are not counted
  as matched (keeps short boilerplate from inflating scores).
- **Typographic folding (rev. 2026-12-25, pre-scores):** both sides pass
  through NFC + whitespace fold + curly→straight quote/dash equivalence
  (`normalize_typo`). Motivation, measured on this corpus: CUAD masters
  were ASCII-normalized by their authors while the product preserves the
  PDF's original glyphs; unfolded, that mismatch alone cost ~13 points of
  coverage and ~1.2 points of proxy, i.e. the metric charged typography
  instead of content. Case is NOT folded.
- `coverage(clause)` uses a single best run: split clauses (headers or
  footers interleaved by the content stream) lose the split tail, making
  the metric charge segmentation — conservative and order-sensitive by
  design.
- Category recall = Σ covered tokens / Σ gold tokens over that category.
- Precision proxy (anti-hallucination) = tokens of the extraction also
  present in the CUAD master text of that document (token **multiset**
  intersection / extraction tokens). It is a reference-set check, not a
  full-text gold claim — #948 explicitly states no full-text gold exists
  for CUAD, so `Edit_dist` claims are prohibited for this corpus.
- Document/category F1 = harmonic mean of recall and the proxy precision.
  Aggregate population scores are micro-averaged by token counts;
  denominators (gold clauses, gold tokens, categories, documents) are
  published with the record.

### FinTabNet.c — deferred with the native tables surface

No metric contract is frozen for this corpus while its pin carries no PDF
container (see finding above). When table-form PDF cells exist (instrument
or a future license-cleared source), the intended contract is the
corpusgen-gate `content/stream_edit_dist` pair over the annotated page
word-stream (`pdf_text_content` joined per table), to be frozen in a design
amendment before implementation — not assumed here.

## Negative controls (mechanical, every scored pair)

Inherited per-pair mutation controls (drop-token / corrupt-char must score
>0; otherwise the run aborts). CUAD additionally runs a **shuffle control**
per document: the extraction token stream is shuffled and clause coverage
must drop materially (shuffled stream charges the contiguity term); the
control value is stored per document.

## Output

- Exporter: `oxidize-pdf-core/examples/t7_export.rs` (same JSON envelope
  `oxidize-pdf-corpusgen-export/v1`-style, keyed by corpus/document).
- Gate: `tools/benchmarks/t7_gate.py` (stdlib + its unittest companion
  `t7_gate_test.py`), schema `oxidize-pdf-t7-gate/v1`, writes `export-raw`
  (no corpus-derived text — rule 1 of the instrument applies equally to
  CUAD/FinTabNet content: page texts are stored as SHA-256), `per-doc.json`,
  `per-category.json`, `summary.json` under
  `docs/benchmarks/t7-enterprise-2026-12/`.
- Integrity: `~/datasets/t7-enterprise/<corpus>/` content re-verified via
  each `test-corpus/t7-enterprise/*/download.sh --verify` before scoring;
  the gate refuses to run on a mismatched tree.

## Attribution obligations

Published artifacts carry the CC BY attribution lines for CORD/CUAD/SROIE
required by the 2026-12-23 audit, and the FinTabNet.c CDLA notice.
