# Enterprise extraction evidence: CUAD contracts (T7, 2026-12)

First sealed enterprise baseline for #948 (AC4) on the native-PDF surface:
real EDGAR contracts with human clause annotations (CUAD v1), graded by
`tools/benchmarks/t7_gate.py` (schema `oxidize-pdf-t7-gate/v1`) with
`oxidize-pdf-core/examples/t7_export.rs`. Metric contract frozen in
`docs/benchmarks/t7-enterprise-design-2026-12-25.md` before any score was
computed. This record is evidence for **contracts**; invoices and financial
tables have no native claim here (see Limits).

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
  (runs < 3 tokens of a longer snippet credit 0). Computed exactly via a
  suffix automaton over the extraction token stream. Contiguity charges
  reading order, header/footer interruption and segmentation on purpose —
  this is not a token-bag score.
- **Precision proxy** (anti-hallucination): share of extracted tokens also
  occurring in the CUAD master text (token multiset intersection). It is a
  reference-set check — #948 states CUAD has no full-text gold, so no
  `Edit_dist` claim is made on it.
- **F1** = harmonic mean of micro-averaged coverage and proxy.
- Control: every document additionally scores its **shuffled** extraction;
  the gate aborts if a shuffle does not strictly reduce credited coverage
  (contiguity is genuinely being measured). 196/196 controls fired.

## Results (micro over 196 documents; identical for strict and recovery)

| Metric | Value |
| --- | ---: |
| Clause coverage | **0.8672** |
| Precision proxy | **0.9881** |
| F1 | **0.9237** |
| Docs scored / unscored | 196 / 0 |
| Coverage p10 / p50 / p90 | 0.747 / 0.905 / 1.000 |
| F1 p10 / p50 / p90 | 0.849 / 0.944 / 1.000 |
| Docs with coverage < 0.7 | 16 (2 below 0.5) |

Per-document headline rows (coverage, proxy, F1, token denominators,
shuffle-control value, `pages_digest`): `per-doc.json`; category
aggregates: `summary.json`; exporter record (page texts reduced to one
SHA-256-derived digest per profile): `export-raw.json`.

Weakest categories (fully covered clauses / clauses): Affiliate
License-Licensor 0.29, Joint Ip Ownership 0.53, Uncapped Liability 0.54,
Change Of Control 0.57, Expiration Date 0.57, Audit Rights 0.59, Ip
Ownership Assignment 0.60. Strongest: Third Party Beneficiary 1.00,
Document Name 0.97, Governing Law 0.94.

Reading: extraction faithfully reproduces the contract text (proxy 0.988,
and the worst-scoring document extracts **exactly** the master's 435
tokens). Coverage loss is concentrated in short/rare clauses and clauses
that span page boundaries: headers and reflow interrupt contiguous runs —
the failure mode contiguity is designed to charge, not lost content.
Strict equals recovery on every document: these born-digital EDGAR PDFs
need no tolerant parsing, which is a property of the corpus, not evidence
about corrupted containers (that side is the corpusgen gate's claim).

## AC5: next numeric targets (floors sealed from this baseline)

Future releases must not regress below (strict profile, same 196-document
population and metric contract):

- micro clause coverage ≥ **0.86**
- micro precision proxy ≥ **0.98**
- micro F1 ≥ **0.92**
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

Re-run determinism was verified during preparation: two independent runs
produced identical headline values.

Attribution: CUAD v1 (The Atticus Project), CC BY 4.0, as pinned in the
2026-12-23 license record. Related: #948 (goal), #947 (metric lineage),
`docs/benchmarks/t7-enterprise-design-2026-12-25.md` (contract).
