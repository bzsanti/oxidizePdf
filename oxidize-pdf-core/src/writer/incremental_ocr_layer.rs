//! Lossless incremental OCR text layers for existing PDFs.
//!
//! The appended text runs are invisible (`3 Tr`) and use a synthetic Identity-H Type0
//! font with a `/ToUnicode` CMap instead of a standard-14 face. A base-14 font is limited
//! to a single-byte code page, so caller-supplied text outside it could only be written
//! as `/ActualText` plus a `?` placeholder in the glyph string; readers that decode the
//! content stream without consulting `/ActualText` (pypdf, pdfminer.six) then recover the
//! placeholders instead of the text. With Identity-H every codepoint gets a CID and the
//! CMap maps each CID back to its UTF-16 sequence, including surrogate pairs for astral
//! characters, so both reader strategies yield the same string.
//!
//! The font carries no glyph data: the layer is never rendered, and `OcrLayerFragment`
//! regions stay authoritative because the font metrics are uniform (1000-unit advance,
//! 750/-250 extents), which makes the mapped text box equal the requested region.

use super::incremental_update::IncrementalUpdate;
use crate::error::{PdfError, Result};
use crate::parser::objects::{PdfArray, PdfDictionary, PdfName, PdfObject, PdfStream};
use crate::parser::{PdfDocument, PdfReader};
use crate::signatures::{ensure_modification_allowed, IncrementalModification};
use std::collections::HashSet;
use std::io::Cursor;

const OCR_FONT_NAME: &str = "OxidizeOCR";

/// One OCR word in PDF user-space coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct OcrLayerFragment {
    /// Recognized Unicode text.
    pub text: String,
    /// Axis-aligned region `[x, y, width, height]` in unrotated PDF user space.
    /// Text is upright in the displayed page, accounting for its `/Rotate` value.
    pub region: [f64; 4],
    /// Recognition confidence in the inclusive range 0–1.
    pub confidence: f64,
    /// Zero-based logical reading-order index.
    pub reading_order: u32,
}

/// OCR text to append to one existing page.
#[derive(Debug, Clone, PartialEq)]
pub struct OcrLayerPage {
    /// Zero-based page index.
    pub page_index: u32,
    /// BCP 47 language tag associated with the recognized text.
    pub language: String,
    /// Positioned fragments in deterministic logical order.
    pub fragments: Vec<OcrLayerFragment>,
}

/// Dry-run description of an incremental OCR update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrLayerPlan {
    /// Pages whose dictionaries will be replaced in the new revision.
    pub pages: Vec<u32>,
    /// Number of new content streams.
    pub streams_added: usize,
    /// Number of isolated font resources added.
    pub resources_added: usize,
    /// Pages skipped because an oxidize-pdf OCR layer already exists.
    pub pages_skipped_existing_ocr: Vec<u32>,
}

/// Result of one validated incremental OCR update.
#[derive(Debug, Clone)]
pub struct OcrLayerUpdate {
    /// Complete PDF bytes; the input is an exact prefix.
    pub pdf_bytes: Vec<u8>,
    /// The plan that was applied.
    pub plan: OcrLayerPlan,
}

/// Plans and applies isolated OCR layers without rebuilding the document graph.
pub struct IncrementalOcrLayerEditor<'a> {
    base_bytes: &'a [u8],
}

impl<'a> IncrementalOcrLayerEditor<'a> {
    /// Create an editor over complete existing PDF bytes.
    pub fn new(base_bytes: &'a [u8]) -> Self {
        Self { base_bytes }
    }

    /// Validate the request and report the exact pages and object classes changed.
    ///
    /// # Errors
    ///
    /// Returns an error when the PDF or request is invalid, encrypted, certified
    /// against page-content edits, or uses an unsupported resource layout.
    pub fn plan(&self, pages: &[OcrLayerPage]) -> Result<OcrLayerPlan> {
        validate_policy(self.base_bytes)?;
        let document = parse_document(self.base_bytes)?;
        validate_request(&document, pages)?;
        build_plan(&document, pages)
    }

    /// Append exactly one incremental revision and reopen it for validation.
    ///
    /// # Errors
    ///
    /// Returns an error for any planning failure or when the incremental output
    /// cannot be serialized and reopened with every requested layer present.
    pub fn apply(&self, pages: &[OcrLayerPage]) -> Result<OcrLayerUpdate> {
        validate_policy(self.base_bytes)?;

        let document = parse_document(self.base_bytes)?;
        validate_request(&document, pages)?;
        let plan = build_plan(&document, pages)?;
        if plan.pages.is_empty() {
            return Ok(OcrLayerUpdate {
                pdf_bytes: self.base_bytes.to_vec(),
                plan,
            });
        }

        let mut update = IncrementalUpdate::from_base(self.base_bytes)?;
        for page_index in &plan.pages {
            let requested = pages
                .iter()
                .find(|page| page.page_index == *page_index)
                .ok_or_else(|| invalid("OCR plan references an absent page request"))?;
            let parsed_page = document
                .get_page(requested.page_index)
                .map_err(|error| invalid(format!("read page {}: {error}", requested.page_index)))?;
            let font_plan = OcrFontPlan::from_fragments(&requested.fragments);
            // Allocation order is fixed so the same request yields the same objects.
            let font_id = update.allocate_id()?;
            let descendant_id = update.allocate_id()?;
            let descriptor_id = update.allocate_id()?;
            let to_unicode_id = update.allocate_id()?;
            update.replace(
                font_id,
                PdfObject::Dictionary(ocr_type0_font(descendant_id, to_unicode_id)),
            )?;
            update.replace(
                descendant_id,
                PdfObject::Dictionary(ocr_cid_font(descriptor_id)),
            )?;
            update.replace(descriptor_id, PdfObject::Dictionary(ocr_font_descriptor()))?;
            update.replace(
                to_unicode_id,
                PdfObject::Stream(PdfStream {
                    dict: PdfDictionary::new(),
                    data: font_plan.to_unicode_cmap(),
                }),
            )?;
            // Content arrays are one graphics program. Save the initial state before
            // existing streams, then restore it before positioning the new layer.
            let guard_id = update.allocate_id()?;
            update.replace(
                guard_id,
                PdfObject::Stream(PdfStream {
                    dict: PdfDictionary::new(),
                    data: b"q\n".to_vec(),
                }),
            )?;
            let stream_id = update.allocate_id()?;
            let stream = PdfStream {
                dict: ocr_stream_dictionary(&requested.language),
                data: build_ocr_content(requested, parsed_page.rotation, &font_plan)?,
            };
            update.replace(stream_id, PdfObject::Stream(stream))?;

            let mut page_dictionary = parsed_page.dict.clone();
            let resources = merged_resources(&parsed_page, &document, font_id)?;
            page_dictionary.insert("Resources".to_string(), PdfObject::Dictionary(resources));
            let contents = append_content_reference(parsed_page.get_contents(), stream_id)?;
            let mut references = vec![PdfObject::Reference(guard_id.0, guard_id.1)];
            match contents {
                PdfObject::Array(array) => references.extend(array.0),
                value => references.push(value),
            }
            page_dictionary.insert(
                "Contents".to_string(),
                PdfObject::Array(PdfArray(references)),
            );
            update.replace(parsed_page.obj_ref, PdfObject::Dictionary(page_dictionary))?;
        }

        let pdf_bytes = update.finish()?;
        validate_output(self.base_bytes, &pdf_bytes, &plan)?;
        Ok(OcrLayerUpdate { pdf_bytes, plan })
    }
}

fn validate_policy(bytes: &[u8]) -> Result<()> {
    let mut reader = PdfReader::new(Cursor::new(bytes))
        .map_err(|error| invalid(format!("parse base PDF: {error}")))?;
    if reader.is_encrypted() {
        return Err(PdfError::PermissionDenied(
            "incremental OCR is not supported on encrypted PDFs".to_string(),
        ));
    }
    let catalog = reader
        .catalog()
        .map_err(|error| invalid(format!("read catalog: {error}")))?
        .clone();
    ensure_modification_allowed(&mut reader, &catalog, IncrementalModification::OcrTextLayer)
}

fn parse_document(bytes: &[u8]) -> Result<PdfDocument<Cursor<&[u8]>>> {
    let reader = PdfReader::new(Cursor::new(bytes))
        .map_err(|error| invalid(format!("parse base PDF: {error}")))?;
    if reader.is_encrypted() {
        return Err(PdfError::PermissionDenied(
            "incremental OCR is not supported on encrypted PDFs".to_string(),
        ));
    }
    Ok(PdfDocument::new(reader))
}

fn validate_request(document: &PdfDocument<Cursor<&[u8]>>, pages: &[OcrLayerPage]) -> Result<()> {
    let page_count = document
        .page_count()
        .map_err(|error| invalid(format!("read page tree: {error}")))?;
    let mut seen = HashSet::new();
    for page in pages {
        if page.page_index >= page_count {
            return Err(invalid(format!(
                "OCR page {} is outside the document",
                page.page_index
            )));
        }
        if !seen.insert(page.page_index) {
            return Err(invalid(format!(
                "OCR page {} is requested more than once",
                page.page_index
            )));
        }
        if page.language.trim().is_empty() || !page.language.is_ascii() {
            return Err(invalid("OCR language must be a non-empty ASCII BCP 47 tag"));
        }
        let mut previous_order = None;
        for fragment in &page.fragments {
            if fragment.text.is_empty()
                || !fragment.confidence.is_finite()
                || !(0.0..=1.0).contains(&fragment.confidence)
                || fragment.region.iter().any(|value| !value.is_finite())
                || fragment.region[2] <= 0.0
                || fragment.region[3] <= 0.0
            {
                return Err(invalid(
                    "OCR fragment contains invalid text, confidence, or region",
                ));
            }
            if previous_order.is_some_and(|value| fragment.reading_order <= value) {
                return Err(invalid(
                    "OCR fragments must have strictly increasing logical reading order",
                ));
            }
            previous_order = Some(fragment.reading_order);
        }
    }
    Ok(())
}

fn build_plan(
    document: &PdfDocument<Cursor<&[u8]>>,
    pages: &[OcrLayerPage],
) -> Result<OcrLayerPlan> {
    let mut changed = Vec::new();
    let mut skipped = Vec::new();
    for requested in pages {
        let page = document
            .get_page(requested.page_index)
            .map_err(|error| invalid(format!("read page {}: {error}", requested.page_index)))?;
        if has_existing_ocr_layer(&page, document)? {
            skipped.push(requested.page_index);
        } else if !requested.fragments.is_empty() {
            for fragment in &requested.fragments {
                text_transform(fragment, page.rotation, fragment.text.chars().count())?;
            }
            merged_resources(&page, document, (u32::MAX, 0))?;
            append_content_reference(page.get_contents(), (u32::MAX, 0))?;
            changed.push(requested.page_index);
        }
    }
    changed.sort_unstable();
    skipped.sort_unstable();
    Ok(OcrLayerPlan {
        streams_added: changed.len() * 2,
        resources_added: changed.len(),
        pages: changed,
        pages_skipped_existing_ocr: skipped,
    })
}

fn has_existing_ocr_layer(
    page: &crate::parser::page_tree::ParsedPage,
    document: &PdfDocument<Cursor<&[u8]>>,
) -> Result<bool> {
    let Some(contents) = page.get_contents() else {
        return Ok(false);
    };
    let values: Vec<&PdfObject> = match contents {
        PdfObject::Array(array) => array.0.iter().collect(),
        value => vec![value],
    };
    for value in values {
        let object =
            match value {
                PdfObject::Reference(number, generation) => document
                    .get_object(*number, *generation)
                    .map_err(|error| invalid(format!("resolve page content: {error}")))?,
                object => object.clone(),
            };
        if object
            .as_stream()
            .and_then(|stream| stream.dict.get("OxidizeOCR"))
            == Some(&PdfObject::Boolean(true))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn merged_resources(
    page: &crate::parser::page_tree::ParsedPage,
    document: &PdfDocument<Cursor<&[u8]>>,
    font_id: (u32, u16),
) -> Result<PdfDictionary> {
    let mut resources = page.get_resources().cloned().unwrap_or_default();
    let mut fonts = match resources.get("Font") {
        None => PdfDictionary::new(),
        Some(PdfObject::Dictionary(fonts)) => fonts.clone(),
        Some(PdfObject::Reference(number, generation)) => document
            .get_object(*number, *generation)
            .map_err(|error| invalid(format!("resolve page fonts: {error}")))?
            .as_dict()
            .cloned()
            .ok_or_else(|| invalid("page /Font resource is not a dictionary"))?,
        Some(_) => return Err(invalid("page /Font resource is not a dictionary")),
    };
    if fonts.get(OCR_FONT_NAME).is_some() {
        return Err(invalid("page already reserves the /OxidizeOCR font name"));
    }
    fonts.insert(
        OCR_FONT_NAME.to_string(),
        PdfObject::Reference(font_id.0, font_id.1),
    );
    resources.insert("Font".to_string(), PdfObject::Dictionary(fonts));
    Ok(resources)
}

fn append_content_reference(
    contents: Option<&PdfObject>,
    stream_id: (u32, u16),
) -> Result<PdfObject> {
    let new_stream = PdfObject::Reference(stream_id.0, stream_id.1);
    match contents {
        None => Ok(new_stream),
        Some(PdfObject::Reference(number, generation)) => Ok(PdfObject::Array(PdfArray(vec![
            PdfObject::Reference(*number, *generation),
            new_stream,
        ]))),
        Some(PdfObject::Array(array))
            if array
                .0
                .iter()
                .all(|value| matches!(value, PdfObject::Reference(_, _))) =>
        {
            let mut values = array.0.clone();
            values.push(new_stream);
            Ok(PdfObject::Array(PdfArray(values)))
        }
        Some(_) => Err(invalid(
            "incremental OCR requires indirect page content streams",
        )),
    }
}

/// Metrics of the synthetic invisible font. A uniform 1000-unit advance keeps the
/// measured word geometry independent of the text, and the ascent/descent pair sums to
/// 1000 so the em box equals the fragment region height. The layer renders nothing
/// (`3 Tr`), so no glyph outlines are embedded and `/ToUnicode` is what carries meaning.
const OCR_ASCENT: f64 = 750.0;
const OCR_DESCENT: f64 = -250.0;
const OCR_GLYPH_WIDTH: f64 = 1000.0;
const OCR_BASE_FONT: &str = "OxidizeOCR-Regular";
/// ISO 32000-1 Appendix C.12: a bfchar or bfrange array holds at most 100 entries.
const BFCHAR_CHUNK: usize = 100;

/// Page-scoped CID table for one OCR layer.
///
/// Characters are assigned CIDs `1..=` in first-appearance order, and `/ToUnicode`
/// maps each CID back to its UTF-16 sequence (a surrogate pair for astral characters).
/// Readers that resolve `/ActualText` and readers that decode the glyph string through
/// the CMap therefore reach the same text.
struct OcrFontPlan {
    chars: Vec<char>,
}

impl OcrFontPlan {
    fn from_fragments(fragments: &[OcrLayerFragment]) -> Self {
        let mut chars: Vec<char> = Vec::new();
        for fragment in fragments {
            for character in fragment.text.chars() {
                if !chars.contains(&character) {
                    chars.push(character);
                }
            }
        }
        Self { chars }
    }

    fn cid(&self, character: char) -> u16 {
        self.chars
            .iter()
            .position(|known| *known == character)
            .map(|index| index as u16 + 1)
            .unwrap_or(0)
    }

    /// The Identity-H string operand for a fragment: one 2-byte CID per character.
    fn glyph_string(&self, text: &str) -> String {
        let mut output = String::from("<");
        for character in text.chars() {
            output.push_str(&format!("{:04X}", self.cid(character)));
        }
        output.push('>');
        output
    }

    /// CMap stream content mapping every assigned CID back to UTF-16.
    fn to_unicode_cmap(&self) -> Vec<u8> {
        let mut output = String::new();
        output.push_str(
            "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
             /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
             /CMapName /OxidizeOCR-UCS2 def\n/CMapType 2 def\n\
             1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
        );
        for chunk in self.chars.chunks(BFCHAR_CHUNK) {
            output.push_str(&format!("{} beginbfchar\n", chunk.len()));
            for character in chunk {
                let destination: String = character
                    .to_string()
                    .encode_utf16()
                    .map(|unit| format!("{unit:04X}"))
                    .collect();
                output.push_str(&format!(
                    "<{:04X}> <{}>\n",
                    self.cid(*character),
                    destination
                ));
            }
            output.push_str("endbfchar\n");
        }
        output.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
        output.into_bytes()
    }
}

/// The Type0 parent. `/Encoding /Identity-H` means the content string is a sequence of
/// 2-byte CIDs, which is what makes non-ASCII text representable without a code page.
fn ocr_type0_font(descendant: (u32, u16), to_unicode: (u32, u16)) -> PdfDictionary {
    let mut font = PdfDictionary::new();
    font.insert("Type".to_string(), name("Font"));
    font.insert("Subtype".to_string(), name("Type0"));
    font.insert("BaseFont".to_string(), name(OCR_BASE_FONT));
    font.insert("Encoding".to_string(), name("Identity-H"));
    font.insert(
        "DescendantFonts".to_string(),
        PdfObject::Array(PdfArray(vec![PdfObject::Reference(
            descendant.0,
            descendant.1,
        )])),
    );
    font.insert(
        "ToUnicode".to_string(),
        PdfObject::Reference(to_unicode.0, to_unicode.1),
    );
    font
}

fn ocr_cid_font(descriptor: (u32, u16)) -> PdfDictionary {
    let mut system_info = PdfDictionary::new();
    system_info.insert(
        "Registry".to_string(),
        PdfObject::String(crate::parser::objects::PdfString(b"Adobe".to_vec())),
    );
    system_info.insert(
        "Ordering".to_string(),
        PdfObject::String(crate::parser::objects::PdfString(b"Identity".to_vec())),
    );
    system_info.insert("Supplement".to_string(), PdfObject::Integer(0));

    let mut font = PdfDictionary::new();
    font.insert("Type".to_string(), name("Font"));
    font.insert("Subtype".to_string(), name("CIDFontType2"));
    font.insert("BaseFont".to_string(), name(OCR_BASE_FONT));
    font.insert(
        "CIDSystemInfo".to_string(),
        PdfObject::Dictionary(system_info),
    );
    font.insert("CIDToGIDMap".to_string(), name("Identity"));
    font.insert(
        "FontDescriptor".to_string(),
        PdfObject::Reference(descriptor.0, descriptor.1),
    );
    font.insert("DW".to_string(), PdfObject::Integer(1000));
    font
}

fn ocr_font_descriptor() -> PdfDictionary {
    let font_bbox = PdfArray(vec![
        PdfObject::Integer(0),
        PdfObject::Integer(OCR_DESCENT as i64),
        PdfObject::Integer(OCR_GLYPH_WIDTH as i64),
        PdfObject::Integer(OCR_ASCENT as i64),
    ]);
    let mut descriptor = PdfDictionary::new();
    descriptor.insert("Type".to_string(), name("FontDescriptor"));
    descriptor.insert("FontName".to_string(), name(OCR_BASE_FONT));
    // Flag 4 = Symbolic: no standard encoding is implied, the CMap is authoritative.
    descriptor.insert("Flags".to_string(), PdfObject::Integer(4));
    descriptor.insert("FontBBox".to_string(), PdfObject::Array(font_bbox));
    descriptor.insert("ItalicAngle".to_string(), PdfObject::Integer(0));
    descriptor.insert("Ascent".to_string(), PdfObject::Integer(OCR_ASCENT as i64));
    descriptor.insert(
        "Descent".to_string(),
        PdfObject::Integer(OCR_DESCENT as i64),
    );
    descriptor.insert(
        "CapHeight".to_string(),
        PdfObject::Integer(OCR_ASCENT as i64),
    );
    descriptor.insert("StemV".to_string(), PdfObject::Integer(80));
    descriptor
}

fn ocr_stream_dictionary(language: &str) -> PdfDictionary {
    let mut dictionary = PdfDictionary::new();
    dictionary.insert("OxidizeOCR".to_string(), PdfObject::Boolean(true));
    dictionary.insert(
        "Lang".to_string(),
        PdfObject::String(crate::parser::objects::PdfString(
            language.as_bytes().to_vec(),
        )),
    );
    dictionary
}

fn build_ocr_content(
    page: &OcrLayerPage,
    rotation: i32,
    font_plan: &OcrFontPlan,
) -> Result<Vec<u8>> {
    let mut content = Vec::new();
    content.extend_from_slice(b"Q\nq\nBT\n/OxidizeOCR 1 Tf\n3 Tr\n0 Tc\n0 Tw\n0 Ts\n");
    for (index, fragment) in page.fragments.iter().enumerate() {
        let [x, y, width, height] = fragment.region;
        // Logical separation belongs to ActualText; it must not add glyph advance
        // to the word's measured region.
        let logical_text = if index + 1 < page.fragments.len() {
            format!("{} ", fragment.text)
        } else {
            fragment.text.clone()
        };
        let actual_text = encode_actual_text(&logical_text);
        let glyph_string = font_plan.glyph_string(&fragment.text);
        let OcrTextTransform {
            font_size,
            horizontal_scale,
            matrix,
        } = text_transform(fragment, rotation, fragment.text.chars().count())?;
        let crate::coordinate_system::TransformMatrix {
            a,
            b,
            c,
            d,
            e: tx,
            f: ty,
        } = matrix;
        content.extend_from_slice(
            format!(
                "/Span << /ActualText {} /Lang ({}) /OxidizeConfidence {:.6} /OxidizeRegion [{:.6} {:.6} {:.6} {:.6}] /OxidizeReadingOrder {} >> BDC\n/OxidizeOCR {} Tf\n{} Tz\n{a} {b} {c} {d} {} {} Tm\n{} Tj\nEMC\n",
                actual_text,
                escape_literal(page.language.as_bytes()),
                fragment.confidence,
                x,
                y,
                width,
                height,
                fragment.reading_order,
                font_size,
                horizontal_scale,
                tx,
                ty,
                glyph_string,
            )
            .as_bytes(),
        );
    }
    content.extend_from_slice(b"ET\nQ\n");
    Ok(content)
}

struct OcrTextTransform {
    font_size: f64,
    horizontal_scale: f64,
    matrix: crate::coordinate_system::TransformMatrix,
}

fn text_transform(
    fragment: &OcrLayerFragment,
    rotation: i32,
    glyph_count: usize,
) -> Result<OcrTextTransform> {
    if glyph_count == 0 {
        return Err(invalid("OCR fragment has no glyphs to position"));
    }
    let [x, y, width, height] = fragment.region;
    let rotation = rotation.rem_euclid(360);
    let (text_width, text_height) = if matches!(rotation, 90 | 270) {
        (height, width)
    } else {
        (width, height)
    };
    let font_size = text_height * 1000.0 / (OCR_ASCENT - OCR_DESCENT);
    let advance = OCR_GLYPH_WIDTH * f64::from(glyph_count as u32);
    let horizontal_scale = text_width / (advance * font_size / 1000.0) * 100.0;
    let descent = -OCR_DESCENT * font_size / 1000.0;
    let (a, b, c, d, tx, ty) = match rotation {
        0 => (1, 0, 0, 1, x, y + descent),
        90 => (0, 1, -1, 0, x + width - descent, y),
        180 => (-1, 0, 0, -1, x + width, y + height - descent),
        270 => (0, -1, 1, 0, x + descent, y + height),
        _ => {
            return Err(invalid(
                "OCR page rotation must be a multiple of 90 degrees",
            ))
        }
    };
    if !font_size.is_finite()
        || font_size <= 0.0
        || !horizontal_scale.is_finite()
        || horizontal_scale <= 0.0
        || !tx.is_finite()
        || !ty.is_finite()
    {
        return Err(invalid(
            "OCR region cannot be represented by a finite text transform",
        ));
    }
    Ok(OcrTextTransform {
        font_size,
        horizontal_scale,
        matrix: crate::coordinate_system::TransformMatrix::new(
            a as f64, b as f64, c as f64, d as f64, tx, ty,
        ),
    })
}

fn encode_actual_text(text: &str) -> String {
    let mut output = String::from("<FEFF");
    for unit in text.encode_utf16() {
        output.push_str(&format!("{unit:04X}"));
    }
    output.push('>');
    output
}

fn escape_literal(bytes: &[u8]) -> String {
    let mut output = String::new();
    for byte in bytes {
        match byte {
            b'(' | b')' | b'\\' => {
                output.push('\\');
                output.push(*byte as char);
            }
            b'\n' => output.push_str("\\n"),
            b'\r' => output.push_str("\\r"),
            byte => output.push(*byte as char),
        }
    }
    output
}

fn validate_output(base: &[u8], output: &[u8], plan: &OcrLayerPlan) -> Result<()> {
    if !output.starts_with(base) {
        return Err(invalid(
            "incremental OCR output does not preserve the input prefix",
        ));
    }
    let document = parse_document(output)?;
    for page_index in &plan.pages {
        let page = document
            .get_page(*page_index)
            .map_err(|error| invalid(format!("reopen page {page_index}: {error}")))?;
        if !has_existing_ocr_layer(&page, &document)? {
            return Err(invalid(format!(
                "reopened page {page_index} has no validated OCR layer"
            )));
        }
    }
    Ok(())
}

fn name(value: &str) -> PdfObject {
    PdfObject::Name(PdfName(value.to_string()))
}

fn invalid(message: impl Into<String>) -> PdfError {
    PdfError::InvalidStructure(message.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotations::TextAnnotation;
    use crate::geometry::Point;
    use crate::text::{ExtractionOptions, TextExtractor};
    use crate::{Document, Font, Page};

    fn base_pdf() -> Vec<u8> {
        let mut document = Document::new();
        document.set_title("preserved metadata");
        let mut page = Page::a4();
        page.set_rotation(90);
        page.text()
            .set_font(Font::Helvetica, 12.0)
            .at(20.0, 800.0)
            .write("visible original")
            .unwrap();
        page.add_annotation(
            TextAnnotation::new(Point::new(40.0, 760.0))
                .with_contents("preserved annotation")
                .to_annotation(),
        );
        document.add_page(page);
        document.to_bytes().unwrap()
    }

    fn xref_stream_base_pdf() -> Vec<u8> {
        let mut document = Document::new();
        document.enable_xref_streams(true);
        document.set_title("xref metadata");
        document.add_page(Page::a4());
        document.to_bytes().unwrap()
    }

    fn layer() -> OcrLayerPage {
        OcrLayerPage {
            page_index: 0,
            language: "en-US".to_string(),
            fragments: vec![OcrLayerFragment {
                text: "searchable".to_string(),
                region: [50.0, 700.0, 80.0, 12.0],
                confidence: 0.98,
                reading_order: 0,
            }],
        }
    }

    #[test]
    fn dry_run_reports_only_incremental_ocr_objects() {
        let base = base_pdf();
        let plan = IncrementalOcrLayerEditor::new(&base)
            .plan(&[layer()])
            .unwrap();
        assert_eq!(plan.pages, vec![0]);
        assert_eq!(plan.streams_added, 2);
        assert_eq!(plan.resources_added, 1);
        assert!(plan.pages_skipped_existing_ocr.is_empty());
    }

    #[test]
    fn update_preserves_base_as_exact_prefix_and_reopens() {
        let base = base_pdf();
        let update = IncrementalOcrLayerEditor::new(&base)
            .apply(&[layer()])
            .unwrap();
        assert!(update.pdf_bytes.starts_with(&base));
        assert!(update.pdf_bytes.len() > base.len());
        let document = parse_document(&update.pdf_bytes).unwrap();
        assert_eq!(document.page_count().unwrap(), 1);
        let page = document.get_page(0).unwrap();
        assert_eq!(page.rotation, 90);
        assert!(page.has_annotations());
        assert_eq!(
            document.metadata().unwrap().title.as_deref(),
            Some("preserved metadata")
        );
        let extracted = TextExtractor::with_options(ExtractionOptions::default())
            .extract_from_page(&document, 0)
            .unwrap();
        assert!(extracted.text.contains("visible original"));
        assert!(extracted.text.contains("searchable"));
    }

    #[test]
    fn second_application_detects_existing_ocr_layer() {
        let base = base_pdf();
        let first = IncrementalOcrLayerEditor::new(&base)
            .apply(&[layer()])
            .unwrap();
        let second = IncrementalOcrLayerEditor::new(&first.pdf_bytes)
            .apply(&[layer()])
            .unwrap();
        assert_eq!(second.pdf_bytes, first.pdf_bytes);
        assert_eq!(second.plan.pages_skipped_existing_ocr, vec![0]);
    }

    #[test]
    fn supports_xref_stream_sources() {
        let base = xref_stream_base_pdf();
        assert!(base
            .windows(b"/Type /XRef".len())
            .any(|bytes| bytes == b"/Type /XRef"));
        let update = IncrementalOcrLayerEditor::new(&base)
            .apply(&[layer()])
            .unwrap();
        assert!(update.pdf_bytes.starts_with(&base));
        let reopened = parse_document(&update.pdf_bytes).unwrap();
        assert_eq!(reopened.page_count().unwrap(), 1);
        assert_eq!(
            reopened.metadata().unwrap().title.as_deref(),
            Some("xref metadata")
        );
    }

    #[test]
    fn unicode_actual_text_and_logical_order_are_extractable() {
        let base = base_pdf();
        let mut requested = layer();
        requested.fragments = vec![
            OcrLayerFragment {
                text: "café".to_string(),
                region: [50.0, 700.0, 40.0, 12.0],
                confidence: 0.99,
                reading_order: 0,
            },
            OcrLayerFragment {
                text: "世界".to_string(),
                region: [95.0, 700.0, 30.0, 12.0],
                confidence: 0.97,
                reading_order: 1,
            },
        ];
        let update = IncrementalOcrLayerEditor::new(&base)
            .apply(&[requested])
            .unwrap();
        let document = parse_document(&update.pdf_bytes).unwrap();
        let extracted = TextExtractor::with_options(ExtractionOptions::default())
            .extract_from_page(&document, 0)
            .unwrap();
        let first = extracted.text.find("café").unwrap();
        let second = extracted.text.find("世界").unwrap();
        assert!(first < second, "{}", extracted.text);
    }

    #[test]
    fn docmdp_certification_rejects_ocr_page_content_changes() {
        let base = include_bytes!("../../tests/fixtures/signatures/docmdp_p2_rsa.pdf");
        let error = IncrementalOcrLayerEditor::new(base)
            .apply(&[layer()])
            .unwrap_err();
        assert!(matches!(error, PdfError::PermissionDenied(message) if message.contains("DocMDP")));
    }

    #[test]
    fn dry_run_also_rejects_forbidden_docmdp_changes() {
        let base = include_bytes!("../../tests/fixtures/signatures/docmdp_p2_rsa.pdf");
        let error = IncrementalOcrLayerEditor::new(base)
            .plan(&[layer()])
            .unwrap_err();
        assert!(matches!(error, PdfError::PermissionDenied(message) if message.contains("DocMDP")));
    }

    #[test]
    fn page_request_order_does_not_change_output() {
        let mut document = Document::new();
        document.add_page(Page::a4());
        document.add_page(Page::a4());
        let base = document.to_bytes().unwrap();
        let first = layer();
        let mut second = layer();
        second.page_index = 1;
        let forward = IncrementalOcrLayerEditor::new(&base)
            .apply(&[first.clone(), second.clone()])
            .unwrap();
        let reverse = IncrementalOcrLayerEditor::new(&base)
            .apply(&[second, first])
            .unwrap();
        assert_eq!(forward.pdf_bytes, reverse.pdf_bytes);
    }
}
