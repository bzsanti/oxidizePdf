//! Issue #451 on the OTHER public API: `PlainTextExtractor` also dropped `TD`.
//!
//! The #451 fix was applied to `TextExtractor`'s operation arm, but
//! `text::plaintext::PlainTextExtractor` (re-exported, independent public path)
//! keeps its own `match`: it handles `Td` (`ContentOperation::MoveText`) and
//! `TL` (`SetLeading`), and leaves `MoveTextSetLeading` in the `_ =>` arm. Double
//! consequence, identical to the main extractor's: the line break of
//! `tx ty TD` does not exist (`dx = dy = 0` at the decision point → fused words)
//! and the leading is never set, so each later `T*` advances by a stale leading
//! (0.0 by default).
//!
//! The oracle here is poorer than in `extraction_td_operator_test.rs`: the flat
//! output has no coordinates and the separator compares `dy.abs()` against
//! `newline_threshold`, so the SIGN of the leading is UNOBSERVABLE by this path.
//! The magnitude is bounded from both sides using displacements on either side of
//! the threshold.

#[path = "common/mod.rs"]
mod common;
use common::synthetic_pdf::build_pdf_with_content_stream;

use oxidize_pdf::parser::{PdfDocument, PdfReader};
use oxidize_pdf::text::plaintext::{LineBreakMode, PlainTextConfig, PlainTextExtractor};
use std::io::Cursor;

/// Extraction with the default mode (`LineBreakMode::Auto`), which is what
/// callers of `PlainTextExtractor::new()` see. Auto turns an internal `\n` into a
/// space except after punctuation, so it distinguishes "there is a separator" from
/// "words fused", not for counting lines.
fn extract_default(content: &[u8]) -> String {
    extract_with(content, PlainTextConfig::default())
}

/// Extraction with `PreserveAll`: the breaks the extractor decides reach the
/// output intact. It is the mode needed to assert line structure.
fn extract_preserving_breaks(content: &[u8]) -> String {
    extract_with(
        content,
        PlainTextConfig {
            line_break_mode: LineBreakMode::PreserveAll,
            ..Default::default()
        },
    )
}

fn extract_with(content: &[u8], config: PlainTextConfig) -> String {
    let pdf = build_pdf_with_content_stream(content);
    let reader = PdfReader::new(Cursor::new(pdf)).expect("synthetic PDF must parse");
    let document = PdfDocument::new(reader);
    let mut extractor = PlainTextExtractor::with_config(config);
    extractor
        .extract(&document, 0)
        .expect("extract page 0")
        .text
}

/// The symptom reported in #451, through the `PlainTextExtractor` path: two `Tj`
/// separated by a `TD` of 20 units at 12pt (above `newline_threshold = 10`) must
/// stay separated. Without the operator arm the extractor measures `dx = dy = 0`
/// and fuses them.
#[test]
fn plaintext_td_breaks_the_line_so_words_do_not_fuse() {
    let content = b"BT\n/F1 12 Tf\n100 700 Td\n(condition)Tj\n0 -20 TD\n(records)Tj\nET\n";
    let text = extract_preserving_breaks(content);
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

/// The same defect seen from the default configuration, which is what 99% of
/// calls use: `Auto` degrades the break to a space, but fusing or not fusing is
/// still observable. Pin that the fix reaches the API as it is consumed, not only
/// under a configuration chosen for the test.
#[test]
fn plaintext_td_does_not_fuse_words_under_the_default_config() {
    let content = b"BT\n/F1 12 Tf\n100 700 Td\n(condition)Tj\n0 -20 TD\n(records)Tj\nET\n";
    let text = extract_default(content);
    assert!(
        !text.contains("conditionrecords"),
        "TD must separate the runs under the default config; got {:?}",
        text
    );
    assert!(
        text.contains("condition records") || text.contains("condition\nrecords"),
        "expected the two runs separated; got {:?}",
        text
    );
}

/// The forgotten half of the contract (`TD` = `-ty TL` + `tx ty Td`): a later `T*`
/// advances by the leading `TD` set. With the leading unset (0.0) the `T*` moves
/// nothing and the third line sticks to the second.
#[test]
fn plaintext_td_sets_leading_for_subsequent_t_star() {
    let content = b"BT\n/F1 12 Tf\n100 700 Td\n(one)Tj\n0 -20 TD\n(two)Tj\nT*\n(three)Tj\nET\n";
    let text = extract_preserving_breaks(content);
    assert!(
        text.contains("two\nthree"),
        "T* must advance by the leading set by TD; got {:?}",
        text
    );
}

/// Upper bound on the leading's magnitude, impossible to pin with the previous
/// test: `0 -6 TD` at 12pt falls BELOW `newline_threshold = 10`, so neither the
/// `TD` itself nor the `T*` that inherits its leading can break the line. An
/// exaggerated leading (e.g. `3 * ty`, 18 units) would cross the threshold at the
/// `T*` and insert a break that does not belong.
#[test]
fn plaintext_td_leading_magnitude_does_not_exceed_ty() {
    let content = b"BT\n/F1 12 Tf\n100 700 Td\n(one)Tj\n0 -6 TD\n(two)Tj\nT*\n(three)Tj\nET\n";
    let text = extract_preserving_breaks(content);
    assert!(
        !text.contains('\n'),
        "a 6-unit TD is below the 10-unit newline threshold, so neither it nor the T* that \
         inherits its leading may break the line; got {:?}",
        text
    );
}

/// `TD` is, by definition, `Td` with leading: the output must be identical to the
/// explicit `TL` + `Td` pair for the same displacement. Pins the whole contract by
/// this path, not just the fusion symptom.
#[test]
fn plaintext_td_is_equivalent_to_tl_plus_td_lowercase() {
    let with_td = extract_preserving_breaks(
        b"BT\n/F1 12 Tf\n100 700 Td\n(alpha)Tj\n0 -20 TD\n(beta)Tj\nT*\n(gamma)Tj\nET\n",
    );
    let explicit = extract_preserving_breaks(
        b"BT\n/F1 12 Tf\n100 700 Td\n(alpha)Tj\n20 TL\n0 -20 Td\n(beta)Tj\nT*\n(gamma)Tj\nET\n",
    );
    assert_eq!(
        with_td, explicit,
        "`tx ty TD` must behave exactly as `-ty TL` followed by `tx ty Td`"
    );
}
