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
| CUAD v1 (`theatticusproject/cuad` @ `a3c393f5…`) | `CUAD_v1/CUAD_v1.json` (verified layout): `{version, data: [510]}`; per contract, `paragraphs.qas` — one QA per category (category = id suffix after `__`), `answers: [{text, answer_start}]` with clause snippets into the contract text; the text itself ships as `CUAD_v1/full_contract_txt/**/*.txt`; PDFs under `CUAD_v1/full_contract_pdf/**` (510 EDGAR contracts; PDF and TXT share the filename stem) | every contract whose stem has a PDF, a master TXT and gold clauses (the TXT is required for the precision proxy; excluded counts are published by the gate) |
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
- Micro F1 = harmonic mean of the population-level recall and the
  population-level proxy precision. Categories publish their own recall and
  clause counts but no per-category F1: the precision proxy is only defined
  against the whole-document master text, so a per-category precision would
  not be a measurable quantity here.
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

## Negative controls (mechanical)

Per-pair mutation controls (drop-token / corrupt-char must score >0, else the
run aborts) are implemented in the **corpusgen** gate, where the content
metric is a token multiset; they are not what proves the t7 metric alive.

The t7 gate runs a **shuffle control** instead, per document and per
profile: the extraction token stream is shuffled (fixed seed 948) and the
credited clause coverage must STRICTLY drop, because coverage depends on
contiguity, which a shuffle destroys. The control value
(`controls.shuffle_coverage`) is stored per document next to the unshuffled
credit.

Two honest limits of the shuffle control, both recorded in the output:
- a document whose unshuffled credit is already 0 cannot show a strict
  decrease; it is recorded with `controls.skipped = true` and counted in
  `summary.<profile>.controls_skipped` rather than silently passing;
- the control proves the metric is order-sensitive, not that it is
  accurate; the automaton's exactness is proven separately by
  differential tests against a brute-force oracle (`t7_gate_test.py`).

The gate also refuses to run on an empty ground-truth document (no gold
clauses) and on an empty extraction, so a 1.0 or 0.0 cannot come from
comparing nothing against nothing.

## Output

- Exporter: `oxidize-pdf-core/examples/t7_export.rs`, a thin `main` over the
  shared `examples/export_common.rs`, which owns the envelope for BOTH
  benchmark exporters: `{schema, crate_version, extraction_config, results:
  [[name, {strict|recovery: {ok, error, page_count, page_errors, pages}}]]}`.
  Per-page extraction failures are recorded in `page_errors` as
  `"<index>: <message>"` with an empty slot in `pages` (index alignment), so
  a page-level regression is visible instead of silently becoming blank.
  Usage errors exit 2, runtime failures exit 1, for both exporters.
- Gate: `tools/benchmarks/t7_gate.py` (stdlib + unittest companion
  `t7_gate_test.py`), schema `oxidize-pdf-t7-gate/v1`. Shared pieces live in
  `tools/benchmarks/edit_metrics.py` (pure metrics + hashes) and
  `tools/benchmarks/gate_common.py` (binary discovery, exporter handshake,
  page digest formula), each with its own unittest companion.
- Record files under `docs/benchmarks/t7-enterprise-2026-12/`:
  `export-raw.json`, `per-doc.json`, `summary.json`, `README.md`,
  `SHA256SUMS`. Category aggregates live inside `summary.json` (no separate
  `per-category.json`).
- Rule 1 (no corpus text in git): page texts are never committed. Each
  document/profile carries `pages_digest = SHA256(concat(SHA256(page_i.utf8)
  .hexdigest() for i in order))`, pinned as a literal in
  `gate_common_test.py`.
- Integrity: the gate verifies the committed
  `test-corpus/t7-enterprise/cuad/manifest.json` itself, before scoring, and
  in both directions — every pinned file under the scored prefixes must
  match its bytes, and every file on disk under those prefixes must be
  pinned. Manifest paths must be relative and traversal-free and resolve
  inside `files/`. Pins prefer SHA-256 (primary); git blob ids are retained
  as informational values. `bash test-corpus/t7-enterprise/<ds>/download.sh
  --verify` remains the operator-facing check but is not the gate's
  integrity source.
- Population accounting: `summary.json` publishes
  `population_breakdown = {gold_docs, pdf_docs, master_docs, scored}`, so the
  510/510/200/196 denominators come from the gate, not from prose.
- Percentiles: nearest-rank (`ceil(q*n)-1`), stated in `summary.json`.
- Controls: the shuffle control must strictly reduce credited coverage; a
  document with zero credited coverage cannot exercise it and is recorded
  with `controls.skipped = true`, counted as `controls_skipped` in
  `summary.json`, never silently passed.

## Attribution obligations

Published artifacts carry the CC BY attribution lines for CORD/CUAD/SROIE
required by the 2026-12-23 audit, and the FinTabNet.c CDLA notice.
