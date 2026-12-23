//! Issue #957 regression: leaf ordering is caller policy, not facade policy.
//!
//! Releases 5.9.1 bundled the #899 band-ordered leaf into `preserve_layout`
//! with no way out, reordering born-digital PDFs whose content-stream order
//! already was the reading order (112 pages regressed on the sealed OmniDocBench
//! v1.0 baseline while 90 improved; see
//! `docs/benchmarks/bracketing-5.9.1/README.md`). The fix decouples the two:
//! `PlainTextConfig::preserve_layout` runs stream-ordered leaves (the
//! through-5.9.0 contract) and `TextExtractor::with_leaf_order(LeafOrder::Bands)`
//! stays the explicit opt-in. Neither mode may corrupt content — the difference
//! between them is always a permutation.
use common::pdf_assembler::{assemble_pdf, stream_obj};
use oxidize_pdf::parser::PdfReader;
use oxidize_pdf::text::plaintext::{PlainTextConfig, PlainTextExtractor};
use oxidize_pdf::text::{ExtractedText, LeafOrder, TextExtractor};
use std::io::Cursor;

mod common;

/// Visual top-to-bottom target; the content stream emits rows shuffled
/// (4, 1, 6, 2, 5, 3), so stream order never equals visual order.
const TARGET_ORDER: [&str; 6] = [
    "Introduction to reading order",
    "Chapter one begins here",
    "Section heading appears next",
    "Body paragraph continues down",
    "Another line follows below",
    "Final line at the bottom",
];

const SHUFFLED: [usize; 6] = [3, 0, 5, 1, 4, 2]; // indices into TARGET_ORDER

fn build_pdf() -> Vec<u8> {
    let mut content = String::from("BT\n/F1 12 Tf\n");
    for &idx in &SHUFFLED {
        let y = 700 - 20 * idx as i32; // y tracks visual position, not emission
        content.push_str(&format!(
            "1 0 0 1 72 {} Tm\n({}) Tj\n",
            y, TARGET_ORDER[idx]
        ));
    }
    content.push_str("ET");
    let page_stream = stream_obj("", content.as_bytes());
    let objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>".to_vec(),
        page_stream,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
    ];
    assemble_pdf(&objects)
}

fn lines_from<F>(build: F) -> Vec<String>
where
    F: FnOnce(&oxidize_pdf::parser::PdfDocument<Cursor<Vec<u8>>>) -> String,
{
    let document = PdfReader::new(Cursor::new(build_pdf()))
        .expect("parse fixture")
        .into_document();
    build(&document).lines().map(str::to_string).collect()
}

fn plain_text(config: PlainTextConfig) -> Vec<String> {
    lines_from(|document| {
        let mut extractor = PlainTextExtractor::with_config(config);
        extractor.extract(document, 0).expect("extract page").text
    })
}

fn extractor_text(extractor: TextExtractor) -> Vec<String> {
    lines_from(move |document| {
        let mut extractor = extractor;
        let page: ExtractedText = extractor
            .extract_from_page(document, 0)
            .expect("extract page");
        page.text
    })
}

#[test]
fn facade_preserve_layout_uses_stream_leaves() {
    let got = plain_text(PlainTextConfig::preserve_layout());
    let expected: Vec<String> = SHUFFLED
        .iter()
        .map(|&i| TARGET_ORDER[i].to_string())
        .collect();
    assert_eq!(
        got, expected,
        "with the default Stream leaf, preserve_layout must reproduce emission \
         order for a leaf the cut cannot split (the through-5.9.0 contract)"
    );
}

#[test]
fn extractor_reading_order_defaults_to_stream_leaves() {
    // Low-level default too: with_reading_order(true) alone must not band-reorder.
    let got = extractor_text(TextExtractor::new().with_reading_order(true));
    let expected: Vec<String> = SHUFFLED
        .iter()
        .map(|&i| TARGET_ORDER[i].to_string())
        .collect();
    assert_eq!(got, expected, "LeafOrder default is Stream (#957)");
}

#[test]
fn bands_stay_opt_in_and_recover_visual_order() {
    let got = extractor_text(
        TextExtractor::new()
            .with_reading_order(true)
            .with_leaf_order(LeafOrder::Bands),
    );
    let expected: Vec<String> = TARGET_ORDER.iter().map(|s| s.to_string()).collect();
    assert_eq!(
        got, expected,
        "the #899 band recovery must remain reachable via the explicit knob"
    );
}

#[test]
fn leaf_order_modes_only_permute_never_corrupt() {
    let mut stream_lines = extractor_text(TextExtractor::new().with_reading_order(true));
    let mut band_lines = extractor_text(
        TextExtractor::new()
            .with_reading_order(true)
            .with_leaf_order(LeafOrder::Bands),
    );
    assert_ne!(
        stream_lines, band_lines,
        "the fixture must exercise the difference"
    );
    stream_lines.sort();
    band_lines.sort();
    assert_eq!(
        stream_lines, band_lines,
        "leaf policy is an ordering decision; the line multiset must be identical"
    );
}
