# #620 QR fixes

Issue: #620 — benchmark(quality): define a consistent OmniDocBench text serialization contract — https://github.com/bzsanti/oxidizePdf/issues/620

All seven findings are fixed locally in the
`fix/issue-620-serialization` worktree and in the affected oxidize-stats files.
Authorization: «ok, fix them all». No commits, publication, or changes to
historical data, baselines, corpus, evaluator, or production database.

1. **Stats consumer:** typed contract `omnidocbench-contract/v1`, mandatory
   for importing official results; the worker checks equality against the
   manifest. Migration 14 keeps historical values as `legacy-unverified`.
   Summaries and breakdowns use the canonical contract in their unique key. API and
   dashboard preserve identity and separate incompatible comparisons.
   Tests: manual import, worker, persistence of two variants/breakdowns,
   migration from v13, idempotency and dashboard groupings.
2. **Score linkage:** new command `evaluate` runs the pinned evaluator
   over verified copies in a fresh directory. It only emits the run
   manifest after success and entry/score verification. `summarize`
   requires the linkage with export, identity, configuration and scores;
   `compare` requires the hash of the run manifest. Tests: changed scores,
   incompatible serialization, process failure and mutated entries.
3. **YAML:** single-pass token substitution in both repositories.
   Tests with paths containing the other token and quotes.
4. **Source hash:** computed over the files copied into the harness before
   compilation; vectors and template are pinned in that same snapshot.
   Regression that alters the live source during a simulated Cargo call.
5. **Mandatory provenance:** type validation, non-empty strings and SHA-256
   of 64 hexadecimal characters. Negative tests for empty values,
   spaces, booleans, numbers, lists, objects and malformed hashes.
6. **Stats summary tests:** check the full contract and correspondence
   with manifest, exporter, vectors, template and protocols. Removing the
   contract from the summary makes the test fail again.
7. **Vectors:** unique and complete inventory, 25 explicit separators and
   negative controls with concrete bytes. Emptying, removing a required case
   or duplicating a vector makes the tests fail. Identical copies in both repos.

## Validation

**106 tests** pass: 33 Python gate, 6 Rust local exporter, 8 Rust stats exporter,
5 Python release, 42 Rust stats application and 12 Node dashboard. The
formatting of both repositories passes, Clippy of the example and of stats with warnings
denied, and `git diff --check`. All four controlled mutations are detected;
they only affected copies under `target/issue-620/qr-fixes-mutations`.

Logs: `target/issue-620/qr-fixes-*.log`. Hashes and results:
`2026-09-24-issue-620-qr-fixes.json`. Prior copies and isolated stats delta:
`target/issue-620/qr-fixes-before` and `qr-fixes-stats-session.diff`.
The Cargo manifests of stats keep their pre-existing changes.

## Limits and next step

The official full corpus was not re-run: the extraction/serialization logic
did not change and the prior historical evidence is preserved. The regressions of
the new evaluation wrapper replace the external engine in a controlled way;
they do not accredit a new official run of 981 pages. The earlier summary
has not been relabeled nor sealed with a run that never happened.

Prepare the coordinated integration of both repositories and run the new
`export → evaluate → summarize → compare` flow from clean revisions before
using its results as an official gate. The migration has only been exercised
on test databases; its real application belongs to the stats deployment.
