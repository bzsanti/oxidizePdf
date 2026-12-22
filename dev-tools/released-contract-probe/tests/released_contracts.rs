//! External-consumer probe of the #794/#795 contracts against the RELEASED crate.
//!
//! Everything here compiles and runs against the published crates.io version
//! (pin and rationale in `Cargo.toml`), using only public imports. That is the
//! external-consumer aspect issue #795 asked for and the released-surface
//! aspect the .NET acceptance queue (oxidize-pdf-dotnet #92/#98) needs from
//! issue #794. The full in-repo policy matrix lives in
//! `oxidize-pdf-core/tests/issue_794_form_policy_test.rs` and
//! `issue_795_public_polygon_options_test.rs`; this probe deliberately keeps
//! only the acceptance claims of the two issues.
//!
//! #794 fixture provenance (from the issue, rephrased faithfully): these are
//! synthetic structural policy fixtures, not cryptographically valid
//! signatures. The claim under test is enforcement consistency of the
//! recognized DocMDP policy, not demonstrated cryptographic signature
//! forgery.

use oxidize_pdf::annotations::{
    BorderStyle, LineAnnotation, LineEndingStyle, PolygonAnnotation, PolygonBorderStyle,
    PolygonBorderStyleType, PolylineAnnotation, PolylineLineEndingStyle,
};
use oxidize_pdf::geometry::Point;
use oxidize_pdf::parser::objects::PdfDictionary;
use oxidize_pdf::parser::PdfReader;
use oxidize_pdf::writer::{IncrementalFormFiller, IncrementalObjectEditor};
use oxidize_pdf::{Document, Page, PdfError};
use std::io::Cursor;

// ---------------------------------------------------------------------------
// #794: DocMDP policy enforcement in IncrementalFormFiller
// ---------------------------------------------------------------------------

/// Object numbers: 1 Catalog, 2 Pages, 3 Page, 4 AcroForm, 5 Widget field,
/// 6 DocMDP reference signature (only when `permission` is given).
fn template(permission: Option<u8>, read_only: bool) -> Vec<u8> {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Annots [5 0 R] >>".to_string(),
        "<< /Fields [5 0 R] /DA (/Helv 12 Tf 0 g) >>".to_string(),
        format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /V (original) /Ff {} /Rect [10 10 200 40] /P 3 0 R >>",
            u8::from(read_only)
        ),
    ];
    if let Some(p) = permission {
        objects[0] =
            "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R /Perms << /DocMDP 6 0 R >> >>".into();
        objects.push(format!(
            "<< /Type /Sig /ByteRange [0 999999 1000001 1] /Contents <0000> /Reference [<< /TransformMethod /DocMDP /TransformParams << /P {p} /V /1.2 >> >>] >>"
        ));
    }
    let size = objects.len() + 1;
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = vec![0];
    for (i, object) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for offset in offsets.iter().skip(1) {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    pdf
}

fn field_value(pdf: &[u8], object: u32) -> Vec<u8> {
    let mut reader = PdfReader::new(Cursor::new(pdf)).unwrap();
    reader
        .get_object(object, 0)
        .unwrap()
        .as_dict()
        .unwrap()
        .get("V")
        .unwrap()
        .as_string()
        .unwrap()
        .as_bytes()
        .to_vec()
}

#[test]
fn resolved_release_is_expected() {
    // Every green run of this probe documents claims about one specific
    // release (the acta in docs/reports/2026-12-20-issue-794-795-contrast.md).
    // Without this assert a caret-floor resolution could silently describe a
    // newer artifact. Raising the floor in Cargo.toml MUST bump this expected
    // value and the acta wording in the same commit.
    assert_eq!(
        oxidize_pdf::VERSION, "5.9.0",
        "the probe resolved {} instead of the release this run documents (5.9.0): bump the floor, this assert, and the acta together",
        oxidize_pdf::VERSION
    );
}

#[test]
fn writable_control_preserves_prefix_and_updates_value() {
    let base = template(None, false);
    let output = IncrementalFormFiller::new(&base)
        .fill("name", "changed")
        .unwrap();
    assert!(
        output.starts_with(&base),
        "allowed fills must retain the incremental prefix"
    );
    assert_eq!(field_value(&output, 5), b"changed");
}

#[test]
fn missing_field_batch_is_rejected() {
    let base = template(None, false);
    assert!(IncrementalFormFiller::new(&base)
        .fill_many(&[("name", "changed"), ("missing", "bad")])
        .is_err());
}

#[test]
fn read_only_field_rejects_mutation() {
    let base = template(None, true);
    assert!(
        IncrementalFormFiller::new(&base)
            .fill("name", "changed")
            .is_err(),
        "ReadOnly /Ff 1 must reject filling, but the released core returned an updated PDF"
    );
}

#[test]
fn certified_no_changes_policy_rejects_form_fill_and_editor() {
    let base = template(Some(1), false);
    // The same policy is understood and rejected by the public object editor.
    assert!(matches!(
        IncrementalObjectEditor::new(&base),
        Err(PdfError::PermissionDenied(_))
    ));
    assert!(
        matches!(
            IncrementalFormFiller::new(&base).fill("name", "changed"),
            Err(PdfError::PermissionDenied(_))
        ),
        "DocMDP P=1 must not allow a form-field update in the released core"
    );
    assert!(
        matches!(
            IncrementalFormFiller::new(&base).fill_many(&[("name", "changed")]),
            Err(PdfError::PermissionDenied(_))
        ),
        "DocMDP P=1 must not allow a form-field batch either"
    );
}

#[test]
fn certified_forms_and_fill_p2_p3_allow_fill_with_prefix_preserved() {
    // Forms and annotations are permitted under P=2 and P=3; the filler must
    // not blanket-reject every signed document.
    for p in [2u8, 3] {
        let base = template(Some(p), false);
        let output = IncrementalFormFiller::new(&base)
            .fill("name", "changed")
            .unwrap_or_else(|e| panic!("DocMDP P={p} must allow a form-field update, got {e:?}"));
        assert!(
            output.starts_with(&base),
            "P={p}: allowed updates must retain the incremental prefix"
        );
        assert_eq!(field_value(&output, 5), b"changed", "P={p}");
    }
}

#[test]
fn certified_p2_mixed_batch_aborts_without_output() {
    // Batch atomicity on the released crate: with P=2 the valid entry is
    // fillable alone, but a batch mixing it with a missing field must fail
    // closed with FieldNotFound and produce no partial output (the Err arm
    // carries no bytes by type; the in-repo counterpart asserts the same at
    // oxidize-pdf-core/tests/issue_794_form_policy_test.rs:108).
    let base = template(Some(2), false);
    assert!(matches!(
        IncrementalFormFiller::new(&base).fill_many(&[("name", "changed"), ("missing", "bad")]),
        Err(PdfError::FieldNotFound(_))
    ));
}

// ---------------------------------------------------------------------------
// #795: usable public polyline/polygon option types for external consumers
// ---------------------------------------------------------------------------

fn annotations(bytes: &[u8]) -> Vec<PdfDictionary> {
    let mut reader = PdfReader::new(Cursor::new(bytes)).unwrap();
    let pages = reader.pages().unwrap();
    let page_id = pages.get("Kids").unwrap().as_array().unwrap().0[0]
        .as_reference()
        .unwrap();
    let page = reader
        .get_object(page_id.0, page_id.1)
        .unwrap()
        .as_dict()
        .unwrap();
    let ids: Vec<_> = page
        .get("Annots")
        .unwrap()
        .as_array()
        .unwrap()
        .0
        .iter()
        .map(|x| x.as_reference().unwrap())
        .collect();
    ids.into_iter()
        .map(|id| {
            reader
                .get_object(id.0, id.1)
                .unwrap()
                .as_dict()
                .unwrap()
                .clone()
        })
        .collect()
}

#[test]
fn public_polyline_endings_and_polygon_borders_survive_pdf_serialization() {
    // Public imports only: if any option type behind these signatures lived in
    // a private module, this file would not compile as an external crate.
    use PolygonBorderStyleType as B;
    use PolylineLineEndingStyle as L;
    let endings = [
        (L::None, "None"),
        (L::Square, "Square"),
        (L::Circle, "Circle"),
        (L::Diamond, "Diamond"),
        (L::OpenArrow, "OpenArrow"),
        (L::ClosedArrow, "ClosedArrow"),
        (L::Butt, "Butt"),
        (L::ROpenArrow, "ROpenArrow"),
        (L::RClosedArrow, "RClosedArrow"),
        (L::Slash, "Slash"),
    ];
    let borders = [
        (B::Solid, "S"),
        (B::Dashed, "D"),
        (B::Beveled, "B"),
        (B::Inset, "I"),
        (B::Underline, "U"),
    ];
    for (border, border_name) in borders {
        for (ending, name) in endings {
            let vertices = vec![
                Point::new(20.0, 20.0),
                Point::new(100.0, 80.0),
                Point::new(160.0, 30.0),
            ];
            let style = PolygonBorderStyle {
                width: 2.5,
                style: border,
                dash_pattern: Some(vec![4.0, 2.0]),
            };
            let polyline = PolylineAnnotation::new(vertices.clone())
                .with_endings(ending, L::ClosedArrow)
                .with_border_style(style.clone());
            let polygon = PolygonAnnotation::new(vertices).with_border_style(style);
            let mut page = Page::new(200.0, 200.0);
            page.add_annotation(polyline.to_annotation().unwrap());
            page.add_annotation(polygon.to_annotation().unwrap());
            let mut document = Document::new();
            document.add_page(page);
            let parsed = annotations(&document.to_bytes().unwrap());
            assert_eq!(parsed.len(), 2);
            assert_eq!(
                parsed[0]
                    .get("Subtype")
                    .unwrap()
                    .as_name()
                    .unwrap()
                    .as_str(),
                "PolyLine"
            );
            assert_eq!(
                parsed[1]
                    .get("Subtype")
                    .unwrap()
                    .as_name()
                    .unwrap()
                    .as_str(),
                "Polygon"
            );
            let le = parsed[0].get("LE").unwrap().as_array().unwrap();
            assert_eq!(le.0.len(), 2);
            assert_eq!(le.0[0].as_name().unwrap().as_str(), name);
            assert_eq!(le.0[1].as_name().unwrap().as_str(), "ClosedArrow");
            for annot in &parsed {
                let bs = annot.get("BS").unwrap().as_dict().unwrap();
                assert_eq!(bs.get("W").unwrap().as_real(), Some(2.5));
                assert_eq!(
                    bs.get("S").unwrap().as_name().unwrap().as_str(),
                    border_name
                );
                let dash = bs.get("D").unwrap().as_array().unwrap();
                assert_eq!(
                    dash.0
                        .iter()
                        .map(|x| x.as_integer().unwrap())
                        .collect::<Vec<_>>(),
                    [4, 2]
                );
            }
        }
    }
}

#[test]
fn existing_line_and_base_border_types_remain_usable() {
    let line = LineAnnotation::new(Point::new(10.0, 10.0), Point::new(90.0, 90.0))
        .with_endings(LineEndingStyle::OpenArrow, LineEndingStyle::Circle);
    assert_eq!(line.start_style.pdf_name(), "OpenArrow");
    let border = BorderStyle::default();
    assert_eq!(border.style.pdf_name(), "S");
}
