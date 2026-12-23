//! Issue #899 regression: content stream emission order differs from visual
//! top-to-bottom order. The default extraction preserves stream order; the
//! opt-in reading-order mode must recover visual order with content preserved.
use common::pdf_assembler::{assemble_pdf, stream_obj};
use oxidize_pdf::parser::PdfReader;
use oxidize_pdf::text::{ExtractedText, TextExtractor};
use std::io::Cursor;

mod common;

/// Visual top-to-bottom target. The stream emits them shuffled (rows 4, 1, 6,
/// 2, 5, 3), so emission order never equals visual order.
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

fn extract(extractor: TextExtractor) -> Vec<String> {
    let document = PdfReader::new(Cursor::new(build_pdf()))
        .expect("parse fixture")
        .into_document();
    let mut extractor = extractor;
    let page: ExtractedText = extractor
        .extract_from_page(&document, 0)
        .expect("extract page");
    page.text.lines().map(str::to_string).collect()
}

#[test]
fn shuffled_fixture_emits_every_token_once() {
    let lines = extract(TextExtractor::new());
    assert_eq!(lines.len(), TARGET_ORDER.len());
    let mut sorted = lines.clone();
    sorted.sort();
    let mut expected: Vec<String> = TARGET_ORDER.iter().map(|s| s.to_string()).collect();
    expected.sort();
    assert_eq!(
        sorted, expected,
        "content must be complete regardless of order"
    );
}

#[test]
fn default_extraction_documents_stream_emission_order() {
    // Current public contract: extract_text preserves content-stream order.
    let lines = extract(TextExtractor::new());
    let expected: Vec<String> = SHUFFLED
        .iter()
        .map(|&i| TARGET_ORDER[i].to_string())
        .collect();
    assert_eq!(lines, expected);
}

#[test]
fn reading_order_mode_recovers_visual_top_to_bottom() {
    // #957: banding is opt-in; the default leaf (Stream) keeps emission order.
    let lines = extract(
        TextExtractor::new()
            .with_reading_order(true)
            .with_leaf_order(oxidize_pdf::text::LeafOrder::Bands),
    );
    assert_eq!(
        lines,
        TARGET_ORDER
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>(),
        "the opt-in mode must restore visual top-to-bottom order"
    );
}
