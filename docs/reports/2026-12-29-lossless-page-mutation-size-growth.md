# Excessive file size growth during lossless page replacement

- Date: 2026-12-29
- Reported environment: `oxidize-pdf` Python bindings `0.26.1`, API
  `mutate_pdf_pages_lossless`, 112-page PDF with vector illustrations and
  embedded fonts, four existing pages replaced with `PageMutation.delete()` +
  `PageMutation.insert()`.
- Reported measurements: original 33,683,641 bytes; PyMuPDF update ~35 MB;
  oxidize-pdf update 71,480,895 bytes (~2.12x original); 112 pages, page
  dimensions, text and vector content preserved with no visual differences at
  54 DPI.
- Status: **verified at code level; document-specific object profiling not
  performed** (the reported 33,683,641-byte PDF was not supplied).
- Evidence revision: `aa4ce5b7` (all paths below are versioned in this
  repository).

## Verified facts from source

1. **The public Rust API binding exists and is incremental by contract.**
   `oxidize-pdf-core/src/operations/reorder.rs:285-319` (`mutate_pdf_pages_lossless`)
   documents "one lossless incremental revision; the source bytes remain an
   exact prefix", calls `mutate_pdf_bytes_lossless(&base, batch, true)`, and
   validates that the output begins with `base`. The Python `0.26.1` wrapper
   (in the separate bindings repository) dispatches to this same Rust function;
   the reported symptom is consistent with that wiring, but the binding binary
   itself was not profiled here.
2. **The incremental writer appends the entire base file verbatim.**
   `oxidize-pdf-core/src/writer/incremental_update.rs:118-135`:
   `IncrementalUpdate::finish` copies `self.base` into the output buffer before
   writing replacement/added objects and a partial xref/trailer. Free entries
   (`retire_unreachable`, `:101-112`) only mark object numbers free in the new
   xref; they do not reclaim bytes from the prefix. Consequently the output is
   necessarily at least 33,683,641 bytes plus the appended revision, so the
   reported 71,480,895 bytes implies ~37,797,254 appended bytes.
3. **Each `Insert` deep-clones the page's reachable indirect object graph with
   a per-page mapping and no cross-page deduplication.**
   `oxidize-pdf-core/src/operations/reorder.rs:591-680` handles each planned
   page; `PlannedPage::Import` (`:651-678`) calls `clone_page_into_update`
   (`:972-1023`), which creates a fresh `mapping` HashMap per page (`:984`)
   and invokes `clone_page_object` (`:1154-1262`). Every referenced indirect
   object outside exempt structural types (`Page`/`Pages`/`Catalog` and
   `OCG`/`OCMD`, `:1185-1202`) is allocated a new object ID and appended via
   `added.push((id, cloned))` (`:1208-1222`), then written into the revision
   (`:697-699`). Shared fonts, font descriptors, ToUnicode CMaps, resource
   dictionaries and content streams referenced by multiple inserted pages are
   therefore copied once per inserted page. Four inserts can produce up to four
   copies of the same shared resource subgraph in the appended revision.
4. **No compaction, unreachable-object collection or stream recompression
   exists in this mutation path.**
   `IncrementalUpdate::finish` has no sweep of superseded definitions;
   `write_object` (`incremental_update.rs:243-253`) writes `stream.data`
   verbatim with a recomputed `/Length`, preserving the existing `/Filter`
   encode without recompressing. `oxidize-pdf-core/tests/issue_538_page_tree_mutations_test.rs:100-123`
   pins the incremental prefix (`bytes.starts_with(&source)`) and asserts
   `report.added_objects` is non-empty for a single `Insert`. No full-rewrite
   or compaction entry point exists in `oxidize-pdf-core/src/operations/`.

## Root-cause assessment (bounded by the evidence above)

- **Structural cause (confirmed):** incremental retention of the 33.7 MB base
  bytes plus a new revision for the four deleted page definitions, updated page
  tree and inserted objects.
- **Dominant candidate for the ~37.8 MB appended revision (confirmed as a
  mechanism, not quantified on the reported file):** per-`Insert` deep cloning
  with a per-page `mapping`, which duplicates shared embedded fonts, resources
  and content streams across the four inserted pages.
- **Obsolete objects retained:** yes, as bytes in the prefix; only free xref
  entries are appended. This is required to preserve the revision history.
- **Unused objects imported from the source document:** not applicable in the
  sense of external-import bloat; source-side objects that become unreachable
  after deletion remain physically in the prefix.
- **Inefficient compression:** excluded as a primary mechanism on this code
  path — compressed stream bytes are copied verbatim, not re-encoded.

The exact byte attribution among (a) the four inserted page graphs,
(b) duplication of shared resources across those four inserts, and
(c) rewritten page-tree/catalog objects **cannot be established without the
object graph of the reported PDF**. That profiling requires: parse both input
and output, classify xref entries by object ID and byte offset, sum stream
lengths per object and group inserted objects by decoded content/dictionary
equivalence.

## Proposed solution space and trade-offs (not implemented, no decision taken)

- **Cross-insert deduplication inside the incremental revision:** share a
  canonical key -> allocated ID map across `clone_page_into_update` calls
  (e.g. exact encoded stream bytes plus filter/dictionary, or preserved source
  object ID for same-document `Duplicate`). Reduces repeated copies of shared
  resources while keeping the source prefix intact; does not reclaim obsolete
  objects from the prefix and cannot reduce output below the original size.
- **Optional full-rewrite compaction mode (distinct API from incremental
  mutation):** write only objects reachable from the new catalog, with
  deduplication of equivalent resources and verbatim preservation of encoded
  stream bytes (lossless, no rasterization). This can approach the PyMuPDF
  baseline size because obsolete definitions are dropped, but breaks the
  byte-prefix property, invalidates incremental revision history and
  invalidates signatures tied to earlier revisions. Requires an explicit
  opt-in flag/API in Rust and exposure in the Python bindings.
- **Preserve existing incremental mode unchanged** for workflows that require
  revision history or signature preservation, as required by the report.

The choice among these mechanisms, the exact compaction contract and any
architecture change require an explicit maintainer decision before
implementation.

## Acceptance criteria to validate any eventual fix

- Preserve all 112 pages and their ordering; preserve vector graphics,
  embedded fonts, text and page dimensions; no rasterization or lossy
  compression.
- Achieve a size comparable to the ~35 MB PyMuPDF baseline on the reported
  input (requires obtaining that input for profiling and regression).
- Regression tests and benchmarks covering repeated page replacements,
  asserting no cumulative resource duplication when compaction is enabled.
- Capability exposed through both the Rust API and the Python bindings;
  incremental mode retained unchanged.

## Limits of this record

- No claim is made about the exact byte breakdown of the reported 71,480,895
  byte output; the 33,683,641 -> ~37,797,254 appended-byte figure is arithmetic
  from the reported numbers and the verified prefix property.
- `docs/CLAIMS.md:52` (existing-document operations have operation-specific
  preservation limits; reconstruction is not lossless) remains applicable; this
  record does not certify visual equivalence of the reported output beyond the
  reporter's 54 DPI check.
