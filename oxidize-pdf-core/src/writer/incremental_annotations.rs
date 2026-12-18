//! Shared page and annotation discovery for incremental annotation editors.

use crate::error::{PdfError, Result};
use crate::parser::objects::{PdfDictionary, PdfObject};
use crate::parser::{PdfDocument, PdfReader};
use std::collections::HashMap;
use std::io::Cursor;

#[derive(Clone)]
pub(super) struct PageState {
    pub(super) reference: (u32, u16),
    pub(super) dictionary: PdfDictionary,
    pub(super) bounds: [f64; 4],
    pub(super) container: AnnotationContainer,
    /// True when the indirect `/Annots` array is referenced by more than one
    /// page. Editing such a page must detach the container (write a page-owned
    /// array) instead of rewriting the shared object (#912).
    pub(super) container_shared: bool,
    pub(super) annotations: Vec<PdfObject>,
}

#[derive(Clone, Copy)]
pub(super) enum AnnotationContainer {
    Page,
    Indirect((u32, u16)),
}

pub(super) struct AnnotationState {
    pub(super) page_index: u32,
    pub(super) dictionary: PdfDictionary,
}

/// How the snapshot treats annotation objects or /Annots containers referenced
/// by several pages. #912 gave the note and highlight editors the occurrence
/// model (`Allow`); the free-text and geometric editors keep the pre-#912
/// rejection policy until their own issues decide otherwise.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SharedOccurrences {
    Allow,
    Reject,
}

pub(super) struct AnnotationSnapshot {
    pub(super) pages: Vec<PageState>,
    /// Occurrence-keyed: `(object, generation, page)`. One annotation dictionary
    /// referenced by several pages yields one entry per page occurrence (#912).
    pub(super) annotations: HashMap<(u32, u16, u32), AnnotationState>,
}

impl AnnotationSnapshot {
    pub(super) fn parse(
        bytes: &[u8],
        target_subtype: &str,
        feature: &str,
        sharing: SharedOccurrences,
    ) -> Result<Self> {
        Self::parse_subtypes(bytes, &[target_subtype], feature, sharing)
    }

    pub(super) fn parse_subtypes(
        bytes: &[u8],
        target_subtypes: &[&str],
        feature: &str,
        sharing: SharedOccurrences,
    ) -> Result<Self> {
        let reader = PdfReader::new(Cursor::new(bytes))
            .map_err(|e| PdfError::InvalidStructure(format!("parse base PDF: {e}")))?;
        if reader.is_encrypted() {
            return Err(PdfError::PermissionDenied(format!(
                "incremental {feature} editing is not supported on encrypted PDFs"
            )));
        }
        let document = PdfDocument::new(reader);
        let page_count = document
            .page_count()
            .map_err(|e| PdfError::InvalidStructure(format!("read page tree: {e}")))?;
        let mut pages = Vec::with_capacity(page_count as usize);
        let mut annotations = HashMap::new();
        let mut indirect_annots_pages: HashMap<(u32, u16), (u32, u32)> = HashMap::new();

        for page_index in 0..page_count {
            let page = document
                .get_page(page_index)
                .map_err(|e| PdfError::InvalidStructure(format!("read page {page_index}: {e}")))?;
            let bounds = page.crop_box.unwrap_or(page.media_box);
            let (container, values) = match page.dict.get("Annots") {
                None => (AnnotationContainer::Page, Vec::new()),
                Some(PdfObject::Array(array)) => (AnnotationContainer::Page, array.0.clone()),
                Some(PdfObject::Reference(number, generation)) => {
                    // Shared /Annots containers are legal reuse for #912
                    // editors; Reject callers keep the historical error.
                    if let Some((first_page, count)) =
                        indirect_annots_pages.get(&(*number, *generation))
                    {
                        if sharing == SharedOccurrences::Reject {
                            return Err(PdfError::InvalidStructure(format!(
                                "page /Annots array {number} {generation} is shared by multiple pages ({first_page} and {page_index})"
                            )));
                        }
                        indirect_annots_pages
                            .insert((*number, *generation), (*first_page, count + 1));
                    } else {
                        indirect_annots_pages.insert((*number, *generation), (page_index, 1));
                    }
                    let object = document.get_object(*number, *generation).map_err(|e| {
                        PdfError::InvalidStructure(format!("resolve page /Annots: {e}"))
                    })?;
                    let array = object.as_array().ok_or_else(|| {
                        PdfError::InvalidStructure("indirect /Annots is not an array".to_string())
                    })?;
                    (
                        AnnotationContainer::Indirect((*number, *generation)),
                        array.0.clone(),
                    )
                }
                Some(_) => {
                    return Err(PdfError::InvalidStructure(
                        "page /Annots must be an array or indirect array".to_string(),
                    ))
                }
            };

            for value in &values {
                match value {
                    PdfObject::Reference(number, generation) => {
                        let object = document.get_object(*number, *generation).map_err(|e| {
                            PdfError::InvalidStructure(format!(
                                "resolve annotation {number} {generation}: {e}"
                            ))
                        })?;
                        let dictionary = object.as_dict().cloned().ok_or_else(|| {
                            PdfError::InvalidStructure(format!(
                                "annotation {number} {generation} is not a dictionary"
                            ))
                        })?;
                        // Every indirect reference is recorded, not just the
                        // target subtypes: consumers filter by subtype after,
                        // so a shared unrelated annotation still surfaces as
                        // "not a /Text annotation" rather than "does not exist",
                        // and Reject callers keep byte-identical errors.
                        if sharing == SharedOccurrences::Reject
                            && annotations.iter().any(|((n, g, p), _)| {
                                *n == *number && *g == *generation && *p != page_index
                            })
                        {
                            return Err(PdfError::InvalidStructure(format!(
                                "annotation {number} {generation} is referenced from multiple pages"
                            )));
                        }
                        annotations.insert(
                            (*number, *generation, page_index),
                            AnnotationState {
                                page_index,
                                dictionary,
                            },
                        );
                    }
                    PdfObject::Dictionary(dictionary)
                        if subtype(dictionary)
                            .is_some_and(|value| target_subtypes.contains(&value)) =>
                    {
                        let target_subtype = subtype(dictionary).unwrap_or("unknown");
                        return Err(PdfError::InvalidStructure(format!(
                            "inline /{target_subtype} annotations have no stable object identity"
                        )));
                    }
                    _ => {}
                }
            }
            pages.push(PageState {
                reference: page.obj_ref,
                dictionary: page.dict,
                bounds,
                container,
                container_shared: false,
                annotations: values,
            });
        }
        for page in pages.iter_mut() {
            page.container_shared = matches!(page.container,
                AnnotationContainer::Indirect(id) if indirect_annots_pages.get(&id).is_some_and(|(_, count)| *count > 1));
        }
        Ok(Self { pages, annotations })
    }
}

pub(super) fn subtype(dictionary: &PdfDictionary) -> Option<&str> {
    dictionary
        .get("Subtype")
        .and_then(PdfObject::as_name)
        .map(|name| name.0.as_str())
}

/// Shared policy gate for nonempty annotation mutation batches.
/// Keep reads and empty batches independent of mutation permissions.
pub(super) fn validate_annotation_policy(bytes: &[u8]) -> Result<()> {
    use crate::signatures::{ensure_modification_allowed, IncrementalModification};
    let mut reader = PdfReader::new(Cursor::new(bytes))
        .map_err(|error| PdfError::InvalidStructure(format!("parse base PDF: {error}")))?;
    let catalog = reader
        .catalog()
        .map_err(|error| PdfError::InvalidStructure(format!("read catalog: {error}")))?
        .clone();
    ensure_modification_allowed(
        &mut reader,
        &catalog,
        IncrementalModification::AddAnnotation,
    )
}
