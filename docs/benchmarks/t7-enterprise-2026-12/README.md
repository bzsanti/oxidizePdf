# Enterprise extraction evidence: CUAD contracts (T7, 2026-12)

First sealed enterprise baseline for #948 (AC4) on the native-PDF surface:
real EDGAR contracts with human clause annotations (CUAD v1), graded by
`tools/benchmarks/t7_gate.py` (schema `oxidize-pdf-t7-gate/v1`) with
`oxidize-pdf-core/examples/t7_export.rs`. Metric contract frozen in
`docs/benchmarks/t7-enterprise-design-2026-12-25.md` before any score was
computed. This record is evidence for **contracts**; invoices and financial
tables have no native claim here (see Limits).

**Revision 2026-12-25 (pre-merge):** the first sealed run scored without
typographic folding and published coverage 0.8672 / proxy 0.9881.
Investigation of the unmatched tail showed it is dominated by CUAD's
ASCII-normalized masters (`JOHN'S`, `AZUL-ATR`) against the product's
faithful PDF glyphs (`JOHN’S`, `AZUL–ATR`) - the metric was charging
typography, not content. The contract now folds quote/dash equivalence
(design doc, `normalize_typo`); numbers below are the corrected contract.
Case is not folded. The floors in the first revision (0.86/0.98/0.92)
sealed measurement noise and are superseded.

## Provenance

| Input | Identity |
| --- | --- |
| Product crate | `oxidize-pdf` 5.10.0 workspace sources at this PR's tip (library identical to develop `02f3dcc2`; the PR adds examples + tools + docs only) |
| Toolchain | rustc 1.96.0, Python 3.12.3 (standard library only) |
| Corpus | CUAD v1, `theatticusproject/cuad` @ `a3c393f5d103fd0c516374e4fdff676c8176dcb1` (CC BY 4.0) |
| Integrity | 711 files under the scored prefixes re-verified against the committed manifest before scoring (SHA-256 for the 10 LFS pins, git blob ids for the 701 plain files); the gate aborts on any mismatch |
| License record | `docs/benchmarks/enterprise-corpora-licenses-2026-12-23.md` |

## Protocol

- Population: **196 contracts** = gold∩PDF∩TXT masters. The CUAD pin ships
  510 PDFs and all 510 qas annotations but only 200 `.txt` masters; the
  precision proxy requires the master, so 310 contracts are **not** silently
  scored — the denominator is 196.
- Profiles: `strict` (`ParseOptions::strict()`) and `recovery`
  (`ParseOptions::tolerant()`), extraction
  `PlainTextExtractor::with_config(preserve_layout())`, leaf order `stream`.
- **Clause coverage** (primary): for every gold answer snippet, the longest
  contiguous token run also present in the extraction, ÷ snippet tokens
  (runs < 3 tokens of a longer snippet credit 0). NFC + whitespace +
  typographic folding on both sides. Exact computation via suffix automaton.
  Contiguity charges reading order, header/footer interruption and
  segmentation on purpose — this is not a token-bag score.
- **Precision proxy** (anti-hallucination): share of extracted tokens also
  occurring in the CUAD master text (token multiset intersection, same
  folding). It is a reference-set check — #948 states CUAD has no full-text
  gold, so no `Edit_dist` claim is made on it.
- **F1** = harmonic mean of micro-averaged coverage and proxy.
- Control: every document additionally scores its **shuffled** extraction;
  the gate aborts if a shuffle does not strictly reduce credited coverage
  (contiguity is genuinely being measured). 196/196 controls fired.

## Results (micro over 196 documents; identical for strict and recovery)

| Metric | Value |
| --- | ---: |
| Clause coverage | **0.9957** |
| Precision proxy | **0.9995** |
| F1 | **0.9976** |
| Docs scored / unscored | 196 / 0 |
| Coverage p10 / p50 / p90 | 0.977 / 0.998 / 1.000 |
| Docs with coverage < 0.9 | 5 |
| Docs at full coverage | 52 |

Per-document headline rows (coverage, proxy, F1, token denominators,
shuffle-control value, `pages_digest`): `per-doc.json`; category
aggregates: `summary.json`; exporter record (page texts reduced to one
SHA-256-derived digest per profile): `export-raw.json`.

Weakest categories (fully covered clauses / clauses): Agreement Date 0.81,
Parties 0.84, Effective Date 0.85, Competitive Restriction Exception 0.91,
Revenue/Profit Sharing 0.91 — short snippets where a page boundary or
column reflow interrupts the contiguous run: the failure mode contiguity
is designed to charge.

Reading: on born-digital EDGAR contracts the product recovers essentially
all clause content (coverage 0.9957, 52/196 documents exact) and invents
nothing (proxy 0.9995: 0.05% of extracted tokens are absent from the
reference text). Strict equals recovery on every document: this corpus
exercises the parser, not the recovery side (corrupted-container claims
belong to the corpusgen gate).

## AC5: next numeric targets (floors sealed from this baseline)

Future releases must not regress below (strict profile, same 196-document
population and metric contract):

- micro clause coverage ≥ **0.99**
- micro precision proxy ≥ **0.99**
- micro F1 ≥ **0.99**
- docs_unscored = **0**

Improvement targets beyond the floors are a product decision; this record
only seals what the current version demonstrably achieves.

## Limits of this record

- **Contracts only.** No native invoice or financial-tables claim exists:
  the download audit (design doc, 2026-12-25) showed no pinned public
  corpus supplies PDF containers for those types; they are deferred to
  instrument-synthetic cells (maintainer decision 2026-12-25).
- CORD/SROIE/PubTables-1M are seam-layer (image) corpora; they appear in no
  score above.
- 196 of 510 CUAD contracts (TXT-master availability), English EDGAR
  filings: population, not coverage of contract practice at large.
- Clause coverage is order-sensitive by design; a score here can be beaten
  by reflow loss even when the token bag survives — the corpusgen gate
  separates those two failure modes.

## Reproduce

```sh
cargo build --release -p oxidize-pdf --example t7_export
bash test-corpus/t7-enterprise/cuad/download.sh --verify
python3 -m unittest discover -s tools/benchmarks -p 't7_gate_test.py'
python3 tools/benchmarks/t7_gate.py --out docs/benchmarks/t7-enterprise-2026-12
sha256sum -c docs/benchmarks/t7-enterprise-2026-12/SHA256SUMS
```

Attribution: CUAD v1 (The Atticus Project), CC BY 4.0, as pinned in the
2026-12-23 license record. Related: #948 (goal), #947 (metric lineage),
`docs/benchmarks/t7-enterprise-design-2026-12-25.md` (contract).
