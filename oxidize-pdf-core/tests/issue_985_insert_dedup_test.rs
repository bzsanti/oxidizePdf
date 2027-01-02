//! Regression coverage for issue #985: repeated page imports must not
//! duplicate identical embedded resource streams inside one incremental
//! revision, while preserving the exact byte prefix and lossless content.

mod common;

use common::pdf_assembler::{assemble_pdf, stream_obj};
use oxidize_pdf::operations::{mutate_pdf_pages_lossless, PageMutation, PageMutationBatch};
use oxidize_pdf::parser::{PdfObject, PdfReader};
use std::fs;
use std::io::{Cursor, Write};
use std::path::Path;
use tempfile::TempDir;

fn flate_payload(seed: u8, len: usize) -> Vec<u8> {
    let mut raw = Vec::with_capacity(len);
    for i in 0..len {
        raw.push((i as u8).wrapping_mul(31).wrapping_add(seed));
    }
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder
        .write_all(&raw)
        .expect("flate encoder must accept raw bytes");
    encoder.finish().expect("flate encoder must finish")
}

fn pdf_with_forms(shared: &[u8], distinct: &[u8]) -> Vec<u8> {
    assemble_pdf(&[
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] /Resources 4 0 R >>"
            .to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R >>".to_vec(),
        b"<< /XObject << /Fm1 6 0 R /Fm2 7 0 R >> >>".to_vec(),
        stream_obj("", b"q /Fm1 Do /Fm2 Do Q"),
        stream_obj(
            "/Type /XObject /Subtype /Form /BBox [0 0 10 10] /Filter /FlateDecode",
            shared,
        ),
        stream_obj(
            "/Type /XObject /Subtype /Form /BBox [0 0 10 10] /Filter /FlateDecode",
            distinct,
        ),
    ])
}

fn count_occurrences(haystack: &[u8], needle: &[u8]) -> usize {
    assert!(!needle.is_empty(), "needle must not be empty");
    haystack
        .windows(needle.len())
        .filter(|window| *window == needle)
        .count()
}

fn insert_ops(source: &Path, count: usize) -> Vec<PageMutation> {
    (0..count)
        .map(|at| PageMutation::Insert {
            source: source.to_path_buf(),
            page: 0,
            at,
        })
        .collect()
}

fn write_pdf(path: &Path, bytes: impl AsRef<[u8]>) {
    fs::write(path, bytes).expect("fixture PDF must be writable");
}

fn read_pdf(path: &Path) -> Vec<u8> {
    fs::read(path).expect("output PDF must be readable")
}

fn run_mutation(input: &Path, output: &Path, operations: Vec<PageMutation>) -> Vec<u8> {
    mutate_pdf_pages_lossless(input, output, &PageMutationBatch { operations })
        .expect("lossless page mutation must succeed");
    read_pdf(output)
}

fn invalid_insert_batch(source: &Path) -> PageMutationBatch {
    PageMutationBatch {
        operations: vec![PageMutation::Insert {
            source: source.to_path_buf(),
            page: 99,
            at: 0,
        }],
    }
}

fn form_refs(bytes: &[u8], page: (u32, u16), form: &str, alt: &str) -> ((u32, u16), (u32, u16)) {
    let mut reader = PdfReader::new(Cursor::new(bytes)).expect("output must parse");
    let page_dict = reader
        .get_object(page.0, page.1)
        .expect("page object must resolve")
        .as_dict()
        .expect("page object must be a dictionary")
        .clone();
    let resources = page_dict
        .get("Resources")
        .and_then(PdfObject::as_reference)
        .expect("page must reference /Resources");
    let resources = reader
        .get_object(resources.0, resources.1)
        .expect("resources must resolve")
        .as_dict()
        .expect("resources must be a dictionary")
        .clone();
    let xobjects = resources
        .get("XObject")
        .and_then(PdfObject::as_dict)
        .expect("/XObject must be a dictionary");
    let first = xobjects
        .get(form)
        .and_then(PdfObject::as_reference)
        .expect("first form must be a reference");
    let second = xobjects
        .get(alt)
        .and_then(PdfObject::as_reference)
        .expect("second form must be a reference");
    (first, second)
}

fn form_ref(bytes: &[u8], page: (u32, u16), form: &str) -> (u32, u16) {
    let mut reader = PdfReader::new(Cursor::new(bytes)).expect("output must parse");
    let page_dict = reader
        .get_object(page.0, page.1)
        .expect("page object must resolve")
        .as_dict()
        .expect("page object must be a dictionary")
        .clone();
    let resources = page_dict
        .get("Resources")
        .and_then(PdfObject::as_reference)
        .expect("page must reference /Resources");
    let resources = reader
        .get_object(resources.0, resources.1)
        .expect("resources must resolve")
        .as_dict()
        .expect("resources must be a dictionary")
        .clone();
    resources
        .get("XObject")
        .and_then(PdfObject::as_dict)
        .expect("/XObject must be a dictionary")
        .get(form)
        .and_then(PdfObject::as_reference)
        .unwrap_or_else(|| panic!("form {form} must be a reference"))
}

fn page_refs(bytes: &[u8]) -> Vec<(u32, u16)> {
    let document = PdfReader::new(Cursor::new(bytes))
        .expect("output must parse")
        .into_document();
    (0..document.page_count().expect("page count must be available"))
        .map(|index| document.get_page(index).expect("page must resolve").obj_ref)
        .collect()
}

#[test]
fn repeated_inserts_share_one_copy_of_identical_form_stream() {
    let directory = TempDir::new().expect("temp dir must be created");
    let input = directory.path().join("base.pdf");
    let source = directory.path().join("source.pdf");
    let output = directory.path().join("output.pdf");
    let shared = flate_payload(7, 32 * 1024);
    let distinct = flate_payload(99, 16 * 1024);
    let base = pdf_with_forms(&shared, &distinct);
    write_pdf(&input, &base);
    write_pdf(&source, &base);

    let inserted = 4;
    let bytes = run_mutation(&input, &output, insert_ops(&source, inserted));
    assert!(bytes.starts_with(&base), "incremental prefix must be exact");
    let appended = &bytes[base.len()..];
    let refs = page_refs(&bytes);
    let expected_pages = 1 + inserted;
    assert_eq!(refs.len(), expected_pages, "all pages must be preserved");

    let inserted_refs = &refs[0..inserted];
    let shared_refs: Vec<_> = inserted_refs
        .iter()
        .map(|page| form_ref(&bytes, *page, "Fm1"))
        .collect();
    assert!(
        shared_refs.iter().all(|r| *r == shared_refs[0]),
        "four identical imported form streams must share one object ID: {shared_refs:?}"
    );
    let expected_copies = 1;
    assert_eq!(
        count_occurrences(appended, &shared),
        expected_copies,
        "appended revision must contain exactly one copy of the shared encoded form"
    );
    assert_eq!(
        count_occurrences(appended, &distinct),
        expected_copies,
        "distinct form stream must also be copied once"
    );
    let unique_stream_bytes = shared.len() + distinct.len();
    assert!(
        appended.len() < unique_stream_bytes + 16 * 1024,
        "appended revision {} must stay near the {} unique stream bytes",
        appended.len(),
        unique_stream_bytes
    );
    let (fm1, fm2) = form_refs(&bytes, inserted_refs[0], "Fm1", "Fm2");
    assert_ne!(fm1, fm2, "distinct streams must not be aliased");
    let mut reader = PdfReader::new(Cursor::new(&bytes)).expect("output must parse");
    let shared_stream = reader
        .get_object(fm1.0, fm1.1)
        .expect("shared form must resolve")
        .as_stream()
        .expect("shared form must be a stream");
    assert_eq!(
        shared_stream.data, shared,
        "encoded stream must be copied verbatim"
    );
    assert_eq!(
        shared_stream
            .dict
            .get("Filter")
            .and_then(PdfObject::as_name)
            .map(|name| name.0.as_str()),
        Some("FlateDecode"),
        "filter must be preserved"
    );
    let rejected = directory.path().join("rejected.pdf");
    let error = mutate_pdf_pages_lossless(&input, &rejected, &invalid_insert_batch(&source))
        .expect_err("out-of-bounds insert must be rejected strictly");
    assert!(
        !error.to_string().is_empty(),
        "strict error must carry a diagnostic message"
    );
    let mut reader = PdfReader::new(Cursor::new(&bytes)).expect("output must parse");
    let expected_dangling: Option<&PdfObject> = None;
    let dangling = reader.get_object(9999, 0).ok();
    assert_eq!(
        dangling, expected_dangling,
        "dangling object numbers must not resolve"
    );
    assert!(
        !rejected.exists(),
        "rejected mutation must not publish output"
    );
}

#[test]
fn identical_bytes_with_different_dictionaries_are_not_aliased() {
    let directory = TempDir::new().expect("temp dir must be created");
    let input = directory.path().join("base.pdf");
    let source = directory.path().join("source.pdf");
    let output = directory.path().join("output.pdf");
    let shared = flate_payload(7, 16 * 1024);
    let base = assemble_pdf(&[
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] /Resources 4 0 R >>"
            .to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R >>".to_vec(),
        b"<< /XObject << /Fm1 6 0 R /Fm2 7 0 R >> >>".to_vec(),
        stream_obj("", b"q /Fm1 Do /Fm2 Do Q"),
        stream_obj(
            "/Type /XObject /Subtype /Form /BBox [0 0 10 10] /Filter /FlateDecode",
            &shared,
        ),
        stream_obj(
            "/Type /XObject /Subtype /Form /BBox [0 0 20 20] /Filter /FlateDecode",
            &shared,
        ),
    ]);
    write_pdf(&input, &base);
    write_pdf(&source, &base);

    let bytes = run_mutation(&input, &output, insert_ops(&source, 1));
    assert!(bytes.starts_with(&base), "incremental prefix must be exact");
    let (fm1, fm2) = form_refs(&bytes, page_refs(&bytes)[0], "Fm1", "Fm2");
    assert_ne!(
        fm1, fm2,
        "dictionary differences forbid aliasing identical bytes"
    );
    let distinct_dict_copies = 2;
    assert_eq!(
        count_occurrences(&bytes[base.len()..], &shared),
        distinct_dict_copies,
        "each distinct dictionary must keep its own payload"
    );
    let rejected = directory.path().join("rejected.pdf");
    let error = mutate_pdf_pages_lossless(&input, &rejected, &invalid_insert_batch(&source))
        .expect_err("out-of-bounds insert must be rejected strictly");
    assert!(
        !error.to_string().is_empty(),
        "strict error must be descriptive"
    );
    assert!(
        !rejected.exists(),
        "rejected mutation must not publish output"
    );
    let mut reader = PdfReader::new(Cursor::new(&bytes)).expect("output must parse");
    let expected_dangling: Option<&PdfObject> = None;
    let dangling = reader.get_object(9999, 0).ok();
    assert_eq!(
        dangling, expected_dangling,
        "dangling object numbers must not resolve"
    );
}

#[test]
fn duplicate_and_insert_share_identical_form_stream() {
    let directory = TempDir::new().expect("temp dir must be created");
    let input = directory.path().join("base.pdf");
    let source = directory.path().join("source.pdf");
    let output = directory.path().join("output.pdf");
    let shared = flate_payload(7, 16 * 1024);
    let distinct = flate_payload(99, 8 * 1024);
    let base = pdf_with_forms(&shared, &distinct);
    write_pdf(&input, &base);
    write_pdf(&source, &base);

    let bytes = run_mutation(
        &input,
        &output,
        vec![
            PageMutation::Insert {
                source: source.clone(),
                page: 0,
                at: 0,
            },
            PageMutation::Duplicate { page: 0, at: 1 },
            PageMutation::Insert {
                source: source.clone(),
                page: 0,
                at: 2,
            },
        ],
    );
    assert!(bytes.starts_with(&base), "incremental prefix must be exact");
    let refs = page_refs(&bytes);
    let added = 3;
    assert_eq!(refs.len(), 1 + added, "three added pages must be present");
    let shared_refs: Vec<_> = refs[0..added]
        .iter()
        .map(|page| form_ref(&bytes, *page, "Fm1"))
        .collect();
    assert!(
        shared_refs.iter().all(|r| *r == shared_refs[0]),
        "Duplicate and Insert must share the cached stream: {shared_refs:?}"
    );
    let expected_copies = 1;
    assert_eq!(
        count_occurrences(&bytes[base.len()..], &shared),
        expected_copies,
        "shared form payload must be appended once"
    );
    let rejected = directory.path().join("rejected.pdf");
    let error = mutate_pdf_pages_lossless(&input, &rejected, &invalid_insert_batch(&source))
        .expect_err("out-of-bounds insert must be rejected strictly");
    assert!(
        !error.to_string().is_empty(),
        "strict error must be descriptive"
    );
    assert!(
        !rejected.exists(),
        "rejected mutation must not publish output"
    );
    let mut reader = PdfReader::new(Cursor::new(&bytes)).expect("output must parse");
    let expected_dangling: Option<&PdfObject> = None;
    let dangling = reader.get_object(9999, 0).ok();
    assert_eq!(
        dangling, expected_dangling,
        "dangling object numbers must not resolve"
    );
}

#[test]
fn nested_direct_decode_parms_deduplicate_across_source_documents() {
    let directory = TempDir::new().expect("temp dir must be created");
    let input = directory.path().join("base.pdf");
    let source_a = directory.path().join("source_a.pdf");
    let source_b = directory.path().join("source_b.pdf");
    let output = directory.path().join("output.pdf");
    let shared = flate_payload(11, 16 * 1024);

    let make_pdf = |marker: &str, columns: i64| {
        assemble_pdf(&[
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] /Resources 4 0 R >>"
                .to_vec(),
            format!(
                "<< /Type /Page /Parent 2 0 R /Contents 5 0 R /PieceInfo << /Tag ({marker}) >> >>"
            )
            .into_bytes(),
            b"<< /XObject << /Fm1 6 0 R >> >>".to_vec(),
            stream_obj("", b"q /Fm1 Do Q"),
            stream_obj(
                &format!(
                    "/Type /XObject /Subtype /Form /BBox [0 0 10 10] /Filter /FlateDecode \
                     /DecodeParms << /Predictor 12 /Colors 1 /Columns {columns} >>"
                ),
                &shared,
            ),
        ])
    };
    let base = make_pdf("base", 4);
    write_pdf(&input, &base);
    write_pdf(&source_a, make_pdf("A", 4));
    write_pdf(&source_b, make_pdf("B", 4));

    let bytes = run_mutation(
        &input,
        &output,
        vec![
            PageMutation::Insert {
                source: source_a.clone(),
                page: 0,
                at: 0,
            },
            PageMutation::Insert {
                source: source_b.clone(),
                page: 0,
                at: 1,
            },
        ],
    );
    assert!(bytes.starts_with(&base), "incremental prefix must be exact");
    let refs = page_refs(&bytes);
    let expected_pages = 3;
    assert_eq!(refs.len(), expected_pages, "two inserts must be present");
    let fm1_a = form_ref(&bytes, refs[0], "Fm1");
    let fm1_b = form_ref(&bytes, refs[1], "Fm1");
    assert_eq!(
        fm1_a, fm1_b,
        "identical nested direct dictionaries across documents must deduplicate"
    );
    let expected_copies = 1;
    assert_eq!(
        count_occurrences(&bytes[base.len()..], &shared),
        expected_copies,
        "deduplicated nested-dictionary form must be appended once"
    );

    let mismatch_output = directory.path().join("mismatch.pdf");
    write_pdf(&source_b, make_pdf("B", 8));
    let mismatch_bytes = run_mutation(
        &input,
        &mismatch_output,
        vec![
            PageMutation::Insert {
                source: source_a,
                page: 0,
                at: 0,
            },
            PageMutation::Insert {
                source: source_b.clone(),
                page: 0,
                at: 1,
            },
        ],
    );
    let mismatch_refs = page_refs(&mismatch_bytes);
    assert_ne!(
        form_ref(&mismatch_bytes, mismatch_refs[0], "Fm1"),
        form_ref(&mismatch_bytes, mismatch_refs[1], "Fm1"),
        "different nested dictionaries must not be aliased"
    );
    let rejected = directory.path().join("rejected.pdf");
    let error = mutate_pdf_pages_lossless(&input, &rejected, &invalid_insert_batch(&source_b))
        .expect_err("out-of-bounds insert must be rejected strictly");
    assert!(
        !error.to_string().is_empty(),
        "strict error must be descriptive"
    );
    assert!(
        !rejected.exists(),
        "rejected mutation must not publish output"
    );
    let mut reader = PdfReader::new(Cursor::new(&bytes)).expect("output must parse");
    let expected_dangling: Option<&PdfObject> = None;
    let dangling = reader.get_object(9999, 0).ok();
    assert_eq!(
        dangling, expected_dangling,
        "dangling object numbers must not resolve"
    );
}

fn pdf_with_indirect_form_resources(shared: &[u8], resources: &str) -> Vec<u8> {
    assemble_pdf(&[
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] /Resources 4 0 R >>"
            .to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 5 0 R >>".to_vec(),
        b"<< /XObject << /Fm1 6 0 R >> >>".to_vec(),
        stream_obj("", b"q /Fm1 Do Q"),
        stream_obj(
            "/Type /XObject /Subtype /Form /BBox [0 0 10 10] /Resources 7 0 R \
             /Filter /FlateDecode",
            shared,
        ),
        resources.as_bytes().to_vec(),
    ])
}

#[test]
fn form_with_indirect_resources_deduplicates_identical_subgraphs() {
    let directory = TempDir::new().expect("temp dir must be created");
    let input = directory.path().join("base.pdf");
    let source = directory.path().join("source.pdf");
    let output = directory.path().join("output.pdf");
    let shared = flate_payload(13, 16 * 1024);
    let base = pdf_with_indirect_form_resources(&shared, "<< /ProcSet [/PDF] >>");
    write_pdf(&input, &base);
    write_pdf(&source, &base);

    let inserted = 2;
    let expected_pages = 1 + inserted;
    let bytes = run_mutation(&input, &output, insert_ops(&source, inserted));
    assert!(bytes.starts_with(&base), "incremental prefix must be exact");
    let refs = page_refs(&bytes);
    assert_eq!(
        refs.len(),
        expected_pages,
        "two inserts must preserve one base page"
    );
    let fm1_a = form_ref(&bytes, refs[0], "Fm1");
    let fm1_b = form_ref(&bytes, refs[1], "Fm1");
    assert_eq!(
        fm1_a, fm1_b,
        "identical resolved indirect resources must deduplicate"
    );
    let expected_copies = 1;
    assert_eq!(
        count_occurrences(&bytes[base.len()..], &shared),
        expected_copies,
        "shared form payload must be appended once"
    );
    let rejected = directory.path().join("rejected.pdf");
    let error = mutate_pdf_pages_lossless(&input, &rejected, &invalid_insert_batch(&source))
        .expect_err("out-of-bounds insert must be rejected strictly");
    assert!(
        !error.to_string().is_empty(),
        "strict error must be descriptive"
    );
    assert!(
        !rejected.exists(),
        "rejected mutation must not publish output"
    );
    let mut reader = PdfReader::new(Cursor::new(&bytes)).expect("output must parse");
    let expected_dangling: Option<&PdfObject> = None;
    let dangling = reader.get_object(9999, 0).ok();
    assert_eq!(
        dangling, expected_dangling,
        "dangling object numbers must not resolve"
    );
}

#[test]
fn form_with_distinct_indirect_resources_is_not_aliased() {
    let directory = TempDir::new().expect("temp dir must be created");
    let input = directory.path().join("base.pdf");
    let source_a = directory.path().join("source_a.pdf");
    let source_b = directory.path().join("source_b.pdf");
    let output = directory.path().join("output.pdf");
    let shared = flate_payload(13, 16 * 1024);
    let base = pdf_with_indirect_form_resources(&shared, "<< /ProcSet [/PDF] >>");
    write_pdf(&input, &base);
    write_pdf(
        &source_a,
        pdf_with_indirect_form_resources(&shared, "<< /ProcSet [/PDF] >>"),
    );
    write_pdf(
        &source_b,
        pdf_with_indirect_form_resources(&shared, "<< /ProcSet [/PDF /Text] >>"),
    );

    let bytes = run_mutation(
        &input,
        &output,
        vec![
            PageMutation::Insert {
                source: source_a,
                page: 0,
                at: 0,
            },
            PageMutation::Insert {
                source: source_b.clone(),
                page: 0,
                at: 1,
            },
        ],
    );
    assert!(bytes.starts_with(&base), "incremental prefix must be exact");
    let refs = page_refs(&bytes);
    let inserted = 2;
    assert_eq!(
        refs.len(),
        1 + inserted,
        "two inserts must preserve one base page"
    );
    assert_ne!(
        form_ref(&bytes, refs[0], "Fm1"),
        form_ref(&bytes, refs[1], "Fm1"),
        "different resolved indirect resources forbid aliasing"
    );
    let expected_copies = inserted;
    assert_eq!(
        count_occurrences(&bytes[base.len()..], &shared),
        expected_copies,
        "distinct subgraphs must each keep their own payload"
    );
    let rejected = directory.path().join("rejected.pdf");
    let error = mutate_pdf_pages_lossless(&input, &rejected, &invalid_insert_batch(&source_b))
        .expect_err("out-of-bounds insert must be rejected strictly");
    assert!(
        !error.to_string().is_empty(),
        "strict error must be descriptive"
    );
    assert!(
        !rejected.exists(),
        "rejected mutation must not publish output"
    );
    let mut reader = PdfReader::new(Cursor::new(&bytes)).expect("output must parse");
    let expected_dangling: Option<&PdfObject> = None;
    let dangling = reader.get_object(9999, 0).ok();
    assert_eq!(
        dangling, expected_dangling,
        "dangling object numbers must not resolve"
    );
}
