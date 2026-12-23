//! Issue #957 regression: `PlainTextConfig::preserve_layout` must not decide
//! leaf ordering for the caller.
//!
//! Releases 5.9.1 bundled the #899 band-ordered leaf into the `preserve_layout`
//! facade with no way out, reordering born-digital PDFs whose content-stream
//! order already was the reading order (112 pages regressed on the sealed
//! OmniDocBench v1.0 baseline while 90 improved; see
//! `docs/benchmarks/bracketing-5.9.1/README.md`). The fix decouples the two:
//! the facade defaults to `LeafOrder::Stream` (the through-5.9.0 contract) and
//! `LeafOrder::Bands` stays opt-in. Neither mode may corrupt content — the
//! difference between them is always a permutation.
use common::pdf_assembler::{assemble_pdf, stream_obj};
use oxidize_pdf::parser::PdfReader;
use oxidize_pdf::text::plaintext::{LeafOrder, PlainTextConfig, PlainTextExtractor};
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

fn extract(config: PlainTextConfig) -> Vec<String> {
    let document = PdfReader::new(Cursor::new(build_pdf()))
        .expect("parse fixture")
        .into_document();
    let mut extractor = PlainTextExtractor::with_config(config);
    let page = extractor.extract(&document, 0).expect("extract page");
    page.text.lines().map(str::to_string).collect()
}

#[test]
fn preserve_layout_defaults_to_stream_leaves() {
    let config = PlainTextConfig::preserve_layout();
    assert_eq!(
        config.leaf_order,
        LeafOrder::Stream,
        "#957: the facade must not opt callers into band reordering by default"
    );
}

#[test]
fn default_facade_output_is_content_stream_order() {
    let lines = extract(PlainTextConfig::preserve_layout());
    let expected: Vec<String> = SHUFFLED
        .iter()
        .map(|&i| TARGET_ORDER[i].to_string())
        .collect();
    assert_eq!(
        lines, expected,
        "with the default Stream leaf, preserve_layout must reproduce emission \
         order for a leaf the cut cannot split (the through-5.9.0 contract)"
    );
}

#[test]
fn bands_stay_opt_in_and_recover_visual_order() {
    let config = PlainTextConfig {
        leaf_order: LeafOrder::Bands,
        ..PlainTextConfig::preserve_layout()
    };
    let lines = extract(config);
    let expected: Vec<String> = TARGET_ORDER.iter().map(|s| s.to_string()).collect();
    assert_eq!(
        lines, expected,
        "the #899 band recovery must remain reachable via the explicit knob"
    );
}

#[test]
fn both_modes_only_permute_never_corrupt() {
    let mut stream_lines = extract(PlainTextConfig::preserve_layout());
    let mut band_lines = extract(PlainTextConfig {
        leaf_order: LeafOrder::Bands,
        ..PlainTextConfig::preserve_layout()
    });
    stream_lines.sort();
    band_lines.sort();
    assert_eq!(
        stream_lines, band_lines,
        "leaf policy is an ordering decision; the token multiset must be identical"
    );
}
