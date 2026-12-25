# QR: benchmark harnesses — PR #979 (corpusgen scoring) & PR #980 (T7 enterprise gate)

Review date: 2026-12-25. Mode: read-only quality review per `quality-review`
composition (two independent Thermos reviewers + Antislop audit + Kripteia
scans, coordinator-reconciled). No reviewed file was modified.

## Executive summary

Scope: `02f3dcc2..04142938` (PR #979: `corpusgen_export.rs`, `corpusgen_gate.py`
+ 21-test suite, sealed record) and `02f3dcc2..c7df2eff` (PR #980:
`t7_export.rs`, `t7_gate.py` + 22-test suite, shared `edit_metrics.py`,
design doc, sealed CUAD record, tier-README correction). Base is `develop`.

Strongest evidence obtained: the correctness reviewer **re-scored the entire
sealed corpusgen record from the branch-tip code (152 field comparisons +
full summary equality, 0 mismatches)** and re-derived the sealed t7 numbers
from `per-doc.json`; the suffix automaton is differential-tested against a
brute-force oracle (7,000 trials, 0 mismatches); the coordinator's independent
full t7 gate re-run reproduced `summary.json` byte-identically. Both sealed
records are currently truthful and reproducible.

The main risks are **maintenance divergence** (two sibling gates with inverted
build-preference order, forked content semantics, duplicated runners),
**design-doc drift against shipped code** (the doc is declared the frozen
contract and already misdescribes outputs, controls and envelopes),
**fail-open discovery edges** (unpinned extra files, silently skipped cells —
latent today, both trees verified clean), and **missing wiring** (gate tests
not in CI; no CHANGELOG entries; stale gate index).

34 confirmed findings below. Two reviewer claims were overruled/corrected
during reconciliation (see Reconciliation). Kripteia's Rust test analyzer
does not support Python suites in 0.15.0: the test-quality dimension rests on
the manual mutation analysis recorded here, and that scan is a documented
environmental limitation, not a pass.

## Contracts and evidence

| Contract | Status | Evidence |
| --- | --- | --- |
| Sealed sha256 verification before scoring (both gates) | demonstrated | live 711/711 + 19/19 manifest verify; tamper/missing/mis-keyed abort tests |
| One-directional check: unpinned extra files ARE scored (t7) | demonstrated fail-open | correctness probe A (`target/qr-probe-correctness/failopen/`); code asymmetry manifest-loop vs rglob discovery |
| Mutation controls abort on dead comparison (corpusgen) | demonstrated | suite + mutations M4/M5; stream metric has no control (finding 11) |
| Shuffle control fires on live corpus, 196/196 (t7) | demonstrated | record recompute + fresh-doc end-to-end; zero-coverage docs would skip silently (finding 9) |
| Sealed t7 record numbers & SHA256SUMS | demonstrated | recompute from per-doc.json; coordinator second full run byte-identical |
| Sealed corpusgen record numbers & summary | demonstrated | full independent re-score at 04142938, 0 mismatches |
| Folding asymmetry (typography folded, case not) | demonstrated | suite + mutation M3 |
| Exporter envelope stability across the two gates | pending | no schema assertion (finding 3); envelopes diverge (finding 29) |
| `cargo clippy`/full build of examples in-review | pending (shared target/ with concurrent agents; `cargo fmt --check` clean) | — |
| CI execution of the two new test suites | demonstrated ABSENT | grep `.github/workflows/` |

## Architecture: SOLID and Clean Architecture

- **SRP — violated** (findings 16-22): both gates mix metric policy,
  manifest/transport, subprocess orchestration, record shaping and CLI in one
  module (455 / 422 lines, ~20-24 top-level units each); `edit_metrics.py` is
  the one SRP-clean new module but is consumed by only one gate.
- **OCP — partially supported**: new *runs* of an existing corpus are
  plug-in-by-parameter (corpusgen `run_root`); a new *corpus* is copy-fork
  (CUAD cost a full second gate; a third fork is planned at FinTabNet.c
  deferral). Proportional seam proposed at findings 16-19.
- **LSP — violated** between the two exporters: same envelope family,
  incompatible per-page failure semantics (data-with-marker vs unmarked
  empty string), different page-count fields and exit codes; the t7 docstring
  claims substitutability ("matching ... the corpusgen gate") that the code
  contradicts (findings 1, 29).
- **ISP — mostly N/A** (flat function module); real risk is fold-axis naming
  (finding 17).
- **DIP — satisfied at the product boundary**: `oxidize-pdf-core/src` imports
  nothing from tools/examples; gates depend on the exporter only through a
  process contract. The boundary is, however, convention-only — no schema
  check (finding 3) and the target-layout detail is triplicated with
  different lookup orders (finding 4).

## Findings

1. **Per-page errors discarded** `oxidize-pdf-core/examples/t7_export.rs:59-67`: `unwrap_or_default` converts page errors into silent empty pages while `ok:true`; the module docstring's "matching ... the corpusgen gate" is false (`corpusgen_export.rs:74-84` records `page {index}: {error}`). Fix: add `page_errors` to `ProfileResult` or adopt corpusgen semantics; correct the claim.
2. **Manifest verification is one-directional** `tools/benchmarks/t7_gate.py:148-180` vs discovery `:203-215`: files on disk not present in the manifest are scored unverified (probed). Fix: reverse check — any file under scored prefixes with no pin → abort; add the missing test.
3. **Export envelope never schema-checked** `t7_gate.py:340`, `corpusgen_gate.py:345-349`: a stale/foreign binary output is consumed if keys line up. Fix: assert `export["schema"] == "<expected>"` in `run_exporter`.
4. **Stale-binary trust + inverted build order** `t7_gate.py:221-229` probes `("release","debug")`, `corpusgen_gate.py:262-270` probes `("debug","release")`; both prefer prebuilt binaries without freshness evidence. One machine state ⇒ different build profiles per gate. Fix: one shared order + record the binary SHA-256 in record provenance (t7 record currently publishes no source/binary hashes, unlike corpusgen's).
5. **SHA-1 strength for 701/711 pins** `test-corpus/t7-enterprise/cuad/manifest.json` + `edit_metrics.py:85-91`: plain-file pins are git blob ids (SHA-1, chosen-prefix collisions practical). Bytes are already read; also this removes the autocrlf-filter divergence vs `t7-lib.sh` (finding 7e). Fix: add sha256 per file to the manifest, keep blob id informational.
6. **No path containment in verify_manifest** `t7_gate.py:159`: absolute or `../` manifest keys escape `files_root` (probed). Committed manifest makes this defense-in-depth. Fix: `(files_root / rel).resolve()` must be `is_relative_to(files_root)`, reject absolute rel.
7. **Design doc (frozen contract) drifts from shipped code** `docs/benchmarks/t7-enterprise-design-2026-12-25.md`: (a) `:67,86-92` define per-category token recall and per-category F1 — unimplemented; `summary.json` publishes fully-covered-clause counts, a stricter statistic the README then narrates; (b) `:119-123` promise `per-category.json` — not written; (c) same lines say page texts are stored as SHA-256 — t7 stores one derived `pages_digest`, formula only in code `:256-260`, untested; (d) `:116` claims a corpusgen-style envelope — top-level keys and per-profile fields differ; (e) `:124-126` claims re-verification "via download.sh --verify" — the gate runs its own Python verifier instead (different mechanism, see 5). Fix: amend the design doc to the actual contract or implement the promises — silently reinterpreting is exactly what `:6-8` forbids.
8. **Excluded-document counts claimed but not computed** `t7_gate.py:31-32,344` (+ always-`True` `has_txt` column; `masters.get(doc, "")` default unreachable at `:350`; `load_gold` gates on `normalize` while scoring folds via `normalize_typo` `:198/:264`): fix by emitting `gold_docs/pdf_docs/master_docs` in summary, dropping `has_txt`, unifying fold use.
9. **Zero-coverage docs skip the shuffle control silently** `t7_gate.py:295-305` (`if covered_tokens and ...`): a systematic regression to 0 coverage publishes without any control firing. Today 0 such docs (verified). Fix: surface `control_skipped` per doc + count in summary; assert semantics in a test (mutation showed only indirect protection).
10. **corpusgen `discover_cells` silently skips incomplete cells** `corpusgen_gate.py:179-197` (04142938): for corpusgen, discovery IS the population; a manifest without artifact/pagespec vanishes untraced (0 skipped today, verified). With the ~3k-cell gt-expansion this corrupts the denominator silently. Fix: collect and abort/report skipped dirs.
11. **`stream_edit_dist` has no alive-check** `corpusgen_gate.py:273-292`: controls cover the content metric only despite the "every scored pair" phrasing. Fix: positional-pair mutation (e.g. swap two words must raise stream distance).
12. **`verify_seal` mixes structured errors with raw KeyErrors** `corpusgen_gate.py:204-217`. Fail-closed either way; fix for symmetry via `.get` + explicit ValueError.
13. **`_work` residue windows (both gates)** `t7_gate.py:246-249`, `corpusgen_gate.py:256-258,415`: crash between subprocess success and unlink leaves full-text `export.json` inside the record dir (rule-1 breach; normal aborts are clean — run_exporter deletes before scoring); a leftover file makes `rmdir()` raise AFTER full scoring. Fix: `try/finally shutil.rmtree(work, ignore_errors=True)` in both mains; existence-check env-var overrides (typo currently → bare FileNotFoundError).
14. **Gate test suites not wired in CI** `.github/workflows/` (grep: only omnidocbench/non_regression suites): release-gating harness code has zero mechanical protection; both suites run in ~7 ms. Fix: add a fast job running `unittest discover -s tools/benchmarks`.
15. **Repo conventions skipped by both PRs**: no `CHANGELOG.md` entries (precedents at `:35-44`, `:51-60` for bench tooling) and `tools/benchmarks/README.md:92-96` gate index not updated with `t7_gate.py`, `corpusgen_gate.py`, `edit_metrics.py`. Fix: add entries before merge.
16. **`edit_metrics.py` is shared in name only** `corpusgen_gate.py:66-123` keeps byte-equivalent inline copies (equivalence fuzz-verified at 300 pairs); the consolidation promise is prose without ticket ID and the module has no own tests. Fix: corpusgen imports it (−55 lines) or `edit_metrics_test.py` + tracked issue.
17. **The folding change forked "same content" between the two gates**: t7 content claims run through `normalize_typo`; the shared content metric (`edit_metrics.py:59-70`) is NFC-only; nothing marks which equivalence each sealed number's contract uses, and a future naive consolidation would silently re-baseline corpusgen's 0.0 semantics. Fix: fold parameter at the API (`canonical_multiset(text, fold_typography=False)`), state per-record which fold is contractual, literal-vector tests for both.
18. **Page-lineage divergence inside one rule-1 family**: corpusgen stores `pages_sha256` lists, t7 a single `pages_digest` with an unspaced, untested formula. Fix: one shared helper + formula in the design doc + pinning test.
19. **`PROFILE_KEYS` vs 6 hard-coded tuples** `t7_gate.py:58`; `corpusgen_gate.py:319,357,382`; `corpusgen_export.rs:94-96,114-117`. One shared constant per language.
20. **`score()` API collision** `t7_gate.py:325 (repo_root, work_dir)` vs `corpusgen_gate.py:295 (run_root, repo_root, work_dir)`: same name, different arity/order, different returns, no docstrings; visible confusion in `corpusgen_gate_test.py:224` passing one dir for both. Fix: docstrings or `run_gate()` rename + uniform order.
21. **`dictexport` misnomer + O(n²)** `corpusgen_gate.py:303-349`: linear search per cell; fine at 19, a trap at ~3k. Fix: one `dict(export["results"])` (t7 already does).
22. **Positional triple + two undocumented "covered" concepts** `t7_gate.py:384-397` (`[covered_clauses, clauses, docs]` by position) and `covered_tokens` (partial credit) vs `covered_clauses` (all-or-nothing) in one row. Fix: keyed dicts, rename to `fully_covered_clauses`.
23. **`sys.path.insert` import hack** `t7_gate.py:51-52` diverges from the repo's `importlib.util.spec_from_file_location` convention (`omnidocbench_gate_test.py:15-17`) and leaks module names. Fix: follow the existing convention or a package layout.
24. **Documented test command broken** `corpusgen_gate.py:46-47`: `python3 -m unittest tools/benchmarks/corpusgen_gate_test.py` → ModuleNotFoundError on 3.12.3. README `discover -s` forms work (verified). Fix the docstring.
25. **Implementation-derived test expectations** `t7_gate_test.py:204` (pages_digest via the function under test), `corpusgen_gate_test.py:144-147` (self-referential content distance), `:160` (digest via `gate.sha256_bytes`). Good counterexamples exist (`t7_gate_test.py:175,230-231`). Fix: literal vectors.
26. **Contract-boundary test gaps**: 2-token clause vs MIN_COUNTED_RUN boundary untested (`t7_gate.py:140`); `score()` population/`manifest_files_verified` and `main()` per-doc slimming untested; unpinned-extra (finding 2), zero-coverage-skip (finding 9) and stream-control (finding 11) semantics unasserted.
27. **Python/CLI micro-drift between sibling gates** `corpusgen_gate.py`: no `from __future__ import annotations` and runtime `dict | None` (`:273`) → 3.10 floor, while t7+edit_metrics are 3.9-clean; `sys.exit(main())` vs `raise SystemExit(main())`; full-summary vs slim print; `indent=2` vs compact export-raw. Fix: pick one house style.
28. **Rust exporter duplication** `t7_export.rs` vs `corpusgen_export.rs` (~80 shared lines: Job/ProfileResult/envelope/arg-parse), diverging serialization styles, `Job.path` type, exit codes (2 vs 1), `api` strings, and missing extraction-threshold metadata the sealed OmniDocBench protocol records. Fix: shared `examples/export_common.rs`; each example ≈15 lines.
29. **MSRV/edition: supported** (static): workspace 1.88/2021 (`Cargo.toml:17-18`); only `let-else`, `ExitCode`, inline format args used; compile-cleanliness not re-executed here (shared target/), though both sealed records prove builds at their tips.
30. **Stale handoff count** `docs/reports/2026-12-25-benchmark-line-handoff.md` claimed corpusgen 25/25; committed tip runs **21** (grep + two executions). Corrected in the handoff during this QR.
31. **Percentile method undocumented** t7 README `:63` p10 0.977 recomputes 0.978 under linear interpolation (0.977 under nearest-rank): state the method or drop to "min/lower-decile by nearest-rank".
32. **`block_text` text-over-html preference never exercises** (corpusgen): sealed pagespec tables have `html` and no `text`; the branch is latent for future runs. Note + keep the existing preference test.
33. **Tracked-file markup nit** `test-corpus/t7-enterprise/README.md`: struck-through text (`~~…~~`) persists as an edit marker in a tracked doc; prefer a dated correction sentence.
34. **Small style set**: unnecessary `job.name.clone()` `t7_export.rs:98`; return annotations for `env_binary`; `normalize_typo` name reads "typo"; shebang on tests inconsistent; duplicate `tempfile` import `corpusgen_gate_test.py:205`.

## Test quality (Kripteia)

Real output (mandatory scan) — environment limitation, recorded not worked
around:

```
$ kripteia analyze --language python tools/benchmarks        → Overall Score: 100 | Tests: 0 | Files: 0
$ kripteia analyze --language python tools/benchmarks/t7_gate_test.py → Tests: 0 | Files: 0
$ kripteia analyze oxidize-pdf-core/examples/t7_export.rs    → Tests: 0 | Files: 0
kripteia 0.15.0 (`analyze` is Rust-source test analysis; unittest-style Python and example files yield 0 detections)
```

Because the tool cannot see these suites, the test-quality dimension was
covered manually: mutation analysis per guard (findings 9, 11, 25, 26 and the
Ledger: shuffle-abort, folding, empty-GT, dead-metric and seal-before-score
mutations each break exactly the intended tests; four contract edges have NO
discriminating test). Suites: 22/22 (t7) and 21/21 (corpusgen) executed green
in this review.

## Security analysis (Kripteia Security)

Real output:

```
$ kripteia security tools/benchmarks            → No security issues found.
$ kripteia security tools/benchmarks/corpusgen_gate.py (branch 04142938) → No security issues found.
$ kripteia security oxidize-pdf-core/examples/t7_export.rs → No security issues found.
$ kripteia security oxidize-pdf-core/examples/corpusgen_export.rs → No security issues found.
$ kripteia security docs/benchmarks/corpusgen-2026-12-24-multi-producer → No security issues found.
```

Manual cross-check (clean scans do not retire trust-boundary findings):
no `shell=True`, argv-list subprocess, no secrets in either diff, no injection
surface; the confirmed security-relevant items are findings 2 (fail-open
verification), 5 (SHA-1 pins), 6 (path containment), 13 (text-residue window),
4/14 (provenance/staleness, CI absence).

## Metrics

- Files reviewed (tracked, both PRs): 15 (+ trace into `.github/workflows/`, `Cargo.toml`, `test-corpus/t7-enterprise/t7-lib.sh`, `omnidocbench_export.rs`, sealed corpora on disk).
- Total findings: 34 (flat list, no severities by design).
- Product files modified by the review: 0 (read-only; handoff correction in an untracked doc only).
- Thermos: `ses_d50e233f2ffeSamk1uZIgWdpe5` (security/correctness — completed, probes under `oxidize-pdf-core/target/qr-probe-correctness/`) and `ses_d50e20332ffe8Tv6cCDjBl2DoN` (maintainability — completed, mirror under `target/qr-probe-quality/`); both at base `02f3dcc2`, tips `04142938` / `c7df2eff`.
- Antislop: no UI in scope → visual rules (R-01…R-14, R-19…R-37 dials/Delivery Gate) not applicable, reason: benchmark tooling only. Text/comment checks: R-17/R-36 PASS with evidence (every published number recomputed from sealed JSONs by both reviewers; the only unreproducible value, percentile method, is finding 31); R-02 (em dash) — **convention conflict recorded**: existing tracked records already use em dashes (`docs/benchmarks/extraction-5.10.0/README.md` etc.), flagged per R-37 protocol rather than silently rewritten; hygiene `--english` gate unaffected. No fabricated-claim findings.
- Pending verifications: full 196-doc end-to-end t7 re-run by the correctness reviewer (4-doc + record-recompute substituted; coordinator's own full re-run DID reproduce byte-identically — combined, effectively closed); `cargo clippy/check` on both examples in a clean window; runtime behavior of `run_exporter`/`env_binary`/`discover_cells` under the ~3k-cell gt-expansion once sealed.

## Reconciliation

- **Overruled**: maintainability's "abort leaves full text in `_work`" — corrected analysis (and code order: `run_exporter` deletes before scoring) narrows it to the crash-window-only finding 13. Coordinator's earlier `hashlib` dead-import suspicion: disproved (all imports used).
- **Corrected**: handoff test-count 25→21 (finding 30, fixed on disk).
- **Agreement (supporting evidence, not proof)**: both reviewers independently flagged per-page error divergence (1), build-order inversion (4), and duplication debt (16-19).
- **Kept visible unresolved**: findings 2/5/6 (integrity hardening before these gates actually release-gate), 7 (contract drift), 14/15 (CI/CHANGELOG/index wiring). No claim that anything outside these two PRs is current; omnidocbench_gate.py (815 l) was only read for convention evidence.
- Tree state after QR: on `bench/issue-948-t7-harness` @ `c7df2eff`, clean; probe dirs remain under `oxidize-pdf-core/target/` (gitignored, disposable); `git checkout` was used twice (to #979 tip and back) to feed Kripteia real files — declared deviation, tree was clean throughout.

## Fix status (applied 2026-12-25, maintainer order "corrige todos los hallazgos")

All 35 findings (34 listed + the AC5-floor asymmetry from the
maintainability report, added here as 35) fixed across two commits:
`451e1f52` (bench/issue-948-t7-harness) and `90bbf5b7`
(bench/issue-948-corpusgen-scoring). The five shared files
(`edit_metrics.py`, `edit_metrics_test.py`, `gate_common.py`,
`gate_common_test.py`, `examples/export_common.rs`) are byte-identical
across both branches (verified), so merges cannot conflict on them.

| # | Fix | Where |
| --- | --- | --- |
| 1 | `page_errors`+`page_count` recorded (data, not dropped); claim corrected | export_common.rs (both) |
| 2 | Bidirectional manifest check (unpinned disk file aborts); test added | t7_gate + tests |
| 3 | Exporter envelope schema asserted | gate_common |
| 4 | Single release-first order; binary SHA-256 in both `summary.json` + README provenance | gate_common; records re-sealed |
| 5 | sha256 primary pin on all 714 cuad entries (blob kept informational); `download.sh --verify` and `t7_enterprise` (21/21) pass | cuad manifest + verifier |
| 6 | Absolute/`..` manifest keys rejected + resolve-containment; tests | t7_gate |
| 7 | Design doc now matches code: outputs, digest formula, verifier ownership, population rule, per-category recall implemented, no per-category F1 claimed | design doc |
| 8 | `population_breakdown {510/510/200/196}` published by the gate; `has_txt` dropped; masters direct-indexed | t7_gate + record |
| 9 | `controls.skipped` per doc + summary count; zero-credit docs never silently pass; test asserts semantics | t7_gate + tests |
| 10 | Discovery fail-closed: manifest-without-artifact and artifact-without-manifest abort; 2 tests | corpusgen_gate |
| 11 | Stream alive-check: adjacent-swap on a perfect match must move; inversion-repair accepted as data; 2 tests | corpusgen_gate |
| 12 | `verify_seal` raises structured ValueErrors only | corpusgen_gate |
| 13 | `finally`-cleanup in the shared runner (crash window closed); env override validated | gate_common |
| 14 | `.github/workflows/benchmark-gates.yml` runs the whole `tools/benchmarks` suite set per PR (identical file on both branches) | both |
| 15 | CHANGELOG entries (one per PR) + `tools/benchmarks/README.md` index updated on both branches | both |
| 16 | Inline metric copies deleted: corpusgen imports `edit_metrics` (-55 duplicated lines) | corpusgen_gate |
| 17 | Fold is an explicit call-site axis (`FOLD_TYPOGRAPHY` per gate, recorded in both summaries; README states the cross-record divergence) | both gates |
| 18 | One `pages_digest` lineage for both gates; formula + literal pin in `gate_common_test` | both |
| 19 | `PROFILE_KEYS` single home (python); exporter profiles defined once (Rust) | both |
| 20 | `run_gate()`/`score()` docstringned, distinct names, uniform args | both |
| 21 | `dictexport` gone; one `dict(export["results"])` | corpusgen_gate |
| 22 | Keyed dicts; `fully_covered_clauses` vs `covered_tokens` documented | t7_gate |
| 23 | `sys.path` mutation replaced by sibling importlib loader | both gates |
| 24 | Documented test command fixed (`unittest discover` form) | corpusgen docstring |
| 25 | Implementation-derived expectations replaced by literals (digest pins, `1/3`) | both tests |
| 26 | Boundary tests added: 2-token clause, unpinned-extra, absolute key, control-skip, order-blind stream, schema mismatch, discovery aborts, blob/sha paths | both suites |
| 27 | `__future__` annotations, `raise SystemExit`, slim print, compact records aligned across gates | corpusgen_gate |
| 28 | `export_common.rs` shared; each exporter a thin main (−80 duplicated lines) | both |
| 29 | MSRV 1.88 static-clean; both examples rebuilt + clippy 0 on this revision | verified |
| 30 | Handoff count corrected 25→21 | handoff (untracked) |
| 31 | Percentile method documented (nearest-rank) and published in `summary.json`; 0.977 confirmed | t7 record |
| 32 | `block_text` preference documented as latent-until-used; note in code | corpusgen_gate |
| 33 | Struck-through markup removed from test-corpus README (dated prose correction) | tier README |
| 34 | Style set: clone removed, annotations added, shebang on tests, `normalize_typographic` name, duplicate import gone | both |
| 35 | corpusgen record publishes its AC5 floors (C1/C2 mean content ≤ 0.005; C3 recovery ≥ 7/9 and ≤ 0.01; controls structural; no-zero-for-unscored restated) | corpusgen README |

Re-sealed evidence after the fixes: corpusgen gate reproduced every headline
of its prior seal (19 cells, content 0.0 on all 29 scored pairs, streams
unchanged); t7 gate reproduced 0.9956591517687504 / 0.9994916128535665 /
0.9975717014469786-digit-identical values plus new structural fields. Full
suites: 104 OK (`unittest discover -s tools/benchmarks`, #979 tree), 22 OK
(`t7_gate_test`, #980 tree), `t7_enterprise` 21/21 with corpora on disk,
fmt CI + clippy clean, SHA256SUMS re-verified on both records. The two
previously pending QR verifications (full 196-doc re-run; clippy on the
examples) are closed. Review remains separate from acceptance: the PRs are
still unmerged pending maintainer order.
