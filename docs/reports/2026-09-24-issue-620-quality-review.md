# QR of #620 — OmniDocBench serialization contract

> Later update: the seven findings were fixed under explicit
> user authorization. See `2026-09-24-issue-620-qr-fixes.md` for the changes
> and their validation. The body below keeps the diagnosis of the original QR.

## Executive summary

Review of the local changes over `e1792e83dbf0fdb42f65742fbc705dc8de906e25`
in `fix/issue-620-serialization` and of the authorized oxidize-stats adaptation.
Issue #620 confirmed OPEN on GitHub. The reviewed sources match the
hashes of the implementation report. I do not recommend integrating yet: the contract
is dropped in the stats consumer and several controls do not guarantee the
provenance they advertise. No fixes have been implemented.

46 focused tests were repeated (6 Rust exporter, 28 Python gate, 8 Rust
stats, 4 Python release), plus format and Clippy of the example with warnings denied:
all pass. The historical equivalences and the full evaluation from the
previous shift keep their evidence; the corpus was not re-run during the QR.
Rust 2021, MSRV 1.88 in oxidizePdf; synchronous harnesses with serde/serde_json,
Python 3.12 and stdlib. The stats compilation uses the fix's isolated runner;
it does not change the neighboring repository's pre-existing Cargo.toml or Cargo.lock.

## Findings

1. **Stats drops the contract when importing the results**:
   `../oxidize-stats/benchmark/scripts/release_oracle.py:109` adds
   `benchmark_contract`, but `../oxidize-stats/src/db.rs:260` does not declare it in
   `BenchmarkSummary`. Serde ignores that field; the worker (`src/benchmark_worker.rs:106`)
   only verifies the old protocol and revision. The persistence layer
   (`src/db.rs:518`) also does not store the contract and keeps the conflict key
   `(dataset_revision,library,version,protocol)`. Two variants with that same
   key can be mixed or replaced despite having different serializations.
   Confirmed by inspecting the producer, deserializer, validations and SQL;
   nothing was written to any database. Fix: make the
   contract mandatory in the new import model, validate it in the worker and manual
   import, persist its identity and use it when comparing or resolving conflicts;
   treat contract-less historical rows via an explicit migration.

2. **The scores are not tied to the evaluated predictions/configuration**:
   `tools/benchmarks/omnidocbench_gate.py:545` loads any `--scores` with the
   valid pages. The check at `:558` authenticates the export-manifest YAML by
   hash, but not that this file nor those predictions were the ones used to
   obtain the scores. Reproduction: a separate scores file
   is accepted and sealed as `rust-split-whitespace-v1` without providing any
   identity of its evaluating run. Therefore, accidentally pairing the preserved
   variant's scores with a normalized export evades the incompatibility
   guarantee. The linkage gap already existed in the prior flow;
   the new configuration field does not resolve it. Fix: produce an
   evaluation manifest with hashes of inputs, YAML and outputs, and require
   that it matches the export manifest before summarizing/comparing.

3. **Placeholder substitution can break valid YAML paths**:
   `tools/benchmarks/omnidocbench_gate.py:528` substitutes `/predictions` after
   inserting the dataset path. If the latter contains, for example,
   `/predictions-dataset/OmniDocBench.json`, the second substitution also modifies
   that already-inserted path and produces invalid nested quotes.
   Reproduced with the evaluator environment's `yaml.safe_load`: parse error
   on line 12. The same pattern exists in
   `../oxidize-stats/benchmark/scripts/release_oracle.py:98` since before the fix.
   Fix: build the configuration as a YAML structure or use a single-pass token
   substitution that does not examine the interpolated values; add
   the case of a dataset directory containing `/predictions`.

4. **The manifest can record a serializer different from the one used by the harness**:
   `tools/benchmarks/omnidocbench_gate.py:499` copies the sources, but `:521`
   computes the hashes by re-reading the live files after running
   Cargo. An edit during compilation produces hashes of the new code
   associated with the previous one's predictions. Isolated reproduction with the
   simulated Cargo process: the copied bundle's hash starts with `69381f20`, while
   the manifest records `4bfcc9fe` after changing the live serializer. No
   production sources were modified and the simulation is not presented as a
   real compilation. Fix: compute and keep the hashes of the bytes
   copied into the harness, within its lifetime, and record those values;
   apply the same discipline to the fixture and to the effective configuration.

5. **Identities with empty required fields are accepted**:
   `tools/benchmarks/omnidocbench_gate.py:61` only rejects missing keys or
   `None`. Two summaries sealed with empty `exporter_sha256`, `source_lock_sha256`,
   `rustc_version`, `cargo_version` and `evaluator_config_sha256` pass
   `compare_summaries` and produce a delta 0.0. This contradicts the documented
   mandatory provenance, even without modifying the seal after generating
   the summary. Fix: validate types, non-empty strings and SHA-256 hash format;
   replace test placeholders with valid fixtures and cover
   empty fields on both sides.

6. **The release tests do not protect the contract's propagation to the summary**:
   `../oxidize-stats/benchmark/scripts/test_release_oracle.py:75` checks the
   manifest and that `summary.json`'s hash matches, but not its contractual
   content. When only the `benchmark_contract` assignment is removed in a
   copy of the producer, the four tests still pass. Fix: verify the summary's full
   contractual object, its match with the effective report, and the rejection/persistence
   in the real consumer. That mutation must
   make the test fail on contract absence, not on an altered hash.

7. **The conformance test passes with all vectors removed**:
   `oxidize-pdf-core/examples/support/omnidocbench_serialization.rs:55` accepts
   `[]` and enters an empty loop with no assertions. Reproduction in an isolated
   crate that copies the module: its two tests pass with the empty fixture.
   The stats copy has the same behavior. Fix: validate that
   the mandatory cases and all the contract's separators/negative controls
   exist, with unique IDs, before walking the vectors; add the
   check for an empty corpus and for removing a required case.

## Test Quality (Kripteia)

Real output of `run-kripteia.sh rust` over three unique scope sources:
**Overall Score: 98 | Tests: 12 | Files: 3**. The identical stats
serializer was not counted twice. Per-file scores: exporter 98,
serializer 100, quality_oracle 97. Worst tests, at 90:
`effective_configuration_is_reportable`,
`ground_truth_uses_reading_order_and_excludes_non_text_content` and
`whitespace_normalization_is_deterministic`.

The "does not call production code" warnings are dismissed for the tests that
do invoke `extraction_config` or `normalize_text`. Literal expected values are
appropriate for a byte contract; `.unwrap()` in these tests keeps the
error information when triggering the panic. Findings 6 and 7 come from
reproduced mutations, even though the analyzer gives high scores.

Real output for Python: **Overall Score: 100 | Tests: 0 | Files: 0**.
Kripteia did not recognize these unittest tests; that 100 is not evidence of Python
coverage. They were reviewed manually and their 32 tests were run.

## Security Analysis (Kripteia Security)

Both runs, Rust and Python scope, finished with
**No security issues found.** They reported no taint flows, secrets, unsafe/FFI
or dangerous functions. The manual review found no secrets and no new
unsafe/FFI blocks in the diff. The subprocesses use argument lists and the
Git archive extraction uses `filter="data"`. The provenance and
identity defects described above remain relevant even though the scanner does not
classify them as vulnerabilities.

## Metrics

- Files inspected: 28, including consumption context, manifests and docs;
  inventory with hashes in `target/issue-620/qr/scope.json`.
- Total findings: 7, all tied to #620's contract/validation.
- Production/test code files modified by the QR: 0.
- Tracking documents written: this report and TASKS.md.
- Fix sources: hashes verified unchanged with respect to the validation.
- Evidence: `target/issue-620/qr/kripteia-{rust,python}.log`, test and lint
  logs, `reproductions.json`, `path-collision.log`, `mutation-summary-contract.log`
  and `empty-vectors.log`. The mutations were done only in copies.
