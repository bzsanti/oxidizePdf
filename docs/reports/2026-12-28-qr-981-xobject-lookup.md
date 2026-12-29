# Quality Review — PR #981 `perf(text): look up form XObjects without cloning the dictionary`

- Repository: `bzsanti/oxidizePdf` (package `oxidize-pdf` v5.10.0, workspace `oxidize-pdf-core` + `oxidize-pdf-cli`)
- Reviewed revision: `f02a33b05e352e544a85d3e908458515c9dc2d8e` (single commit, base `develop@02f3dcc2`), detached checkout
- Diff: 3 files, +49/−7 — `oxidize-pdf-core/src/text/extraction.rs:3229-3243`, `oxidize-pdf-core/tests/issue_319_form_xobject_test.rs:180-211`, `CHANGELOG.md:47-51`
- QR date: 2026-12-28. Read-only review; product files modified: 0 (probes below were run in a disposable detached checkout and reverted; tree verified clean after each).

## Executive summary

The change removes a per-`Do` deep clone of the `/XObject` resource dictionary in
`TextExtractor::load_form_xobject`, adds one characterization test and a CHANGELOG entry.
Two independent Thermos reviewers, both mandatory Kripteia scans, a targeted local
validation (fmt, clippy, four test binaries) and executed mutation/A-B probes found **no
High or Medium security, correctness, devex or feature-gate defect**. One real, empirically
confirmed semantic divergence exists: the indirect arm now resolves through
`PdfObject::as_dict()`, which also accepts a **stream** object (`objects.rs:1097-1103`),
where the pre-PR code accepted only `PdfObject::Dictionary`. The divergence is reachable
only via malformed `/XObject` references, is untested, undocumented and contrary to the
canonical same-shape idiom in this codebase (`extraction_cmap.rs:1425-1427`). No CI check
has ever run on this revision (fork PR by a `FIRST_TIME_CONTRIBUTOR`; 8 workflow runs are
blocked at `action_required`). Merge safety is therefore **conditional** on resolving the
widening decision and on CI (or an equivalent maintainer run) passing — see Findings and
Pending verifications.

## Contracts and evidence

Contract reconstructed from sources, not from the PR description:

| Aspect | Value |
| --- | --- |
| Contract | `load_form_xobject` (`extraction.rs:3223`): resolve a painted name to a `/Subtype /Form` stream; `Ok(None)` = skip `Do`; decode errors propagate (doc comment `:3221-3222`) |
| Producer of inputs | page/form `/Resources/XObject` dictionary (direct or indirect reference), parsed from untrusted files; `PdfReader::get_object` (`reader.rs:735`) can cache `PdfObject::Null` for missing/free/circular objects in lenient mode |
| Consumers | single production call site: `PaintXObject` arm `extraction.rs:3105`, `MAX_XOBJECT_DEPTH=12`; other `PaintXObject` consumers (`ocr_image_placement.rs:128`, `semantic_redactor.rs:1180`, `tagged_pdf.rs:1136`) do not call this function |
| Authority | PDF object model `parser/objects.rs`; `PdfDocument::get_object` returns an **owned clone** of the cached object (`document.rs:736-743`, deliberate #854 ownership design) |
| Failure semantics | unchanged in kind: every `None` path is still a skip; every `Err` path is untouched |

Old-vs-new equivalence (joint reviewer analysis, table reconciled line-by-line against
source, then executed where divergent):

| `res.get("XObject")` / resolved indirect object | Old | New | Divergence |
| --- | --- | --- | --- |
| `Dictionary` (direct) | clone + lookup | borrow + lookup | none (the perf win) |
| `Reference` → `Dictionary` | resolve+clone + lookup | resolve(+clone) + borrow lookup | none |
| `Reference` → **`Stream`** | skip | **lookup in `stream.dict`** | **only divergence — confirmed executed (below)** |
| `Reference` → `Reference`/`Null`/array/scalar | skip | skip | none |
| entry value not a `Reference` | skip | skip | none |
| absent key / `Err` | skip | skip | none |

Executed evidence (commands run by the coordinator on the checked-out revision):

- GREEN baseline: `cargo test -p oxidize-pdf --locked --features internal-testing --test
  issue_319_form_xobject_test --test formxobject_group_test --test text_extraction_e2e_test
  --test issue_452_text_state_graphics_state_test` → 4 + 4 + 4 + 10 passed, 0 failed, new
  test `indirect_xobject_dictionary_resolves_every_painted_form ... ok`.
- RED mutation (confirms the author's PR-body claim verbatim): replacing the indirect arm
  with `return None` → `indirect_xobject_dictionary_resolves_every_painted_form` fails at
  `tests/issue_319_form_xobject_test.rs:210` with `left: "" / right: "First form\nSecond form"`.
  Intended assertion failure, not a build/setup failure. Status: demonstrated.
- A/B probe for the stream divergence (throwaway fixture: `/XObject 7 0 R`, object 7 a
  stream whose dict is `/Fx 6 0 R`): on `f02a33b0` the probe **extracted** "Streamed form"
  (passed); on `02f3dcc2` (old) the same fixture yielded `text: ""` (failed). Status:
  demonstrated — the widening is real and observable on malformed input.
- Same A/B run also showed the PR's new test **passes on the old code** (it is a
  characterization test; it pins neither the direct-vs-borrow change nor the widening).
  Status: demonstrated.
- Borrow/lifetime soundness of `.get_object(..).ok()?.as_dict()?.get(name)?.as_reference()?`
  over a temporary: sound; `get_object` returns an owned value, `(u32,u16)` is copied out
  before the temporary drops; no `RefCell` borrow escapes or is held across calls
  (reviewer 1 traced; consistent with `document.rs:736-743`).

## Architecture: SOLID and Clean Architecture

Assessment of the affected boundary (`text::extraction` → `parser::objects/document/reader`),
per `references/architecture-review.md`. Dependency path inspected: `extract_from_page` →
`PaintXObject` (`extraction.rs:3105`) → `load_form_xobject` → `PdfDocument::get_object` →
`PdfReader` object cache. No new imports in the diff.

- **SRP — supported.** `load_form_xobject` keeps one job (resolve a painted name to a form
  stream). The change removes an intermediate owned `xobjects` local; no responsibility is
  added to the function or shifted across layers. Evidence: `extraction.rs:3223-3260`.
- **OCP — supported / not extended.** A new resource encoding needs no edit here beyond
  the object-shape match; the PR adds no speculative variation point. Evidence: single
  match, both arms in place.
- **LSP — violated against the codebase's own idiom for this shape (minor).** The sibling
  resolver for the identical "direct dict / indirect reference" pattern,
  `extraction_cmap.rs:1425-1427`, accepts only `Dictionary` in both paths; this PR's
  indirect arm accepts `Dictionary` **and** `Stream` via `as_dict()`. Two call sites of one
  concept now enforce different precondition sets, and the widened arm cannot be
  substituted by the old one for malformed inputs (Finding 1). Scenario demonstrated by
  the executed A/B probe.
- **ISP — not applicable.** No interface changed; private inherent method only.
- **DIP — supported.** Policy (text extraction) continues to depend on the parser's public
  API (`get`, `as_reference`, `as_dict`, `get_object`); no reverse parser→text edge, no new
  crate, no internal state exposure.
- **Clean Architecture boundary.** `PdfDocument::get_object` returning owned clones is the
  deliberate 5.5.7 cache-ownership design (`CHANGELOG.md:422-425`); the PR respects it.
  The maintainability reviewer verified there is **no behavior-preserving "code-judo"
  alternative** within the current API: `resolve()` re-clones the direct dictionary (the
  exact cost removed), and a borrow-returning resolver would require a new document-level
  API reversing the #854 ownership decision. The hand-rolled two-arm match is the minimal
  clean form; the 2-chain duplication across arms is acceptable. Recorded so the next
  reader does not re-litigate it.
- **Testability at the real boundary.** The new test drives the public
  `TextExtractor::extract_from_page` over byte-built PDFs (real parser, no mocks); it
  cannot prove the `Ok(Stream)` branch — that branch is untested (Findings 1-2).

Green tests here show behavior under their fixtures only; they do not certify the whole
text subsystem.

## Addendum — divergence-impact measurement and review action (same day)

Shape scan (`oxidize-pdf-core/tests/qr981_probe_xobject_shapes.rs`, throwaway probe,
parser-level classification of every `/XObject` container: direct, indirect-resolved,
form-nested, page and inherited resources, depth cap mirroring the extractor):

- Repository tree at `f02a33b0` (excluding `target/`): 3,080 PDFs found, 2,874 parsed,
  206 unopenable (fuzz crashers / intentionally broken fixtures; no output either way),
  **0 files with the divergent indirect stream-container shape**, 0 direct stream
  containers.
- `~/datasets` (corpusgen-runs 3,145 PDFs, OmniDocBench v1.0 1,962, t3-sources 1,983):
  7,145 found, 6,963 parsed, 182 unopenable, **0 divergent shapes**.

Conclusion: the Finding-1 widening is unreachable on ~9,800 distinct corpus files
(repos + generated + benchmark); its impact on sealed baselines is zero on the measured
population, and zero by construction if the requested strict-arm fix is applied.

Actions taken:

- CI workflow runs approved by the maintainer (were parked at `action_required`). As of
  this addendum: `Corpus Tests`, `Text contracts`, `OmniDocBench contract`, `CLI`,
  `Security Audit`, `Interoperability`, `CI evidence contracts`, the macOS/Ubuntu/Windows
  contract matrix and the MSRV 1.88 jobs all pass on `f02a33b0`; the main `CI` test job
  completed `success` shortly after. Local `cargo test --workspace --locked --features
  internal-testing` on the revision: **11,557 passed, 0 failed, 93 ignored** — minus the
  one throwaway probe test, exactly the author's declared 11,556/93, independently
  reproduced on Linux x86-64.
- Codecov posted a patch-coverage note (:x: comment, check itself green): patch 75.00%,
  2 lines missing. Local `cargo llvm-cov --test issue_319_form_xobject_test` on
  `f02a33b0` attributes the zero-hit exits of the touched block to `extraction.rs:3242`
  (new catch-all `_ => return None`: no fixture makes `/XObject` a non-dictionary) and
  `extraction.rs:3245` (pre-existing non-stream exit; no fixture resolves a name to a
  non-stream). A repository-wide test grep confirms neither shape exists anywhere in
  `tests/`, so the gap is real for the whole suite, not an artifact of the single binary.
  This is the same missing-fixtures issue the requested review changes address; adopting
  them lifts patch coverage without extra work. `codecov.yml` policy: patch target 80%,
  threshold 5% (75.00% passes at the boundary); project coverage not regressed.
- Formal review submitted: `CHANGES_REQUESTED` as `bzsanti`
  (https://github.com/bzsanti/oxidizePdf/pull/981#pullrequestreview-6530237688), asking
  for: strict `Dictionary` match in both arms (symmetric acceptance), a test pinning the
  stream-container decision, CHANGELOG accuracy + issue/measurement conventions, and
  `/Resources` declared in the new fixture's forms. (An identical review was first
  submitted under the wrong account and has been dismissed; GitHub does not allow
  deleting submitted reviews via the API.)

## Findings

1. **Undocumented, untested behavior widening in the indirect arm**: `extraction.rs:3239` —
   `as_dict()` accepts `Stream` (`objects.rs:1097-1103`), so a malformed
   `/XObject N G R` pointing at a stream now yields form lookups from the stream's dict
   where pre-PR code skipped the `Do` (demonstrated by A/B probe: `"Streamed form"` vs
   `""`). Reachable from untrusted files and the existing fuzz target surface
   (`fuzz/fuzz_targets/extract_text.rs`, lenient options). Blast radius bounded (form
   Subtype gate, depth cap, byte budget unchanged), but a `perf` PR should not silently
   ship a leniency change that also contradicts the canonical same-shape idiom
   (`extraction_cmap.rs:1425-1427`). Fix (restores exact pre-PR semantics, symmetric):
   `PdfObject::Reference(n, g) => match document.get_object(*n, *g).ok()? { PdfObject::Dictionary(d) => d.get(name)?.as_reference()?, _ => return None }`.
   If the leniency is instead desired, state it in the doc comment and CHANGELOG and pin
   it with a test (Finding 2).
2. **New test does not discriminate the change**: `tests/issue_319_form_xobject_test.rs:181`
   — passes unchanged on `02f3dcc2` (demonstrated in A/B run). It is valuable as a
   characterization test for the indirect arm (the file previously had no indirect
   fixture), but no test pins either the direct-dictionary in-place lookup against
   arm-drift or the Finding-1 branch. Fix: after resolving Finding 1, add one fixture for
   the chosen `/XObject`-as-stream behavior (skip or resolve), so the decision is pinned.
3. **CHANGELOG overstates the win**: `CHANGELOG.md:49-51` — "without copying it for every
   `Do` operator" is true only for direct dictionaries; the indirect case still deep-clones
   on every `Do` via `PdfDocument::get_object` (`document.rs:736-743`). The PR body
   discloses this; the changelog entry does not. Fix: qualify with "a direct `/XObject`
   dictionary".
4. **CHANGELOG drops two established conventions**: `CHANGELOG.md:47-51` — modern
   `### Performance` entries cite their issue (`#854`, `#822`, `#700`, `#661` at lines
   420/501/634/676) and fold measured impact into the entry (e.g. "46.6% less peak memory
   … (#854)", `CHANGELOG.md:423-425`). Here the reference is absent and the benchmark
   (median of 11 rounds, 8 files) lives only in the PR body and is lost on merge. Fix: add
   `(#981)`-style reference plus one headline number, or land the run under
   `docs/benchmarks/` per the 5.10.0 evidence convention.
5. **Fixture couples the new test to a different mechanism**:
   `tests/issue_319_form_xobject_test.rs:199-206` — objects 6/7 omit `/Resources`, unlike
   every sibling test in the file; their `/F1` resolves only through the extractor's
   inherited font-cache fallback (`streams.rs:26-31` sets resources from the form's own
   `/Resources` only; `FontScope::Inherited` clones the cache at `streams.rs:37-56`). The
   test then breaks for font-scope reasons if that fallback ever changes. Fix: declare
   `/Resources << /Font << /F1 5 0 R >> >>` on both forms, matching file convention.
6. **No CI evidence on the reviewed revision**: 0 checks have run (`gh pr checks 981` empty;
   `gh api pulls/981` → `FIRST_TIME_CONTRIBUTOR`, 8 workflow runs parked at
   `action_required` since 2026-12-26). The PR checkboxes ("cargo test --workspace passes",
   "clippy clean") are author-reported; the coordinator's local runs cover fmt, clippy
   (all-targets, clean) and the four focused text/XObject suites, but not the full
   workspace, Windows/macOS matrix, doc build, dylint lints (author: not run) or the
   OmniDocBench non-regression gate (author: not run). Fix before merge: approve the
   parked workflow runs and require green, or run the full gate locally on `f02a33b0`.

## Test quality (Kripteia)

Real `kripteia analyze` output on the reviewed scope (package `oxidize-pdf`):

```
oxidize-pdf-core/src/text/extraction.rs        Overall Score: 89 | Tests: 92 | Files: 1
oxidize-pdf-core/tests/issue_319_form_xobject_test.rs  Overall Score: 88 | Tests: 4
```

Worst offenders (both scans) are heuristic; each material claim was checked manually:
- "does not call any production code" — false positive: the inline tests call private
  `append_bounded` etc. directly (`extraction.rs:5766-5790`); the integration tests drive
  `TextExtractor::extract_from_page` through `build_pdf`/`extract`.
- "asserts against a hardcoded constant" for the new test — not a defect: `"First form\nSecond
  form"` is an independent oracle, not copied production logic (file header: "Content is
  asserted exactly — no smoke tests"), and the executed mutation (Finding 2 evidence) shows
  the assertion discriminates arm removal.
- Coverage limitation: file-level scan of a 7,717-line module; scores dominated by
  pre-existing tests unrelated to this PR. A clean scan cannot approve a contract; the
  executed A/B probes above carry the real weight.

## Security analysis (Kripteia Security)

Real `kripteia security` output:

```
oxidize-pdf-core/src/text/extraction.rs              No security issues found.
oxidize-pdf-core/tests/issue_319_form_xobject_test.rs  No security issues found.
```

Manual security pass (reviewer 1 + coordinator): no unsafe/FFI/transmute in the diff; no
new panic surface (no unwrap/expect/indexing/arithmetic in changed lines); no DoS growth —
per-`Do` work is ≤ old (direct case strictly cheaper, indirect case unchanged); lenient
`Null`-cache path skips as cheaply as before; encrypted-document gate
(`reader.rs:ensure_unlocked`, `:737`) untouched; recursion cap and byte budget unchanged.
The one untrusted-input change is Finding 1 (acceptance widening, not an injection or
memory-safety issue). Fuzz targets exist for the path (`fuzz/fuzz_targets/extract_text.rs`)
but no fuzz run was performed by author or reviewers.

## Metrics

- Files reviewed: 3 changed + ~12 traced context files (`objects.rs`, `document.rs`,
  `reader.rs`, `streams.rs`, `extraction_cmap.rs`, `CHANGELOG.md`, test file, CI workflow,
  PR metadata, fuzz target)
- Findings: 6 (flat list above)
- Product files modified by the review: 0 (mutation and A/B probes reverted;
  `git status --porcelain` empty at f02a33b0 before restore)
- Thermos: two independent subagent sessions on the same revision `f02a33b0`, same diff
  and contract evidence, cross-conclusions withheld until both closed:
  `ses_d439403e5ffemQXVYS6C2e51zc` (security/correctness) completed;
  `ses_d4393c3beffeSQlIo1i13vw02E` (maintainability/code-quality) completed
- Antislop (audit-only profile per `references/integrated-review.md`; no mode selected —
  no `~/.config/antislop/settings.json` on this host): UI rules not applicable (Rust
  parser diff, no UI/copy surfaces). Applicable checks: no em-dash in added lines
  (R-02, `git show` grep verified); claims in PR body/CHANGELOG backed by stated
  measurements, inputs and declared limitations (R-36/C-5) except Findings 3-4
  (overstatement/missing evidence); added comments are specific and purpose-stating
  (R-31 analogue for code comments); no filler/boilerplate found; "🤖 Generated with
  Claude Code" footer: repo has no attribution policy found in CONTRIBUTING.md — noted,
  not a defect
- Verifications executed locally: `cargo fmt -p oxidize-pdf -- --check` clean;
  `cargo clippy -p oxidize-pdf --all-targets --features internal-testing` clean;
  focused tests 22/22 green; RED mutation + A/B probes as documented
- Pending verifications: full `cargo test --workspace` at `f02a33b0` (author-reported
  11,556 pass; not re-run here); `unstable-spi` feature combo; MSRV `+1.88.0` build
  (author-reported only); Windows/macOS CI matrix; dylint lints (`scripts/run_lints.sh`);
  OmniDocBench non-regression gate; fuzz run on `extract_text` with a
  `/XObject`-as-stream corpus; independent perf measurement (author's numbers are
  Apple M4, no x86-64/Linux)

## Reconciliation

- Reviewers independently identified the same core divergence (Finding 1) and the same two
  CHANGELOG issues (Findings 3-4); agreement is supporting evidence, and each claim was
  re-checked against source by the coordinator (`as_dict` body, `document.rs` clone
  contract, `streams.rs` resources handling, `extraction_cmap.rs` idiom, changelog
  precedents) — all confirmed. No disagreements to resolve; no finding was discarded.
- The coordinator upgraded two "reasoned but not executed" reviewer conclusions to
  demonstrated via the executed mutation and A/B probes (both reviewers were barred from
  cargo to avoid target-dir contention).
- Reviewer 2's code-judo investigation found no behavior-preserving simplification
  available under the current API; recorded under Architecture so the design is not
  re-demanded.
- Review completion: **complete** for the declared scope at `f02a33b0`. This is separate
  from merge acceptance: see Findings 1-2 and 6 for the conditions assessed before
  integration.
