//! Issue #451 — the `TD` operator (ISO 32000-1 §9.4.2) was silently dropped.
//!
//! `tx ty TD` is defined as `-ty TL` followed by `tx ty Td`: it moves the line
//! and sets the leading. With no arm in the operation `match`, the extractor
//! neither moved the line matrix (the jump did not exist: `dx = dy = 0` measured
//! at the fusion point) nor set the leading (later `T*` inherited a stale one).
//!
//! Measured over the full t3-stress corpus (1802 PDFs) against poppler:
//! 6298 -> 752 fusions once implemented, and the opposite metric also improves
//! (7428 -> 5545 lost words). No threshold moved the metric; see
//! `.private/specs/2026-07-25-issue-448-flat-path-reading-order-design.md`.

#[path = "common/mod.rs"]
mod common;
use common::synthetic_pdf::build_pdf_with_content_stream;

use oxidize_pdf::parser::{PdfDocument, PdfReader};
use oxidize_pdf::text::{ExtractionOptions, TextExtractor};
use std::io::Cursor;

fn extract_text(content: &[u8]) -> String {
    let pdf = build_pdf_with_content_stream(content);
    let reader = PdfReader::new(Cursor::new(pdf)).expect("synthetic PDF must parse");
    let document = PdfDocument::new(reader);
    let mut extractor = TextExtractor::with_options(ExtractionOptions::default());
    extractor
        .extract_from_page(&document, 0)
        .expect("extract page 0")
        .text
}

/// `(text, x, y)` of every fragment under `preserve_layout` — the only
/// extraction mode that exposes coordinates, and therefore the only oracle that
/// can pin the SIGN and MAGNITUDE of the leading `TD` sets. The flat separator
/// logic compares `dy.abs()` against a threshold, so it cannot distinguish
/// `+20` from `-20` nor `20` from `60`.
///
/// Fragments come back in reading order (`sort_by_position` is on by default),
/// which for a correct `TD` coincides with emission order; a wrong leading sign
/// also permutes this vector, and the tests below assert on both position and
/// text so either symptom fails.
fn fragments_of(content: &[u8]) -> Vec<(String, f64, f64)> {
    let pdf = build_pdf_with_content_stream(content);
    let reader = PdfReader::new(Cursor::new(pdf)).expect("synthetic PDF must parse");
    let document = PdfDocument::new(reader);
    let options = ExtractionOptions {
        preserve_layout: true,
        ..Default::default()
    };
    let mut extractor = TextExtractor::with_options(options);
    extractor
        .extract_from_page(&document, 0)
        .expect("extract page 0")
        .fragments
        .into_iter()
        .map(|f| (f.text, f.x, f.y))
        .collect()
}

/// The minimal case of the real defect (`format-corpus/preserve_303226.pdf`): two
/// `Tj` separated by a single `TD`. The vertical jump (20 units at 12pt) exceeds
/// `newline_threshold` (10.0), so the correct separator is a line break. Before the
/// fix the extractor measured `dx = dy = 0` and emitted nothing: the two words came
/// out fused.
#[test]
fn td_moves_to_next_line_so_words_do_not_fuse() {
    let content = b"BT\n/F1 12 Tf\n100 700 Td\n(condition)Tj\n0 -20 TD\n(records)Tj\nET\n";
    let text = extract_text(content);
    assert!(
        !text.contains("conditionrecords"),
        "TD must break the line; got fused text {:?}",
        text
    );
    assert!(
        text.contains("condition\nrecords"),
        "expected a newline between the two runs; got {:?}",
        text
    );
}

/// `TD` is, by definition, `Td` with leading. The output must be identical to that
/// of the explicit `TL` + `Td` pair for the same displacement. This pins the full
/// contract, not just the fusion symptom.
#[test]
fn td_is_equivalent_to_tl_plus_td_lowercase() {
    let with_td = extract_text(b"BT\n/F1 12 Tf\n100 700 Td\n(alpha)Tj\n0 -20 TD\n(beta)Tj\nET\n");
    let explicit =
        extract_text(b"BT\n/F1 12 Tf\n100 700 Td\n(alpha)Tj\n20 TL\n0 -20 Td\n(beta)Tj\nET\n");
    assert_eq!(
        with_td, explicit,
        "`tx ty TD` must behave exactly as `-ty TL` followed by `tx ty Td`"
    );
}

/// The forgotten half of the contract: `TD` sets the leading, so a later `T*` must
/// advance by THAT leading. With the leading unset (0.0 by default) the `T*` would
/// move nothing and the third line would stick to the second. This test fails even
/// if someone implements only the translation and forgets the leading.
#[test]
fn td_sets_leading_for_subsequent_t_star() {
    let content = b"BT\n/F1 12 Tf\n100 700 Td\n(one)Tj\n0 -20 TD\n(two)Tj\nT*\n(three)Tj\nET\n";
    let text = extract_text(content);
    assert!(
        text.contains("two\nthree"),
        "T* must advance by the leading set by TD; got {:?}",
        text
    );
    assert!(
        !text.contains("twothree"),
        "a stale leading of 0 fuses the T* line; got {:?}",
        text
    );
}

/// Content stream shared by the two coordinate pins: `TD` with displacement on both
/// axes followed by a `T*` that inherits its leading. Nominal origin (100, 700); after
/// `50 -20 TD` the line starts at (150, 680); the following `T*` drops ONE leading, i.e.
/// to (150, 660).
const TD_THEN_T_STAR: &[u8] =
    b"BT\n/F1 12 Tf\n100 700 Td\n(one)Tj\n50 -20 TD\n(two)Tj\nT*\n(three)Tj\nET\n";

/// The horizontal axis of the contract: `TD` translates the LINE matrix by
/// `(tx, ty)`, so the new line starts at `(x + tx, y + ty)`. Coordinates are asserted,
/// not the presence of a `\n`: the flat separator only looks at `dy.abs()` against a
/// threshold and yields the same text for any `ty` that exceeds it.
#[test]
fn td_translates_the_line_origin_by_tx_and_ty() {
    let frags = fragments_of(TD_THEN_T_STAR);
    assert_eq!(
        frags.len(),
        3,
        "expected one fragment per Tj; got {:?}",
        frags
    );
    assert_eq!(frags[0].0, "one");
    assert!(
        (frags[0].1 - 100.0).abs() < 0.01 && (frags[0].2 - 700.0).abs() < 0.01,
        "first line must sit at the Td origin (100, 700); got {:?}",
        frags[0]
    );
    assert_eq!(frags[1].0, "two");
    assert!(
        (frags[1].1 - 150.0).abs() < 0.01 && (frags[1].2 - 680.0).abs() < 0.01,
        "`50 -20 TD` must move the line origin to (150, 680); got {:?}",
        frags[1]
    );
}

/// The half no test pinned: `TD` sets the leading to `-ty` EXACTLY. The following
/// `T*` drops one leading from the line origin, so the third line lands at
/// y = 680 - 20 = 660. This pin kills the two mutations that survived the plain-text
/// tests: leading `+ty` (inverted sign → the line RISES to 700) and leading `-3*ty`
/// (magnitude x3 → falls to 620). Both still produce `dy.abs() > newline_threshold`,
/// so plain text does not see them.
#[test]
fn td_sets_the_leading_to_exactly_minus_ty() {
    let frags = fragments_of(TD_THEN_T_STAR);
    assert_eq!(frags.len(), 3, "expected three fragments; got {:?}", frags);
    assert_eq!(frags[2].0, "three");
    assert!(
        (frags[2].2 - 660.0).abs() < 0.01,
        "T* must descend by the leading TD set (20), landing at y = 660; got y = {} \
         (700 would be an inverted sign, 620 a tripled magnitude)",
        frags[2].2
    );
    assert!(
        (frags[2].1 - 150.0).abs() < 0.01,
        "T* keeps the line origin's x from TD (150); got x = {}",
        frags[2].1
    );
}

/// The `TD` line break must survive a rotated CTM. The separator heuristics do not
/// compare deltas in user space, but their projection onto the baseline direction
/// (#443); that mechanism is unrelated to `TD` and could disable it without any
/// axis-aligned test noticing. At 90° the line advance falls on the user x axis, which
/// is exactly the axis the pre-#443 version used to decide spaces.
#[test]
fn td_breaks_the_line_under_a_rotated_ctm() {
    let content = b"q\n0 1 -1 0 0 0 cm\nBT\n/F1 12 Tf\n100 700 Td\n(condition)Tj\n0 -20 TD\n(records)Tj\nET\nQ\n";
    let text = extract_text(content);
    assert!(
        !text.contains("conditionrecords"),
        "TD must break the line under a rotated CTM too; got fused text {:?}",
        text
    );
    assert!(
        text.contains("condition\nrecords"),
        "expected a newline between the two runs under rotation; got {:?}",
        text
    );
}

/// The two public extractors must agree on the line structure that `TD` produces. The
/// flat path of `PlainTextExtractor` cannot observe the sign of the leading (it compares
/// `dy.abs()`), so this contrast with `TextExtractor` — which does pin it via coordinates —
/// is what keeps the two implementations of the operator from diverging without any test
/// seeing it.
#[test]
fn both_public_extractors_agree_on_the_line_structure_td_produces() {
    use oxidize_pdf::text::plaintext::{LineBreakMode, PlainTextConfig, PlainTextExtractor};

    let content = b"BT\n/F1 12 Tf\n100 700 Td\n(alpha)Tj\n0 -20 TD\n(beta)Tj\nT*\n(gamma)Tj\nET\n";

    let flat = extract_text(content);

    let pdf = build_pdf_with_content_stream(content);
    let reader = PdfReader::new(Cursor::new(pdf)).expect("synthetic PDF must parse");
    let document = PdfDocument::new(reader);
    let mut plain = PlainTextExtractor::with_config(PlainTextConfig {
        line_break_mode: LineBreakMode::PreserveAll,
        ..Default::default()
    });
    let plain_text = plain.extract(&document, 0).expect("extract page 0").text;

    assert_eq!(
        flat.trim(),
        plain_text.trim(),
        "TextExtractor and PlainTextExtractor must produce the same lines for the same TD"
    );
    assert!(
        flat.contains("alpha\nbeta\ngamma"),
        "and that shared structure must be the correct one; got {:?}",
        flat
    );
}

/// `TD` with horizontal displacement in addition to the vertical one: the translation is
/// applied to the LINE matrix, so the origin of the new line is `(x + tx, y + ty)` and the
/// following `T*` starts from there, not from the original margin. Pin that `text_line_matrix`
/// is translated and not only `text_matrix`.
#[test]
fn td_translates_the_line_matrix_including_tx() {
    let content =
        b"BT\n/F1 12 Tf\n100 700 Td\n(first)Tj\n50 -20 TD\n(second)Tj\nT*\n(third)Tj\nET\n";
    let text = extract_text(content);
    assert!(
        text.contains("first\nsecond\nthird"),
        "each TD/T* line must be its own line; got {:?}",
        text
    );
}
