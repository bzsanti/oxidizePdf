# Enterprise benchmark corpora: license and redistribution audit (#948)

Input to acceptance criterion 1 of #948 ("License and redistribution terms recorded per dataset
before integration"). The repository stores download scripts and SHA-256 manifests only, never
corpus bytes. Every claim below was verified against a primary source; where a claim rests on a
secondary attestation, that is stated. HF pins were re-verified against the HF API on 2026-12-23.

## Summary

| Dataset | Document role | License (stated) | Scripted download | Public derived outputs | Redistribution | Verdict |
| --- | --- | --- | --- | --- | --- | --- |
| **CORD** (v2) | invoices | CC BY 4.0 | yes (HF, ungated) | yes | yes, with attribution | **integrable** |
| **SROIE** (ICDAR2019) | invoices | CC BY 4.0 (not publicly quotable; see notes) | no on official portal; yes via third-party HF mirror | yes if CC BY holds | mirror-only | **conditional** (see notes) |
| **FinTabNet** | financial tables | CDLA-Permissive (original, per author card) | no — original host defunct | yes | only via HF derivatives | **substitute**: pin `bsmock/FinTabNet.c` |
| **PubTables-1M** | financial tables | CDLA-Permissive-2.0 | yes (HF, ungated) | yes | yes | **integrable** (~117 GB) |
| **CUAD** | contracts | CC BY 4.0 | yes (HF and GitHub raw, ungated) | yes | yes, with attribution | **integrable** |
| **InvoiceCI** | invoices | — | — | — | — | **excluded** (decision below); replacement open for AC3 |

Pinnable integrity: HF-hosted corpora pin `dataset@revision` plus per-file SHA-256 from
`GET https://huggingface.co/api/datasets/<id>/tree/<sha>` (`lfs.oid`). Verified live this session:
CORD v2 `7f0115a4b758a71d6473b8d085751692da2fef98`, FinTabNet.c `e5673a90b98d02c4832f9e836d72762f0e8933a0`,
PubTables-1M `35b1c097807e0b07ec5313879b85956b7b3890db`, CUAD `a3c393f5d103fd0c516374e4fdff676c8176dcb1`,
SROIE mirror `bffe40c26759f3376ec2b3ae9031dbba54cd587c`. All five: `gated: false`. No host
publishes a standalone checksum file; the tree API is the integrity source.

## Maintainer decisions (2026-12-23)

- **SROIE: accepted via the third-party HF mirror**, on the condition that the
  source is named: manifests and published artifacts cite the mirror revision
  AND the ICDAR competition origin, and record that the mirror is a
  corrected/extended snapshot, not the byte-original.
- **InvoiceCI: excluded** from the tier (artifact not verifiable to exist).
  Choosing a replacement (DocILE / FATURA / VRDU candidates) is deferred to the
  AC3 harness design.
- Scope note recorded with both decisions: SROIE/CORD/PubTables payloads are
  images, so their numbers belong to the OCR-seam layer, not to native
  extraction claims (see `test-corpus/t7-enterprise/README.md`).

## Per-dataset terms

### CORD — Consolidated Invoice Receipt Dataset (invoices)

- Official repo `github.com/clovaai/cord` README: *"This work is licensed under a Creative
  Commons Attribution 4.0 International License."*
- Official HF org: `naver-clova-ix/cord-v1` and `cord-v2`; v2 card metadata `license: cc-by-4.0`,
  ungated, parquet splits 800/100/100.
- Scope caveat: only 1,000 of the ~11,000 described receipts were ever released, and README
  2019-12-12: *"Some class labels shown in the original paper were removed due to Indonesian
  legal issues. In particular, the store_info, payment_info, and etc fields have been removed."*
  KIE field-F1 must enumerate only the shipped classes.
- Claims of CC BY-NC-SA in third-party catalogues are contradicted by the primary repo.

### SROIE — ICDAR2019 scanned receipts (invoices)

- Only live official host `rrc.cvc.uab.es/?ch=13` (HTTP only). Downloads page: *"You will need to
  register to get access to the download section."* No license text appears on any public page;
  the license statement sits behind the login wall.
- The mirror `jsdnrs/ICDAR2019-SROIE` (HF, ungated, `cc-by-4.0`, contains `LICENSE`/`NOTICE`)
  documents: *"The original dataset is licensed under the CC-BY-4.0 as noted on the ICDAR's Robust
  Reading Competition website for this dataset"*. The uploader is not the rights holder; the claim
  could not be independently confirmed today (the archive snapshot was unreachable during the
  audit). The mirror is also corrected/extended (adds 14 missing task-3 test labels), so it is
  **not** the byte-original: manifests must cite mirror revision, never "ICDAR original".
- Consequence for AC2: no credential-less `download.sh` exists on the official channel. If SROIE
  is kept, it is pinned against the HF mirror with this provenance caveat recorded beside it.

### FinTabNet — financial tables

- Original IBM DAX channel is defunct: `developer.ibm.com/exchanges/data/all/fintabnet/`
  redirects to the catalog root and the download CDN does not resolve. No file-level hashes of
  the original are retrievable; no license quote is possible from a live primary page.
- Author-grade secondary record: the `bsmock/FinTabNet.c` card states *"According to the dataset
  website, the license of the original FinTabNet dataset is CDLA-Permissive."* The mirror itself
  carries HF tag `cdla-permissive-2.0`, ungated, with `extract_fintabnet.sh`.
- `bsmock/FinTabNet.c` is a corrected/curated derivative by the Table-Transformer authors
  (arXiv 2303.00717): *"removed whose annotations could not be corrected or verified"*-style
  curation, fewer samples than the original. The `docling-project/FinTabNet_OTSL` re-release is
  tagged `license: other` with no text in the card — do not pin it without terms from ds4sd.
- Source PDFs are SEC EDGAR filings (public domain); the licensing weight is on the annotation
  release, which is CDLA-Permissive per the records above.
- Decision recorded: **substitute** the original with `bsmock/FinTabNet.c`, labelled as the
  derivative it is.

### PubTables-1M — table detection + structure

- Canonical: HF `bsmock/pubtables-1m` (the GitHub repo 404s). Front-matter and HF tag:
  `cdla-permissive-2.0`; ungated; 18 `tar.gz` files, ~117 GB; card: *"we only support downloading
  the dataset as tar.gz files… use a command such as wget"*.
- CDLA-Permissive-2.0 permits sharing received data, Derivated Sources and outputs; keep the
  dataset Notice with any redistributed archive; no credit obligation on benchmark outputs.
- Page images derive from PubMed Central open-access articles; underlying article licenses stay
  with publishers — acceptable for a scores+manifest repository that never stores page images.

### CUAD — Contract Understanding Atticus Dataset (contracts)

- Site `atticusprojectai.org/legal/`: *"CUAD — CC BY 4.0"*, *"CUAD Labeling Handbook — CC0 1.0"*.
  HF `theatticusproject/cuad` metadata `cc-by-4.0`, ungated; GitHub `The-Atticus-Project/cuad`
  ships `data.zip` in-tree.
- Caveat: the GitHub repo carries **no LICENSE file**; the legal page and HF metadata are the
  authoritative statements. Contracts are SEC EDGAR exhibits (US government records).
- Matches #948 scope: clause-span coverage F1 only; CC BY 4.0 permits publishing derived spans.

### InvoiceCI — excluded

No verifiable artifact. Checked during the audit: arXiv API (`all:"InvoiceCI"` → 0 results), ACL
Anthology EMNLP 2022 full-event listing including industry track (0 "invoice" titles), GitHub
repo search (only unrelated matches), HF dataset search (empty), OpenAlex and Crossref title
searches (no match). The #948 body's citation cannot be recorded with any license. The goal
should replace it (candidates with known public terms: DocILE — access form required; FATURA —
Zenodo, CC BY; VRDU line-items; OpenInvoice) or drop the second invoice corpus.

## Obligations to carry into the harness

- Attribution lines in any published enterprise-benchmark artifact naming the CC BY sources
  (CORD, CUAD, SROIE-if-used) per §attribution of each license.
- CDLA "Notice" preserved wherever PubTables-1M / FinTabNet.c archives are mirrored by CI caches.
- Manifests record: dataset id or repo@commit, HF revision SHA, per-file `lfs.oid` SHA-256, and
  the exact source sentence for derivative claims (SROIE mirror, FinTabNet.c).
