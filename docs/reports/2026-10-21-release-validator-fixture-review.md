# QR — release validator process fixtures (#800)

## Executive summary

Issue: [#800](https://github.com/bzsanti/oxidizePdf/issues/800). Scope: only the cfg(test) process-contract helper and new regression in oxidize-pdf-core/src/verification/validators.rs, on top of88b5ce3a. PR806 coverage job119282706297 failed with qpdf execution error Text file busy (ETXTBSY), despite its overall workflow success via continue-on-error. Integration was withheld.

## Contracts and evidence

Every simulated validator case must independently exercise the production process invocation with its own script/status. The previous helper truncated the same executable path between cases. A deterministic regression keeps a writable handle to the previous case, then invokes the next case through production run_qpdf: old helper RED reproduces ETXTBSY; new helper GREEN returns the expected success, preserves the first case content and then its expected failure status after closing the writer.

Use a distinct NamedTempFile per case, set executable permission and convert into TempPath to close the writer before exec while retaining path cleanup. Existing qpdf/veraPDF argument, exit-code and report assertions remain intact. No retry, suppression or product-code change. All23validator tests pass. Exact scheduling/descriptor provenance in the remote failure is not retrospectively proven; the shared executable lifetime hazard is reproduced and removed. Remote coverage must still validate the final candidate.

## Findings

1. **Mutable executable shared between cases**: oxidize-pdf-core/src/verification/validators.rs:646 — repeated truncation of the same executable couples successive process fixtures and permits ETXTBSY when an earlier handle remains writable. Resolved by independently owned files with writers closed before invocation. RED/GREEN and23validator contracts retained.

## Test quality (Kripteia)

Mandatory Rust scan:93overall,23tests,1file. Existing helper/tool-availability tests limit external-validator claims; this new regression invokes the actual process boundary with shell fixtures and preserves distinct exit semantics. It does not claim to validate qpdf/PDF-A conformance; the separate interoperability job remains mandatory.

## Security analysis (Kripteia Security)

Mandatory scan: No security issues found. Manual review confirms changes stay under cfg(test), use unique temporary executable paths with0700permissions, close writable descriptors before exec, and clean up through TempPath ownership. Product error handling remains unchanged.

## Metrics

- Source files reviewed:1; production behavior changes:0.
- Findings:1 corrected; regression RED then23tests GREEN.
- Clippy lib+tests PASS; format and diff whitespace PASS.
- Pending: final remote CI/coverage, release integration/publication.

## Reopening: the reviewed fix does not resolve the failure

Candidate 0d497d0d failed again with ETXTBSY on Linux (run39641274357/job119365129760). The earlier resolution conclusion is invalidated. Later local evidence reproduces the error with the existing contracts, excluding the regression that keeps a writer open: 90/1000 parallel executions fail versus 0/1000 with tests serial within each binary; in both cases eight binaries run simultaneously. This does not yet establish the identity of the responsible descriptor nor validate a new fix. No new uploads have been made.

## Review of the local candidate with a fixed dispatcher

Sources: validators.rs (cfg(test) only) and tests/fixtures/issue_729/validator-dispatch.sh; hashes in dispatcher-source-sha256.json. The fixed executable is reached through a private symlink per case. The scenarios are written as data, read with /bin/sh and retained until Command::output finishes. Tool execution in the product does not change.

Contracts and evidence: arguments are passed with "$@", without reinterpreting them; ${0%/*} keeps the scenario path corresponding to the symlink. qpdf preserves the 0/2/3/9 exit states and veraPDF the argument controls, valid/invalid XML and status-disagreement checks. Missing/non-executable tool errors remain distinguished. All 23 validator tests pass. The regression keeps the current scenario open for writing, runs successive cases and checks that the first one is unchanged: RED ETXTBSY with the previous fixture and GREEN with the dispatcher. No test opens the repository dispatcher for writing.

The comparison without a forced writer runs eight concurrent binaries with eight threads each: 90/1000 failures before and 0/1000 after. The full library suite finishes with 6731 PASS/3 ignored/0 FAIL. This demonstrates the local removal of the observed failure; it does not identify the specific descriptor on the remote runner nor constitute macOS validation. Preserving executable permissions in Git is required before the next checkout. Tests are not serialized and ETXTBSY is not tolerated in the product.

Findings: the previous single-executable-file design was insufficient; executing freshly written files is replaced by a fixed dispatcher. No other confirmed findings appear in the change. The shell only consumes test content controlled by the repository, inside a private TempDir; paths and arguments are quoted. No external inputs, network, dependencies or API changes are introduced.

Test quality (Kripteia): 93, 23 tests, 1 file; full output in issue800-dispatcher-kripteia.log. unwrap warnings are expected in tests (an error causes failure); the supposed empty verapdf branch is a false positive after inspecting its two branches with assertions. Weaknesses in unchanged historical tests are not used as evidence for the new contract.

Security analysis (Kripteia Security): No security issues found. Additional manual review of the dispatcher, not covered by the Rust analyzer: path expansion and quoted "$@", fixed /bin/sh exec and trusted private scenarios. This is not a guarantee for external scripts.

Metrics: two implementation/fixture files reviewed; one reopened finding addressed; zero product changes outside cfg(test). Format and diff --check PASS. Clippy still pending: the review is not closed until its result is collected. This candidate has not been uploaded and 5.5.1 has not been published.

Local close: Clippy lib+tests -D warnings finished with 0; evidence in issue800-dispatcher-clippy.log. Local review complete, with no pending findings in the change. Cross-platform acceptance and publication remain pending.
