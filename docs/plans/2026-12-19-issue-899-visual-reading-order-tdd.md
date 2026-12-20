# TDD design — visual reading order for shuffled content streams (#899)

Issue: #899 — fix(text): visual reading order for shuffled content streams —
https://github.com/bzsanti/oxidizePdf/issues/899
Repro branch: `research/issue-899-reading-order` (`b6df72e7`), test
`oxidize-pdf-core/tests/issue_899_reading_order_shuffled_test.rs`.

> Note (QR of #936, finding 7): all `file:line` references in this document
> come from the diagnosed review (`develop` `57cf669a`, pre-#932).
> After the `680a2452` refactor the cited symbols have moved (for example
> `emit_leaf` now lives further down in `flat_reading_order.rs`); search by
> name, not by line number.

## Verified diagnosis on develop (`57cf669a`)

The opt-in mode `TextExtractor::with_reading_order(true)` does not recover visual
order for a single-column document whose lines are emitted shuffled. The chain:

1. Each `Tm` jump with |dy| > `newline_threshold` opens a line group
   (`record_line_group`, `src/text/extraction.rs:4267-4306`). In the fixture,
   6 groups with correct boxes in page space, stacked in emission order.
2. `finish_run` (`src/text/extraction.rs:1778-1806`) calls
   `flat_reading_order::reading_order` with `READING_ORDER_CFG`
   (`horizontal_k: 1.0`, `vertical_k: 1.5`, `src/text/extraction.rs:4650-4653`).
3. In `src/text/flat_reading_order.rs`: `find_column_gap` sees no gap (all
   boxes start at x=72); `find_section_gap` discards the 8 pt gap
   (ratio 0.67 < 1.5·glyph-median). `cut_recursive` falls into `(None, None) =>`
   `emit_leaf` (`:110-113`), and `emit_leaf` (`:145-149`) returns the indices
   in emission order. Identity permutation: the text comes out shuffled.

The leaf-stream rule is not an oversight: it was measured as the best on the
corpus (misplaced-rate `t3-stress-reading-order` 0.2255 vs a worse geometric leaf;
header of `tests/differential_order_test.rs`). Removing the rule outright or
lowering `vertical_k` to force cuts by line spacing would regress that gate and
alter the semantics of "significant section" of the cut. The real defect is
narrower: **inside an indivisible leaf there is no geometric signal at all**;
any order among vertically stacked blocks is left at the mercy of the stream.

## Design: band ordering inside the leaf

Change contained in `emit_leaf` (`src/text/flat_reading_order.rs:145-149`):

- Group the leaf's boxes into **horizontal bands** by overlap in Y,
  with the same factor `0.2·min(height)` used by `sort_and_merge_fragments`
  and `visual_lines::reconstruct`, but a different comparison shape: the flat
  leaf merges by interval overlap against the band's growing ceiling; the
  positioned path anchors on the line header and compares absolute baseline
  distance. (Corrected in the QR review 2026-12-19, finding 1:
  "same semantics" was false.)
- Sort the bands top-to-bottom (descending y in PDF space, `total_cmp`),
  **keeping the emission order within each band** (tie-break among
  degenerate/equal bands: the band's minimum index).
- Guards: if any leaf coordinate is not finite, or there are not at least two
  distinguishable bands, the permutation is identity (degenerate streams of
  the `adversarial_inputs_do_not_panic` kind keep their contract).

Properties that make the rule safe:

1. **Identity on ordered documents**: if the stream already emits bands from
   top to bottom, the band order is the emission order → the byte-for-byte
   identity of §5.2 (`tests/issue_448_reading_order_wiring_test.rs`) is kept
   for the normal case, including the full-content fixture.
2. **Does not touch columns**: lines of two columns without a cut share a y-band →
   the same relative order as today (the interleaved mix does not worsen; it
   remains the domain of the X cut with `horizontal_k`, unchanged).
3. **Repairs the issue's defect**: 6 shuffled single-column bands → the
   top-to-bottom sort recovers `TARGET_ORDER` exactly.
4. **No public-surface change**: no new APIs or flags; the SemVer gate
   (cargo-semver-checks, crates.io baseline) does not see the opt-in mode's
   behavior change. Precedent of a behavior fix accepted as minor: #910.

Non-goals (declared in the docs, not touched):

- Unrotated space: the flat mode keeps paging without applying `/Rotate`
  (documented §5.1 ceiling; the positioned path was pinned by #910).
- Groups already merged by the newline heuristic (§5.1 ceiling): out of
  scope; if two lines fall into one group, no XY-cut separates them.
- `visual_line_order` keeps precedence over `reading_order` (l.884-890).
- `XYCutReadingOrder` of the partition pipeline is another surface; it is
  neither used nor modified.

## TDD steps

1. **RED**: bring the repro test from `b6df72e7` onto develop and remove the
   `#[ignore]` from `reading_order_mode_recovers_visual_top_to_bottom`; the two
   documented contracts (default=stream, full content) are kept as fixation.
2. **GREEN**: implement bands in `emit_leaf` + new unit tests:
   two inverted bands → sorted; same band → emission order; non-finite
   coordinates → identity; bands with equal y → index order.
3. **Update the defect fixations** in
   `src/text/flat_reading_order_tests.rs:90-158`
   (`horizontal/vertical_threshold_degrades_on_both_sides`,
   `single_column_in_reading_order_is_the_identity_permutation`): the
   "stream order stands" assertions over stacked leaves change to expect band
   order; the identity-when-already-ordered cases are kept.
4. **Corpus/gates**: `tests/differential_order_test.rs` must not degrade
   `t3-stress-reading-order` (0.2255); if it improves, regenerate the baseline
   with a note. Full suites: text contracts (`tests/common/text_contracts`
   — default stays stream), flat `389/390/408/447/495`, `448` wiring,
   `868/870` visual-line, `910/911`, OmniDocBench and Corpus in CI.
5. **Docs**: rewrite the `emit_leaf` ceiling in the `flat_reading_order.rs`
   header and the doc of `with_reading_order` (extraction.rs
   l.857-866): "indivisible leaves are ordered by vertical bands; within a
   band, emission order".

## Known risks

- Documents whose stream is logically ordered but vertically inverted
  (e.g. form filling in tab order, watermarks at the end) will see the order
  between bands inverted in the opt-in mode. It is the measurable trade-off of
  the differential gate; if the nightly run degrades, the band-merge threshold
  is documented and adjusted, not the rule.
- The PlainText façade (`src/text/plaintext/extractor.rs:166`) inherits the
  change for callers with `preserve_layout` in their config; there are no
  fixations against the leaf-stream on that façade today.

## Acceptance criterion (from the issue)

- `with_reading_order(true)` returns the visual order of the shuffled fixture with
  content F1 of 1.0 and order 1.0 (ported test without `#[ignore]`).
- Default (`false`) and `extract_text()`: no change (byte-identity preserved).
- Behavior documented in the mode and in `flat_reading_order.rs`.
- Regressions covered: counterexample + representative columns/tables
  (bands do not mix columns; flat suites above).
