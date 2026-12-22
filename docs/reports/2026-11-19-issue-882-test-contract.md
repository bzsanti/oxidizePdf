# Test contract for JBIG2 and CCITT (#882)

The contract divides into complete valid decoding, explicit rejection of
invalid data, identifiable normative recovery and a budget applied
throughout the operation. Each conformance vector or corpus must record
provenance, license, checksum, PDF/codec configuration, dimensions and expected
bytes/pixels. An empty or partial `Ok` result does not satisfy the contract.

## Public contract of `decode_stream_with_limit`

| ID | Input | Required result |
|---|---|---|
| API-01 | Valid JBIG2 page, exact output size | `Ok`, complete bitmap bytes, exact length from dimensions/stride. |
| API-02 | Same stream, limit smaller than the output | Limit error before building/returning the oversized output. |
| API-03 | Valid CCITT page, exact limit | `Ok`, complete CCITT samples with correct row padding and PDF polarity. |
| API-04 | CCITT/JBIG2 filters in a chain | Each phase respects the common budget; each filter's result is the next filter's input in PDF order. |
| API-05 | `DecodeParms` by name/array and document references | Parameters associated with the correct filter; invalid/circular references are an error. |
| API-06 | `JBIG2Globals` as a valid indirect PDF stream | Globals resolved/decoded once, limited and shared with the page. |
| API-07 | Malformed globals, absent when required or above the budget | Typed error; never ignore the global nor produce a partial image as success. |
| API-08 | Dimensions, segments, references or temporary memory exceed the limit | Resource error prior to the allocation that would exceed the limit. |
| API-09 | Truncated/malformed input or reserved segment | Explicit error except for recovery authorized by the standard, recorded as such. |
| API-10 | No complete image page | Error; do not synthesize `[0]` as a valid image. |

## JBIG2 — conformance test matrix

Each type requires a minimal positive syntax, valid variants, truncation per
field, out-of-range values and an exceeded budget. The cases are not considered
implemented by testing flag parsing alone.

| ID | T.88 requirement | Mandatory cases and oracle |
|---|---|---|
| JBG-01 | Segment header and organization | Sequential/random, long/short referred numbers, page association, indeterminate lengths, retention bits, EOF, exact payload boundaries. Normative vectors and differential oracle. |
| JBG-02 | Reference rules (§7.3.1) | Valid prior reference, nonexistent one, pointing to a future segment, prohibited type, invalid count, segment number wrap/width. Oracle: normative structural validation. |
| JBG-03 | Generic region (§6.2, §7.4.6; Amd. 2) | Arithmetic templates 0–3, adaptive pixels including the 12 AT pixels of EXTTEMPLATE, standalone file capability bit, typical prediction on/off, MMR, all dimensions and row termination. Fixtures separated per parameter. |
| JBG-04 | Generic refinement (§6.3, §7.4.7; types 40/42/43) | Reference/missing reference, templates, offsets, differing dimensions, immediate/intermediate/lossless. Compare the exact bitmap. |
| JBG-05 | Text region (§6.4, §7.4.3; types 4/6/7) | Arithmetic/Huffman, strip size, transposed, reference corner, combination op, all standard tables, OOB, refinement on/off, instance counts and placement. |
| JBG-06 | Symbol dictionary (§6.5, §7.4.2; type 0) | Arithmetic/Huffman, height classes, export flags, referred dictionaries, refinement/aggregate coding, number of symbols, malformed counts. Assert every bitmap and exported order. |
| JBG-07 | Halftone region (§6.6, §7.4.5; types 20/22/23) | MMR/arithmetic bit planes, skip bitmap, default pixel, grid dimensions/origin/vectors, pattern references, combination ops. Assert rendered pixels. |
| JBG-08 | Pattern dictionary (§6.7, §7.4.4; type 16) | MMR/arithmetic templates 0–3, pattern width/height, gray max, collective bitmap split and resource overflow. Assert each pattern. |
| JBG-09 | Huffman Annex B + custom table (§7.4.13; type 53) | B.1–B.15 exact values, OOB/low/high range escapes, custom table segment parse/use, invalid codes and table references. Normative vectors/differential. |
| JBG-10 | Arithmetic Annex A/E | IA, IAID, context reset/persistence, typical prediction, arithmetic termination and truncated input. Normative test vectors/differential. |
| JBG-11 | Pages and composition (§7.4.8–11, §8) | Page information must be the first page-associated segment in sequential and random-access streams; test profiles and comments before it, and a valid profile after it. Cover all combination operators, default pixel, dimensions, page numbering, stripes and unknown height, end-of-stripe/page/file semantics, multiple pages. Exact pixels/dimensions. |
| JBG-12 | Profiles and extensions (§7.4.12–15) | Type 52 syntactic validation; type 62 single/multi-byte comments require complete name/value pairs and the extra final terminator, including a regression where an odd terminator count alone is insufficient. Cover supported extensions including color extension where required by T.88 08/2018; unsupported/reserved IDs rejected rather than silently skipped. |
| JBG-13 | PDF embedding / globals | Headerless page stream + shared globals, global-reference ordering, reuse across pages, DecodeParms reference resolution and malformed global handling. Compare with an independent PDF renderer. |
| JBG-14 | Limits | Input, output, width, height, bitmap bytes, symbols, text instances, segment count/size, references, Huffman tables, arithmetic contexts, page/stripe growth, globals and work budget. Test exact limit and one over. |
| JBG-15 | Recovery/error contract | Strict malformed vectors fail; only specifically permitted compatibility repairs succeed and emit typed diagnostics. No zero page or partial-page success on ordinary error. |

Support for the type-54 palette segment (T.88 Amendment 3, §7.4.16) is
verified separately: RGB/sRGB/Adobe RGB spaces, 8/16/32-bit
components, exact lengths, reserved flags, an extensible flag chain with no
format cap, truncation and the work budget (exact limit and one below).
Its presence alone does not imply full color support. Immediate generic
regions with `COLEXTFLAG` accept palette IDs. Immediate text regions decode the T.45 section
under budget and assign color and coverage to each instance; the public cases of the default palette,
a referenced palette 54 and four Annex H instances (one refined) pass, contrasted
with the normative positions and the Poppler bitmap, plus an internal
two-color composition test. An external color
decoder and the intermediate regions inside JBG-12 remain pending.

## CCITT — conformance test matrix

| ID | PDF/T.4/T.6 requirement | Mandatory cases and oracle |
|---|---|---|
| CCF-01 | Group 3 1D | Complete white/black terminating and makeup tables, long runs, zero runs, alternating colors, EOL/EOB, byte alignment, row count and trailing bits. Compare expected row pixels. |
| CCF-02 | Group 3 2D | Pass, horizontal, vertical offsets ±0–3, reference-line changes, mixed 1D/2D tags, first-row 1D requirement and equivalent decoding for all positive PDF `K` values, EOL/EOB, malformed modes, T.4 uncompressed extension and exit tag. Verify exact row-boundary termination before EOL, reset the next row's starting color, and reject codes whose pixels cross a Group 3 row. Compare exact rows. |
| CCF-03 | Group 4 | Pass/horizontal/vertical coding, reference rows, exact 24-bit EOFB, zero pad bits after EOFB, row termination, all-black/all-white and mixed rows, T.6 uncompressed mode including row crossing. No copying or padding compressed input. |
| CCF-04 | PDF DecodeParms | K, Columns, Rows, EndOfLine, EncodedByteAlign, EndOfBlock, BlackIs1 and DamagedRowsBeforeError valid/missing/wrong type/out-of-range. Damaged-row recovery requires `EndOfLine=true`, `K≥0`, next-EOL resynchronization, previous-good-row substitution or white after damage, and a bounded number of recovered rows; verify the next 2D row's reference, byte-aligned EOL and RTC after damage. Include EOD before declared `Rows` with `EndOfBlock=false`, `Rows=0` ending at EOD and zero-only fill between rows when `EncodedByteAlign=true`. Invalid values error, not clamp. |
| CCF-05 | Bounds | Checked row-stride/height multiplication, output/intermediate budget, dimensions, input exhaustion and damaged-row budget. Include EOB overriding `Rows` and charge allocation/work for rows actually decoded rather than the maximum output allowance; final zero fill must not charge another row. Exact boundary and one over. |
| CCF-06 | Filter composition | CCITT as one filter and in filter arrays, correct DecodeParms index, output polarity/packing preserved. |

## Oracles and execution

- Main normative sources: ITU-T T.88 08/2018 and PDF Reference 1.7; for CCITT,
  the references cited by PDF Reference (T.4/T.6) and the PDF parameters.
- Independent oracles: `pdftoppm`/Poppler for conformance PDF pages;
  an independent Rust decoder only after verifying its source, coverage,
  license and bounds safety. Compare bitmap bytes after
  normalizing stride/polarity per contract.
- The initial RED phase is implemented in unit tests: API-01/02/03 and
  reserved/truncated-segment cases; the expected result is a current failure. The
  T.88 fixtures of each row are integrated together with their codec before starting
  that increment and are never replaced with random data and `is_ok() || is_err()`.
- A globally green `cargo test` is not accepted as a substitute for the matrix; each row
  keeps its test, oracle and execution evidence.
- In the temporary trial `F01_200_TT9/TT10`, adding a valid EOF
  segment to copies allows comparing the exact bitmap with the delivered BMP and with
  `jbig2dec` 0.20. Both match (1728 × 2339); TT10 raises a termination
  warning in `jbig2dec`. The corpus license still must be
  verified before incorporating fixtures into the repository.
