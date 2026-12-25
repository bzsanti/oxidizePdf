# Enterprise extraction evidence: CUAD contracts (T7, 2026-12)

First sealed enterprise baseline for #948 (AC4) on the native-PDF surface:
real EDGAR contracts with human clause annotations (CUAD v1), graded by
`tools/benchmarks/t7_gate.py` (schema `oxidize-pdf-t7-gate/v1`) with
`oxidize-pdf-core/examples/t7_export.rs`. Metric contract source of truth:
`docs/benchmarks/t7-enterprise-design-2026-12-25.md`. This record is
evidence for **contracts**; invoices and financial tables have no native
claim here (see Limits).

## Revision history

- 2026-12-25 rev 1 (pre-merge): sealed without typographic folding
  (coverage 0.8672 / proxy 0.9881 / F1 0.9237). Decomposition showed the
  unmatched tail was CUAD's ASCII-normalized masters (`JOHN'S`) versus the
  product's faithful PDF glyphs (`JOHN’S`): typography charged as content.
  Floors from rev 1 (0.86/0.98/0.92) encoded measurement noise; superseded.
- 2026-12-25 rev 2: contract + QR fixes. Typography folding is now
  contractual (case NOT folded); manifest verification is bidirectional
  (unpinned files abort too) with sha256 as the primary pin (git blob ids
  kept informational); per-document `page_errors` from the exporter are
  recorded; excluded-document counts are published by the gate itself;
  zero-coverage documents declare `controls.skipped` instead of silently
  passing. Headline values are unchanged from rev 1's corrected contract.

## Provenance

| Input | Identity |
| --- | --- |
| Product crate | `oxidize-pdf` 5.10.0 workspace sources at this PR's tip (library identical to develop `02f3dcc2`; the PR adds examples + tools + docs only) |
| Toolchain | rustc 1.96.0, Python 3.12.3 (standard library only) |
| Corpus | CUAD v1, `theatticusproject/cuad` @ `a3c393f5d103fd0c516374e4fdff676c8176dcb1` (CC BY 4.0) |
| Integrity | Bidirectional check of 711 scored-prefix files against the committed manifest before scoring: every pin verified against bytes (SHA-256 primary; git blob id informational) and every file on disk under the prefixes required to be pinned; paths validated relative/contained. Any violation aborts |
| Exporter binary | SHA-256 `9024755a26933604…` (recorded by the gate in `summary.json`) |
| License record | `docs/benchmarks/enterprise-corpora-licenses-2026-12-23.md` |

## Protocol (summary; the design doc is normative)

- Population: **196 contracts** = gold∩PDF∩TXT masters (gate-published
  breakdown: 510 gold docs, 510 PDFs, 200 masters). The pin ships only 200
  `.txt` masters, so 310 contracts are excluded from scoring; the exclusion
  is computed by the gate (`population_breakdown`), not only narrated.
- Profiles: `strict` / `recovery` (`ParseOptions::strict()` /
  `ParseOptions::tolerant()`), extraction
  `PlainTextExtractor::with_config(preserve_layout())`, leaf order `stream`,
  thresholds recorded in the export envelope.
- **Clause coverage** (primary): longest contiguous token run per gold
  answer snippet ÷ snippet tokens; runs < 3 tokens of a longer snippet
  credit 0. NFC + whitespace + **typographic folding** (`fold_typography=
  True`, case not folded) on both sides; exact via suffix automaton.
- **Precision proxy**: share of extracted tokens occurring in the CUAD
  master text (token multiset, same folding). Reference-set check; #948
  prohibits full-text `Edit_dist` claims on CUAD.
- **F1**: harmonic mean of micro coverage and micro proxy. Category
  aggregates publish token recall (`covered_tokens/gold_tokens`) AND
  `fully_covered_clauses` counts.
- Percentiles: **nearest-rank** (`ceil(q*n)-1`), stated in `summary.json`.
- Control: shuffled-extraction coverage must STRICTLY reduce credited
  coverage per document, else abort; documents with zero credit record
  `controls.skipped=true` (counted in the summary).

## Results (micro over 196 documents; identical for strict and recovery)

| Metric | Value |
| --- | ---: |
| Clause coverage | **0.9957** |
| Precision proxy | **0.9995** |
| F1 | **0.9976** |
| Docs scored / unscored | 196 / 0 |
| Controls skipped | 0 |
| Coverage p10 / p50 / p90 (nearest-rank) | 0.977 / 0.998 / 1.000 |
| Docs with coverage < 0.9 | 5 |
| Docs at full coverage | 52 |
| Exporter page errors | 0 (recorded per document in `per-doc.json`) |

Per-document rows: `per-doc.json` (headline metrics, `page_errors`,
`pages_digest` — formula pinned in `gate_common.pages_digest`:
sha256 of the concatenated per-page sha256 hexes). Category aggregates
(recall + clause counts): `summary.json`. Exporter record without page
texts: `export-raw.json`.

Weakest categories by clause completeness (fully covered / total):
Agreement Date 0.81, Parties 0.84, Effective Date 0.85, Competitive
Restriction Exception 0.91, Revenue/Profit Sharing 0.91 — short snippets
where a page boundary or reflow interrupts the contiguous run: the failure
mode contiguity charges. Strongest: Third Party Beneficiary 1.00,
Document Name 0.97, Governing Law 0.94.

Reading: on born-digital EDGAR contracts the product recovers essentially
all clause content (52/196 documents exact) and invents nothing (proxy
0.9995). Strict equals recovery on every document: this corpus exercises
the parser, not the recovery side (corrupted-container claims belong to
the corpusgen gate).

## AC5: next numeric targets (floors sealed from this baseline)

Future releases must not regress below (strict profile, same 196-document
population and metric contract):

- micro clause coverage ≥ **0.99**
- micro precision proxy ≥ **0.99**
- micro F1 ≥ **0.99**
- docs_unscored = **0**

## Limits of this record

- **Contracts only.** No native invoice or financial-tables claim exists:
  the download audit (design doc) showed no pinned public corpus supplies
  PDF containers for those types; both are deferred to instrument-synthetic
  cells (maintainer decision 2026-12-25).
- CORD/SROIE/PubTables-1M are seam-layer (image) corpora; they appear in no
  score above.
- 196 of 510 CUAD contracts (TXT-master availability), English EDGAR
  filings: population, not coverage of contract practice at large.
- Clause coverage is order-sensitive by design; reflow loss charges it
  even when the token bag survives — the corpusgen gate separates those
  two failure modes.

## Reproduce

```sh
cargo build --release -p oxidize-pdf --example t7_export
bash test-corpus/t7-enterprise/cuad/download.sh --verify
python3 -m unittest discover -s tools/benchmarks -p 'gate_common_test.py'
python3 -m unittest discover -s tools/benchmarks -p 'edit_metrics_test.py'
python3 -m unittest discover -s tools/benchmarks -p 't7_gate_test.py'
python3 tools/benchmarks/t7_gate.py --out docs/benchmarks/t7-enterprise-2026-12
sha256sum -c docs/benchmarks/t7-enterprise-2026-12/SHA256SUMS
```

Attribution: CUAD v1 (The Atticus Project), CC BY 4.0, as pinned in the
2026-12-23 license record. Related: #948 (goal), #947 (metric lineage),
`docs/benchmarks/t7-enterprise-design-2026-12-25.md` (contract).
