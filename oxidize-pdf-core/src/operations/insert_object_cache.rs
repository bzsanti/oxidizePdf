//! Content-addressed identity for imported streams and their resource subgraphs.
//!
//! Single responsibility: map a canonical stream identity to the object ID
//! already allocated in the current incremental revision. This module knows
//! nothing about `IncrementalUpdate`, `PdfReader`, or page-tree planning;
//! indirect objects are supplied through a caller-provided resolver.

use crate::parser::{PdfDictionary, PdfObject, PdfStream};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

/// Digest of the canonical (dictionary, encoded bytes) identity of a stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct StreamIdentity([u8; 32]);

/// Allocates one object ID per distinct stream and resource subgraph across imports.
#[derive(Debug, Default)]
pub(crate) struct InsertObjectCache {
    ids: HashMap<StreamIdentity, (u32, u16)>,
}

impl InsertObjectCache {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Returns a canonical identity for a stream whose entire indirect subgraph
    /// can be resolved safely, or `None` when it must be cloned independently.
    ///
    /// `/Length` is excluded because `write_object` always normalizes it from
    /// `PdfStream::raw_data()` (`writer/incremental_update.rs`). Keys are sorted
    /// and every key and value is length-prefixed and type-tagged, so the
    /// encoding is injective even for PDF names containing `#00`. A reference is
    /// hashed by its resolved contents rather than its source object number,
    /// so identical subgraphs in different source documents deduplicate. Cycles,
    /// excessive depth, unresolvable references, and structural or optional-
    /// content objects make a subgraph non-cacheable.
    pub(crate) fn identity_with<F>(object: &PdfObject, resolve: &mut F) -> Option<StreamIdentity>
    where
        F: FnMut((u32, u16)) -> Option<PdfObject>,
    {
        const MAX_IDENTITY_DEPTH: usize = 64;
        let stream = object.as_stream()?;
        let mut hasher = Sha256::new();
        let mut visiting = HashSet::new();
        if !hash_stream(
            &mut hasher,
            stream,
            resolve,
            &mut visiting,
            MAX_IDENTITY_DEPTH,
        ) {
            return None;
        }
        Some(StreamIdentity(hasher.finalize().into()))
    }

    pub(crate) fn get(&self, identity: StreamIdentity) -> Option<(u32, u16)> {
        self.ids.get(&identity).copied()
    }

    pub(crate) fn insert(&mut self, identity: StreamIdentity, id: (u32, u16)) {
        self.ids.insert(identity, id);
    }
}

fn hash_bytes(hasher: &mut Sha256, bytes: &[u8]) {
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

fn hash_stream<F>(
    hasher: &mut Sha256,
    stream: &PdfStream,
    resolve: &mut F,
    visiting: &mut HashSet<(u32, u16)>,
    depth: usize,
) -> bool
where
    F: FnMut((u32, u16)) -> Option<PdfObject>,
{
    if depth == 0 {
        return false;
    }
    hash_dict(hasher, &stream.dict, resolve, visiting, depth - 1, true) && {
        hasher.update(b"s");
        hash_bytes(hasher, stream.raw_data());
        true
    }
}

fn hash_dict<F>(
    hasher: &mut Sha256,
    dict: &PdfDictionary,
    resolve: &mut F,
    visiting: &mut HashSet<(u32, u16)>,
    depth: usize,
    skip_length: bool,
) -> bool
where
    F: FnMut((u32, u16)) -> Option<PdfObject>,
{
    if depth == 0 {
        return false;
    }
    hasher.update(b"d");
    let mut keys: Vec<_> = dict.0.keys().collect();
    keys.sort_by(|left, right| left.0.cmp(&right.0));
    for key in keys {
        if skip_length && key.0 == "Length" {
            continue;
        }
        hash_bytes(hasher, key.0.as_bytes());
        if !hash_value(hasher, &dict.0[key], resolve, visiting, depth - 1) {
            return false;
        }
    }
    true
}

fn hash_value<F>(
    hasher: &mut Sha256,
    object: &PdfObject,
    resolve: &mut F,
    visiting: &mut HashSet<(u32, u16)>,
    depth: usize,
) -> bool
where
    F: FnMut((u32, u16)) -> Option<PdfObject>,
{
    if depth == 0 {
        return false;
    }
    match object {
        PdfObject::Reference(number, generation) => {
            let id = (*number, *generation);
            if !visiting.insert(id) {
                return false;
            }
            let Some(resolved) = resolve(id) else {
                return false;
            };
            let forbidden = resolved
                .as_dict()
                .and_then(PdfDictionary::get_type)
                .is_some_and(|kind| matches!(kind, "Page" | "Pages" | "Catalog" | "OCG" | "OCMD"));
            let ok = !forbidden && {
                hasher.update(b"r");
                hash_value(hasher, &resolved, resolve, visiting, depth - 1)
            };
            visiting.remove(&id);
            ok
        }
        PdfObject::Dictionary(dict) => hash_dict(hasher, dict, resolve, visiting, depth, false),
        PdfObject::Array(array) => {
            hasher.update(b"a");
            array
                .0
                .iter()
                .all(|value| hash_value(hasher, value, resolve, visiting, depth - 1))
        }
        PdfObject::Stream(stream) => hash_stream(hasher, stream, resolve, visiting, depth - 1),
        scalar => {
            hasher.update(b"v");
            let text = format!("{scalar:?}");
            hash_bytes(hasher, text.as_bytes());
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{PdfArray, PdfDictionary, PdfName, PdfObject, PdfStream};
    use std::collections::HashMap;

    fn no_resolve(_: (u32, u16)) -> Option<PdfObject> {
        None
    }

    fn simple_stream(dict: PdfDictionary, data: &[u8]) -> PdfObject {
        PdfObject::Stream(PdfStream {
            dict,
            data: data.to_vec(),
        })
    }

    fn dict(pairs: &[(&str, PdfObject)]) -> PdfDictionary {
        PdfDictionary(
            pairs
                .iter()
                .map(|(key, value)| (PdfName(key.to_string()), value.clone()))
                .collect(),
        )
    }

    fn name(text: &str) -> PdfObject {
        PdfObject::Name(PdfName(text.to_string()))
    }

    fn nested_decode_parms(reversed: bool, columns: i64) -> PdfObject {
        let entries = if reversed {
            vec![
                ("Colors", PdfObject::Integer(1)),
                ("Predictor", PdfObject::Integer(12)),
                ("Columns", PdfObject::Integer(columns)),
            ]
        } else {
            vec![
                ("Predictor", PdfObject::Integer(12)),
                ("Columns", PdfObject::Integer(columns)),
                ("Colors", PdfObject::Integer(1)),
            ]
        };
        simple_stream(
            dict(&[("DecodeParms", PdfObject::Dictionary(dict(&entries)))]),
            b"encoded",
        )
    }

    fn resolver<'a>(
        map: &'a HashMap<(u32, u16), PdfObject>,
    ) -> impl FnMut((u32, u16)) -> Option<PdfObject> + 'a {
        move |id| map.get(&id).cloned()
    }

    fn single_binding(id: (u32, u16), object: PdfObject) -> HashMap<(u32, u16), PdfObject> {
        HashMap::from([(id, object)])
    }

    fn stream_with_ref(id: (u32, u16)) -> PdfObject {
        simple_stream(
            dict(&[("Resources", PdfObject::Reference(id.0, id.1))]),
            b"encoded",
        )
    }

    #[test]
    fn identity_ignores_derived_length_and_key_order() {
        let a = simple_stream(dict(&[("Filter", name("FlateDecode"))]), b"encoded");
        let b = simple_stream(
            dict(&[
                ("Length", PdfObject::Integer(7)),
                ("Filter", name("FlateDecode")),
            ]),
            b"encoded",
        );
        let id_a = InsertObjectCache::identity_with(&a, &mut no_resolve)
            .expect("flat stream must be cacheable");
        let id_b = InsertObjectCache::identity_with(&b, &mut no_resolve)
            .expect("derived /Length must be ignored");
        let other = simple_stream(dict(&[("Filter", name("FlateDecode"))]), b"other");
        let id_other = InsertObjectCache::identity_with(&other, &mut no_resolve)
            .expect("different bytes must yield a different identity");
        assert_eq!(id_a, id_b, "derived /Length must not change identity");
        assert_ne!(id_a, id_other, "payload bytes must participate in identity");
    }

    #[test]
    fn identity_distinguishes_bytes_and_dictionary() {
        let base = InsertObjectCache::identity_with(
            &simple_stream(dict(&[]), b"encoded"),
            &mut no_resolve,
        )
        .expect("empty dict stream must be cacheable");
        let other_data = InsertObjectCache::identity_with(
            &simple_stream(dict(&[]), b"different"),
            &mut no_resolve,
        )
        .expect("different payload must be cacheable");
        let other_dict = InsertObjectCache::identity_with(
            &simple_stream(dict(&[("Filter", name("FlateDecode"))]), b"encoded"),
            &mut no_resolve,
        )
        .expect("different dict must be cacheable");
        assert_ne!(base, other_data, "different bytes must not alias");
        assert_ne!(base, other_dict, "different dictionaries must not alias");
    }

    #[test]
    fn identity_is_stable_for_nested_direct_dictionaries() {
        let a = nested_decode_parms(false, 4);
        let b = nested_decode_parms(true, 4);
        let changed = nested_decode_parms(false, 8);
        let id_a = InsertObjectCache::identity_with(&a, &mut no_resolve)
            .expect("nested direct dictionary must be cacheable");
        let id_b = InsertObjectCache::identity_with(&b, &mut no_resolve)
            .expect("reordered nested dictionary must be cacheable");
        let id_changed = InsertObjectCache::identity_with(&changed, &mut no_resolve)
            .expect("different nested value must be cacheable");
        assert_eq!(
            id_a, id_b,
            "nested dictionary key order must not change identity"
        );
        assert_ne!(
            id_a, id_changed,
            "different nested dictionary values must not alias"
        );
    }

    #[test]
    fn identity_is_injective_for_names_containing_nul() {
        let flat = simple_stream(
            dict(&[("A", PdfObject::Integer(1)), ("B", PdfObject::Integer(2))]),
            b"encoded",
        );
        let smuggled = simple_stream(
            dict(&[("A\0Integer(1)\0B", PdfObject::Integer(2))]),
            b"encoded",
        );
        let id_flat = InsertObjectCache::identity_with(&flat, &mut no_resolve)
            .expect("flat dict must be cacheable");
        let id_smuggled = InsertObjectCache::identity_with(&smuggled, &mut no_resolve)
            .expect("NUL name dict must be cacheable");
        assert_ne!(
            id_flat, id_smuggled,
            "length-prefixed keys must prevent delimiter-injection aliasing"
        );
    }

    #[test]
    fn identity_resolves_indirect_subgraphs_by_content() {
        let resources = dict(&[("ProcSet", PdfObject::Array(PdfArray(vec![name("PDF")])))]);
        let mut first = HashMap::new();
        first.insert((9, 0), PdfObject::Dictionary(resources.clone()));
        let mut second = HashMap::new();
        second.insert((42, 0), PdfObject::Dictionary(resources));
        let a = simple_stream(
            dict(&[("Resources", PdfObject::Reference(9, 0))]),
            b"encoded",
        );
        let b = simple_stream(
            dict(&[("Resources", PdfObject::Reference(42, 0))]),
            b"encoded",
        );
        let resolved = resolver;
        let id_a = InsertObjectCache::identity_with(&a, &mut resolved(&first))
            .expect("resolved indirect resources must be cacheable");
        let id_b = InsertObjectCache::identity_with(&b, &mut resolved(&second))
            .expect("equivalent indirect resources must be cacheable");
        assert_eq!(
            id_a, id_b,
            "identical resolved subgraphs must produce the same identity"
        );
        assert_eq!(
            None,
            InsertObjectCache::identity_with(&a, &mut no_resolve),
            "unresolvable references must not be cached"
        );
    }

    #[test]
    fn identity_refuses_reference_cycles() {
        let cyclic = single_binding(
            (9, 0),
            PdfObject::Dictionary(dict(&[("Resources", PdfObject::Reference(9, 0))])),
        );
        let mut resolve = resolver(&cyclic);
        let id = InsertObjectCache::identity_with(&stream_with_ref((9, 0)), &mut resolve);
        assert_eq!(id, None, "reference cycles must not be cached");
        assert!(id.is_none(), "cyclic subgraph must produce no identity");
    }

    #[test]
    fn identity_refuses_structural_references() {
        let structural = single_binding(
            (9, 0),
            PdfObject::Dictionary(dict(&[("Type", name("Catalog"))])),
        );
        let mut resolve = resolver(&structural);
        let id = InsertObjectCache::identity_with(&stream_with_ref((9, 0)), &mut resolve);
        assert_eq!(id, None, "structural references must not be cached");
        assert!(id.is_none(), "structural subgraph must produce no identity");
    }

    #[test]
    fn identity_accepts_indirect_length_but_refuses_unresolvable_dict_entries() {
        let indirect_length = simple_stream(
            dict(&[
                ("Length", PdfObject::Reference(9, 0)),
                ("Filter", name("FlateDecode")),
            ]),
            b"encoded",
        );
        let direct_length = simple_stream(dict(&[("Filter", name("FlateDecode"))]), b"encoded");
        let indirect_id = InsertObjectCache::identity_with(&indirect_length, &mut no_resolve)
            .expect("indirect /Length must not block dedup");
        let direct_id = InsertObjectCache::identity_with(&direct_length, &mut no_resolve)
            .expect("direct stream must be cacheable");
        assert_eq!(
            indirect_id, direct_id,
            "writer recomputes /Length from raw_data"
        );

        let with_ref = simple_stream(
            dict(&[("Resources", PdfObject::Reference(9, 0))]),
            b"encoded",
        );
        let nested = simple_stream(
            dict(&[(
                "Nested",
                PdfObject::Array(PdfArray(vec![PdfObject::Reference(9, 0)])),
            )]),
            b"encoded",
        );
        let ref_id = InsertObjectCache::identity_with(&with_ref, &mut no_resolve);
        let nested_id = InsertObjectCache::identity_with(&nested, &mut no_resolve);
        assert_eq!(ref_id, None, "unresolved ref must not be cached");
        assert_eq!(nested_id, None, "nested unresolved ref must not be cached");
    }
}
