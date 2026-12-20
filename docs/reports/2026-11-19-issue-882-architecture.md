# Architecture decision — JBIG2 and CCITT (#882)

## Decision

The JBIG2 decoders already present in the project are kept as the source of
the algorithms, but a strict, bounded path with its own interfaces is added.
The bounded API must not call `decode_jbig2` nor `decode_ccitt`, because both
current paths can allocate without sharing the limit received by
`decode_stream_with_limit`. Do not integrate `hayro-jbig2 0.3.0` directly:
it bounds each bitmap by dimension, but does not accept an accumulated budget for
its internal allocations and its output is bilevel; the color-extension flag
is parsed and discarded. This does not satisfy the memory contract nor the
agreed T.88 coverage.

The implementation is split into boundaries already testable by contract:

1. `DecodeBudget`: single owner of the per-decoding budget, with checked
   charges for input, output, dimensions/pixels, temporary memory, work,
   segments and references. Every dynamic allocation of the strict path goes
   through a fallible reservation before initializing memory.
2. JBIG2 parser: header/body reading with checked lengths and offsets;
   no silently skipping reserved segments, truncated data or leftover
   bytes.
3. Document manager: references, segment order, globals, pages,
   stripes and retention. It produces decoded segments or an error; it never
   turns failures into a successful partial page.
4. Decoders by class: entropy Huffman, arithmetic and MMR; generic
   regions/refinement, symbols/text and patterns/halftone. Each decoder
   receives the same budget and a bounded view of its inputs.
5. Compositor: reserves dimensions and growth before combining regions;
   represents bilevel pixels and any lossless color extension.
6. PDF adapters: select parameters per filter, resolve `/JBIG2Globals`
   through the document and apply the PDF polarity/output, without enlarging
   the budget across globals, filters of a chain and the page.
7. Strict CCITT: bit reader, T.4/T.6 modes, row reference and packed
   writer as separate components; it avoids the 2D→1D fallback and bounds
   output and working rows before reserving.

## SOLID application

- **SRP:** framing, segment semantics, codec, composition and PDF integration
  have separate responsibilities and independent error contracts.
- **OCP:** new types/modes are added to the explicit dispatch and to the test
  matrix; unknown/reserved ones fail instead of being discarded.
- **LSP:** the Huffman/arithmetic/MMR and region decoders share
  explicit preconditions (bounded input, budget and typed error), without
  a fallback that changes the requested mode.
- **ISP:** the codecs receive only the read, reservation and reference
  operations they need; they do not access the `PdfDocument` nor all segments.
- **DIP:** the PDF adapter depends on the internal decoding and budget
  interfaces, not on concrete allocations or parsers; the oracles stay only
  in tests.

## Implementation order

1. Fix structural errors and establish the shared budget.
2. Implement bounded adapters of already verified primitives and keep
   RED tests for every normative gap.
3. Complete JBIG2 including all rows JBG-01..15; types 52/54/62,
   color, Huffman tables, refinement and the profile cannot remain ignored.
4. Complete CCITT Group 3 1D/2D and Group 4, with T.4/T.6 and PDF parameters.
5. Resolve globals and filter chains against the same limit.
6. Close the matrix with normative vectors and differential oracles.

## Scope risk

The `JBIG2Decode` output in PDF is monochrome, while T.88 includes the
color extension. The internal engine must preserve such a representation to
meet the full agreed scope; the PDF adapter separately validates its
monochrome profile. JPX/JPEG 2000 also remains undecoded in the current
dispatch and is registered as a separate image finding until a
later decision widens the scope.
