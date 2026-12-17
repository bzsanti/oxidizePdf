//! Reader matrix for caller-supplied OCR text layers (#902).
//!
//! Complements `issue_708_ocr_geometry_test.rs`, which checks what Poppler selects.
//! Poppler resolves `/ActualText`, so it cannot see the defect #902 recorded: before the
//! fix the layer wrote the Unicode text only into `/ActualText` and put a literal `?` in
//! the glyph string for every non-ASCII character
//! (`writer::incremental_ocr_layer::encode_invisible_glyphs`, removed by this change).
//! Readers that decode the glyph string instead — `pypdf` and `pdfminer.six`, both common
//! in RAG ingestion — recovered `caf? ?? ?` from a layer written for `café 世界 😀`.
//!
//! Measured on 2026-12-11 against published versions, with `pdftotext` 24.02.0,
//! `pypdf` 7.3.1 and `pdfminer` 20260107:
//!
//! | Fragment | Region | 5.4.2 | 5.7.0 (Poppler) | 5.7.0 (pypdf, pdfminer) |
//! |---|---|---|---|---|
//! | `searchable` | `[30,80,100,12]` | recovered | recovered | recovered |
//! | `the quick brown fox` | `[30,80,200,12]` | Poppler: `the quick b` | full phrase | full phrase |
//! | `the quick brown fox` | `[30,80,40,12]` | recovered | recovered | recovered |
//! | `café 世界 😀` | `[30,80,200,12]` | lost by all four readers | recovered | **`caf? ?? ?`** |
//! | `searchable` on `/Rotate 90` | `[30,80,100,12]` | recovered | recovered | recovered |
//!
//! 5.4.2 emitted no `/ActualText` and a fixed `1000 Tz`, which is what truncated the
//! phrase. `847ca761` (#708, v5.5.3) added `/ActualText` and the measured transform. The
//! remaining gap is closed here: the layer now uses an Identity-H Type0 font with a
//! `/ToUnicode` CMap, so the glyph string carries the text for readers that never look at
//! `/ActualText`.
//!
//! The checks below decode the emitted content stream and apply the embedded CMap, which
//! is exactly what a glyph-string reader does. That keeps the assertion independent of
//! `/ActualText` and of any external tool.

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
    apply_fragments(&base, case.language, case.region, &[case.text])
}

fn apply_fragments(
    base: &[u8],
    language: &str,
    region: [f64; 4],
    texts: &[&str],
) -> (Vec<u8>, Vec<u8>) {
    let layer = OcrLayerPage {
        page_index: 0,
        language: language.to_string(),
        fragments: texts
            .iter()
            .enumerate()
            .map(|(index, text)| OcrLayerFragment {
                text: (*text).to_string(),
                region,
                confidence: 0.98,
                reading_order: index as u32 + 1,
            })
            .collect(),
    };
    let update = IncrementalOcrLayerEditor::new(base)
        .apply(&[layer])
        .unwrap_or_else(|error| panic!("apply failed: {error}"));
    (base.to_vec(), update.pdf_bytes)
}

/// The bytes the editor appended to the input.
fn revision(base: &[u8], result: &[u8]) -> String {
    String::from_utf8_lossy(&result[base.len()..]).into_owned()
}

/// CID to UTF-16, read back from the `/ToUnicode` CMap in the revision.
fn to_unicode_map(text: &str) -> Vec<(u16, Vec<u16>)> {
    let mut map = Vec::new();
    for block in text.split("beginbfchar").skip(1) {
        let body = block.split("endbfchar").next().unwrap_or("");
        for line in body.lines() {
            let mut parts = line.split('<').skip(1).map(|part| {
                part.split('>')
                    .next()
                    .unwrap_or("")
                    .chars()
                    .filter(|c| c.is_ascii_hexdigit())
                    .collect::<String>()
            });
            let Some(source) = parts.next() else { continue };
            let Some(destination) = parts.next() else {
                continue;
            };
            if source.len() != 4 {
                continue;
            }
            let Ok(cid) = u16::from_str_radix(&source, 16) else {
                continue;
            };
            let units = (0..destination.len() / 4)
                .filter_map(|index| {
                    u16::from_str_radix(&destination[index * 4..index * 4 + 4], 16).ok()
                })
                .collect();
            map.push((cid, units));
        }
    }
    map
}

/// What a reader that ignores `/ActualText` gets from one fragment of the layer.
fn decoded_glyph_string(block: &str, map: &[(u16, Vec<u16>)]) -> String {
    let literal = block
        .split_whitespace()
        .rev()
        .find(|token| token.starts_with('<') && token.ends_with('>'))
        .unwrap_or_else(|| panic!("no hex glyph string in {block}"));
    let hex = &literal[1..literal.len() - 1];
    let cids = (0..hex.len() / 4)
        .filter_map(|index| u16::from_str_radix(&hex[index * 4..index * 4 + 4], 16).ok())
        .collect::<Vec<_>>();
    let mut units = Vec::new();
    for cid in cids {
        let mapped = map
            .iter()
            .find(|(known, _)| *known == cid)
            .unwrap_or_else(|| panic!("CID {cid:04X} is not present in the /ToUnicode CMap"))
            .1
            .clone();
        units.extend(mapped);
    }
    String::from_utf16(&units).expect("CMap destination is valid UTF-16")
}

fn ocr_blocks(base: &[u8], result: &[u8]) -> Vec<String> {
    let text = revision(base, result);
    text.split("EMC")
        .filter(|block| block.contains("Tj") && block.contains("/OxidizeOCR"))
        .map(str::to_string)
        .collect()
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

/// The layer is a connector surface: it must not depend on a code page. A base-14
/// WinAnsi font cannot represent CJK or emoji at all, which is what forced the old `?`.
#[test]
fn the_layer_font_is_identity_h_with_a_to_unicode_cmap() {
    let (base, result) = apply(&NON_ASCII);
    let text = revision(&base, &result);
    assert!(text.contains("/Type0"), "no Type0 font in {text}");
    assert!(
        text.contains("/Identity-H"),
        "no Identity-H encoding in {text}"
    );
    assert!(
        text.contains("/CIDFontType2"),
        "no CID descendant in {text}"
    );
    assert!(
        text.contains("/ToUnicode"),
        "no /ToUnicode reference in {text}"
    );
    assert!(
        text.contains("beginbfchar"),
        "no /ToUnicode CMap body in {text}"
    );
    // The page's own base-14 fonts are copied into the merged /Resources by the editor,
    // so the code-page check applies to the layer's font object, not to the revision.
    let layer_font = text
        .split("endobj")
        .find(|object| object.contains("/Subtype /Type0"))
        .expect("the revision declares a Type0 font for the layer");
    assert!(
        !layer_font.contains("WinAnsiEncoding"),
        "the layer font still declares a code page: {layer_font}"
    );
    assert!(
        !layer_font.contains("/Helvetica"),
        "the layer font is based on a standard-14 face: {layer_font}"
    );
}

/// This is the #902 acceptance condition: reconstructing the text from the glyph string
/// and the embedded CMap yields what the caller supplied.
#[test]
fn every_fragment_is_readable_from_the_glyph_string_alone() {
    let cases = CASES
        .iter()
        .chain(std::iter::once(&NON_ASCII))
        .collect::<Vec<_>>();
    for case in cases {
        let (base, result) = apply(case);
        let map = to_unicode_map(&revision(&base, &result));
        let blocks = ocr_blocks(&base, &result);
        assert_eq!(blocks.len(), 1, "{}: expected one layer block", case.label);
        let decoded = decoded_glyph_string(&blocks[0], &map);
        assert!(!decoded.contains('?'), "{:?} contains ?", decoded);
        assert_eq!(decoded, case.text, "{}: glyph string mismatch", case.label);
    }
}

/// An astral character needs a surrogate pair in the CMap destination, and more than
/// 100 distinct characters must split into several `bfchar` blocks (Appendix C.12).
#[test]
fn wide_astral_and_multi_block_cmaps_round_trip() {
    let base = base_pdf(0);
    let many: String = (0x20u32..0x200)
        .filter_map(char::from_u32)
        .chain((0x4E00u32..0x4F00).filter_map(char::from_u32))
        .filter(|character| !character.is_whitespace())
        .collect();
    assert!(
        many.chars().collect::<Vec<_>>().windows(2).len() > 100,
        "fixture must exceed the 100-entry bfchar limit"
    );
    let astral = "😀🙁🚀";
    let long: String = many.chars().take(140).collect();

    let (base_copy, result) =
        apply_fragments(&base, "en-US", [30., 80., 400., 12.], &[&long, astral]);
    let map = to_unicode_map(&revision(&base_copy, &result));
    assert!(
        map.len() > 100,
        "expected more than 100 mapped CIDs, got {}",
        map.len()
    );
    let blocks = ocr_blocks(&base_copy, &result);
    assert_eq!(blocks.len(), 2);
    assert_eq!(decoded_glyph_string(&blocks[0], &map), long);
    assert_eq!(decoded_glyph_string(&blocks[1], &map), astral);
}

/// Locks the behavior `847ca761` (#708, v5.5.3) introduced: `/ActualText` carries UTF-16.
#[test]
fn unicode_is_recorded_in_actual_text() {
    let (base, result) = apply(&NON_ASCII);
    let block = ocr_blocks(&base, &result).remove(0);
    let hex = block
        .split("/ActualText <")
        .nth(1)
        .expect("ActualText present")
        .split('>')
        .next()
        .unwrap();
    let units = hex
        .as_bytes()
        .chunks(4)
        .filter_map(|chunk| std::str::from_utf8(chunk).ok())
        .skip(1) // the leading FEFF byte-order mark
        .filter_map(|group| u16::from_str_radix(group, 16).ok())
        .collect::<Vec<_>>();
    assert_eq!(
        String::from_utf16(&units).unwrap(),
        NON_ASCII.text,
        "ActualText does not carry the requested text in {block}"
    );
}

#[test]
#[ignore = "requires Poppler; run explicitly in interoperability CI"]
fn poppler_selects_the_layer_text_at_every_reported_region() {
    for case in CASES.iter().chain(std::iter::once(&NON_ASCII)) {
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

/// Criterion 2 of #902: a fragment whose target width cannot be honored fails
/// explicitly instead of being silently clipped. Under the Identity-H + `Tz`
/// design any finite positive extent is honored exactly by scaling (the
/// `phrase-narrow` matrix case shows a very tight width still round-trips);
/// the genuinely unhonorable geometries — zero, negative or non-finite
/// extents — must surface as errors.
#[test]
fn unhonorable_region_geometry_fails_rather_than_clipping() {
    let base = base_pdf(0);
    for region in [
        [30., 80., 0., 12.],
        [30., 80., -5., 12.],
        [30., 80., f64::NAN, 12.],
        [30., 80., f64::INFINITY, 12.],
        [30., 80., 100., 0.],
    ] {
        let layer = OcrLayerPage {
            page_index: 0,
            language: "en-US".to_string(),
            fragments: vec![OcrLayerFragment {
                text: "unhonorable geometry probe".to_string(),
                region,
                confidence: 0.9,
                reading_order: 1,
            }],
        };
        let result = IncrementalOcrLayerEditor::new(&base).apply(&[layer]);
        assert!(
            result.is_err(),
            "region {region:?} must fail explicitly, not clip"
        );
    }
}
