//! A retained document must support bounded reads after idle time.
use oxidize_pdf::parser::{ParseError, PdfObject, PdfReader};
use std::cell::Cell;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::rc::Rc;
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

#[path = "common/pdf_assembler.rs"]
mod pdf_assembler;

fn document_bytes() -> Vec<u8> {
    pdf_assembler::assemble_pdf(&[
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Count 0 /Kids [] >>".to_vec(),
        b"42".to_vec(),
    ])
}

struct CountedCursor {
    inner: Cursor<Vec<u8>>,
    seeks: Rc<Cell<usize>>,
}

impl Read for CountedCursor {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.inner.read(buf)
    }
}

impl Seek for CountedCursor {
    fn seek(&mut self, position: SeekFrom) -> std::io::Result<u64> {
        self.seeks.set(self.seeks.get() + 1);
        self.inner.seek(position)
    }
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn retained_document_can_read_uncached_object_after_idle() {
    let mut reader = PdfReader::new(Cursor::new(document_bytes())).unwrap();
    assert!(matches!(
        reader.get_object(1, 0),
        Ok(PdfObject::Dictionary(_))
    ));
    reader.parse_context_mut().start_time = Instant::now() - Duration::from_secs(121);
    let document = reader.into_document();

    assert!(matches!(
        document.get_object(1, 0),
        Ok(PdfObject::Dictionary(_))
    ));
    assert!(matches!(
        document.get_object(3, 0),
        Err(ParseError::SyntaxError { message, .. }) if message == "Parsing timeout exceeded: 120s"
    ));
    let (cached, uncached) = document
        .with_parse_scope(|document| Ok((document.get_object(1, 0)?, document.get_object(3, 0)?)))
        .unwrap();
    assert!(matches!(cached, PdfObject::Dictionary(_)));
    assert!(matches!(uncached, PdfObject::Integer(42)));
    assert!(matches!(
        document.get_object(3, 0),
        Ok(PdfObject::Integer(42))
    ));
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_new_scope_keeps_object_cache_and_cross_reference_index() {
    let seeks = Rc::new(Cell::new(0));
    let mut reader = PdfReader::new(CountedCursor {
        inner: Cursor::new(document_bytes()),
        seeks: Rc::clone(&seeks),
    })
    .unwrap();
    reader.get_object(1, 0).unwrap();
    reader.parse_context_mut().start_time = Instant::now() - Duration::from_secs(121);
    let document = reader.into_document();

    let before_cached = seeks.get();
    document
        .with_parse_scope(|document| document.get_object(1, 0))
        .unwrap();
    assert_eq!(seeks.get(), before_cached, "a cache hit must not seek");

    assert_eq!(
        document
            .with_parse_scope(|document| document.get_object(3, 0))
            .unwrap(),
        PdfObject::Integer(42)
    );
    let after_uncached = seeks.get();
    document
        .with_parse_scope(|document| document.get_object(3, 0))
        .unwrap();
    assert_eq!(seeks.get(), after_uncached, "the object stays cached");
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn a_new_scope_keeps_the_configured_timeout() {
    let mut reader = PdfReader::new(Cursor::new(document_bytes())).unwrap();
    reader.parse_context_mut().timeout = Duration::ZERO;
    let document = reader.into_document();

    let result = document.with_parse_scope(|document| document.get_object(3, 0));
    assert!(
        matches!(result, Err(ParseError::SyntaxError { message, .. }) if message == "Parsing timeout exceeded: 0s"),
        "an uncached read must retain the configured limit"
    );
}

#[test]
fn a_new_scope_keeps_the_configured_recursion_limit() {
    let mut reader = PdfReader::new(Cursor::new(document_bytes())).unwrap();
    reader.parse_context_mut().max_depth = 0;
    let document = reader.into_document();

    let result = document.with_parse_scope(|document| document.get_object(3, 0));
    assert!(
        matches!(result, Err(ParseError::SyntaxError { message, .. }) if message.contains("Maximum recursion depth exceeded")),
        "a new scope must keep the configured depth limit"
    );
}

#[test]
fn a_new_scope_rejects_active_recursion_state() {
    let mut reader = PdfReader::new(Cursor::new(document_bytes())).unwrap();
    reader.parse_context_mut().depth = 1;
    let document = reader.into_document();

    let result = document.with_parse_scope(|document| document.get_object(3, 0));
    assert!(
        matches!(result, Err(ParseError::SyntaxError { message, .. }) if message.contains("active recursion")),
        "an invalid context must not be reset"
    );
}

#[test]
fn a_new_scope_rejects_active_reference_state() {
    let mut reader = PdfReader::new(Cursor::new(document_bytes())).unwrap();
    reader.parse_context_mut().active_stack.push((3, 0));
    let document = reader.into_document();

    let result = document.with_parse_scope(|document| document.get_object(3, 0));
    assert!(
        matches!(result, Err(ParseError::SyntaxError { message, .. }) if message.contains("active recursion or references")),
        "an invalid context must not be reset"
    );
}
