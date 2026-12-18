//! Per-word geometry in positioned extraction of an OCR layer (#911).
//!
//! Measured 2026-12-15 against published `=5.7.0` and the `fix/issue-902-unicode-glyph-layer`
//! tree: identical result, so it is independent of #902 and of #910.
//!
//! #911 is a capability request, not a wrong-bytes report. `IncrementalOcrLayerEditor`
//! writes three independently positioned words; Poppler keeps three separate boxes; our
//! positioned extraction collapses them into one fragment, and no public option prevents
//! it (`reconstruct_paragraphs` is already false). The result is that a consumer cannot
//! locate `café` for search highlighting or selection.
//!
//! This file therefore carries three things: a characterization test that is green today
//! and must change when the capability lands, the acceptance assertion (ignored until then),
//! and a Poppler contract proving the emitted file is already correct.

use oxidize_pdf::text::{ExtractionOptions, TextExtractor};
use oxidize_pdf::writer::{IncrementalOcrLayerEditor, OcrLayerFragment, OcrLayerPage};
use oxidize_pdf::{parser::PdfReader, Document, Page};

const WORDS: [(&str, [f64; 4]); 3] = [
    ("tomo", [93.84, 299.76, 40.80, 13.92]),
    ("café", [141.12, 299.76, 33.84, 13.92]),
    ("con", [181.68, 299.76, 28.08, 13.92]),
];

fn layered_pdf() -> Vec<u8> {
    let mut document = Document::new();
    document.add_page(Page::new(504.0, 360.0));
    let original = document.to_bytes().expect("serialize base");
    let layer = OcrLayerPage {
        page_index: 0,
        language: "eng".into(),
        fragments: WORDS
            .iter()
            .enumerate()
            .map(|(index, (text, region))| OcrLayerFragment {
                text: (*text).into(),
                region: *region,
                confidence: 1.0,
                reading_order: index as u32,
            })
            .collect(),
    };
    let result = IncrementalOcrLayerEditor::new(&original)
        .apply(&[layer])
        .expect("apply OCR layer");
    assert!(result.pdf_bytes.starts_with(&original));
    result.pdf_bytes
}

fn positioned_fragments_with(bytes: &[u8], preserve_run_geometry: bool) -> Vec<(String, f64, f64)> {
    let directory = tempfile::tempdir().expect("tempdir");
    let path = directory.path().join("layered.pdf");
    std::fs::write(&path, bytes).expect("write pdf");
    let document = PdfReader::open_document(&path).expect("open document");
    // #911 mode on the extractor builder: the flag lives on TextExtractor so
    // ExtractionOptions (exhaustively constructible, minor-release gate) keeps
    // its shape.
    let mut extractor = TextExtractor::with_options(ExtractionOptions {
        preserve_layout: true,
        ..Default::default()
    })
    .with_preserve_run_geometry(preserve_run_geometry);
    extractor
        .extract_from_page(&document, 0)
        .expect("extract with layout")
        .fragments
        .iter()
        .map(|fragment| (fragment.text.trim().to_string(), fragment.x, fragment.width))
        .collect()
}

/// Green today. This is the behavior #911 asks to change: the three source runs come back
/// as one span whose left edge is the first word and whose width covers all three.
#[test]
fn positioned_extraction_currently_merges_the_three_source_runs() {
    let fragments = positioned_fragments_with(&layered_pdf(), false);
    let merged = fragments
        .iter()
        .filter(|(text, _, _)| text.contains("tomo"))
        .collect::<Vec<_>>();
    assert_eq!(merged.len(), 1, "expected one merged run: {fragments:?}");
    let (text, x, width) = merged[0];
    assert_eq!(text, "tomo café con");
    assert!((x - 93.84).abs() < 0.01, "left edge {x}");
    assert!(
        *width > 110.0,
        "the merged span should cover all three words, got {width}"
    );
    assert!(
        !fragments
            .iter()
            .any(|(_, known_x, _)| (*known_x - 141.12).abs() < 0.01),
        "café must not be separately addressable while #911 is open: {fragments:?}"
    );
}

/// The acceptance condition of #911, via the mode the issue body authorises
/// ("an explicit bounded extraction mode retaining source run/word geometry"):
/// every word is independently addressable with its own geometry.
#[test]
fn every_word_keeps_its_own_region() {
    let fragments = positioned_fragments_with(&layered_pdf(), true);
    for (text, region) in WORDS {
        let word = fragments
            .iter()
            .find(|(known, _, _)| known == text)
            .unwrap_or_else(|| panic!("missing separate fragment for {text}: {fragments:?}"));
        assert!((word.1 - region[0]).abs() < 0.01, "{text}: x {}", word.1);
        assert!(
            (word.2 - region[2]).abs() < 0.01,
            "{text}: width {}",
            word.2
        );
    }
}

/// The file is already correct: Poppler reports three separate word boxes. Run in the
/// Interoperability workflow. Proves any fix belongs in extraction, not in the writer.
#[test]
#[ignore = "requires Poppler; run explicitly in interoperability CI"]
fn poppler_keeps_the_three_word_boxes_apart() {
    let directory = tempfile::tempdir().expect("tempdir");
    let path = directory.path().join("layered.pdf");
    std::fs::write(&path, layered_pdf()).expect("write pdf");
    std::process::Command::new("pdftotext")
        .args(["-bbox", "-raw", "layered.pdf", "boxes.html"])
        .current_dir(directory.path())
        .output()
        .expect("pdftotext");
    let html = std::fs::read_to_string(directory.path().join("boxes.html")).expect("bbox output");
    let boxes = html
        .lines()
        .filter(|line| line.contains("<word "))
        .map(|line| {
            let number = |key: &str| -> f64 {
                line.split(&format!("{key}=\""))
                    .nth(1)
                    .and_then(|rest| rest.split('"').next())
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(f64::NAN)
            };
            // The element text sits between the opening tag's '>' and the closing tag, and
            // splitting on '>' already consumed the closing bracket: "tomo </word" -> "tomo".
            let text = line
                .split('>')
                .nth(1)
                .unwrap_or_default()
                .split("<")
                .next()
                .unwrap_or_default()
                .trim_end()
                .to_string();
            (text, number("xMin"), number("xMax"))
        })
        .collect::<Vec<_>>();
    assert_eq!(
        boxes.len(),
        WORDS.len(),
        "Poppler collapsed the layer runs, so the writer would be at fault: {boxes:?}"
    );
    for (text, region) in WORDS {
        // Non-final fragments carry the logical separator in /ActualText ("tomo "), which is
        // #708 behavior and is why the comparison trims instead of matching exactly.
        let (_, x_min, x_max) = boxes
            .iter()
            .find(|(known, _, _)| known == text)
            .unwrap_or_else(|| panic!("no independent box for {text}: {boxes:?}"));
        assert!(
            (x_min - region[0]).abs() < 0.01,
            "{text}: xMin {x_min} vs requested {}",
            region[0]
        );
        assert!(
            ((x_max - x_min) - region[2]).abs() < 0.01,
            "{text}: width {:.4} vs requested {}",
            x_max - x_min,
            region[2]
        );
    }
}
