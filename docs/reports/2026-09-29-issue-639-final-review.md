# Final review of #639 and dependencies #653/#654/#655

## Executive summary

Base develop `8c3c7fabe34ab33bd379dc2dc048d745f1a5af32`, branch
`fix/issue-639-completion`. The previous WIP was kept in its original clone.
The manifest `2026-09-29-issue-639-final-evidence/source-sha256.json` identifies
the reviewed product. All four issues were confirmed OPEN before publishing.

Identification remains enabled by default, with a public opt-out. Producer and
Creator keep their independent setters. The incremental APIs preserve Info,
XMP and catalog/page metadata; replacing Info requires an explicit policy.
The hash remains descriptive metadata, not authentication. The inherited
defects that made validating that preservation impossible have their own
issues.

## Contracts and evidence

| Contract and source | Counterexample, input and consumer | Evidence | Status |
|---|---|---|---|
| #639: compatible opt-out with no hidden marker | `to_bytes`, `save` and variants with modern WriterConfig; default/enabled/disabled; Info read and bytes inspected | 15 final regressions, three configurations; Producer/Creator and standard fields compared | Demonstrated |
| #639: preserve unrequested metadata | Three incremental APIs, independent source with custom Info/generation 7/absent, XMP, Lang, binary strings and escaped names | RED for Lang loss and for names; GREEN; qpdf compares catalog, Info and XMP; original references and prefix preserved | Demonstrated |
| #653: leaf pages and inheritance | Flat/nested tree, append, partial replacement and overlay; external sources, non-zero origin, CropBox/Rotate, indirect annotation and destination | RED for Parent; GREEN with identities/content; qpdf/Poppler confirm 30 outputs | Demonstrated |
| #654: encryption rejected before effects | qpdf AES-256 fixture, three APIs across two Info policies | RED accepts input and writes; GREEN demands encryption error, zero bytes and no callback | Demonstrated |
| #639/#655: effective identification and xref | Compression on/off matrix per classic/stream xref | GREEN internally and with four qpdf outputs; isolated mutation restores the wrong filter and fails reading Info | Demonstrated |
| Failures and successive revisions | Exhausted ID, incompatible incremental configuration, EOF without final newline, append followed by overlay | Error without bytes for rejected inputs; second revision keeps Info, text and prefix | Demonstrated |

Main commands:

- `cargo test --workspace`: 9931 pass, 0 fail, 71 skipped; 371 suites. This
  run precedes the final hardening of escaped PDF names.
- `cargo test -p oxidize-pdf --test issue_639_build_identification_test`:
  final tree, 15 pass. Also 15 pass with
  `--features internal-testing,unstable-spi,semantic` and 15 with
  `--no-default-features --features compression`.
- `cargo test -p oxidize-pdf --doc` on the final tree: 220 pass, 24 skipped.
- `cargo clippy -p oxidize-pdf --lib --tests -- -D warnings`, format and diff
  check pass.
- Independent public probe: 42 incremental attempts, 30 successes and 12
  rejections (encrypted/exhausted IDs) with no output; four generation
  configurations. qpdf 11.9.0 and Poppler verify 40 PDFs including six valid
  fixtures. `assertions.py` demands prefix, pages, text, metadata, XMP and
  Parent links.

The tests do not depend on qpdf being installed in CI: they include small
independent fixtures and verify the real API. The external probe complements
the own parser. `xref-mutation.log` comes from a throwaway clone: only the
Filter suppression for uncompressed xref was removed; the test fails due to
missing Info, not compilation. `names-red.log` discriminates the loss of
escaped keys.

## Findings

No open findings remain within scope. Verified corrections:

1. **Unconditional identification and misleading description**: `document.rs:451` and
   `writer/build_identification.rs` — public opt-out, explicit default and
   description of the hash as editable data; the three keys are omitted together.
2. **Info implicitly overwritten**: `writer/pdf_writer/mod.rs:621` and `:3934`
   — preserve reference/generation or absence; Replace is explicit.
3. **Kids confused with leaf pages and lost inheritance**: `writer/pdf_writer/mod.rs:456`
   — traverse leaves, materialize resources/boxes/rotation and rebuild Parent;
   reusing page IDs preserves destinations and annotation references (#653).
4. **Reduced catalog/pages and mis-serialized names**: `writer/pdf_writer/mod.rs:456`,
   `:606` and `:2401` — preserve dictionaries, binary strings, references and
   escaped names; update only entries controlled by the edit (#639).
5. **Encrypted input accepted without valid output**: `writer/pdf_writer/mod.rs:621`
   — reject Encrypt before copying bytes or invoking overlay (#654).
6. **Document flags distinct from WriterConfig**: `writer/build_identification.rs:89`
   — compression/xref come from the effective configuration (#639).
7. **FlateDecode over uncompressed xref**: `writer/pdf_writer/mod.rs:3753`
   — remove Filter when the xref bytes are not compressed (#655).
8. **Overlay documented as future**: rustdoc of the incremental APIs —
   compilable example of the real callback and metadata/failure policies described.
9. **Tests limited to empty pages**: `tests/issue_639_build_identification_test.rs`
   — independent fixtures with visible content, generations, inheritance, names,
   annotations, destinations, errors and successive updates; external oracle.

Limits: encrypted editing, sanitization of previous revisions, signature
permission validation nor semantic repair of tagging when substituting
content are not implemented. Preserving references does not imply those
guarantees. Rejecting incompatible legacy configurations avoids emitting
objects without a valid xref. The review covers the change and its
consumers, it does not certify the whole writer. Clippy
all-features/all-targets of semantic examples is not run: the prior finding
for that combination is out of scope and is not declared fixed.

## Test quality (Kripteia)

Real execution of the quality-review script on the writer and the final
regression: 199 tests / 12 writer files, score 96; 15 tests / 1 regression
file, score 100. Worst inherited scores: two `test_extract_font_references_*`
tests at 70 and three at 80 in `content_stream_utils.rs`, outside the diff.
The constant, diagnostic and unwrap warnings were inspected: the constants are
the independent contract/fixture and unwrap produces test failures, it does
not hide a product Result. The score does not replace RED/GREEN nor qpdf.

## Security analysis (Kripteia Security)

Both scans finish with `No security issues found.` The real logs sit next to
the report. Manual review: encryption guard before effects, dictionary
conversion with maximum depth 64, ID checked_add, binary preservation and
escaping of name delimiters. No network, unsafe, FFI nor secrets are added.
Static analysis does not demonstrate a global absence of vulnerabilities.

## Metrics

- Rust files reviewed: 15 (8 affected, the regression, and 6 producer/consumer modules).
- Findings closed: 9; open in scope: 0.
- Product files modified by the final review phase: 0; earlier corrections
  authorized and verified before this reconciliation.
- Pending local verifications: none within the stated scope.
- Remote CI and integration: pending; PR https://github.com/bzsanti/oxidizePdf/pull/656.
