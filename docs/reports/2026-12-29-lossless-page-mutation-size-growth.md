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
- Status: **verified at code level and profiled on the two supplied PDFs**
  (2026-12-29; SHA-256 `8f27f35e...` for the 71,480,895-byte Oxidize output
  and `9cf879ea...` for the 31,529,993-byte compacted comparison PDF).
- Evidence revision: `aa4ce5b7` for source paths (all paths below are versioned
  in this repository).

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

## Object-structure profiling of the supplied PDFs

Profile of the 71,480,895-byte output (`8f27f35e...`) and the 31,529,993-byte
compacted comparison PDF (`9cf879ea...`), both `qpdf --check` clean:

- Output xref chain: latest at offset 71,476,572 with `/Prev 33677685`,
  `/Size 496`; 207 live objects in the appended chain, 495 live objects total.
  The original base ends at 33,683,641 bytes (33677685 + 5,956 bytes of xref
  and trailer), matching the reported original size exactly. Appended revision:
  **37,797,254 bytes**.
- Four appended `Page` objects: **290, 342, 393, 444**, each with its own
  `/Resources` reference (296, 347, 398, 450).
- Appended live objects contain **178 streams totaling 37,732,746 bytes**
  (99.8% of the appended object span), of which **152 are
  `/XObject /Subtype /Form /FlateDecode` totaling 37,273,028 bytes** (98.8% of
  appended stream payload).
- Grouping appended streams by exact SHA-256 of encoded bytes: **25 duplicate
  groups contribute 28,299,448 extra bytes** (74.9% of the appended revision).
  **21 of those groups have exactly four copies**, one per inserted page
  (e.g. object IDs 339/390/441/493 of 815,259 bytes each; 329/380/431/483 of
  760,939 bytes each), adding **28,297,887 bytes**. The remaining four groups
  have 2, 2, 6 and 76 copies (1,561 extra bytes total).
- **158 appended streams (30,341,694 bytes) are byte-identical to streams
  already present in the original prefix**, confirming verbatim copies of
  shared resources rather than re-encoded content. Unique appended stream
  payload is 9,433,298 bytes.
- The compacted comparison PDF has 199 live objects and 72 unique streams
  totaling 31,501,599 bytes (112 pages, same title/metadata). 52 of its stream
  digests match the original prefix (23,175,551 bytes) and 20 do not
  (8,326,048 bytes), so it is an edited/compacted revision rather than a pure
  compaction of the unmodified original; its size still demonstrates the
  achievable order of magnitude.

## Root-cause assessment (confirmed by profiling)

- **Dominant cause (74.9% of the appended revision, 39.6% of the final file):**
  per-`Insert` deep cloning with a fresh per-page `mapping`, duplicating 21
  shared form XObject streams four times (28,297,887 extra bytes) plus minor
  duplicated streams (1,561 bytes) = **28,299,448 duplicated bytes**.
- **Structural cause (remaining ~9.5 MB of appended revision, plus the entire
  33.7 MB prefix retained):** incremental retention of the base bytes plus the
  unique inserted/rewritten resource streams (9,433,298 bytes unique payload)
  and page-tree/catalog objects. Obsolete definitions from deleted pages stay
  physically in the prefix; only free xref entries are appended. This is
  required to preserve revision history.
- **Unused objects imported from the source document:** the inserted pages
  mostly reuse vector form XObjects already present in the original document
  (30,341,694 appended bytes match original stream digests); they are re-cloned
  rather than referenced in place.
- **Inefficient compression:** excluded. Streams are copied verbatim, not
  re-encoded; duplicate groups have identical encoded-byte SHA-256 digests.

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
  input (profiling complete; the supplied PDFs are needed for regression).
- Regression tests and benchmarks covering repeated page replacements,
  asserting no cumulative resource duplication when compaction is enabled.
- Capability exposed through both the Rust API and the Python bindings;
  incremental mode retained unchanged.

## Limits of this record

- Byte attribution above is measured on the supplied PDFs (xref chain, object
  spans, encoded-stream SHA-256 grouping), not estimated from code alone; the
  two supplied files are outside this repository and are identified by their
  SHA-256 digests.
- `docs/CLAIMS.md:52` (existing-document operations have operation-specific
  preservation limits; reconstruction is not lossless) remains applicable; this
  record does not certify visual equivalence of the reported output beyond the
  reporter's 54 DPI check.
