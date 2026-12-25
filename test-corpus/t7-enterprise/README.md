# T7 — Enterprise document-type corpora (issue #948)

Public, license-cleared corpora for the enterprise extraction benchmark
(invoices, financial tables, contracts). Acceptance criterion 2 of #948:
this tier stores **download scripts and pinned manifests only — never corpus
bytes**. The evaluation harness (AC3) and the first baseline (AC4) build on
this ingestion layer once #947/#957 close.

## Datasets

| Directory | HF repo @ revision | Pinned payload | Benchmark role (#948) |
| --- | --- | --- | --- |
| `cord/` | `naver-clova-ix/cord-v2` @ `7f0115a4…` | 8 files, ~2.31 GB (splits + metadata) | invoices: key-field F1, text `Edit_dist` |
| `fintabnet-c/` | `bsmock/FinTabNet.c` @ `e5673a90…` | 4 files, ~3.43 GB (Structure + PDF annotations tarballs + extractor) | financial tables: TEDS |
| `pubtables-1m/` | `bsmock/pubtables-1m` @ `35b1c097…` | 5 files, ~2.73 GB (TEST-split structure subset only) | financial/general tables: TEDS |
| `cuad/` | `theatticusproject/cuad` @ `a3c393f5…` | 714 files, ~157 MB (labels + clause master + all contract PDFs + available TXTs) | contracts: clause-span coverage F1 |
| `sroie/` | `jsdnrs/ICDAR2019-SROIE` @ `bffe40c2…` | 5 files, ~510 MB (train+test parquet + LICENSE/NOTICE/README) | invoices (scanned receipts): text-block `Edit_dist`, KIE F1 |

Scope decisions recorded by the maintainer on 2026-12-23 (see the license
record for the underlying research):

- **SROIE is pinned via the third-party HF mirror**, not the official ICDAR
  portal (registration-gated). The manifest carries a `provenance` field and
  every published artifact must cite both the mirror revision and the ICDAR
  competition source: the mirror is a corrected/extended snapshot (adds 14
  task-3 test labels, strips EXIF, xyxy bboxes), not the byte-original.
- **InvoiceCI is excluded**: the dataset cited by #948 could not be located in
  any primary index; replacing it (DocILE / FATURA / VRDU candidates) remains
  open for the AC3 harness design.

## Determinism contract

Each `manifest.json` pins the repo, one immutable revision, and per-file
integrity: LFS objects pin 64-hex SHA-256 (HF `lfs.oid`), plain git files
pin the 40-hex blob id. Since 2026-12-25 every `cuad/` entry also carries a
content SHA-256 (the gate verifies SHA-256 first and keeps the blob id
informational), because a release-gating record must not rest on SHA-1
alone; the same upgrade applies when other datasets' files are first
downloaded for gating. `download.sh` fetches via the `resolve/<revision>`
endpoint and verifies every byte before accepting it. The tier tests
(`oxidize-pdf-core/tests/t7_enterprise.rs`) re-validate manifests on every PR
and verify the full tree when a corpus is present; absent corpora skip
gracefully (T0–T6 pattern).

## What each corpus measures (claim discipline)

The pinned payloads differ in container, and the AC3 harness must not blur
them:

- **Native extraction claims (oxidize-pdf parser surface):** `cuad/` (510 real
  EDGAR PDFs; `CUAD_v1.json` qas answers + `full_contract_txt` as text gold).
  Correction 2026-12-25, after downloading the pin: `fintabnet-c/`'s
  PDF_Annotations tarball contains table-annotation JSONs only, no PDFs, so
  it provides **no native surface** (see
  `docs/benchmarks/t7-enterprise-design-2026-12-25.md`); `fintabnet-c/` is
  structure/image gold and joins the seam/synthetic layer.
- **Image-container claims (OCR seam, caller-supplied engines per #903):**
  `sroie/` and `cord/` ship receipt *images* (HF parquet rows: image bytes +
  annotations) and `pubtables-1m/` ships table images. Any published number
  from these measures the caller's OCR pipeline wrapped around the container,
  never the parser alone. Enterprise scanned PDFs (JPX/JBIG2) sit at the seam
  tracked by #950.

## Usage

```bash
bash cord/download.sh          # ensure: fetch/repair the pinned tree into cord/files/
bash cord/download.sh --verify # verify only; nonzero on any mismatch
bash cord/download.sh --list   # print manifest-relative paths
cargo test --test t7_enterprise
```

## License obligations carried by consumers of results

CORD and CUAD are CC BY 4.0 (visible attribution required in published
benchmark artifacts); PubTables-1M and FinTabNet.c are CDLA-Permissive-2.0
(preserve the dataset Notice on shared copies). Full terms and sources:
`docs/benchmarks/enterprise-corpora-licenses-2026-12-23.md`.
