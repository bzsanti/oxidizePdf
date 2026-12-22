# Quality review — fixes #633 and #634

Author review via the quality-review skill. Two passes: contract/design
before checking implementation and tests. Base develop ff263dba; diff in
writer/pdf_writer/mod.rs and operations/semantic_preservation.rs. No new public API
nor dependency changes. No delegated review.

## Contracts and evidence

#633: sibling and Parent links must represent the tree built
by the user. IDs are now reserved per list before walking children;
First/Last/Prev/Next come from that same list. O(n) allocation complexity;
the prior counting pass and the accumulated ID vectors are removed.
visible_count and the conversion of each dictionary/target/style are preserved.
Five tests: root siblings after descendants, three nested branches with grandchildren,
flat list, single closed/bold branch and empty tree. Comparison of the
full tree; parser validates Parent/Prev/Last, cycles and references. RED: both trees
with descendants fail with cycle or duplicate; the flat control passes. GREEN: five.

#634: report and output must apply the same policy. A private helper creates
PageExtractor with preserve_metadata derived from ReconstructMetadataPolicy.
Both operations use it over the already-validated snapshot; persistence, aliases,
permissions, part-preparation order and rollback remain intact.
Legacy PageExtractor::new keeps its behavior for existing consumers.
Four tests compare title/author/subject/keywords and report, two parts in split,
page count and source bytes intact. RED: both Discard fail due to a present
title, both FirstInputWins controls pass. GREEN: four.

Existing regressions #539/#548/#621: 37 pass. No substitutes nor mocks; synthetic PDFs
created, written and read with real APIs. The new tests have
shown discrimination against the original defective code; no additional
mutation reproducing those same failures was required.

## Findings

No correction findings remain within the diff scope. The two causes
confirmed in the prior review are fixed and verified with RED/GREEN.

## Test quality (Kripteia)

Official skill script over a copy of the two changed files,
page_extraction, writer tests, #539 and the two new regressions:
98/100, 141 tests in 6 files. New tests: #633 5/100, #634 4/85.
The tool flags #634 wrappers as without productive call: manual
review confirms they call check_metadata, which runs real extract/split and
assertions over four fields and the report. Generic notices about unwrap/constants
are not defects in these tests. Partial scope, not a whole-core metric.

## Security analysis (Kripteia Security)

Real result: No security issues found. No unsafe/FFI added nor new
network inputs or public routes. Metadata retention contrary to Discard
is covered by the two negative regressions. The scan does not replace this
behavior check.

## Final validation

Library: 6791 pass, 3 skipped. Clippy all-targets with -D warnings,
cargo fmt --all -- --check and git diff --check pass. QR completed before the PR.
Remote CI after, separate from the local review. No package publication.

## Metrics

Two product files changed, two new regression files, nine new tests
and four relevant RED failures. Zero pending findings from the diff.
