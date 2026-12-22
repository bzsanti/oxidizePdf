//! Issue #455 — the `q`/`Q` stack is bounded, and the cap must NOT
//! de-pair the operators.
//!
//! A 2 MB content stream made of repeated `q` stacks a million snapshots. Since
//! #452 each snapshot carries the text state — a heap allocation per `q` when a
//! font is active — so the amplification factor grew. Annex C of ISO 32000-1
//! gives 28 as the historical graphics-state nesting limit, so a generous cap
//! never touches a real document.
//!
//! The contract these tests pin is that of the CORRECT cap:
//!
//! 1. `q`s beyond the cap store no snapshot, but they ARE counted, and the
//!    first `Q`s of the unwind consume that count without restoring anything.
//!    A cap that dropped pushes yet honoured every `Q` would restore from the
//!    wrong snapshot: each `Q` from there on would return the state of a level
//!    more outer than the one it owns, and with the text state inside (#452)
//!    that corrupts font decoding, not just the CTM.
//! 2. The levels that DO fit remain exact: the full unwind returns the state
//!    with which the first `q` opened.
//!
//! The oracle is the y of fragments under `preserve_layout`: the leading in
//! force is exact arithmetic over the `T*` advance, it does not depend on the
//! font's metrics.

#[path = "common/mod.rs"]
mod common;
use common::pdf_assembler::{assemble_pdf, stream_obj};
use common::synthetic_pdf::build_pdf_with_content_stream;

use oxidize_pdf::parser::{PdfDocument, PdfReader};
use oxidize_pdf::text::plaintext::{LineBreakMode, PlainTextConfig, PlainTextExtractor};
use oxidize_pdf::text::{ExtractionOptions, TextExtractor};
use std::io::Cursor;

/// Depth at which both extractors stop storing snapshots.
/// Deliberately duplicated here: the test pins the observable contract, it does
/// not read the code's constant, so changing the cap has to be deliberate.
const CAP: usize = 1024;

/// Pushes above the cap in this file's cases.
const OVERFLOW: usize = 976;

/// `q` repeated `n` times, in a content stream.
fn q_flood(n: usize) -> Vec<u8> {
    b"q\n".repeat(n)
}

/// `Q` repeated `n` times.
fn q_unwind(n: usize) -> Vec<u8> {
    b"Q\n".repeat(n)
}

/// `(text, x, y, font_size)` of each fragment under `preserve_layout`.
fn fragments_of_pdf(pdf: Vec<u8>) -> Vec<(String, f64, f64, f64)> {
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
        .map(|f| (f.text, f.x, f.y, f.font_size))
        .collect()
}

fn fragments_of(content: &[u8]) -> Vec<(String, f64, f64, f64)> {
    fragments_of_pdf(build_pdf_with_content_stream(content))
}

fn fragment_named<'a>(
    frags: &'a [(String, f64, f64, f64)],
    text: &str,
) -> &'a (String, f64, f64, f64) {
    frags
        .iter()
        .find(|f| f.0 == text)
        .unwrap_or_else(|| panic!("no fragment {text:?} among {frags:?}"))
}

fn plain_text_of(pdf: Vec<u8>) -> String {
    let reader = PdfReader::new(Cursor::new(pdf)).expect("synthetic PDF must parse");
    let document = PdfDocument::new(reader);
    let mut plain = PlainTextExtractor::with_config(PlainTextConfig {
        line_break_mode: LineBreakMode::PreserveAll,
        ..Default::default()
    });
    plain.extract(&document, 0).expect("extract page 0").text
}

/// Witness document for both extractors: leading 10 outside, an avalanche of
/// `CAP + OVERFLOW` pushes, leading 50 inside, and only the `OVERFLOW` `Q`s that
/// correspond to the dropped pushes.
///
/// The leading is changed AFTER the avalanche on purpose: every snapshot stores
/// 10, so restoring even one too many is directly visible as a `T*` advance of
/// 10 instead of 50.
fn overflow_only_unwind_content() -> Vec<u8> {
    let mut content = b"BT\n/F1 12 Tf\n100 700 Td\n10 TL\n(one)Tj\nET\n".to_vec();
    content.extend_from_slice(&q_flood(CAP + OVERFLOW));
    content.extend_from_slice(b"50 TL\n");
    content.extend_from_slice(&q_unwind(OVERFLOW));
    content.extend_from_slice(b"BT\n/F1 12 Tf\n100 400 Td\n(two)Tj\nT*\n(three)Tj\nET\n");
    content
}

/// The `Q`s matching dropped pushes must not restore anything.
#[test]
fn q_operators_matching_dropped_pushes_restore_nothing() {
    let frags = fragments_of(&overflow_only_unwind_content());

    let three = fragment_named(&frags, "three");
    assert!(
        (three.2 - 350.0).abs() < 0.01,
        "the {OVERFLOW} Q operators that pair with dropped pushes must restore nothing, so the \
         leading in force is still the 50 set inside the flood and `three` sits at 350; got \
         y = {} (390 means a Q consumed a snapshot that belongs to an outer level, restoring \
         the leading of 10)",
        three.2
    );
}

/// And the levels that do fit within the cap remain exact: a full unwind
/// returns the state with which the first `q` opened.
#[test]
fn the_levels_within_the_cap_still_restore_exactly() {
    let mut content = overflow_only_unwind_content();
    content.extend_from_slice(&q_unwind(CAP));
    content.extend_from_slice(b"BT\n/F1 12 Tf\n100 200 Td\n(four)Tj\nT*\n(five)Tj\nET\n");
    let frags = fragments_of(&content);

    let five = fragment_named(&frags, "five");
    assert!(
        (five.2 - 190.0).abs() < 0.01,
        "after unwinding the whole flood the leading is the outer 10 again, so `five` sits at \
         190; got y = {} (150 means the 50 set inside the flood survived the last Q)",
        five.2
    );
}

/// Unwinding past the avalanche is still tolerated: the drop count cannot go
/// negative nor turn an orphan `Q` into a phantom restore.
#[test]
fn unbalanced_q_after_a_flood_does_not_break_extraction() {
    let mut content = overflow_only_unwind_content();
    content.extend_from_slice(&q_unwind(CAP + 5));
    content.extend_from_slice(b"20 TL\n");
    content.extend_from_slice(&q_unwind(3));
    content.extend_from_slice(b"BT\n/F1 12 Tf\n100 200 Td\n(four)Tj\nT*\n(five)Tj\nET\n");
    let frags = fragments_of(&content);

    let five = fragment_named(&frags, "five");
    assert!(
        (five.2 - 180.0).abs() < 0.01,
        "with the stack empty, the extra Q operators must be ignored and the leading of 20 set \
         after the unwind stays in force, so `five` sits at 180; got y = {}",
        five.2
    );
}

/// The plain extractor is an independent implementation of the same contract and
/// also stacks one snapshot per `q` since #452.
///
/// It exposes no coordinates, but it does expose the line structure: with the
/// leading at 50 the final `T*` breaks the line; with the extra-restored 10, the
/// jump is below the newline threshold and the two words stick together.
#[test]
fn the_plain_extractor_also_keeps_q_and_q_paired_under_a_flood() {
    let mut content = b"BT\n/F1 12 Tf\n100 700 Td\n(one)Tj\nET\n".to_vec();
    content.extend_from_slice(&q_flood(CAP + OVERFLOW));
    content.extend_from_slice(b"50 TL\n");
    content.extend_from_slice(&q_unwind(OVERFLOW));
    content.extend_from_slice(b"BT\n/F1 12 Tf\n100 400 Td\n(two)Tj\nT*\n(three)Tj\nET\n");

    let text = plain_text_of(build_pdf_with_content_stream(&content));
    assert!(
        text.contains("two\nthree"),
        "the {OVERFLOW} Q operators pair with dropped pushes, so the leading of 50 is still in \
         force and the final T* breaks the line; got {text:?} (\"twothree\" means a Q restored \
         the outer leading of 0 and the T* stopped moving the pen)"
    );
}

/// Assembles a page with a Form XObject in its resources.
fn pdf_with_form_xobject(page_content: &[u8], xobject_content: &[u8]) -> Vec<u8> {
    assemble_pdf(&[
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> \
           /XObject << /X1 6 0 R >> >> /Contents 4 0 R >>"
            .to_vec(),
        stream_obj("", page_content),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
        stream_obj(
            "/Type /XObject /Subtype /Form /BBox [0 0 612 792] \
             /Resources << /Font << /F1 5 0 R >> >>",
            xobject_content,
        ),
    ])
}

/// The case the cap makes easy to break: the count of dropped pushes must
/// travel with the stack when entering and leaving a Form XObject.
///
/// `Do` gives the form its own stack so a stray `Q` of its own cannot eat the
/// page's snapshots. If the drop count stayed outside that swap, the form would
/// inherit the page's drops —its own `Q` would consume them— and the page would
/// come back with a depleted count: one of its overflow `Q`s would end up
/// restoring a real snapshot.
#[test]
fn the_overflow_count_does_not_cross_a_form_xobject_boundary() {
    let mut page = b"BT /F1 12 Tf 100 700 Td 10 TL (one)Tj ET\n".to_vec();
    page.extend_from_slice(&q_flood(CAP + OVERFLOW));
    page.extend_from_slice(b"50 TL\n/X1 Do\n");
    page.extend_from_slice(&q_unwind(OVERFLOW));
    page.extend_from_slice(b"BT /F1 12 Tf 100 400 Td (two)Tj T* (three)Tj ET\n");

    // The form opens and closes its own block and changes the leading inside: if
    // its `Q`s consumed the page's drops, that 70 would survive its own `Q` and
    // would also deplete the count the page needs.
    let xobject = b"q\n70 TL\nBT /F1 12 Tf 100 600 Td (inner)Tj T* (inner2)Tj ET\nQ\n";

    let frags = fragments_of_pdf(pdf_with_form_xobject(&page, xobject));

    let inner2 = fragment_named(&frags, "inner2");
    assert!(
        (inner2.2 - 530.0).abs() < 0.01,
        "sanity: inside the form its own leading of 70 is in force, so `inner2` sits at 530; \
         got y = {} (a form that inherited the page's overflow count would have its own q \
         dropped or its Q eaten)",
        inner2.2
    );

    let three = fragment_named(&frags, "three");
    assert!(
        (three.2 - 350.0).abs() < 0.01,
        "back on the page, the {OVERFLOW} Q operators still pair with the page's dropped \
         pushes, so the leading is the 50 set before the Do and `three` sits at 350; got \
         y = {} (390 means the form ate part of the page's overflow count and a Q restored a \
         real snapshot)",
        three.2
    );
}
