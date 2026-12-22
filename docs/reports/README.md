# Reports and evidence

Contents of this directory and the criteria for adding to it.

## What is kept here

- **Decision narrative**: issue reviews, diagnoses, test contracts, handoffs.
  Format `<date>-<issue>-<topic>.md`. This is what retains value after the issue closes.
- **Aggregated results**: one small file per measurement (summary, final metrics,
  comparison tables) with its reproduction command stated.
- **Evidence tooling**: the `.rs`/`.py` that produced the measurement, when regenerating
  it would not be trivial.

## What is not kept

Regenerable run output: page dumps (`.jsonl`), build or `clippy` logs, heap/profile
(`.massif`, `.pgm`, `.stack`), intermediate captures, corpus inventories (population
`.json`), and any large single-use blob.

For those cases the correct reference is **path + SHA-256 + command**, not the file:

```text
Regenerate with: <exact command, including tool features and versions>
sha256 of the expected result: <hash>
```

Proof behind this decision: before this criteria existed the directory held 1,242 files
and 82.6 MB. 82% of the weight sat in 66 dump files — 24 of them synthetic PDFs and 10
`.jsonl` with 35.8 MB. Only 30 documents referenced anything in this directory: there was
no index, so the bulk was never consulted.

## Content rules

- No client names, personal document names or machine paths (`/home/...`) in versioned
  files: the repository is public.
- Files referenced from a report are kept even when bulky. If they must be removed, the
  report is updated in the same commit.
- A session close adds no new evidence while the existing evidence remains valid.
