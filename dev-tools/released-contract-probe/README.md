# released-contract-probe

External-consumer probe for contracts that downstream bridges depend on, verified
against the **published** `oxidize-pdf` from crates.io (never the workspace path).
Standalone crate: excluded from the main workspace; its `Cargo.lock` is generated
at run time (gitignored; the repo hygiene gate forbids committing run-output drops
under `docs/reports/`). A recorded run is reproduced by pinning the release exactly
(`cargo update -p oxidize-pdf --precise <version>`) and identified in the acta by
its crates.io checksum plus the `resolved_release_is_expected` test.

Why it exists: core issues #794 (DocMDP policy in `IncrementalFormFiller`) and
#795 (public polyline/polygon option types) were fixed and released in 5.5.1/5.5.2
and carry full in-repo test coverage, but their acceptance claims are about what
an *external crate consuming the release* observes. The .NET parity queue
(oxidize-pdf-dotnet #92/#98) is anchored on those claims, and the 2026-12-18
project status (`docs/reports/2026-12-18-status.md`) required the contrast against
the released version before writing the downstream acceptance criteria.

## Run

Manual-only: no CI job runs this crate. Re-run it when raising the pin (below).

```sh
cd dev-tools/released-contract-probe
cargo test
```

## Pin policy

`Cargo.toml` pins a floor (`oxidize-pdf = "5.9.0"`, caret semantics) so runs always
exercise the newest published 5.x. Raise the floor after each core release cycle;
lower it in a branch to bisect which release broke a contract.

## Adding a contract

One test per public acceptance claim, self-contained fixtures, public imports
only. Provenance of synthetic fixtures (e.g. non-cryptographic signature policy
fixtures) must be stated at the test, as in #794.
