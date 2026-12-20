# TDD Plan — OmniDocBench serialization contract (#620)

Issue: #620 — benchmark(quality): define a consistent OmniDocBench text serialization contract — https://github.com/bzsanti/oxidizePdf/issues/620

State verified on 2026-11-21: integrated into `develop` and `main` via
PR #628 (`410358d8`). This plan preserves the historical TDD sequence; adoption
in oxidize-stats is tracked separately. Original priority: P2.

Execution: `docs/reports/2026-09-24-issue-620-implementation.md`. The sections
below preserve the original plan; the final evidence is in that report.
Implementation owner: oxidizePdf maintenance; contract coordination and
adoption: oxidize-stats maintenance (`bzsanti`).

## Diagnosis and reviewed evidence

- GitHub confirms the issue OPEN, with no comments, on 2026-09-24.
- `oxidize-pdf-core/examples/omnidocbench_export.rs`, `write_predictions`,
  writes `result.text` directly. Its report only describes extraction.
- `../oxidize-stats/benchmark/src/bin/quality_oracle.rs`, `extract_text`,
  calls `normalize_text` before writing Markdown predictions. It applies
  `split_whitespace().collect::<Vec<_>>().join(" ")`.
- `tools/benchmarks/omnidocbench_gate.py` has prediction and exporter hashes,
  but no explicit post-processing contract in
  `IDENTITY_FIELDS`. `compare_summaries` also compares exporter hashes,
  lockfile and tool versions: separating semantic compatibility from
  provenance requires positive tests, in addition to adding rejections.
- `../oxidize-stats/benchmark/scripts/release_oracle.py` records execution,
  runner and artifacts, but uses a different protocol label
  (`omnidocbench-v1-official`). The local gate labels text only.
  Sharing serialization does not make distinct metrics interchangeable.
- Local tests of the example check names and configuration, not the
  exported bytes. The Python integration test checks existence/hash;
  the stats normalization test covers ASCII whitespace.
- The historical equivalence of 981 predictions is recorded in the issue and in
  the local review report; it has not been re-run during this plan.

The inspected checkout is on `release/v5.1.3-606`, HEAD
`f947ba0a076385d07144514aa992ae40ac6db400`, with prior changes. GitHub confirms
remote develop at `e1792e83dbf0fdb42f65742fbc705dc8de906e25`; the local
references are outdated. Executable reproduction against that integration
remains the first step. The neighboring stats tree also has prior changes.

## Proposed decision

Adopt `rust-split-whitespace-v1` as the default benchmark serialization in
both repositories, compatible with the stats historical output.
Keep `preserve-text-v1` as an explicit option to export the exact text,
with identity incompatible with the first one. Coordination must confirm
these names and the default change before integrating both changes.

The normalized contract writes UTF-8, strips leading/trailing whitespace,
collapses each sequence recognized by Rust `split_whitespace` to U+0020 and
adds no EOL or BOM. Empty and whitespace-only inputs produce zero bytes. It
preserves all other characters, punctuation, Unicode composition and order. The
contract must fix the whitespace character set and cover it with explicit
vectors; a change in Unicode semantics requires a new version, not reusing the
same ID. The preserved variant writes exactly the UTF-8 bytes of the extracted
text.

Apply the transformation at the benchmark's export boundary, without changing
`PlainTextExtractor` or its public API. Share a versioned specification and
conformance vectors between repositories; do not introduce a PDF-library
dependency into the benchmark protocol.

## RED → GREEN → REFACTOR sequence

### 0. Prepare the reproduction

- Fetch remote develop and create an isolated checkout; record the SHA. Review
  the instructions there and re-verify the paths and behaviors.
- Capture the stats identity, effective sources and diff/hash of the required
  local files, without attributing their changes to the base commit or
  overwriting them.
- Initially use a valid two-line PDF and controlled raw text.
  Compare bytes from both exporters with the same extractor
  version/configuration and the same page. Record the divergence before fixing
  it.
- Each cycle must keep the command, expected failure and subsequent result.
  Compilation or dependency failures do not count as functional reproduction.

### 1. Pure serialization and conformance vectors

RED: add cases with literal outputs independent of the implementation.
The current local exporter path must fail for the normalized contract.

| Input (escapes) | Normalized output |
| --- | --- |
| `" A\r\n\tB  C \n"` | `"A B C"` |
| `"A\rB\nC"` | `"A B C"` |
| `"A\u00a0B\u2003C\u202fD\u3000E"` | `"A B C D E"` |
| `"A\u0085B\u2028C\u2029D"` | `"A B C D"` |
| `""` / `" \t\r\n\u00a0"` | `""` |
| `"A\u200bB\ufeffC"` | identical; these are not contract separators |
| `"árbol, 中文 e\u0301"` | identical; composition not normalized |

Cover the entire fixed whitespace set, including VT/FF,
and add negative controls U+001C–U+001F to detect substitutions via different
semantics in Python. For `preserve-text-v1`, every input is identical
byte for byte. Verify idempotence as an additional property, not the sole
oracle.

GREEN: small serialization function with validated selection; an unknown ID
produces an error. Integrate it into the actual writing of both exporters.
REFACTOR: centralize each implementation and consume the same vectors
with a recorded fixture hash. Do not recompute the expected results with
`split_whitespace` inside the tests.

### 2. Exporter integration

RED: run the real write paths with a valid two-line PDF;
compare files against expected bytes and between both exporters for each
contract. Use single-page PDFs equivalent to the slices that stats uses;
do not compare its page 0 against another page of the per-jobs exporter.

Include valid empty text and an extraction error: both produce an empty file,
but only the error increments failures and preserves page identification.
Check the report's names, population, configuration and effective contract.
The pure Unicode cases from cycle 1 do not depend on PDF font support.

GREEN: propagate the option from the CLIs down to writing and reports.
Test the historical default and the preserved option. REFACTOR: avoid
duplicated normalization; leave the stats approximate evaluation and
the official evaluator's original annotations intact.

### 3. Manifests and compatibility

RED: add tests in `omnidocbench_gate_test.py` and
stats' `benchmark/scripts/test_release_oracle.py`. A valid pair of sealed
summaries must be rejected when only serialization, configuration,
dataset, evaluator, OCR, metric or population varies. Re-seal and recompute the
seal in these tests so they fail on incompatibility, not on a broken hash.

Also reject a missing/unknown contract, even if it is absent on both sides.
Tampering with prediction bytes must fail integrity validation. Add a
positive case: implementations with different source hashes and verified
conformance can be compared under the same contract; a candidate version of the
extractor and its predictions may differ from the base. Do not require output
hash equality as a general condition for comparing quality.

GREEN: version the schema and distinguish:

- Semantic identity: serialization and its options, effective extraction,
  dataset/annotations, evaluator/effective configuration, OCR, metric and
  population.
- Verifiable provenance: source commit/state, hashes of the exporter and
  serialization modules, vectors, lockfile, toolchain and actual commands.
- Artifacts: hashes of final predictions per page and of the tree, error
  report, per-page results and summary. Compute them after transforming.

Keep the current integrity/provenance checks; do not remove constraints
globally just to make two tools compatible.
Configure one explicit common identity for text and another for order, with a
configuration fingerprint that does not depend on absolute execution paths;
also store the exact YAML as evidence.

REFACTOR: a common per-flow validator that uses the report's effective
identity, not assumed defaults. Audit the harness copy: the current gate
archives HEAD and copies only `omnidocbench_export.rs`; if a helper module
is added, copy it, identify it and test it against the old release too.

### 4. Historical compatibility and complete local evidence

RED: the tree-comparison test detects a missing/extra file, same names with
different bytes and a different error set. Separate two trials:

1. **Historical:** the exact 5.1.3 extractor and the normalized contract must
   reproduce the 981 predictions from
   `../oxidize-stats/benchmark/results/releases/5.1.3/omnidocbench-v1-official/attempt-1/predictions`.
   Record hashes before/after the historical run to confirm it does not change.
2. **Integrated develop:** both exporters with the same candidate SHA and
   configuration must match each other; do not require equality with 5.1.3,
   because develop contains legitimate extractor changes.

GREEN: generate into new directories and compare name by name and byte by
byte, including empty files and errors. If the historical output does not
reproduce, diagnose version, options, inputs and normalization; do not rewrite
it. An alternative migration requires a document and new artifacts with their
own identity. Old manifests without a contract are not inferred automatically:
generate a provenance and verified-equivalence sidecar that references their
hashes.

Then run OmniDocBench **locally**, dataset
`f5f559bddf50e36f7f9899d842d0006f13ce8afc`, evaluator
`337cc26965893db3ef53ddc119a6d6bb5bde096f`, `end2end_eval / quick_match`, OCR
disabled. Preserve the 981 predictions, 921 text-scorable pages and 780
native ones, as well as errors and fallbacks. Obtain text and order artifacts
per page. Record any score divergence even with identical bytes;
investigate configuration/runtime/timeouts without discarding pages or
recalibrating.
Evaluating the preserved variant is not required to close if it is only
offered as a distinct protocol without attributing scores to it; if it is
evaluated, keep its identity separate.

## Validation and deliverables

Planned focused commands, from each repository's checkout:

```bash
cargo test --locked -p oxidize-pdf --example omnidocbench_export
python3 -m unittest tools/benchmarks/omnidocbench_gate_test.py
cargo fmt --check
cargo clippy --locked -p oxidize-pdf --examples -- -D warnings
```

In stats: Rust tests for the `quality_oracle` binary with
`--manifest-path benchmark/Cargo.toml`, and
`python3 -m unittest discover -s benchmark/scripts -p 'test_release_oracle.py'`.
Add the cross-repository conformance harness command when implementing.
The light tests can run in CI; the full official corpus is
run exclusively locally for this issue.

Check sensitivity by temporarily introducing these mutations: omit
normalization, use `split_ascii_whitespace`, add a trailing LF, ignore the
serialization field and omit an empty file. Each one must break its test;
remove them before the final validation.

Deliverables: documented contract, shared vectors, consistent exporters and
reports, validators and negative/positive tests, new manifests,
a local report with equivalence of 981 files and official results per page.
Update the gate and stats documentation; keep the historical
reports as dated evidence. Record each state and validation in TASKS.md.

Closing #620: both repositories adopt the contract, pass conformance and
rejections, and the historical and official local evidence is available.
The isolated local implementation alone is not enough to close the issue.
External dependency: adoption in stats, owner `bzsanti`; if unavailable,
record a block with unblocking once their validated implementation is
available. Keep #581, other parser defects and baseline changes out of scope.

Validation of this plan: reading local code and remote queries of the issue,
backlog and develop SHA; no tests or new benchmarks have been run.
Exact next action: prepare the isolated develop checkout and run
the reproduction and the first RED of cycle 1.
