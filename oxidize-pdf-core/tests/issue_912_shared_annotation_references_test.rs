//! Shared annotation references and incremental editing (#912).
//!
//! Reproduced 2026-12-15 against published `oxidize-pdf = "=5.7.0"`: all three shapes
//! fail, with the same messages the issue reports.
//!
//! ```text
//! shared-link:  notes=Err(annotation 5 0 is referenced from multiple pages)
//! shared-note:  notes=Err(annotation 5 0 is referenced from multiple pages)
//! shared-array: notes=Err(page /Annots array 7 0 is shared by multiple pages (0 and 1))
//! ```
//!
//! Two independent problems are recorded here, because the issue's acceptance covers both:
//!
//! 1. **Reading.** The snapshot rejects a repeated reference before filtering by subtype, so
//!    one shared `/Link` makes notes, highlights and the other annotation APIs unusable on an
//!    otherwise unrelated document.
//! 2. **Editing.** `TextNote.id` is documented as "Stable indirect-object identity"
//!    (`writer/incremental_text_notes.rs:37-40`), i.e. identity is the shared object, not the
//!    page occurrence. `Update`/`Remove` therefore cannot address one page without touching the
//!    other, which is what the issue asks to isolate by detaching the object or the `/Annots`
//!    array.
//!
//! The first test is green today and must change when the fix lands; the rest are the
//! acceptance conditions and stay ignored until then.

use oxidize_pdf::geometry::Point;
use oxidize_pdf::writer::{
    IncrementalHighlightEditor, IncrementalTextNoteEditor, TextNoteMutation,
};
use std::io::Write;

/// Two pages that share an annotation object, an /Annots array, or both.
fn fixture(subtype: &str, shared_array: bool, shared_annotation: bool) -> Vec<u8> {
    let first = if shared_array { "7 0 R" } else { "[5 0 R]" };
    let second = if shared_array {
        "7 0 R"
    } else if shared_annotation {
        "[5 0 R]"
    } else {
        "[6 0 R]"
    };
    let annotation = format!(
        "<< /Type /Annot /Subtype /{subtype} /Rect [20 30 80 50] /Contents (shared) /A << /S /URI /URI (https://example.com/) >> >>"
    );
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_string(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Annots {first} >>"),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Annots {second} >>"),
        annotation.clone(),
        annotation,
        "[5 0 R]".to_string(),
    ];
    let mut bytes = b"%PDF-1.7\n".to_vec();
    let mut offsets = vec![0];
    for (index, object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        writeln!(bytes, "{} 0 obj\n{object}\nendobj", index + 1).unwrap();
    }
    let xref = bytes.len();
    writeln!(bytes, "xref\n0 {}\n0000000000 65535 f ", offsets.len()).unwrap();
    for offset in &offsets[1..] {
        writeln!(bytes, "{offset:010} 00000 n ").unwrap();
    }
    write!(
        bytes,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        offsets.len()
    )
    .unwrap();
    bytes
}

const SHAPES: [(&str, &str, bool); 3] = [
    ("shared-link", "Link", false),
    ("shared-note", "Text", false),
    ("shared-array", "Link", true),
];

/// Green today: this is the blanket restriction #912 reports. Kept as an executable record
/// of the current rejection so the fix has to change an assertion, not a paragraph.
#[test]
fn shared_references_are_rejected_before_subtype_filtering() {
    for (name, subtype, shared_array) in SHAPES {
        // shared_annotation is true for every shape in the issue's reproduction.
        let bytes = fixture(subtype, shared_array, true);
        let notes = IncrementalTextNoteEditor::new(&bytes).notes();
        let highlights = IncrementalHighlightEditor::new(&bytes).highlights();
        let note_error = notes
            .err()
            .unwrap_or_else(|| panic!("{name}: notes unexpectedly readable, update this test"));
        let highlight_error = highlights.err().unwrap_or_else(|| {
            panic!("{name}: highlights unexpectedly readable, update this test")
        });
        for message in [note_error.to_string(), highlight_error.to_string()] {
            assert!(
                message.contains("multiple pages"),
                "{name}: unexpected rejection reason: {message}"
            );
        }
    }
}

/// #912 acceptance, part 1: reading enumerates each relevant page occurrence and unrelated
/// shared annotations do not disable the other APIs.
#[test]
#[ignore = "issue #912 open: the annotation snapshot rejects repeated references before subtype filtering"]
fn unrelated_shared_annotations_stay_readable() {
    for (name, subtype, shared_array) in SHAPES {
        let bytes = fixture(subtype, shared_array, true);
        let notes = IncrementalTextNoteEditor::new(&bytes)
            .notes()
            .unwrap_or_else(|error| panic!("{name}: notes unreadable: {error}"));
        let highlights = IncrementalHighlightEditor::new(&bytes)
            .highlights()
            .unwrap_or_else(|error| panic!("{name}: highlights unreadable: {error}"));
        if name == "shared-note" {
            assert!(
                notes
                    .iter()
                    .filter(|note| note.contents == "shared")
                    .count()
                    >= 2,
                "both page occurrences must be reported: {notes:?}"
            );
        } else {
            // The shared object is a /Link: nothing of these subtypes exists, but the read
            // itself must succeed instead of poisoning the whole snapshot.
            assert!(notes.is_empty(), "{name}: unexpected text notes {notes:?}");
        }
        assert!(
            highlights.is_empty(),
            "{name}: a Link/Text annotation is not a highlight: {highlights:?}"
        );
    }
}

/// #912 acceptance, part 2: an edit addressed to one page occurrence must not reach the
/// other page, and the original document must stay an exact prefix.
#[test]
#[ignore = "issue #912 open: TextNoteId identifies the shared object, so Update cannot address one page occurrence"]
fn editing_one_occurrence_preserves_the_other_page() {
    let bytes = fixture("Text", false, true);
    let before = IncrementalTextNoteEditor::new(&bytes)
        .notes()
        .expect("reading must succeed once #912 is fixed");
    let page_zero = before
        .iter()
        .find(|note| note.page_index == 0)
        .expect("page 0 occurrence");
    let page_one = before
        .iter()
        .find(|note| note.page_index == 1)
        .expect("page 1 occurrence");

    let update = IncrementalTextNoteEditor::new(&bytes)
        .apply(&[TextNoteMutation::Update {
            id: page_zero.id,
            position: Point::new(120.0, 140.0),
            contents: "edited on page zero".into(),
        }])
        .expect("update applied");
    assert!(
        update.pdf_bytes.starts_with(&bytes),
        "the incremental revision must keep the original prefix"
    );

    let after = IncrementalTextNoteEditor::new(&update.pdf_bytes)
        .notes()
        .expect("re-read after edit");
    let untouched = after
        .iter()
        .find(|note| note.page_index == 1)
        .expect("page 1 still reports an occurrence");
    assert_eq!(
        untouched.contents, "shared",
        "page 1 contents changed: {untouched:?}"
    );
    assert_eq!(
        untouched.position.x, page_one.position.x,
        "page 1 position changed: {untouched:?}"
    );
}
