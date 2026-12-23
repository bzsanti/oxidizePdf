# Fix confirmation: #957 regression recovered (K3, `LeafOrder::Stream` default)

Sealed gate re-run of the OmniDocBench v1.0 protocol (schema
`oxidize-pdf-omnidocbench-gate/v2`, dataset `f5f559bddf50e36f7f9899d842d0006f13ce8afc`, evaluator
`337cc26965893db3ef53ddc119a6d6bb5bde096f`, OCR disabled) against the K3 fix
(`provenance.git_sha` `f47a0399`, tree-identical to branch commit `6cfa9270`; see Scope below).
Same protocol, corpus and
commands as `docs/benchmarks/extraction-5.9.1/`; the recorded extraction identity now includes
`"leaf_order": "stream"` (`export-manifest.json` here with `summary.json`,
`official-text-per-page.json`, `official-order-per-page.json`; manifest path fields
normalized as in the other records).

## Result: full recovery of the published baseline

| Measure (921 scored pages) | 5.7.0 published | 5.9.1 (#957 regression) | fix `f47a0399` | vs 5.7.0 |
| --- | ---: | ---: | ---: | --- |
| Text block `Edit_dist`, global | 0.4757332970620679 | 0.507959924665911 | 0.47573329706206785 | **921/921 per-page identical** |
| Reading order `Edit_dist`, global | 0.29606391762852785 | 0.3271792048549392 | 0.2960639176285279 | **921/921 per-page identical** |

Counts match the sealed 5.9.1 record exactly (981 submitted, 0 failures, 921 scored, 780
native-text population), so the comparison is population-identical.

Between the 5.9.1 record and this run, all 202 previously moved pages (112 regressed + 90
improved) returned byte-for-byte to their v5.9.0 predictions. The 90 pages #899 happened to
improve on this corpus revert with the 112 it regressed: with no ground-truth-free signal
separating the two populations (`docs/benchmarks/bracketing-5.9.1/README.md`), the shipped
default no longer reorders any stream, and `LeafOrder::Bands` is the documented opt-in for
callers whose corpora show bottom-to-top shuffled single-column emission.

## Scope of this record

- Crate source: untagged fix commit `f47a0399` (recorded in `provenance.git_sha`),
  clean worktree, rustc 1.96.0. The branch history was rewritten afterwards for the
  publication path normalization (`extraction-5.9.1/README.md`); the tree-identical
  commit on the current branch is `6cfa9270`. This is the confirmation input for the
  5.10.0 release gate, not a published-version record; the release record will be
  cut against the tag per #947.
- Differential order gate re-recorded for the restored default: `t3-stress-reading-order`
  0.130577 → 0.133607 (`oxidize-pdf-core/tests/baselines/differential_order_baseline.json`);
  that cost is the deliberate consequence of not reordering already-correct streams.

## Audit

`export-manifest.json` is published with local path fields normalized
(`/home/<user>/` → `$HOME/`, values only); all sealed hashes are
path-independent.

```sh
sha256sum -c docs/benchmarks/fix-957-confirmation/SHA256SUMS
```

Numerical cross-checks (stdlib, from the committed files): per-page means above recompute as
`math.fsum(values)/921`; the per-page key sets equal those of `extraction-5.9.1`.
