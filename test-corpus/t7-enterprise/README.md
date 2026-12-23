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

Not included, pending maintainer scope decisions recorded in
`docs/benchmarks/enterprise-corpora-licenses-2026-12-23.md`:

- **SROIE**: official ICDAR channel requires registration; only a third-party
  HF mirror (`jsdnrs/ICDAR2019-SROIE`) is credential-less, with unverified
  provenance of the CC BY 4.0 claim.
- **InvoiceCI**: the dataset cited by #948 could not be located in any primary
  index; replacement is an open decision.

## Determinism contract

Each `manifest.json` pins the repo, one immutable revision, and per-file
integrity: 64-hex SHA-256 (`lfs.oid`) for LFS objects, 40-hex git blob id for
plain files. `download.sh` fetches via the `resolve/<revision>` endpoint and
verifies every byte before accepting it. The tier tests
(`oxidize-pdf-core/tests/t7_enterprise.rs`) re-validate manifests on every PR
and verify the full tree when a corpus is present; absent corpora skip
gracefully (T0–T6 pattern).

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
