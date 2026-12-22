//! Issue #452 — the TEXt state is part of the graphics state and `Q` must
//! restore it.
//!
//! ISO 32000-1 §9.3 and Table 52: leading (`TL`), character spacing (`Tc`) and
//! word spacing (`Tw`), horizontal scaling (`Tz`), font and size (`Tf`), text
//! rise (`Ts`) and rendering mode (`Tr`) are parameters of the graphics state.
//! `q` pushes them and `Q` restores them.
//!
//! The extractor only saved the CTM and the fill colour, so all of the above
//! leaked out of the block: a leading set inside a `q … Q` still governed line
//! breaks after it closed.
//!
//! `Tm` and `Tlm` are NOT graphics state (they belong to the text object, which
//! `BT` resets), so `Q` must not restore them. That is not asserted here because
//! the later `BT` itself sets them; it is documented in the code.
//!
//! Oracle: fragment coordinates under `preserve_layout` for what is exact
//! arithmetic (the leading), and differential comparison against the same
//! document WITHOUT the `q … Q` block for what depends on font metrics
//! (horizontal scaling).

#[path = "common/mod.rs"]
mod common;
use common::pdf_assembler::{assemble_pdf, stream_obj};
use common::synthetic_pdf::build_pdf_with_content_stream;

use oxidize_pdf::parser::{PdfDocument, PdfReader};
use oxidize_pdf::text::plaintext::{LineBreakMode, PlainTextConfig, PlainTextExtractor};
use oxidize_pdf::text::{ExtractionOptions, TextExtractor};
use std::io::Cursor;

/// `(text, x, y, font_size)` of each fragment under `preserve_layout`.
fn fragments_of(content: &[u8]) -> Vec<(String, f64, f64, f64)> {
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
        .map(|f| (f.text, f.x, f.y, f.font_size))
        .collect()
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

/// The issue's case: a `TL` of 40 inside the block cannot still be in force on
/// exit. The last line is moved by a `T*`, which advances by the leading IN
/// FORCE: 20, the one from outside. With the leak it would advance 40.
#[test]
fn q_restores_the_leading_set_inside_the_block() {
    let content = b"BT\n/F1 12 Tf\n100 700 Td\n20 TL\n(one)Tj\nT*\n(two)Tj\nET\n\
                    q\nBT\n/F1 12 Tf\n100 600 Td\n40 TL\n(three)Tj\nET\nQ\n\
                    BT\n/F1 12 Tf\n100 400 Td\n(four)Tj\nT*\n(five)Tj\nET\n";
    let frags = fragments_of(content);

    let two = fragment_named(&frags, "two");
    assert!(
        (two.2 - 680.0).abs() < 0.01,
        "sanity: inside the first block the leading is 20, so `two` sits at 680; got {two:?}"
    );

    let five = fragment_named(&frags, "five");
    assert!(
        (five.2 - 380.0).abs() < 0.01,
        "after Q the leading must be the outer 20, so `five` sits at 380; got y = {} \
         (360 means the 40 set inside the q…Q block leaked out)",
        five.2
    );
}

/// With no `TL` outside the block, the leading that comes back is the initial
/// one (0): the later `T*` moves nothing. Pin that `Q` restores the saved value
/// and not simply "the last one it saw before the block".
#[test]
fn q_restores_the_initial_leading_when_none_was_set_outside() {
    let content = b"BT\n/F1 12 Tf\n100 700 Td\n(one)Tj\nET\n\
                    q\nBT\n/F1 12 Tf\n100 600 Td\n40 TL\n(two)Tj\nET\nQ\n\
                    BT\n/F1 12 Tf\n100 400 Td\n(three)Tj\nT*\n(four)Tj\nET\n";
    let frags = fragments_of(content);
    let four = fragment_named(&frags, "four");
    assert!(
        (four.2 - 400.0).abs() < 0.01,
        "with no leading in force outside the block, T* must not move; got y = {} \
         (360 means the inner 40 leaked)",
        four.2
    );
}

/// Font size is graphics state too. The last block emits no `Tf`, so it
/// inherits whatever `Q` restored.
#[test]
fn q_restores_the_font_size_set_inside_the_block() {
    let content = b"BT\n/F1 12 Tf\n100 700 Td\n(one)Tj\nET\n\
                    q\nBT\n/F1 30 Tf\n100 600 Td\n(two)Tj\nET\nQ\n\
                    BT\n100 400 Td\n(three)Tj\nET\n";
    let frags = fragments_of(content);
    let three = fragment_named(&frags, "three");
    assert!(
        (three.3 - 12.0).abs() < 0.01,
        "after Q the font size must be the outer 12; got {} (30 means it leaked)",
        three.3
    );
}

/// Horizontal scaling governs the pen advance, so its leak moves the x of
/// everything that comes after. The oracle is differential: the same document
/// without the `q … Q` block must yield exactly the same coordinates, without
/// depending on the font's metrics.
#[test]
fn q_restores_the_horizontal_scale_set_inside_the_block() {
    let with_block = b"BT\n/F1 12 Tf\n100 700 Td\n(one)Tj\nET\n\
                       q\nBT\n/F1 12 Tf\n200 Tz\n100 600 Td\n(two)Tj\nET\nQ\n\
                       BT\n/F1 12 Tf\n100 400 Td\n(three)Tj\n(four)Tj\nET\n";
    let without_block = b"BT\n/F1 12 Tf\n100 700 Td\n(one)Tj\nET\n\
                          BT\n/F1 12 Tf\n100 400 Td\n(three)Tj\n(four)Tj\nET\n";

    // The entire bottom line, in both versions of the document. With the leak,
    // the pen advance doubles: the two `Tj` stop touching, so they neither fuse
    // into one fragment nor land at the same x.
    let line_of = |content: &[u8]| -> Vec<(String, f64)> {
        fragments_of(content)
            .into_iter()
            .filter(|f| (f.2 - 400.0).abs() < 0.01)
            .map(|f| (f.0, (f.1 * 100.0).round() / 100.0))
            .collect()
    };

    let expected = line_of(without_block);
    assert!(
        !expected.is_empty(),
        "the oracle produced no fragments at y = 400 — comparing two empty lists would pass \
         while measuring nothing"
    );
    assert_eq!(
        line_of(with_block),
        expected,
        "the pen after Q must advance as if `200 Tz` had never happened; a leaked scale \
         doubles the advance, which splits the run and moves it right"
    );
}

/// The two public extractors must agree: the flat one exposes no coordinates,
/// but it does expose the line structure the leading produces, and it is an
/// independent implementation of the same contract.
#[test]
fn both_public_extractors_restore_the_leading_on_q() {
    // With the leading restored to 0, the final `T*` does not move the pen, so
    // the last two words stay on the same line. With the 40 leak they separate.
    let content = b"BT\n/F1 12 Tf\n100 700 Td\n(one)Tj\nET\n\
                    q\nBT\n/F1 12 Tf\n100 600 Td\n40 TL\n(two)Tj\nET\nQ\n\
                    BT\n/F1 12 Tf\n100 400 Td\n(three)Tj\nT*\n(four)Tj\nET\n";

    let pdf = build_pdf_with_content_stream(content);
    let reader = PdfReader::new(Cursor::new(pdf)).expect("synthetic PDF must parse");
    let document = PdfDocument::new(reader);
    let mut plain = PlainTextExtractor::with_config(PlainTextConfig {
        line_break_mode: LineBreakMode::PreserveAll,
        ..Default::default()
    });
    let plain_text = plain.extract(&document, 0).expect("extract page 0").text;

    // The negative alone would pass with empty output or a broken decoding, so
    // what MUST come out is pinned as well.
    assert!(
        plain_text.contains("threefour"),
        "with the leading restored to 0 the final T* does not move, so the last two runs share \
         a line; got {plain_text:?}"
    );
    assert!(
        !plain_text.contains("three\nfour"),
        "PlainTextExtractor must restore the leading on Q too: a 40-unit leading from inside \
         the block broke the last line; got {plain_text:?}"
    );
}

/// A `Q` without a `q` is still tolerated: malformed PDFs must not topple
/// extraction. Covers BOTH extractors: the flat extractor's `pop` is new code
/// from this change and was the only one without an empty-stack guard.
#[test]
fn an_unbalanced_q_does_not_break_either_extractor() {
    let content = b"Q\nBT\n/F1 12 Tf\n100 700 Td\n20 TL\n(one)Tj\nT*\n(two)Tj\nET\nQ\nQ\n";

    let frags = fragments_of(content);
    let two = fragment_named(&frags, "two");
    assert!(
        (two.2 - 680.0).abs() < 0.01,
        "extraction must survive unbalanced Q and keep the leading in force; got {two:?}"
    );

    let pdf = build_pdf_with_content_stream(content);
    let reader = PdfReader::new(Cursor::new(pdf)).expect("synthetic PDF must parse");
    let document = PdfDocument::new(reader);
    let mut plain = PlainTextExtractor::with_config(PlainTextConfig {
        line_break_mode: LineBreakMode::PreserveAll,
        ..Default::default()
    });
    let plain_text = plain.extract(&document, 0).expect("extract page 0").text;
    assert!(
        plain_text.contains("one\ntwo"),
        "PlainTextExtractor must survive unbalanced Q and still apply the leading; got \
         {plain_text:?}"
    );
}

/// Nesting more than one level deep: each `Q` must pair with ITS `q`. A pairing
/// error (saving too few, restoring too many) only shows with two levels and
/// three different leading values.
#[test]
fn nested_q_blocks_restore_their_own_leading_at_each_level() {
    let content = b"BT\n/F1 12 Tf\n100 700 Td\n10 TL\n(a)Tj\nET\n\
                    q\n20 TL\n\
                      q\n40 TL\n\
                        BT\n/F1 12 Tf\n100 650 Td\n(inner)Tj\nET\n\
                      Q\n\
                      BT\n/F1 12 Tf\n100 550 Td\n(mid)Tj\nT*\n(mid2)Tj\nET\n\
                    Q\n\
                    BT\n/F1 12 Tf\n100 400 Td\n(out)Tj\nT*\n(out2)Tj\nET\n";
    let frags = fragments_of(content);

    let mid2 = fragment_named(&frags, "mid2");
    assert!(
        (mid2.2 - 530.0).abs() < 0.01,
        "the inner Q must restore the middle level's leading of 20, so `mid2` sits at 530; \
         got y = {} (510 means the innermost 40 survived its own Q)",
        mid2.2
    );

    let out2 = fragment_named(&frags, "out2");
    assert!(
        (out2.2 - 390.0).abs() < 0.01,
        "the outer Q must restore the page's leading of 10, so `out2` sits at 390; got y = {}",
        out2.2
    );
}

/// `q`/`Q` inside a text object: the spec does not bless it (§8.2), but it is
/// abundant in real documents, and it matters now because a `Q` mid `BT … ET`
/// changes the font. The restore must not touch the text matrix: the words stay
/// on the line where they were.
#[test]
fn a_q_block_inside_a_text_object_restores_state_without_moving_the_pen() {
    let content = b"BT\n/F1 12 Tf\n100 700 Td\n20 TL\n(one)Tj\n\
                    q\n/F1 30 Tf\n40 TL\n(two)Tj\nQ\n\
                    T*\n(three)Tj\nET\n";
    let frags = fragments_of(content);

    // `q` does not touch the text matrix, so `two` continues `one`'s line: they
    // are close enough to fuse into a single fragment at the same origin. If the
    // restore moved the pen, `two` would come out separately.
    let joined = fragment_named(&frags, "onetwo");
    assert!(
        (joined.2 - 700.0).abs() < 0.01 && (joined.1 - 100.0).abs() < 0.01,
        "the q/Q must not move the pen: the two runs stay on the line that started at \
         (100, 700); got {joined:?}"
    );

    let three = fragment_named(&frags, "three");
    assert!(
        (three.3 - 12.0).abs() < 0.01,
        "after Q the font size is the outer 12 again; got {}",
        three.3
    );
    assert!(
        (three.2 - 680.0).abs() < 0.01,
        "and the T* advances by the restored leading of 20, landing at 680; got y = {} \
         (660 means the inner 40 leaked past the Q)",
        three.2
    );
}

/// Assembles a page with a Form XObject in its resources. `page_content` runs on
/// the page; `xobject_content` inside the `Do`.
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

fn fragments_of_pdf(pdf: Vec<u8>) -> Vec<(String, f64, f64, f64)> {
    let reader = PdfReader::new(Cursor::new(pdf)).expect("assembled PDF must parse");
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

/// `Do` paints a Form XObject inside an IMPLICIT `q`/`Q` (§8.10.1), so the whole
/// graphics state — and therefore the text state too — comes back on exit. A
/// `TL` set inside the XObject cannot govern the page's `T*`.
#[test]
fn a_form_xobject_does_not_leak_its_text_state_into_the_page() {
    let pdf = pdf_with_form_xobject(
        b"BT /F1 12 Tf 100 700 Td 20 TL (one)Tj ET\n/X1 Do\n\
          BT /F1 12 Tf 100 400 Td (two)Tj T* (three)Tj ET\n",
        b"BT /F1 12 Tf 100 600 Td 40 TL (inner)Tj ET\n",
    );
    let frags = fragments_of_pdf(pdf);
    assert!(
        frags.iter().any(|f| f.0 == "inner"),
        "sanity: the XObject's own text must be extracted, or this proves nothing; got {frags:?}"
    );
    let three = fragment_named(&frags, "three");
    assert!(
        (three.2 - 380.0).abs() < 0.01,
        "the leading of 40 set inside the XObject must die with the implicit Q, leaving the \
         page's 20: expected y = 380, got {}",
        three.2
    );
}

/// A stray `Q` inside the XObject cannot consume the state saved by the PAGE.
/// With a shared stack, that orphan `Q` would take the page's `q` snapshot and
/// the page's later `Q` would restore from an empty stack, i.e. restore nothing.
///
/// The XObject changes the leading AFTER its orphan `Q` on purpose: if it did
/// not, that `Q` would coincidentally restore the same value the page's `Q` was
/// supposed to restore, and the test would pass while discriminating nothing.
#[test]
fn an_unbalanced_q_inside_a_form_xobject_cannot_consume_the_pages_saved_state() {
    let pdf = pdf_with_form_xobject(
        b"BT /F1 12 Tf 100 700 Td 10 TL (one)Tj ET\n\
          q\n30 TL\n/X1 Do\nQ\n\
          BT /F1 12 Tf 100 400 Td (two)Tj T* (three)Tj ET\n",
        b"Q\n50 TL\nBT /F1 12 Tf 100 600 Td (inner)Tj ET\n",
    );
    let frags = fragments_of_pdf(pdf);
    let three = fragment_named(&frags, "three");
    assert!(
        (three.2 - 390.0).abs() < 0.01,
        "the page's Q must restore the leading of 10 it saved, whatever the XObject did to \
         the stack: expected y = 390, got {} (370 means the stray Q ate the page's snapshot)",
        three.2
    );
}
