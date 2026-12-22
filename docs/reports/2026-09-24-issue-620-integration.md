# #620 integration

Issue: #620 — benchmark(quality): define a consistent OmniDocBench text serialization contract — https://github.com/bzsanti/oxidizePdf/issues/620

PR: https://github.com/bzsanti/oxidizePdf/pull/628, toward `develop`.
`oxidize-stats` remains exclusively local per user instruction.

## Official commit validation

Develop was integrated up to `4c479b2`. The extractor base is `e1792e8` and the
tested candidate is `b7fe817`; the corrected wrapper is in `84e274e`.
The complete corpus ran `export → evaluate → summarize → compare` over
clean checkouts of the pinned extractor, dataset and evaluator. The interpreter
keeps its virtual-environment path: resolving its symlink lost the dependencies;
the regression failed before fixing it and the 33 tests pass afterwards.

Both executions keep 981 predictions, 921 scorable pages, 780 native ones,
one extraction error and the official evaluator's timeout fallback. The
scores are linked to run manifests and input hashes.

- Global text error: `0.4731168630606457` in both executions.
- Native similarity: `0.6219601722288931` in both.
- Global and native similarity delta: `0.0`.
- Local and stats exporters: 981/981 identical files and the same failure.
- Predictions SHA-256: `ca23487e62e2347ce0e1a7edd6d82dddf910435d8490db4debe6dcb83eab433f`.

The baseline was not recalibrated. The order metrics and all per-page results are
kept under `target/issue-620/integration/*-evaluation-2/result`.
The hashes, the sealed summary and the comparison are in the same-named JSON.
The first attempts that failed on the interpreter produced no valid run
manifests and are kept for diagnosis.

## Local stats deployment

New image `oxidize-stats:issue-620` built from a copy of the validated code,
without adding a remote or publishing that repository. The web/scheduler
containers and the worker binary were updated. Both containers are
healthy and the worker timer is active again.

The v13→v14 migration was rehearsed first over a consistent copy. An
online backup was created before deployment and the previous images and binary
were kept. After deploying, all previous values of all tables
match the backup and `PRAGMA integrity_check` returns `ok`. The 11
historical results are kept as `legacy-unverified`.

No global stats commit was made: its exporter, worker and dashboard depend on
prior uncommitted local work. That work was preserved and remains local;
the image and the hash inventory `stats-source-snapshot.json` record
exactly the deployed code. The #620-specific deltas are saved in
the task artifacts.

## Validation and next step

The 106 focal tests and the hooks pass (6,791 library tests,
3 ignored), format, Clippy and build. A CI job for the Rust/Python
contract was added. Pending at the time of writing this report: CI of the last
documentation commit and the merge of #628; do not merge if a required check fails.
