# #666 — first TDD increment of text contracts

Issue: #666 — test(text): build normative encoding and glyph-spacing contract batteries — https://github.com/bzsanti/oxidizePdf/issues/666

State: partial implementation, deliberate RED phase. The issue remains open.
Full plan: [matrix and TDD sequence](../plans/2026-10-01-issue-666-text-contracts-tdd.md).
Evidence: [directory](2026-10-01-issue-666-evidence/).

## Implemented scope

21 public tests (7 encoding, 14 spacing), a PDF helper, an offline generator,
six external 256-position tables with provenance, licenses and SHA256,
and a 46-row coverage manifest. The tables are not generated from the decoder.
Standard/MacRoman/WinAnsi cross-checked with 229 rows of PDF 32000-1 annex D.2;
581 assigned codes exercised through real extraction, without trim nor normalization.
MacExpert/Symbol/Zapf have prepared references, not validated conformity.
Undefined positions are recorded in the tables; their extraction contract remains
pending.

Spacing: 216 combinations (9 scenarios × 12 Latin Standard14 fonts × 2 modes),
damaged Type0 controls and three horizontal scales. Differences/ToUnicode precedence,
Unicode sequences, surrogate pairs, combining marks, literal/hexadecimal strings.
Symbol/Zapf coverage is not attributed to the twelve Latin fonts.

## Reproducible comparison

The same new files applied over three isolated clones, with no production changes:

| Revision | SHA | Tests passing | Tests failing |
| --- | --- | ---: | ---: |
| develop | 48d8b8f8bbf08b2976fd739e6c2462c9552a3cc6 | 16 | 5 |
| PR #664 | 70f28714e2ef7115c0f0898d47a3af6cae3de953 | 16 | 5 |
| PR #665 | c7031f7645d947de03264485c8e38c4452feebe3 | 15 | 6 |

```sh
cargo test --locked --offline -p oxidize-pdf \
  --test text_encoding_contract_test --test text_spacing_contract_test \
  --no-fail-fast -- --nocapture
```

All three commands exit with 101 due to contract assertions; zero ignored tests.
They are not compilation errors nor fixtures the parser cannot open.

| Contract | develop | #664 | #665 |
| --- | ---: | ---: | ---: |
| StandardEncoding, discrepancies / 149 | 47 | 47 | 47 |
| WinAnsiEncoding, discrepancies / 224 | 8 | 8 | 8 |
| MacRomanEncoding, discrepancies / 208 | 76 | 1 | 76 |
| Lenient recovery of damaged Type0 | fails | fails | passes |
| Preserve spaces with simple fonts without Widths | passes | passes | fails in 24 cases |
| Do not activate unknown recovery in strict | passes | passes | fails |
| TJ geometry with Tz | fails | fails | fails |

#664 keeps currency 0xDB interpreted as Euro. WinAnsi loses bullet at 0x7F,
replaces five bullet positions with U+FFFD and turns curved quotes 0x93/94 into
straight ones. The geometry expects B.x=104 and 116 for Tz=50 and 200; it gets
105.5 and 113. The Tz=100 case passes. The Tr change prevents a legitimate
fusion of fragments from hiding B's origin and does not modify its position.

## Mutation discrimination

In a copy of #665 only the explicit-space guard was disabled
(`!has_explicit_space` → `false && !has_explicit_space`). The new no-space test
reaches the fallback with three glyphs and two adjustments and fails: it expects
`1 0 1`, it gets `101`. The PR's original test
`corrupt_descendant_fonts_without_explicit_spaces` still passes with that same
mutation. The new test passes over #665 without mutation. This proves a concrete
sensitivity difference; it is not equivalent to a global mutation score.

Independent infrastructure mutation: changing 0xDB from currency to Euro in the
TSV without changing its hash makes the integrity control fail; restoring it
makes it pass. This control detects oracle changes, it does not substitute the
semantic comparison. RED/GREEN logs and the original test are preserved in
evidence.

## Infrastructure validation

- Offline regeneration: six TSVs and provenance.json identical byte for byte.
- The local `.gitattributes` pins LF in the TSV to avoid differing hashes via
  autocrlf; `git check-attr eol` confirms `lf`. CI has not been run on Windows.
- Six representative PDFs pass `qpdf --check`, exit 0. This validates syntax,
  not the correctness of a font: the wrong-type descendant is intentional.
- Focused Clippy with `--locked --offline` and `-D warnings`: exit 0.
- rustfmt of the three Rust files: exit 0. No dependencies have been changed.
- `git diff --exit-code -- oxidize-pdf-core/src Cargo.toml Cargo.lock` in the base clone:
  exit 0; the runs contain no product corrections.

## Test quality (Kripteia)

Real output: Overall Score 90, Tests 21, Files 2; encodings 91, spacing 90.
Worst-scored: `declared_zero_widths_allow_uniform_advances`, 80 due to
setup/assert ratio and an indirect call. The missing-production-call warning
does not correctly identify the helper: it invokes the real PdfReader and
TextExtractor. The constant values are deliberate independent expectations.
The assertions and guards were reviewed manually; the mutation above adds
evidence that the static score alone does not provide.

## Security (Kripteia Security)

Real output: `No security issues found.` Scope: the three Rust files and the new
Python generator in the review directory. It does not constitute an audit of the
complete parser. The generator works on local files, it does not download nor
execute font code. The URLs, hashes and licenses of external references are
recorded. No additional confirmed defects were identified in this increment's
harness.

## Pending items and constraints

The full matrix is not implemented: embedded fonts, Type3, CJK CMaps, vertical,
complete scripts, document strings, the rest of geometry/boundaries, additional
mutations, the differential corpus and CI remain pending. The full workspace has
not been run nor metrics recalibrated; the new suites are still in RED.
MacRoman and recovery are fixed under #662/#663. The StandardEncoding, WinAnsi
and TJ-scale fixes stay blocked until appropriate open issues are
created/linked; owner bzsanti/Codex. #666 authorizes their characterization, it
does not substitute those issues.

The new files were copied into the original workspace for review; the tests ran
on clones of the exact revisions, not over its pre-existing WIP. No commits,
push, merges nor review publication. Next step: continue T1 with the undefined
position contracts and the pending precedence controls, and T2 with the
remaining simple fonts before declaring the matrix covered.
