//! Blank page content contracts through both public parser entry points.
use oxidize_pdf::parser::{ParseError, PdfReader};
use std::io::Cursor;

#[path = "common/pdf_assembler.rs"]
mod pdf_assembler;

type ContentResult = Result<Vec<Vec<u8>>, ParseError>;

fn page_pdf(contents: Option<&str>, extra_objects: &[Vec<u8>]) -> Vec<u8> {
    let contents = contents.map_or(String::new(), |value| format!(" /Contents {value}"));
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Resources << >>{contents} >>"
        )
        .into_bytes(),
    ];
    objects.extend_from_slice(extra_objects);
    pdf_assembler::assemble_pdf(&objects)
}

fn read_both(pdf: &[u8]) -> (ContentResult, ContentResult) {
    let document = PdfReader::new(Cursor::new(pdf)).unwrap().into_document();
    let page = document.get_page(0).unwrap();
    let through_document = page.content_streams_with_document(&document);
    let mut reader = PdfReader::new(Cursor::new(pdf)).unwrap();
    let through_reader = page.content_streams(&mut reader);
    (through_document, through_reader)
}

#[test]
fn absent_contents_has_no_streams() {
    let (document, reader) = read_both(&page_pdf(None, &[]));
    assert!(document.unwrap().is_empty());
    assert!(reader.unwrap().is_empty());
}

#[test]
fn direct_null_has_no_streams() {
    let (document, reader) = read_both(&page_pdf(Some("null"), &[]));
    assert!(document.unwrap().is_empty());
    assert!(reader.unwrap().is_empty());
}

#[test]
fn indirect_null_has_no_streams() {
    let (document, reader) = read_both(&page_pdf(Some("4 0 R"), &[b"null".to_vec()]));
    assert!(document.unwrap().is_empty());
    assert!(reader.unwrap().is_empty());
}

#[test]
fn blank_page_consumers_receive_empty_content() {
    for (contents, extra_objects) in [
        (None, vec![]),
        (Some("null"), vec![]),
        (Some("4 0 R"), vec![b"null".to_vec()]),
    ] {
        let pdf = page_pdf(contents, &extra_objects);
        let document = PdfReader::new(Cursor::new(&pdf)).unwrap().into_document();
        let page = document.get_page(0).unwrap();
        assert_eq!(
            document.get_combined_page_content_stream(&page).unwrap(),
            b""
        );
        assert_eq!(
            page.combined_content_stream_with_document(&document)
                .unwrap(),
            b""
        );
        assert!(document.extract_text_from_page(0).unwrap().text.is_empty());

        let mut reader = PdfReader::new(Cursor::new(&pdf)).unwrap();
        assert_eq!(page.combined_content_stream(&mut reader).unwrap(), b"");
    }
}

#[test]
fn streams_and_arrays_keep_their_bytes() {
    let first = pdf_assembler::stream_obj("", b"q Q");
    let second = pdf_assembler::stream_obj("", b"BT ET");
    for (contents, expected) in [
        ("4 0 R", vec![b"q Q".to_vec()]),
        ("[4 0 R 5 0 R]", vec![b"q Q".to_vec(), b"BT ET".to_vec()]),
    ] {
        let pdf = page_pdf(Some(contents), &[first.clone(), second.clone()]);
        let (document, reader) = read_both(&pdf);
        assert_eq!(document.unwrap(), expected, "document: {contents}");
        assert_eq!(reader.unwrap(), expected, "reader: {contents}");
    }
}

#[test]
fn non_null_invalid_content_and_missing_references_still_error() {
    for contents in ["42", "(text)"] {
        let pdf = page_pdf(Some(contents), &[]);
        let (document, reader) = read_both(&pdf);
        assert!(
            matches!(document, Err(ParseError::SyntaxError { .. })),
            "document: {contents}"
        );
        assert!(
            matches!(reader, Err(ParseError::SyntaxError { .. })),
            "reader: {contents}"
        );
    }
    let pdf = page_pdf(Some("99 0 R"), &[]);
    let (document, reader) = read_both(&pdf);
    assert!(matches!(document, Err(ParseError::InvalidReference(99, 0))));
    assert!(matches!(reader, Err(ParseError::InvalidReference(99, 0))));
}
