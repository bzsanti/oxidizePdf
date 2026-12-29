# CI Slimming Proposal — bzsanti/oxidizePdf (2026-12-28)

Working document (uncommitted by choice). Decision owner: maintainer. Nothing
here is authorized to execute; it is a quantified plan with guardrails.

## Measured baseline (2026-12-27 → 12-28, all workflows, 149 jobs)

| Runner | Jobs | Minutes (2 days) | Share |
| --- | --- | --- | --- |
| ubuntu-latest | 104 | 268 | 60% |
| windows-latest | 21 | 96 | 21% |
| macos-latest | 21 | 87 | 20% |

Cost model: the repo is **public**, so Linux minutes are free and unmetered on
the current plan; only the macOS and Windows minutes (~183 per 2-day window,
≈3 hours) draw on the included paid-runner quota and on wall-clock capacity.
One full PR cycle today (3 workflows' worth of re-checks, as in #979/#980)
burns roughly 90–120 paid-OS minutes.

Top spenders (2-day window, by job label):

- `Test (windows/macos-latest, stable)`: 54 min combined, every PR re-run.
- `Contracts (windows/macos, stable, default/minimal/spi)`: 77 min, 6 jobs/PR.
- `Performance generation (windows/macos, performance[,rayon])`: 41 min, 4 jobs/PR.
- `product (windows/macos)` (release artifacts job): 21 min.
- Linux bulk (free but slow feedback): corpus-tests T0–T6 ≈ 82 min/run,
  Generate Coverage Report 26 min, cargo-audit 11 min.

## Triggers found

`cli.yml` is already path-scoped. Everything else fires on every PR to
main/develop regardless of touched files: `ci.yml` (matrix + performance +
coverage), `corpus-tests.yml`, `omnidocbench-contract.yml`,
`benchmark-gates.yml`, `interoperability.yml`, `no-native-dependencies.yml`,
`security-audit.yml`, `text-contracts.yml`. `docs-hygiene` and
`verify-corpus` are already schedule/dispatch only.

## Proposed reductions (ordered by paid-minute savings per PR cycle)

### P1 — Restrict the paid-OS matrix on `pull_request` events (≈55–70 min saved per cycle)

`ci.yml` today runs Test on 3 OS and Contracts on 3 OS × 3 feature sets. On
`pull_request`, keep:

- `Test (ubuntu-latest, stable)` (full suite, free runner) — always;
- `Test (windows|macos, stable)` — always (1 job each; platform regressions in
  decoding must be visible before merge);
- `Contracts`: only `(ubuntu, stable, default|minimal|spi)` + one paid-OS
  smoke (`macos, stable, default`);
- `Performance generation`: only ubuntu (or skip on PR entirely, see P3).

Rationale: the 6-way Contracts OS×feature matrix mostly re-tests build
feature-gates, not platform behavior. Keep the full 9-cell matrix on `push` to
develop/main (post-merge authority) so protected branches remain fully
characterized on all platforms, and pre-release. Implementation sketch (no new
machinery; GitHub conditionals only):

```yaml
jobs:
  contracts:
    strategy:
      matrix:
        include:
          - { os: ubuntu-latest, rust: stable, features: default, pr: true }
          - { os: ubuntu-latest, rust: stable, features: minimal, pr: true }
          - { os: ubuntu-latest, rust: stable, features: spi,     pr: true }
          - { os: macos-latest,  rust: stable, features: default, pr: true }
          - { os: windows-latest, rust: stable, features: default, pr: false } # push-only cell
          # remaining full cells: pr: false
    if: github.event_name != 'pull_request' || matrix.pr
```

Guardrail: an escape hatch label (`platform:full`) that forces all cells when a
PR genuinely changes platform-specific code (filters, IO, process handling):
`if: ... || contains(github.event.pull_request.labels.*.name, 'platform:full')`.

### P2 — Path-scoping of corpus/benchmark/contract workflows (≈0 paid min, big wall-clock + queue relief)

`corpus-tests.yml`, `omnidocbench-contract.yml`, `benchmark-gates.yml`,
`text-contracts.yml`, `interoperability.yml` gain:

```yaml
on:
  pull_request:
    branches: [main, develop]
    paths:
      - "oxidize-pdf-core/**"
      - "oxidize-pdf-cli/**"
      - "tools/benchmarks/**"
      - "examples/**"
      - "Cargo.*"
      - ".github/workflows/<this-file>"
```

Effect: docs/CHANGELOG-only PRs (a large class in this repo) stop triggering
~80–120 free-but-slow minutes each; PRs like #981 (extraction change) still
trigger everything relevant. Same-path lists for `push` not needed (develop
pushes stay full).

### P3 — Performance-generation on PRs only when benches or hot paths change (≈10–20 paid min)

Same `paths:` list plus `benches/**`; drop the `performance,rayon` variant from
PR matrix (rayon path is exercised by Test and push matrix; it doubled the
paid-OS perf cost with no distinct product surface).

### P4 — cargo-audit on lockfile changes only (11 free min, less queue pressure)

`security-audit.yml` PR trigger scoped to `Cargo.lock`/`Cargo.toml`/workflow
self; keep the weekly Monday schedule and `push` runs (advisory posture
unchanged — weekly catch already agreed in that workflow's header comment).

### Explicitly NOT touched (guardrails)

- Release-path gates: `extraction-non-regression.yml` (v* tags), `release.yml`,
  coverage-reuse mechanism, qpdf interop, MSRV 1.88 ubuntu cells.
- The nightly corpus schedule (03:00 UTC) and weekly docs-hygiene/verify-corpus.
- Nothing that would let a platform-specific regression reach develop unseen:
  every OS keeps one full `Test` job on every PR; full paid matrix still runs
  on every develop push (before any release cut).

## Expected outcome

- Paid-OS minutes per full PR cycle: ≈120 → ≈45–55 (≈60% cut) for typical
  source PRs; docs-only PRs approach zero paid spend and ~5 min feedback.
- Linux behavior unchanged (free), fewer queued jobs → faster feedback for the
  maintainer's own parallel PRs.
- Protected-branch coverage unchanged: full matrix runs on develop/main pushes
  and at release.

## Open decisions for the maintainer

1. P1 semantics: hard push-only cells (proposal above) vs label-only
   (`platform:full` opt-in instead of opt-out).
2. P3: skip Performance generation on PRs entirely, or keep ubuntu-only.
3. Commit as one PR to develop (needs a validation cycle: 2–3 real PRs to
   measure before/after) — I can implement whichever subset you approve.
