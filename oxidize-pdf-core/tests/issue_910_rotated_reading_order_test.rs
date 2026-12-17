//! Reading order of an OCR layer on a page rotated 180 degrees (#910).
//!
//! Measured 2026-12-15 against published `oxidize-pdf = "=5.7.0"` and against the
//! working tree of `fix/issue-902-unicode-glyph-layer`: the failure is identical in
//! both, so it is independent of the #902 layer-font change.
//!
//! Diagnosis recorded here because it locates the defect, not the symptom: for the same
//! output file, Poppler returns the words in the correct visual order while our
//! positioned extraction does not.
//!
//! ```text
//! nuestro extractor (preserve_layout: true):  SECOND FIRST
//! pdftotext -raw  del mismo archivo:          FIRST SECOND
//! pdftotext -layout del mismo archivo:        FIRST SECOND
//! ```
//!
//! So the bytes we write are right. With `/Rotate 180` the visual left-to-right direction
//! is descending x in unrotated user space, and the fragment below places FIRST at x=160
//! and SECOND at x=115 for exactly that reason. Sorting positioned fragments by ascending
//! x without accounting for the page rotation yields the reversed pair.

use oxidize_pdf::text::ExtractionOptions;
use oxidize_pdf::writer::{IncrementalOcrLayerEditor, OcrLayerFragment, OcrLayerPage};
use oxidize_pdf::{parser::PdfReader, Document, Page};

/// Two words whose explicit reading order is FIRST, SECOND.
fn layer_for(rotation: i32) -> Vec<u8> {
    let mut document = Document::new();
    let mut page = Page::new(200.0, 100.0);
    page.set_rotation(rotation);
    document.add_page(page);
    let original = document.to_bytes().expect("serialize base");
    let regions = if rotation == 0 {
        [[10.0, 30.0, 30.0, 10.0], [50.0, 30.0, 35.0, 10.0]]
    } else {
        [[160.0, 60.0, 30.0, 10.0], [115.0, 60.0, 35.0, 10.0]]
    };
    let layer = OcrLayerPage {
        page_index: 0,
        language: "eng".into(),
        fragments: ["FIRST", "SECOND"]
            .into_iter()
            .zip(regions)
            .enumerate()
            .map(|(index, (text, region))| OcrLayerFragment {
                text: text.into(),
                region,
                confidence: 1.0,
                reading_order: index as u32,
            })
            .collect(),
    };
    let result = IncrementalOcrLayerEditor::new(&original)
        .apply(&[layer])
        .expect("apply OCR layer");
    assert!(
        result.pdf_bytes.starts_with(&original),
        "the input must stay an exact prefix"
    );
    result.pdf_bytes
}

fn extracted_words(bytes: &[u8]) -> Vec<String> {
    let directory = tempfile::tempdir().expect("tempdir");
    let path = directory.path().join("layered.pdf");
    std::fs::write(&path, bytes).expect("write pdf");
    let extracted = PdfReader::open_document(&path)
        .expect("open document")
        .extract_text_from_page_with_options(
            0,
            ExtractionOptions {
                preserve_layout: true,
                ..Default::default()
            },
        )
        .expect("extract with layout")
        .fragments
        .iter()
        .flat_map(|fragment| fragment.text.split_whitespace().map(str::to_string))
        .collect();
    extracted
}

/// Control: at rotation 0 the explicit order is preserved today.
#[test]
fn unrotated_pages_keep_the_declared_word_order() {
    assert_eq!(extracted_words(&layer_for(0)), ["FIRST", "SECOND"]);
}

/// #910. Inverting the sort only for `/Rotate 180` is not the whole contract: the issue
/// also requires that selectable geometry, visible pixels and the original prefix stay
/// correct, and that rotations 90 and 270 remain untouched.
#[test]
fn rotated_pages_keep_the_declared_word_order() {
    assert_eq!(
        extracted_words(&layer_for(180)),
        ["FIRST", "SECOND"],
        "the layer declared reading_order 0 for FIRST and 1 for SECOND"
    );
}

/// Locks the location of the fault: our own file is correct, so the fix belongs in the
/// reader. Runs in the Interoperability workflow alongside the other Poppler contracts.
#[test]
#[ignore = "requires Poppler; run explicitly in interoperability CI"]
fn poppler_already_orders_the_same_file_correctly() {
    let directory = tempfile::tempdir().expect("tempdir");
    let path = directory.path().join("ocr-180.pdf");
    std::fs::write(&path, layer_for(180)).expect("write pdf");
    let output = std::process::Command::new("pdftotext")
        .args(["-raw", "ocr-180.pdf", "-"])
        .current_dir(directory.path())
        .output()
        .expect("pdftotext");
    assert!(output.status.success(), "pdftotext failed");
    let text = String::from_utf8_lossy(&output.stdout).replace('\n', " ");
    let first = text.find("FIRST").expect("FIRST present");
    let second = text.find("SECOND").expect("SECOND present");
    assert!(
        first < second,
        "Poppler reversed the layer too, so the writer is at fault: {text:?}"
    );
}

/// Multi-line 180-degree pages invert BOTH axes: raw-y-ascending is visual
/// top-to-bottom and raw-x-descending is visual left-to-right. The single-line
/// reproduction above only exercises the x axis; this locks the line order.
#[test]
fn rotated_pages_order_lines_and_words_on_both_axes() {
    let mut document = Document::new();
    let mut page = Page::new(200.0, 100.0);
    page.set_rotation(180);
    document.add_page(page);
    let original = document.to_bytes().expect("serialize base");
    // Declared order TOP-A TOP-B / MID-A MID-B / BOT-A BOT-B. Under /Rotate 180
    // the visually topmost line sits at the SMALLEST raw y.
    let words = [
        ("TOP-A", [160.0, 20.0, 30.0, 10.0]),
        ("TOP-B", [115.0, 20.0, 35.0, 10.0]),
        ("MID-A", [160.0, 45.0, 30.0, 10.0]),
        ("MID-B", [115.0, 45.0, 35.0, 10.0]),
        ("BOT-A", [160.0, 70.0, 30.0, 10.0]),
        ("BOT-B", [115.0, 70.0, 35.0, 10.0]),
    ];
    let layer = OcrLayerPage {
        page_index: 0,
        language: "eng".into(),
        fragments: words
            .iter()
            .enumerate()
            .map(|(index, (text, region))| OcrLayerFragment {
                text: (*text).to_string(),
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

    let directory = tempfile::tempdir().expect("tempdir");
    let path = directory.path().join("multi-180.pdf");
    std::fs::write(&path, &result.pdf_bytes).expect("write");
    let extracted = PdfReader::open_document(&path)
        .expect("open")
        .extract_text_from_page_with_options(
            0,
            ExtractionOptions {
                preserve_layout: true,
                ..Default::default()
            },
        )
        .expect("extract");
    let order: Vec<&str> = extracted
        .fragments
        .iter()
        .flat_map(|f| f.text.split_whitespace())
        .collect();
    assert_eq!(
        order,
        ["TOP-A", "TOP-B", "MID-A", "MID-B", "BOT-A", "BOT-B"],
        "got {order:?}"
    );
}
