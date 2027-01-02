# Quality Review: Issue #985 cross-Insert stream deduplication

- Repository: `bzsanti/oxidizePdf` (package `oxidize-pdf` v5.11.0)
- Reviewed revision: branch `fix/issue-985-insert-dedup` from `develop@da5be7c93e2ca393f8fdedc12d39c173a98dd12f`, dirty working tree with three tracked modifications and two new files.
- Scope: `oxidize-pdf-core/src/operations/insert_object_cache.rs`, `oxidize-pdf-core/src/operations/reorder.rs`, `oxidize-pdf-core/src/operations/mod.rs`, `oxidize-pdf-core/src/writer/incremental_update.rs`, `oxidize-pdf-core/src/operations/reorder_tests.rs`, `oxidize-pdf-core/tests/issue_985_insert_dedup_test.rs`.
- QR date: 2026-01-01. Independent reviews ran read-only on the initial implementation; all 10 confirmed findings were then corrected by the coordinator and re-validated against the final source.

## Executive summary

The change adds content-addressed deduplication of imported streams and their resolved indirect resource subgraphs across `PageMutation::Insert` and `PageMutation::Duplicate` calls within one incremental revision, while preserving the exact byte-prefix contract of `mutate_pdf_pages_lossless`. Two independent Thermos reviewers and both mandatory Kripteia analyses ran on the initial implementation and confirmed two correctness defects in the canonical identity encoding, a redundant second full-stream hash, a `/Length` self-containment mismatch, parameter proliferation with an unused parameter, a uniform-budget asymmetry, an indirect-subgraph coverage limit, and test-quality advisories. All 10 findings are corrected in the final working tree. Review completion is separate from integration, acceptance, and release.

## Contracts and evidence

| Contract | Source of truth | Producer / consumer | Failure semantics | Status |
| --- | --- | --- | --- | --- |
| Incremental prefix | `reorder.rs:285-319`; `validate_lossless_output` (`:1921-1934`) and `validate_lossless_file` (`:1936-1956`); `issue_538_page_tree_mutations_test.rs` | `mutate_pdf_bytes_lossless` produces one appended revision; `mutate_pdf_pages_lossless` consumers rely on it | Output rejected before atomic publish when prefix, catalog, or page tree differs | Demonstrated (8 passed, 1 ignored in #538; 6 passed in #985 integration tests) |
| Canonical stream identity | `insert_object_cache.rs:38-59` (`identity_with`), `:72-164` (canonical recursive hasher) | `clone_page_object` (`reorder.rs:1234-1238`) supplies a `PdfReader`-backed resolver | Cycles, excessive depth, unresolvable references, and structural or optional-content objects return `None` and are cloned independently | Demonstrated (8 unit tests + integration tests for nested `/DecodeParms`, `#00` names, `/Length`, indirect `/Resources`, cycles, structural refs) |
| No false aliasing | PDF object model (`parser/objects.rs:146-147`, `lexer.rs:380-401`); `validate_lossless_reader` (`reorder.rs:1978-2026`) | Imported page graphs from one or several source PDFs | Distinct resolved dictionaries or payloads never share an allocated ID | Demonstrated for covered cases; structural, optional-content, cyclic, and unresolvable subgraphs conservatively excluded |
| `/Length` normalization | `PdfStream::raw_data()` (`parser/objects.rs:257`); `write_object` (`writer/incremental_update.rs:247`) | Writer and `InsertObjectCache` share the raw encoded byte count | Declared `/Length` is ignored on serialization and identity | Demonstrated (unit test `write_object_normalizes_length_from_raw_data`, `writer/incremental_update.rs:519`) |
| Uniform graph budget | `MAX_CLONED_OBJECTS_PER_PAGE` (`reorder.rs:22`); `ensure_page_can_be_cloned` (`:1034`), `walk_graph_budget` (`:1099`), `walk_graph` (`:1107`) | Both external `Insert` and internal `Duplicate` page graphs | Both paths reject graphs exceeding the same distinct-source-object limit | Demonstrated (`clone_budget_is_uniform_for_external_and_internal_graphs`, `reorder_tests.rs:273`) |
| Public API and dependencies | `operations/mod.rs:8` private module; `insert_object_cache.rs:8-10` imports `crate::parser` and `sha2` only | `sha2` is already a non-optional product dependency (`oxidize-pdf-core/Cargo.toml:45`) | No public signature, feature flag, environment variable, or dependency added | Demonstrated (`cargo clippy -p oxidize-pdf --all-targets -- -D warnings`) |

RED/GREEN evidence: before production changes, `repeated_inserts_share_one_copy_of_identical_form_stream` failed with four distinct object IDs `[(11, 0), (16, 0), (21, 0), (26, 0)]` for four identical imported form streams. After implementation, the same test passes with one shared ID and `count_occurrences(appended, shared) == 1`.

## Architecture: SOLID and Clean Architecture

Dependency path: `mutate_pdf_pages_lossless` (`reorder.rs:297`) to `mutate_pdf_bytes_lossless` (`:420`) to `clone_page_into_update` (`:985`) to `clone_page_object` (`:1188`) to `InsertObjectCache::identity_with` (`insert_object_cache.rs:38`) to `IncrementalUpdate::allocate_id` / `replace` / `finish` (`writer/incremental_update.rs:73,81,118`) to `write_object` (`:221`).

| Principle | Evidence and change scenario | Status |
| --- | --- | --- |
| SRP | `InsertObjectCache` owns canonical identity plus ID mapping; `/Length` normalization is now owned by `PdfStream::raw_data()` and used by both `write_object` and identity. `CloneContext` (`reorder.rs:978-983`) bundles per-revision cloning state instead of threading five mutable locals. | Supported |
| OCP | Identity handles direct and resolved indirect subgraphs through one injected resolver closure (`F: FnMut((u32, u16)) -> Option<PdfObject>`), so a different object provider needs no change to the canonical hasher. One dedup policy is required by option A; no speculative extension boundary was added. | Supported |
| LSP | No trait or polymorphic implementation introduced. Cached IDs come from `update.allocate_id()` in the same revision, while preserved structural references point into the prefix; both resolve in the output. | Not applicable (no substitutable implementations) |
| ISP | No consumer is forced to depend on unused cache capabilities; `InsertObjectCache` is a private collaborator. | Not applicable |
| DIP | Policy in `operations` depends inward only on `parser::objects` and `sha2`; `IncrementalUpdate` and `PdfReader` remain outside the identity module, with resolution supplied by the caller. | Supported |
| Clean Architecture | No domain/application rule acquires an infrastructure dependency. The initial behavioral defects were corrected; the remaining cross-layer invariant (`/Length` from `raw_data()`) is explicit and test-pinned. | Supported |

## Findings

1. **Identity hashed `Debug` of `HashMap`-backed dictionary values, so identity was not canonical** (`insert_object_cache.rs:48` in the reviewed revision; Thermos correctness and maintainability reviewers). `PdfDictionary(pub HashMap<PdfName, PdfObject>)` derives `Debug` (`parser/objects.rs:146-147`), so nested direct dictionaries such as `/DecodeParms << /Predictor 12 /Columns 4 >>` hashed in `RandomState` order, causing missed dedup and nondeterministic output including `/ID[1]` (`writer/incremental_update.rs:156-161`). Corrected by recursive `hash_dict`/`hash_value` with sorted keys and length-prefixed typed encodings (`insert_object_cache.rs:72-164`), plus unit and integration tests.
2. **Delimiter-injective encoding allowed a chosen-input collision on `#00` names** (`insert_object_cache.rs:46-53` in the reviewed revision; Thermos correctness reviewer). The lexer decodes `#00` into a NUL byte in `PdfName` (`parser/lexer.rs:380-401`), so smuggled delimiters in a key could reproduce the preimage of two distinct keys. Corrected by length-prefixed key/value encoding in finding 1, plus `identity_is_injective_for_names_containing_nul` (`insert_object_cache.rs:303-321`).
3. **`/Length` excluded from hash but not from self-containment check** (Thermos maintainability reviewer). Indirect `/Length` blocked dedup despite the writer recomputing it. Corrected by removing the separate self-containment walk in favor of canonical resolution that skips `/Length` for stream dictionaries (`hash_stream`, `insert_object_cache.rs:72-90`), skipping `/Length` when cloning stream dictionaries (`reorder.rs:1320-1323`), and adding `write_object_normalizes_length_from_raw_data` (`writer/incremental_update.rs:519`).
4. **Full identity including SHA-256 over `stream.data` computed twice per cache miss** (`reorder.rs:1210-1213` and `:1233-1237` in the reviewed revision; both reviewers). Corrected by inserting `identity -> id` immediately after `update.allocate_id()` and deleting the post-clone guard (`reorder.rs:1234-1250`).
5. **Parameter proliferation and unused `source_page` parameter** (`reorder.rs:976-986` and `:1160-1171` in the reviewed revision; Thermos maintainability reviewer). Corrected by `CloneContext` (`reorder.rs:978-983`) and dropping `source_page`; `clone_page_object` now takes 6 arguments (`reorder.rs:1188-1194`).
6. **Cross-layer coupling to writer `/Length` normalization** (Thermos correctness reviewer). Corrected at the shared boundary: `write_object` normalizes `/Length` from `PdfStream::raw_data()` (`writer/incremental_update.rs:247`), `hash_stream` skips `/Length` and hashes `stream.raw_data()` (`insert_object_cache.rs:72-90`), and the invariant is pinned by `write_object_normalizes_length_from_raw_data`.
7. **Budget asymmetry between `Duplicate` and `Insert` above 100,000 distinct source IDs** (`reorder.rs:1097-1108` vs `:1209-1223` in the reviewed revision; Thermos correctness reviewer). Corrected by unifying both paths on `walk_graph` with the same `MAX_CLONED_OBJECTS_PER_PAGE` limit (`reorder.rs:1034-1049`, `:1099-1146`) and adding `clone_budget_is_uniform_for_external_and_internal_graphs` (`reorder_tests.rs:273`).
8. **Coverage limit for Form XObjects with indirect `/Resources`** (both reviewers, inference about external PDFs). Corrected by extending canonical identity to resolve indirect subgraphs via an injected resolver (`insert_object_cache.rs:38-59`, `:121-164`; `reorder.rs:1234-1238`), refusing cycles, unresolvable refs, and structural or optional-content objects. Added `form_with_indirect_resources_deduplicates_identical_subgraphs`, `form_with_distinct_indirect_resources_is_not_aliased`, `identity_resolves_indirect_subgraphs_by_content`, `identity_refuses_reference_cycles`, and `identity_refuses_structural_references`.
9. **Test coverage gaps for nested dictionaries, distinct source documents, and indirect clone branch** (both reviewers). Corrected by adding `nested_direct_decode_parms_deduplicate_across_source_documents`, both indirect-resource integration tests, and unit tests with two different resolver maps.
10. **Kripteia test-quality advisories** (Kripteia `analyze` output). Corrected by adding diagnostic messages to every assertion, replacing `.unwrap()` with `.expect("reason")` in test fixtures, deriving expected counts from test inputs, adding strict-error and dangling-object negative assertions (`expect_err`, `expected_dangling: Option<&PdfObject> = None`), and splitting or trimming setup in unit tests. Both scanned files now score 100 with zero advisories.

## Test quality (Kripteia)

Real output of `scripts/run-kripteia.sh rust oxidize-pdf-core/tests/issue_985_insert_dedup_test.rs`:

```text
=== Kripteia Test Quality Report ===
Overall Score: 100 | Tests: 6 | Files: 1
oxidize-pdf-core/tests/issue_985_insert_dedup_test.rs             6    100
No issues reported.
```

Real output of `scripts/run-kripteia.sh rust oxidize-pdf-core/src/operations/insert_object_cache.rs`:

```text
=== Kripteia Test Quality Report ===
Overall Score: 100 | Tests: 8 | Files: 1
oxidize-pdf-core/src/operations/insert_object_cache.rs            8    100
No issues reported.
```

## Security analysis (Kripteia Security)

Real output of `scripts/run-kripteia.sh` on both files:

```text
=== Kripteia Security Analysis ===

No security issues found.
```

## Metrics

- Files reviewed: 6
- Findings total: 10 (deduplicated across both Thermos reviewers, Kripteia, and coordinator)
- Findings corrected: 10
- Product files modified by this QR: 0 (the acta is a review artifact; the coding corrections were applied under the authorized implementation plan, not by the reviewers)
- Thermos: independent security/correctness reviewer `ses_d2d1188e7ffe1yRkfRI29cPJwq` and independent maintainability reviewer `ses_d2d1188dfffehRffjF2OuB64j5`, both completed on the initial implementation of branch `fix/issue-985-insert-dedup`
- Antislop: UI rules not applicable (no UI in scope). Applicable text/comment rules R-02, R-16, R-17, R-31, R-36 checked on in-scope comments, doc strings, and assertion messages: no findings.
- Pending verifications: run the fix on the two external PDFs from issue #985 (outside this repository, SHA-256 prefixes `8f27f35e...` and `9cf879ea...`) to measure the final file size and confirm that no form resource subgraph hits the conservative cycle/structural/unresolvable refusal.

## Reconciliation

Both Thermos reviewers audited the initial implementation. All 10 findings were corrected in the working tree; coordinator re-checked every corrected conclusion against the final source and re-ran `cargo fmt --all --check`, `cargo clippy -p oxidize-pdf --all-targets -- -D warnings`, `cargo test -p oxidize-pdf`, and both Kripteia scans. Independent reviewers were not relaunched on the corrected revision; no finding was dismissed without a code or document check. QR completion does not by itself authorize commit, push, PR, issue comment, or issue closure.
