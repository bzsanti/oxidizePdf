//! Reader matrix for caller-supplied OCR text layers (#902).
//!
//! Complements `issue_708_ocr_geometry_test.rs`, which checks what Poppler selects.
//! Poppler resolves `/ActualText`, so it cannot see the remaining defect: the glyph
//! string itself still carries `?` for every non-ASCII character
//! (`writer::incremental_ocr_layer::encode_invisible_glyphs`). Readers that use the
//! glyph string instead — `pypdf` and `pdfminer.six`, both common in RAG ingestion —
//! therefore recover `caf? ?? ?` from a layer written for `café 世界 😀`.
//!
//! Measured on 2026-12-11 with `oxidize-pdf` published versions, `pdftotext` 24.02.0,
//! `pypdf` 7.3.1 and `pdfminer` 20260107:
//!
//! | Fragment | Region | 5.4.2 | 5.7.0 (Poppler) | 5.7.0 (pypdf, pdfminer) |
//! |---|---|---|---|---|
//! | `searchable` | `[30,80,100,12]` | Poppler: `searchable` | searchable | searchable |
//! | `the quick brown fox` | `[30,80,200,12]` | Poppler: `the quick b` | full phrase | full phrase |
//! | `the quick brown fox` | `[30,80,40,12]` | recovered | full phrase | full phrase |
//! | `café 世界 😀` | `[30,80,200,12]` | lost by all four readers | recovered | `caf? ?? ?` |
//! | `searchable` on `/Rotate 90` | `[30,80,100,12]` | recovered | recovered | recovered |
//!
//! 5.4.2 emitted no `/ActualText` and a fixed `1000 Tz`, which is what truncated the
//! phrase. `847ca761` (#708, released in v5.5.3) added the UTF-16 `/ActualText` and the
//! measured transform, so every ASCII case now survives all four readers.

use oxidize_pdf::writer::{IncrementalOcrLayerEditor, OcrLayerFragment, OcrLayerPage};
use oxidize_pdf::{Document, Font, Page};

struct Case {
    label: &'static str,
    text: &'static str,
    region: [f64; 4],
    language: &'static str,
    rotation: i32,
}

const CASES: &[Case] = &[
    Case {
        label: "reported-region",
        text: "searchable",
        region: [30., 80., 100., 12.],
        language: "en-US",
        rotation: 0,
    },
    Case {
        label: "test-helper-region",
        text: "searchable",
        region: [50., 700., 80., 12.],
        language: "en-US",
        rotation: 0,
    },
    Case {
        label: "phrase-wide",
        text: "the quick brown fox",
        region: [30., 80., 200., 12.],
        language: "en-US",
        rotation: 0,
    },
    Case {
        label: "phrase-narrow",
        text: "the quick brown fox",
        region: [30., 80., 40., 12.],
        language: "en-US",
        rotation: 0,
    },
    Case {
        label: "rotated-90",
        text: "searchable",
        region: [30., 80., 100., 12.],
        language: "en-US",
        rotation: 90,
    },
];

const NON_ASCII: Case = Case {
    label: "multiscript",
    text: "café 世界 😀",
    region: [30., 80., 200., 12.],
    language: "es-ES",
    rotation: 0,
};

/// A4 page with ordinary visible text, so the layer is appended to a real content
/// stream rather than to an empty page.
fn base_pdf(rotation: i32) -> Vec<u8> {
    let mut document = Document::new();
    document.set_title("issue 902 reader matrix");
    let mut page = Page::a4();
    if rotation != 0 {
        page.set_rotation(rotation);
    }
    page.text()
        .set_font(Font::Helvetica, 12.0)
        .at(40.0, 800.0)
        .write("visible original text")
        .expect("write base text");
    document.add_page(page);
    document.to_bytes().expect("serialize base")
}

fn apply(case: &Case) -> (Vec<u8>, Vec<u8>) {
    let base = base_pdf(case.rotation);
    let layer = OcrLayerPage {
        page_index: 0,
        language: case.language.to_string(),
        fragments: vec![OcrLayerFragment {
            text: case.text.to_string(),
            region: case.region,
            confidence: 0.98,
            reading_order: 0,
        }],
    };
    let update = IncrementalOcrLayerEditor::new(&base)
        .apply(&[layer])
        .unwrap_or_else(|error| panic!("{}: apply failed: {error}", case.label));
    (base, update.pdf_bytes)
}

/// The OCR marked-content block inside the appended incremental revision.
fn ocr_block(base: &[u8], result: &[u8]) -> String {
    let revision = String::from_utf8_lossy(&result[base.len()..]).into_owned();
    let start = revision
        .find("BT")
        .expect("appended revision contains a text object");
    let end = revision[start..]
        .find("ET")
        .map(|offset| start + offset + 2)
        .expect("text object is terminated");
    revision[start..end].to_string()
}

fn glyph_literal(block: &str) -> String {
    let open = block.rfind("( ").or(block.rfind('(')).expect("Tj literal");
    let body = &block[open + 1..];
    let close = body.find(") Tj").expect("Tj literal is closed");
    body[..close].to_string()
}

fn actual_text(block: &str) -> Option<String> {
    let hex = block
        .split("/ActualText <")
        .nth(1)?
        .split('>')
        .next()?
        .to_string();
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .filter_map(|index| u8::from_str_radix(&hex[index..index + 2], 16).ok())
        .collect();
    // The literal starts with a FEFF byte-order mark, which u16::from_be_bytes consumes.
    String::from_utf16(
        &bytes
            .chunks(2)
            .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    )
    .ok()
    .map(|decoded| {
        decoded
            .strip_prefix('\u{feff}')
            .unwrap_or(&decoded)
            .to_string()
    })
}

fn run(tool: &str, args: &[&str], directory: &std::path::Path) {
    let output = std::process::Command::new(tool)
        .args(args)
        .current_dir(directory)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{tool}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn applying_a_layer_keeps_the_input_as_an_exact_prefix() {
    for case in CASES.iter().chain(std::iter::once(&NON_ASCII)) {
        let (base, result) = apply(case);
        assert!(
            result.starts_with(&base),
            "{}: the incremental revision replaced existing bytes",
            case.label
        );
        assert!(
            result.len() > base.len(),
            "{}: revision added no objects",
            case.label
        );
    }
}

#[test]
fn ascii_fragments_keep_their_whole_text_in_the_glyph_string() {
    for case in CASES {
        let (base, result) = apply(case);
        let block = ocr_block(&base, &result);
        assert_eq!(
            glyph_literal(&block),
            case.text,
            "{}: truncated glyph string in {block}",
            case.label
        );
    }
}

/// Locks the behavior `847ca761` (#708, v5.5.3) introduced: `/ActualText` carries the
/// UTF-16 text. 5.4.2 emitted none, and every reader lost the non-ASCII fragment.
#[test]
fn unicode_is_recorded_in_actual_text() {
    let (base, result) = apply(&NON_ASCII);
    let block = ocr_block(&base, &result);
    assert_eq!(
        actual_text(&block).as_deref(),
        Some(NON_ASCII.text),
        "ActualText does not carry the requested text in {block}"
    );
}

/// The remaining #902 defect. Readers that do not resolve `/ActualText` read this
/// literal, and today it says `caf? ?? ?`: `encode_invisible_glyphs` maps every
/// non-ASCII character to `?`. Needs the Type0/CID plus `/ToUnicode` decision recorded
/// in issue #902.
#[test]
#[ignore = "requires the #902 fix: the invisible glyph string must carry Unicode itself, not only /ActualText"]
fn non_ascii_fragments_keep_their_whole_text_in_the_glyph_string() {
    let (base, result) = apply(&NON_ASCII);
    let block = ocr_block(&base, &result);
    let glyphs = glyph_literal(&block);
    assert!(
        !glyphs.contains('?'),
        "unmappable characters were written as literal ?, readers without \
         /ActualText support recover {glyphs:?}"
    );
    assert_eq!(glyphs, NON_ASCII.text);
}

#[test]
#[ignore = "requires Poppler; run explicitly in interoperability CI"]
fn poppler_selects_the_layer_text_at_every_reported_region() {
    for case in CASES {
        let (base, result) = apply(case);
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("layered.pdf"), &result).unwrap();
        run(
            "pdftotext",
            &["-raw", "layered.pdf", "text.txt"],
            directory.path(),
        );
        let text = std::fs::read_to_string(directory.path().join("text.txt")).unwrap();
        assert!(
            text.contains(case.text),
            "{}: Poppler did not select {:?} from {text:?}",
            case.label,
            case.text
        );
        let document = oxidize_pdf::parser::PdfDocument::new(
            oxidize_pdf::parser::PdfReader::new(std::io::Cursor::new(result)).unwrap(),
        );
        let extracted = oxidize_pdf::text::TextExtractor::new()
            .extract_from_page(&document, 0)
            .unwrap();
        assert!(
            extracted.text.contains(case.text),
            "{}: oxidize-pdf did not re-read {:?} from {:?}",
            case.label,
            case.text,
            extracted.text
        );
        let _ = base;
    }
}

#[test]
#[ignore = "requires Poppler; run explicitly in interoperability CI"]
fn poppler_selects_unicode_that_glyph_string_readers_cannot() {
    let (base, result) = apply(&NON_ASCII);
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("layered.pdf"), &result).unwrap();
    run(
        "pdftotext",
        &["-raw", "layered.pdf", "text.txt"],
        directory.path(),
    );
    let text = std::fs::read_to_string(directory.path().join("text.txt")).unwrap();
    assert!(
        text.contains(NON_ASCII.text),
        "Poppler lost the fragment that /ActualText carries: {text:?}"
    );
    assert!(base.len() < result.len());
}
