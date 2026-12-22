# TDD plan — complete, bounded decoding of JBIG2 and CCITT (#882)

Issue: #882 — Support bounded CCITT and JBIG2 stream decoding — https://github.com/bzsanti/oxidizePdf/issues/882

Continuation 2026-11-23, JBG-07/two-plane HSKIP: a new fixture combines three
rectangular MMR patterns, two arithmetic planes and a grid with one skipped
cell and another visible. T.88 §6.6.5.1 omits the first one; the XOR
reconstruction selects the diagonal pattern of 2×3. The bounded path and
`jbig2dec` 0.20 produce rows `80 40 80`; the PDF filter returns `7f bf 7f`
with limit 3 and rejects 2. Poppler 24.02.0 leaves the page blank because of
its known `HSKIP` computation; its output is not a positive oracle. The
generator, PDF and hashes are in `provenance.json`. JBG-07 remains partial
for more geometries, planes and variants.

Continuation 2026-11-23, JBG-07/mixed HSKIP: an arithmetic grid of two cells
and two patterns skips the cell at x=-1 and decodes the black pattern at x=0.
The stream `arithmetic-halftone-skip-mixed-page.jb2` reproduces P4 1×1 `0x80`
with `jbig2dec` 0.20. The bounded PDF filter returns `0x7f`; Poppler 24.02.0
leaves the page blank because of its `HSKIP` computation, although it reports
no error. `qpdf --check` accepts the PDF. The public contract also checks
Output 1/0. The hashes, the generator and the configuration are in
`provenance.json`. The three previous fixtures from the same generator keep
their hashes after regeneration. The JBG-07 matrix remains partial for other
patterns, grids and planes.

Continuation 2026-11-23, JBG-07/JBG-14: if `HENABLESKIP` leaves every grid
cell outside the region, the arithmetic path no longer reserves unnecessary
planes, indices or MQ contexts. It still checks MQ termination and returns
the initial bitmap. A RED/GREEN test pins the allocation boundary at
258/259 bytes for two patterns and two discarded cells; a truncated
termination fails. The halftone matrix remains partial.

Continuation 2026-11-23, CCF-05: the fixed 64 MiB input limit and the fixed
256 MiB output cap were removed from the bounded CCITT paths. The default
limits keep those values; larger configured budgets are now honored. A
RED/GREEN test decodes one T.6 row from a 64 MiB + 1 byte stream with a
sufficient budget and checks that the compatibility API keeps its earlier
rejection. The CCF-05 matrix remains partial for the other boundaries and
dimensions.

Continuation 2026-11-23, JBG-04/TT8: `probe_t88_colour_oracle.py` normalizes
the T.45 section of the official ZIP from direct RGB triples to five IDs and a
type-54 palette, after repairing IAEX/references/flags/EOF. The bounded path
now passes NCOMP/COMPLEN and fails at `RefineFlag=-3806`. A colorless variant
with identical text entropy also fails in `jbig2dec` 0.20 with
`reference image dimensions negative`. The TT8 BMP is not a positive oracle
for coloured text; the probe and the hashes remain in the audit.

Continuation 2026-11-23, CCF-03/T.6 uncompressed: [T.6 §2.3.1](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.6-198811-I%21%21PDF-E&lang=e&type=items)
concatenates the last pixels of one row with the first of the next.
A table-4 vector with five whites spans three rows of two pixels; another exit
code with four whites spans four rows of one pixel. The second one failed in
RED because the final fill bit stopped the loop before emitting the pending
pixels. The path now waits until that state is drained. Additionally, with
`EndOfBlock=false` and `Rows=4`, PDF 1.7 §3.3.5 allows stopping after four
rows even though the uncompressed code contains the fifth; the decoder no
longer requires the exit code at that cut. `Rows=0`, truncation and the output
limit are tested separately. `oxiarc-tiff` 0.4.2 declares uncompressed-mode
support, but its decoder rejects a code that exceeds the row width; it is not
usable as a differential oracle for this crossing. The vectors are normative,
derived from the table, without attributing independent agreement to them.

Continuation 2026-11-23, JBG-02/JBG-04/Work: symbol import walks the
references twice and clones the exported symbols; Huffman table selection
walks the references again. Those traversals now reserve Work before running.
The two-reference RED/GREEN regression pins the boundaries 3/4 for symbols and
1/2 for tables; the one-real-symbol contract adjusted its 471/472 boundary to
475/476. All 71 public JBIG2 contracts pass. Indexed intermediate color
support remains pending: its refinement requires verifiable semantics of
color propagation.

Continuation 2026-11-23, CCF-01/02/04: the original libtiff generator
now includes six additional widths (128, 256, 511, 1728, 1729, 2048).
The fixture reproduced with libtiff 4.5.1 contains 110 strips of 12 rows:
44 Group 3 1D, 44 mixed Group 3 and 22 Group 4. The differential test
`group3_and_group4_match_libtiff_across_widths_and_row_patterns` passes for
all widths and existing parameter combinations. The fixture's new SHA-256 is
`feaea74ca71199120bea8e74b01c9788b95aeea1520ea4a084cf5a6a7ea539bb`.
CCITT coverage remains partial for other variants and errors.

Continuation 2026-11-23, CCF-01/02/04: eight additional widths (20, 24,
48, 129, 255, 257, 1024 and 4096) bring the libtiff corpus to 150 strips of
12 rows: 60 Group 3 1D, 60 mixed Group 3 and 30 Group 4. The test
`group3_and_group4_match_libtiff_across_widths_and_row_patterns` passes with
the new cases. Fixture SHA-256:
`72a4550826aef9b57370a543d28407da73475f4fb6c513a984e779a6fba5e756`.
The matrix keeps a partial state for the modes and errors that still lack
independent oracles.

## Current state and handoff — 2026-11-22

Continuation 2026-11-23, JBG-04/color/TT8: after re-encoding IAEX and repairing
metadata in a temporary copy, the parser reaches the T.45 section of the text
and rejects `NCOMP=3`. T.88 §6.4.12.2 requires `NCOMP=1`, `COMPLEN=1` for the
palette IDs of JBIG2 text. TT8 is not a positive oracle of the normative
extension; a conformant external chromatic stream is missing. The validation
stays strict.

Continuation 2026-11-23, JBG-02/JBG-03/TT7: the repair script admits the
extended-template case. It fixes IAEX, reference, retention and EOF, and
activates standalone bit 2 required for 12 AT. Stream SHA-256
`b8cc3c15fd7c1f15b979b9ccb83d27616028f1bfe300363043c1d4bfff5868a2`
produces 448 bytes identical between `decode_file` and the ZIP's BMP after
inverting rows. `jbig2dec` 0.20 rejects 12 AT as NYI; only one external
oracle remains and the data license is still unverified.

Continuation 2026-11-23, JBG-02/TT5: after fixing IAEX and the references
in a temporary copy, the second dictionary remains invalid: the refinement's
RA1 is at `(0,0)`, the current pixel that T.88 §6.3.5.3 forbids.
`decode_file` rejects it and `jbig2dec` 0.20 reports that the adaptive pixel
is out of the field. Re-encoding with RA1 `(-1,-1)` reveals another omission:
the refinement branch of `Jbig2ENC.cpp` has the `IADW` OOB emission commented
out; `jbig2dec` warns that the class end is missing and `decode_file`
rejects excessive symbols. Temporarily enabling that emission changes two
MQ bytes but does not resolve the differential failure. The decoder is not
modified; aggregation/entropy must be traced and a conformant vector built.

Continuation 2026-11-23, JBG-02/repaired TT3 and TT4: a reproducible script
(`repair_t88_symbol_oracles.py`) transforms both files of the official ZIP
without incorporating bytes foreign to the repository. It fixes IAEX
`[0,3]`, dictionary retention, text reference and EOF. Streams SHA-256
`e43a4b52708eb0b8fe8e4bdbfaddf80c5c4995d3b863341b6f547025003d77a9`
and `23d7d6cc8d6e9969c5eb482755c7b0e6a081e0e3d421a9025a8bf7dff5e13032`
produce 64×56/448 bytes identical among `decode_file`, `jbig2dec` 0.20 and
their BMPs from the package after ordering the rows. `jbig2dec` warns about
MQ termination; the data license was not verified. Other height classes,
refinement/aggregation and normative oracles remain before closing JBG-02.

Continuation 2026-11-23, JBG-02/IAEX: audit of TT3/TT4/TT5/TT7, TT6
and TT8 from the official T.88 ZIP. The dictionaries declare 2–3 new/exported
symbols and use the arithmetic branch without refinement;
`Jbig2ENC.cpp` encodes only two zero IAEX runs and terminates MQ. T.88 §6.5.10
requires the runs to cover all symbols. The sample decoder reads
those values without applying them; `jbig2dec` produces for TT3 a PBM different
from the ZIP's BMP. The relationship between source and files is inferred from
the headers of the same package, without a bit-by-bit trace. These files are
not positive exportation oracles. The symbol dictionary row remains partial;
conformant vectors of more height classes and refinement/aggregation are
needed.

Continuation 2026-11-23, CCF-06/document API: indirect scalar values inside
`DecodeParms` (e.g. `Columns` and `EndOfBlock`) reached the CCITT decoder
unresolved. The test failed in RED with “Columns must be an
integer”; now `PdfDocument` resolves the references of recognized parameters
before the filter and keeps the rejection of cycles/invalid types.
The one-row T.4 strip decodes `ff` with Output 1; Output 0 fails.
Direct parameters on the path without a document keep their contract.

Continuation 2026-11-23, JBG-07/fractional MMR grid: the 3×2 grid
`101/010` with origin `(256,256)` and vectors `(384,128)` over a 5×4 page
produces native bitmap `08,40,10,00` and PDF samples `f7,bf,ef,ff`.
Poppler 24.02.0 and `jbig2dec` 0.20 agree; the public contract verifies
both outputs and Output 3 fails/4 passes. Fixture and hashes in `provenance.json`.
JBG-07 remains partial for skip and other combinations of planes and vectors.

Continuation 2026-11-23, JBG-07/rotated MMR grid: the 3×2 grid
`101/010` with fixed origin `(512,512)` and vectors `(0,256)/(256,0)` over a
4×3 page produces raster `20,10,20` and PDF samples `df,ef,df`.
Poppler 24.02.0 and `jbig2dec` 0.20 agree; `qpdf --check` accepts the PDF.
The public contract verifies both outputs and Output 2 fails/3 passes. The
fixture and hashes are in `provenance.json`. JBG-07 remains partial for
skip, fractional vectors and the remaining combinations of planes.

Continuation 2026-11-23, JBG-07/offset MMR grid: a variant of the 3×2
grid uses fixed origin `(256,256)` over a 4×3 page. Poppler 24.02.0
extracts samples `ff,af,df` and `jbig2dec` 0.20 native bitmap `00,50,20`;
the public path matches both and pins Output 2 fails/3 passes. The
fixture, PDF and oracle hashes are in `provenance.json`. The generator's
original mode keeps its hash. JBG-07 remains partial for other
offsets, vectors, skip and plane combinations. In CCF-03, a temporary
PDF with the T.6 row-crossing strip was rejected by Poppler with
`Bad two dim code`; its partial output does not count as a positive oracle.

Continuation 2026-11-23, CCF-06/predictor: `lzw-predictor-ccitt.pdf` places
a PNG predictor 15 in LZW's `DecodeParms[0]` and the CCITT parameters
in `DecodeParms[1]`. LZW delivers `00 98`; the predictor leaves `98` for an
8×1 white T.4 row. `qpdf --check` passes and Poppler 24.02.0 extracts a PNG
with scanline `00 ff`; the bounded path returns `0xff` with limit 2 and fails
with 1. The PDF and PNG have hashes in `provenance.json`; the earlier
strings keep their hashes. CCF-06 remains partial for other orders and
predictors.

Continuation 2026-11-23, JBG-13/API-05-06/indirect `Filter`: a new
variant of the two-image PDF places `/FlateDecode` in object 11 and
refers to it from the global stream 9; the PNG `DecodeParms` stay in 10.
`qpdf --check` passes and Poppler 24.02.0 extracts `bf` and `5f,bf`. The Rust
path failed in RED with `invalid JBIG2Globals Filter type`.
`PdfDocument` now resolves `Filter` names and arrays in both normal and
global streams, including indirect array elements, rejecting
cycles and wrong types. The earlier PDF with a direct name keeps its
hash. JBG-13 and API-05 remain partial for the other variants.

Continuation 2026-11-23, API-05/indirect null `DecodeParms`: a PDF
document can indirectly refer to a valid `null` value to indicate the
absence of parameters. `resolve_decode_parms_entry` rejected that case
although it accepted a direct `null`. A RED test with a single filter and
another null entry inside an array of two filters reproduced the gap;
the helper now accepts the resolved `null`. Both paths produce `0x98` and
keep the output limits. Normative reference: PDF Reference 1.7
§3.3.7. API-05 remains partial for the remaining combinations.

Continuation 2026-11-23, JBG-13/API-05-06/filtered globals: a variant
of the two-image PDF shares global stream 9, compressed with Flate
and a PNG predictor whose `DecodeParms` live in indirect object 10.
Poppler 24.02.0 extracts the same samples `bf` and `5f,bf`, and `qpdf --check`
passes. A RED test showed that `PdfDocument` resolved the reference to the
global stream but passed its internal `DecodeParms` unresolved to the filter.
`resolve_jbig2_globals` now resolves those parameters with the same helper
used for normal streams. The public test opens the PDF and verifies both
XObjects and the intermediate limit 22 fails/23 passes. The generator keeps
the previous PDF byte for byte. JBG-13 remains partial for more combinations.

Continuation 2026-11-23, CCF-06/ASCII85+LZW: two orders of
three filters were added, `ASCII85Decode→LZWDecode→CCITTFaxDecode` and the
inverse, with the CCITT `DecodeParms` at index 2. An original encoder of
9-bit LZW codes (Clear, literal, EOD) allows reproducing both PDFs. `qpdf --check`
accepts them and Poppler 24.02.0 extracts an 8×1 white row (`00 ff` in PNG)
from both; the hashes are recorded in `provenance.json`. The public path produces
`0xff` with intermediate limit 4 and fails with 3. The four PDFs of the
earlier strings keep their hashes. CCF-06 remains partial for other
combinations and predictors.

Continuation 2026-11-23, JBG-01/JBG-02/JBG-11/JBG-14/reuse: a
variant of the two-page file uses a single global MMR pattern dictionary
(association 0), referenced by halftone regions of both pages.
The sequential and random-access organizations produce the same two PBM P4s
as `jbig2dec` 0.20 (SHA-256
`4e9b421a782d7564df01e1f29635435771817b87b713b9466e859183fe19fcb3`).
`max_references=1` fails and 2 passes; removing the global retention after
page 1 makes the page-2 reference fail explicitly. The generator's earlier
files reproduce byte for byte. More
reference combinations and PDF `JBIG2Globals` semantics remain to be covered.
65 public JBIG2 contracts pass, along with format, Clippy with `-D warnings`
and `git diff --check`.

Continuation 2026-11-23, JBG-01/JBG-11/JBG-14: a project-owned generator creates
the same two-page JBIG2 file in sequential and random-access
organization. Page 1 has a 2×1 MMR generic bitmap `0x40`; page 2,
3×2 `0xa0,0x40`. `jbig2dec` 0.20 produces the same concatenated PBM P4 in
both organizations (SHA-256
`4e9b421a782d7564df01e1f29635435771817b87b713b9466e859183fe19fcb3`).
The public contract verifies order, dimensions, pixels and exact cumulative
limits Output 3, Pages 2 and Segments 7, with errors one step
below. The matrix remains partial for more organizations, relations and
normative variants. 64 public JBIG2 contracts pass, along with format, Clippy
with `-D warnings` and `git diff --check`.

Continuation 2026-11-23, JBG-07/two MMR planes in a 3×2 grid: Group 4 planes
with rows `101/010` and `001/000` reconstruct Gray/XOR indices `[3,0,2]`
and `[0,3,0]`; only pattern 3 is black. Poppler 24.02.0 and `jbig2dec`
0.20 agree on P4 `0x80,0x40`; the public path returns those bytes and
PDF samples `0x7f,0xbf`. The strip, stream, PDF and oracle hashes are in
`provenance.json`. JBG-07 remains partial for skip, geometries and other
plane variants. 63 public JBIG2 contracts pass, along with format, Clippy
with `-D warnings` and `git diff --check`.

Continuation 2026-11-23, JBG-07/MMR grid 3×2: libtiff encodes two rows
`101` and `010` in one Group 4 strip, with 1×1 white/black patterns. The new
JBIG2 stream has SHA-256
`1f27b0428bca9ba5eee805b0f905b9208fa216b65f34deba9408c043b7f834bf`.
`qpdf --check` accepts the PDF; Poppler 24.02.0 and `jbig2dec` 0.20 agree
on the 3×2 P4 raster `0xa0,0x40`. The public contract obtains those bytes and
PDF samples `0x5f,0xbf`, with output limit 1 rejected and 2 accepted.
The five previous modes of the generator keep their stream hashes.
62 public JBIG2 contracts pass, along with format, Clippy with `-D warnings`
and `git diff --check`. JBG-07 remains partial for the remaining geometries
and variants.

Continuation 2026-11-23, JBG-11/color of binary regions: the color-capable
page path rejected immediate binary halftone, text and refinement
despite using `REPLACE`. The black-on-transparent composition that already
worked for generic regions was extended. One RED/GREEN test with a 2×1 MMR
halftone produces coverage `[false,true]`; Huffman text 6×6 matches the
reference Poppler raster after inverting the PDF polarity; 1×1 auxiliary
refinement keeps the black pixel. The generator reproduces the colorable
halftone stream (SHA-256
`b225f4f35c25bf03b461094d53563312d05f7783e6209ac671d8232f3404cbc9`),
`qpdf --check` passes and Poppler 24.02.0 extracts samples `0xbf`. `jbig2dec`
0.20 rejects the page with the color bit as NYI, so it is not a chromatic
oracle here. 61 public JBIG2 contracts and 6971/6974 library tests (3 ignored)
pass, along with format, Clippy with `-D warnings` and
`git diff --check`. The same contracts additionally check the immediate/lossless
type pairs 22/23, 6/7 and 42/43 with identical masks. JBG-11
remains partial for the remaining operators and variants. For halftone type 22,
the generator creates another PDF (SHA-256
`a7ed15891ebd42be7376f525767fb6ed1b2355222930aaba21771c979fb8e134`):
`qpdf --check` passes and Poppler extracts a PNG identical to type 23.

Continuation 2026-11-23, JBG-14/API-08: a public contract confirms that
an empty colored 2×1 page returns two indices and two coverage marks,
with a ten-byte output: `max_output_bytes=9` fails as `Output` and 10 passes.
58 public JBIG2 contracts pass. This boundary checks the color output
from `decode_embedded`; other dimensions and resources for JBG-14 are
missing.

Continuation 2026-11-23, CCF-06/Flate: a public three-filter contract
verifies `Flate → ASCIIHex → CCITT` and `ASCIIHex → Flate → CCITT` with the CCITT
parameters at index 2 and an exact/one-less intermediate limit. The PDF
generator creates both orders; `qpdf --check` accepts them and Poppler 24.02.0
extracts an 8×1 one-bit PNG with a white scanline `00 ff` in both, matching
the bounded output `0xff`. The generator's earlier PDFs keep their hashes.
The 12 focused CCITT filter tests pass, along with format, Clippy with
`-D warnings` and `git diff --check`. CCF-06 remains partial for the other
filters and orders.

Continuation 2026-11-23, JBG-14/colored page: `render` initialized an
index vector and a coverage vector without charging Work for those traversals.
A RED/GREEN test for an empty 2×1 page pins 3 fails/4 passes. Two units per
pixel are reserved before creating both vectors. The 60 focused tests of the
bounded decoder and 57 public JBIG2 contracts pass. JBG-14 continues
partial for other paths and limits.

Continuation 2026-11-23, JBG-14/T.45 color section: a 16-byte section with an
extended run of zero length charged only three Work units. The RED/GREEN test
pins the cost of 16 bytes read plus one expanded ID: 16 fails and 17 passes.
The 3 focused color-section tests, the 57 public JBIG2 contracts and
6969/6972 library tests (3 ignored) pass. Format, Clippy with `-D warnings`
and `git diff --check` pass. JBG-14 remains partial for other traversals.

Continuation 2026-11-23, JBG-14/palette 54 header: reading the six bytes of
dimensions and count consumed no Work. One test failed in RED with limit 9
for a ten-byte palette and passes after charging those six bytes: 9 fails and
10 passes. The U16/U32 palette boundaries are now 12/13 and 18/19; the long
flags chain has boundary 18/19. The 5 focused palette tests and 57 public
JBIG2 contracts pass. JBG-14 remains partial.

Continuation 2026-11-23, JBG-14/palette 54: the path loaded Work per RGB
component, but decoding `U16` and `U32` reads two or four bytes per component.
An initial RED/GREEN test fixed limits 6/7 for 16 bits and 12/13 for 32
bits, including the flags byte; the later header correction shifted these
boundaries. The full payload is reserved before creating the palette.
The 4 focused tests, 57 public JBIG2 contracts and
6967/6970 library tests (3 ignored) pass. JBG-14 remains partial for other
traversals. Format, Clippy with `-D warnings` and `git diff --check` pass.

Continuation 2026-11-23, JBG-12/text color: the public contract of the
referred palette 54 now verifies RGB with 8, 16 and 32-bit components;
the path respectively keeps `U8`, `U16` and `U32` in `PagePixels::Color`.
Another public case rejects `COLEXTFLAG=1` with the external OR operator, a
requirement of T.88 Amendment 3 §7.4.1.5. 57 public JBIG2 contracts pass. Color
composition of intermediate text and an external color oracle remain
pending. Format, Clippy with `-D warnings` and `git diff --check` pass.

Continuation 2026-11-23, JBG-07/MMR grid 2×2: the libtiff generator encodes
two different rows, `01` and `10`, and the same pair of 1×1 patterns is placed
on a 2×2 page. `qpdf --check` passes; Poppler 24.02.0 and `jbig2dec` 0.20
extract a P4 with raster `0x40,0x80`. The public contract obtains those two
bytes via `decode_embedded` and the PDF samples `0xbf,0x7f`. 57 contracts
JBIG2 pass, along with format, Clippy with `-D warnings` and `git diff --check`.
The generator reproduces the previous fixtures byte for byte. JBG-07 remains
partial for larger geometries and other variants.

Continuation 2026-11-23, JBG-07/three MMR planes: the libtiff generator creates
eight 1×1 patterns, all white except index 5, and three planes encoded
`01,01,01`. The XOR reconstruction selects index 5 only in the second
cell. `qpdf --check` accepts the PDF; Poppler 24.02.0 and `jbig2dec` 0.20
extract P4 2×1 `0x40`, same as `decode_embedded`. 56 public JBIG2
contracts pass. Other geometries, indices and plane variants remain
pending; the JBG-07 row stays partial. Format, Clippy with
`-D warnings` and `git diff --check` pass; the previous fixtures regenerate
with their hashes intact.

Continuation 2026-11-23, JBG-07/API-09: the MMR halftone decoder accepted
bytes after the last plane and the single-pattern path accepted
data despite having zero planes. T.88 §6.6.5 defines HBPP as
`ceil(log2(HNUMPATS))` and Annex C.5 decodes exactly HBPP planes.
Two regressions failed in RED and pass by requiring that the MMR or
zero-plane path consumes the whole body. The public contract also inserts a
byte after the EOFB of a valid MMR plane and gets `InvalidData`. The 13
module tests, 55 public JBIG2 contracts and 6966/6969 library tests
(3 ignored) pass. The halftone matrix remains partial.
Format, Clippy with `-D warnings` and `git diff --check` also pass.
The full package suite passed with code 0, including integration and
documentation, after this halftone payload validation.

Continuation 2026-11-23, JBG-07/two MMR planes: the libtiff generator now
also produces a 2×1 plane zero and a 4×1 collective bitmap with
white/white/white/black patterns. A stream with two consecutive planes (high
`01`, low encoded `00`) requires XOR with the previous plane to obtain index 3
in the second cell. Poppler 24.02.0 and `jbig2dec` 0.20 give the same P4 2×1
`0x40`; the public contract also obtains `0x40` via `decode_embedded` and
PDF samples `0xbf`. 55 public JBIG2 contracts pass. The matrix remains
partial for three or more planes, other indices, geometries and limits. Format,
Clippy with `-D warnings` and `git diff --check` also pass.

Continuation 2026-11-23, JBG-07/MMR planes: an original project fixture
encodes the white/black row `0x40` with libtiff Group 4, used as a collective
bitmap of two 1×1 patterns and as one MMR plane of a 2×1 grid. The generated
PDF passes `qpdf --check`; Poppler 24.02.0's `pdfimages` and `jbig2dec` 0.20
produce the same PBM P4 (`2×1`, raster `0x40`). The public contract reproduces
that pixel via `decode_embedded`, verifies PDF polarity `0xbf` and the output
limit 0/1. 54 public JBIG2 contracts pass. At that state multiple planes,
plane XOR and more geometries were missing; JBG-07 remains partial. Format,
Clippy with `-D warnings` and `git diff --check` also pass; the previous
generator keeps its PDF and base JBIG2 hashes.

Continuation 2026-11-23, JBG-14/pattern dictionary: splitting the collective
bitmap into patterns walked all its pixels without loading Work. The
RED/GREEN test `pattern_dictionary_charges_collective_bitmap_split_work` uses
a 1×1 white MMR row: limit 10 fails and 11 passes. The reservation is made
before creating the pattern vector. The 11 module tests, 53
public JBIG2 contracts and 6964/6967 library tests (3 ignored) passed.
The full package suite finished with code 0, including integration and
documentation. Format, Clippy with `-D warnings` and `git diff --check` pass.
JBG-14 remains partial for other traversals.

Continuation 2026-11-23, JBG-14/halftone: `decode_halftone` converts the
cell count with a size check, omits the MQ contexts when
the dictionary has a single pattern and charges work for the skip mask,
the per-plane byte XOR, index accumulation and the final
composition. Two RED/GREEN tests check Allocation 518/519 for the case
without planes and Work 3/4 for one skipped cell. The single-cell MMR boundary moves
to Work 38/39. The 10 focused module tests, the 53
public JBIG2 contracts, 6963/6966 library tests (3 ignored), format,
Clippy with `-D warnings` and `git diff --check` passed; JBG-14 and the
halftone matrix remain partial.
An earlier full-suite attempt was interrupted with no output after three
minutes. The later run over the updated state finished with
code 0; one integration test took 155 seconds and passed.

Continuation 2026-11-23, JBG-07/JBG-08: an isolated Annex H subset
contains a page, a pattern dictionary and a lossless halftone region. The PDF
reproducibly generated from that subset passes `qpdf --check`; Poppler
24.02.0 extracts with `pdfimages` a native 64×56 raster of 448 bytes, 568
black bits and SHA-256
`42444cb15d891b0574fffe070f08ae0ddf281a9c1d3c2ff5a764871f5fb06019`.
The new public contract compares those pixels with the embedded path, verifies
the PDF polarity and the output limits 447/448. 45 JBIG2 contracts,
format and `git diff --check` passed. The audit records the
generator, hashes and scope. The rows remain partial for variants without
an oracle and for unaccredited fixture provenance/license.

The same subset was contrasted as immediate type 22 and with operators
AND, XOR, XNOR, REPLACE and initial pixel 1. Six variants match byte for
byte with Poppler 24.02.0's `pdfimages`. The AND/initial-1 combination
differs: Poppler returns 840 black bits and bounded 568. The 8×9 grid
of 4×4 patterns covers the 32×36 region exactly with no overlaps, so
T.88 §6.6.5 requires AND/initial 1 to equal OR/initial 0; the contract
verifies that equality. Two grid offsets without skip also match
Poppler; enabling skip over the original grid produces 441 bits in Poppler
and 568 in bounded, although the normative skip mask is empty. The
audit identifies both causes in the Poppler 24.02.0 source code: the
AND of partial byte tiles ending at the boundary and summing unscaled
dimensions when computing `HSKIP`. The decoder was not changed to
copy those divergences. `jbig2dec` 0.20 matches bounded for empty skip
and three offsets with skip; their rasters were frozen in another
contract. For AND/initial 1 it returns 35 bits, different from Poppler and
bounded; the audit keeps the discrepancy. 49 public JBIG2 contracts,
format and `git diff --check` passed. Type 20, more grid/skip combinations
and other patterns are missing; JBG-07/08 remain partial.

JBG-08/templates: the arithmetic selector 0–3 of the Annex H pattern
dictionary produces four 64×56 rasters that match Poppler 24.02.0 and
`jbig2dec` 0.20 byte for byte. The generator and the public contract include
those four variants; their hashes are in the audit. 50
public JBIG2 contracts passed. A matrix of geometries,
distinct patterns and an independent MMR oracle remain pending.

JBG-08/MMR: an original project C generator creates 16 distinct patterns
of 4×4 and encodes them as a Group 4 strip via libtiff 4.5.1. Every pixel
of the 16 decoded patterns matches the source formula. The PDF
generated from the embedded MMR passes `qpdf --check`; Poppler and `jbig2dec`
agree on their 448 raster bytes (576 black bits), as does bounded.
The hashes and reproduction commands are listed in the audit. 51
public JBIG2 contracts and the focused library test passed; other
geometries, counts and limits of JBG-08 remain pending.

JBG-07/grid: the same Annex H stream was contrasted with rotation and
fractional offsets in four variants. Bounded matches Poppler and
`jbig2dec` byte for byte in three; in one variant with negative origin X it
matches `jbig2dec` and differs from Poppler's raster although both have 518
black bits. The contract freezes the hashes and the audit records the grid
fields and the conflict. 52 public JBIG2 contracts passed. The cause of
the last divergence was located in Poppler's `x < 0` clipping branch:
two adjacent pixels of a pattern placed at `x=-1` are swapped
because it does not shift the bits after discarding the negative origin. Two
library tests verify the clipping and the half-byte tile AND;
both pass. Other vector combinations remain pending.

JBG-07/type 20: a reproducible PDF stream with an MMR dictionary, an
intermediate halftone region and immediate refinement 42 produces one black
pixel `P4 0x80` in Poppler 24.02.0 and in the bounded path. The PDF path
returns `0x7f`, accepts limit 1 and rejects 0; missing reference fails. The
generator `generate_jbig2_auxiliary_oracle.py --halftone` preserves the
hashes and the earlier variants of the same generator stayed identical.
`jbig2dec` 0.20 does not keep the type 20 region as a refinement reference,
so this case uses Poppler as the external oracle. A type 20 without
refinement is rejected for leaving an auxiliary buffer at close per T.88
§8.2, step 6; Poppler accepts that isolated stream and its white result is
not taken as a conformity proof. 53 JBIG2 contracts passed.
The row remains partial for the halftone matrix and other variants.

Before the JBG-14/halftone adjustment, the full package suite (`cargo test
--offline --jobs 1 -p oxidize-pdf --features compression --quiet`) finished
with code 0, including integration and documentation tests. After that
adjustment the 53 public contracts and the library were run; the closure
of #882 remains conditioned on the partial matrix rows and their oracles.

JBG-14: closing binary pages now loads one work unit per row
when clearing the padding of a width not divisible by eight. The
RED/GREEN test of a 1×2 page requires limit 2 and rejects limit 1; the
existing 1×1 refinement case moved to boundary 58/59. 58 JBIG2 tests,
44 public contracts, 6958/6961 library tests (3 ignored), format, Clippy
with `-D warnings` and `git diff --check` passed. The matrix remains partial.

JBG-14: closing documents now loads the work of sorting pages
before doing it. A two-page RED/GREEN test verifies limit 1
rejected and limit 2 accepted in order `[1, 2]`. The public contract also
rejects the old type 40 without a reference. 57 JBIG2 focused tests,
44 public contracts, 6957/6960 library tests (3 ignored), format, Clippy
with `-D warnings` and `git diff --check` passed. JBG-14 remains partial.

JBG-02/04/11: T.88 §7.3.1 requires type 40 to have exactly one
intermediate reference; the validator no longer accepts zero. This revealed
that an earlier positive fixture was invalid. The generator and the tests
now use a valid 36 → 40 → 42 chain, contrasted with Poppler (`P4`, 1×1,
raster `0x80`) and `qpdf --check`; 56 JBIG2 focused tests and 44 public
contracts passed, 6956/6959 library tests (3 ignored), format and Clippy
with `-D warnings`. `decode_file` rejects standalone files without page 1
per T.88 §7.2.6; the embedded stream keeps its separate contract. The
JBG-02/04/11 rows remain partial.

CCF-04/mixed mode: an additional test confirms that resynchronization
keeps the RTC of six EOLs plus label 1 after a damaged row with `K=2` and
byte alignment; a truncated RTC fails. This variant already worked with
the earlier correction, but was not covered by a specific test.

CCF-04/RTC: resynchronization after a damaged row and byte alignment
accepts the first misaligned EOL only if it starts a complete RTC; before,
it jumped to the second EOL and lost the end of block. The regression
failed in RED, passes now and rejects a truncated RTC. 41 CCITT focused
tests passed, 6953/6956 library tests (3 ignored), format, Clippy with
`-D warnings` and `git diff --check`. The complete matrix is still missing.

CCF-04: recovery from a damaged Group 3 row with
`EncodedByteAlign=true` now skips EOLs whose final bit leaves the next row
misaligned and looks for an aligned one. A three-row regression verifies
the replacement of the damaged row and the subsequent decoding; the
40 CCITT focused tests, 6952/6955 library tests (3 ignored),
format and `git diff --check` passed. CCF-04 coverage remains partial.

New normative/differential evidence: the public ITU T.88 (08/2018) ZIP
includes the integrated specification and the conformance corpus. §8.2 backs
the auxiliary buffer cycle, but does not separately define color after a
refinement. TT2 fails in MMR for both bounded and `jbig2dec` 0.20;
TT6 produces negative exportation in bounded and an exportation overflow
in `jbig2dec`; TT8 fails with negative exportation in bounded and `jbig2dec`
rejects its color. The ITU sample software decodes IAEX without using those
values to export, and its encoder writes two IAEX zeros on these paths.
These cases do not authorize relaxing validations. PDF 1.7
§3.3.6 confirms that the PDF path must omit `End of Page`/`End of File` and
return monochrome. Details, hashes and sources in the audit.

JBG-04/color: an intermediate colored generic region now keeps its
foreground color when an immediate refinement consumes the auxiliary
buffer. The test failed before the change and passes with embedded stream and
standalone file; an independent color oracle, colored intermediate
text and other variants are missing. Color propagation is an inference from
the buffer semantics of T.88 §8.2 and of Amd. 3 §6.2.7.
6951/6954 library tests (3 ignored), 44 public JBIG2 contracts, format
and Clippy with `-D warnings` and `git diff --check` passed.

JBG-11/color: pages that allow color now admit immediate binary generic
regions with REPLACE. The RED/GREEN test checks black over
transparency and another test mixes red, blue and a binary layer that covers and
erases pixels. The amendment T.88 §7.4.8.5 clarifies that the page bit allows
color without demanding it in all regions. Refinement, other operators and
other variants of colored intermediate regions remain pending.
6950/6953 library tests (3 ignored), 44 public JBIG2 contracts, format
and Clippy with `-D warnings` and `git diff --check` passed.

JBG-11: the first stripe limit was corrected per T.88 §7.4.8.6:
`y=max_stripe_size` is valid because the standard measures from coordinate 0.
A regression failed before the change and passes for known and
unknown heights; `y=max+1` is rejected. The full verification of JBG-11 is
missing. 6949/6952 library tests (3 ignored), 44 public JBIG2
contracts, format, Clippy with `-D warnings` and `git diff --check` passed.

Latest CCF-03 progress: the independent libtiff corpus now includes 16
additional Group 4 strips with 12 rows and widths from 1 to 127 pixels. The
decoder matches byte for byte with `Rows=12` and with `Rows=0` using EOFB.
6948/6951 library tests (3 ignored), format and Clippy with
`-D warnings` and `git diff --check` passed; the matrix remains partial for
pending T.6 variants. The norm
T.88 §7.4.9–10 allows striped pages of known height to lack a final
`End of Stripe`; no incorrect restriction was added in JBIG2.

**Objective:** close the normative and differential conformance of #882. The
work is unfinished and authorized. Vibeduck review 33: the steps
`ccitt-conformance` and `jbig2-conformance` are in progress;
`full-suite-closeout` remains pending. The contract lists 21 criteria
not fully closed: CCF-01–06 and JBG-01–15; they do not represent 21
independent bugs. See `docs/reports/2026-11-19-issue-882-test-contract.md` and
`docs/reports/2026-11-19-issue-882-coverage-audit.md`.

Most recent progress: immediate colored text applies the T.45 IDs to each
instance and keeps color and coverage when composing the page. Public tests
passed with one symbol of the default palette and with a referred palette 54,
including the absence of that reference, plus the internal test of
two colors with coverage replacement; 43 public contracts passed. Independent
vectors for colored text, intermediate regions and the other partial matrix
rows remain pending.
The AMD3-3 table of T.88 Amendment 3 was contrasted for all 32 default
IDs; 6929/6932 library tests (3 ignored) pass. For ID 16 the hexadecimal
value `#ffa500` was adopted over the inconsistent RGB figure in the printed
table.
A test of three immediate colored generic regions checks, through the
`decode_embedded` path, the red and blue palette, the indices of both pixels and
the transparent erase of only one when applying REPLACE.
After adjusting the width of the erasing region to one pixel, 6930/6933
library tests (3 ignored) passed, format, library Clippy with
`-D warnings` and `git diff --check`.

CCITT: a RED regression found that mixed Group 3 required EOL even with
`EndOfLine=false`. PDF 1.7 §3.3.5 only requires it when the parameter is
true. The bounded path now accepts the optional marker in any
mode; the two-row 1D/2D vector without EOL passes with `K=1`, `2` and `4` and
through the public filter path. The same stream is rejected with
`EndOfLine=true`. Group 4 also accepts optional EOL and requires the marker
when the parameter is enabled. 6933/6936 library tests (3 ignored)
passed, format, library Clippy with `-D warnings` and `git diff --check`.

The later oracle already covers mixed Group 3 without EOL: Poppler 24.02.0's
`pdfimages -png` extracts `ff 00` from an 8×2 PDF generated with strip
`cc4d45`, same as the bounded public path; explicit EOLs give the same result.
`EndOfLine=true` without markers leaves a second white row in Poppler and
our path rejects it. The reproducible generator and hash are in the
audit; the other CCF-02 variants remain partial.
The generator now adds a case without EOL with `EncodedByteAlign=true`; Poppler
still extracts `ff 00` and the public path matches. The decoder rejects a
non-zero bit in the padding between rows. The CCF-04 matrix remains partial.
The same oracle was extended to Group 4: two-row strips with/without
optional EOLs match Poppler's `ff 00` extraction and the
public filter; the hashes of both PDFs are in the audit. CCF-03 remains
partial for the other T.6 variants. 6934/6937 library tests
(3 ignored), format, library Clippy with `-D warnings` and
`git diff --check` passed.

JBIG2: a public test colors the four text instances of T.88
Annex H with distinct T.45 IDs, including one refined 5×8 instance. The
indices are checked against the x=0, 8, 16 and 23 positions of Annex H; the
37×8 coverage matches the Poppler extraction after inverting the PDF polarity.
There is not yet an external decoder of the chromatic extension for a full
differential comparison. 44 public JBIG2 contracts passed,
format, contract Clippy with `-D warnings` and `git diff --check`.

CCITT: 64 strips from libtiff 4.5.1 verify twelve rows of Group 3 1D and
mixed 2D for 16 widths between 1 and 127 pixels, with and without fill bits.
A one-pixel RED case revealed that alignment skipped zeros of the next EOL;
the path now preserves that marker. The corpus passes with `EndOfLine`
true/false, `Rows=12`/`Rows=0` until EOD, `EncodedByteAlign` and, in
mixed, `K=1`, `2` and `4`;
the generator and data live in `tests/fixtures/issue882`. 37 CCITT focused
tests pass, 6936/6939 library tests (3 ignored), format,
library Clippy and tests with `-D warnings` and `git diff --check`.
CCF-01/02/04
remain partial for the variants not represented in the corpus.

JBG-13: a masking of the PDF padding was retired after
contrasting it with the public auxiliary-refinement contract: a one-black-pixel
image returns `0x7f`, where only the high bit is visible. Neither the test nor the
Poppler oracle justifies changing the seven spare bits. JBG-13 remains partial.

JBG-14: a RED test showed that drawing colored text did not charge
the traversal of visible pixels. The Work reservation now includes palette
lookup and clipped area before changing the output. A 10×10 symbol fails
with 100 and passes with 101; clipped to 5×5 it fails with 25 and passes with
26. 6938/6941 library tests (3 ignored), format and Clippy passed
with `-D warnings`; JBG-14 remains partial for the other traversals.
Composing direct regions also charges Work for the visible
area before drawing now: 10×10 fails/passes at 99/100 and a clipped 5×5 at
24/25. 6938/6941 library tests (3 ignored), 44 public JBIG2
contracts and 44 focused tests passed; the rest of JBG-14 remains pending.
`PageBuffer` now also reserves Work when copying pixels during
`grow_checked` and `trim_checked`: the boundaries 5/6 and 3/4 pass.
6939/6942 library tests (3 ignored) and the 44 JBIG2 contracts passed;
JBG-14 remains partial.
Refining regions now reserves Work to copy the reference bitmap,
both from the page and from an intermediate region. The auxiliary 1×1
fixture requires two more units: 19 fails and 20 passes. JBG-14
remains partial for the unaudited traversals. 6940/6943 library tests
passed (3 ignored), 44 public JBIG2 contracts, format and Clippy with
`-D warnings`. Those boundaries precede the header charges and page close
documented below.

JBG-14: the bounded header parser now charges the real bytes of
`Vec<bool>` and `Vec<u32>`, including their two reservation margins, and the work
of walking references and retention flags. A RED/GREEN test pins the
boundaries of the short form (Allocation 261/262; Work 2/3) and long
form (281/282; 10/11). The cumulative Work contracts were updated per each
fixture's headers: 23/24 for auxiliary refinement, 458/459 for
refined text and 134 for two repeated regions before the third rejection.
6941/6944 library tests (3 ignored) and 44 public JBIG2 contracts
passed. Those first two boundaries precede the metadata traversal charge at
page close. JBG-14 remains partial for other reservations and traversals.

JBG-14: page close now charges Work for scanning segment metadata
looking for unconsumed auxiliary buffers. A RED/GREEN test fails with
2 entries and passes with 3; in the cumulative fixtures the auxiliary
refinement boundary moves to 26/27 and the refined-text one to 462/463.
6943/6946 library tests (3 ignored) passed. Other traversals and
reservations remain to be audited.

JBG-14: applying the retention flags walks the references again
after parsing. It now charges Work per reference and for the current
segment's flag before mutating the store. The isolated test fails with 3 and
passes with 4 units for three references; the cumulative boundaries are
30/31 for auxiliary refinement and 467/468 for refined text. The third
repeated region is rejected with limit 137 after accepting the first two.
6944/6947 library tests (3 ignored) passed. JBG-14 remains partial.
The 44 public JBIG2 contracts, `cargo fmt --all --check`,
library Clippy and tests with `-D warnings`, and `git diff --check` also passed.

JBG-14: segmental reference validation now charges the passes of
page association, allowed type and auxiliary-buffer marking before
mutating metadata. Two dictionary references fail/pass with Work 5/6;
an extension with two references fails/passes at 1/2 because it only walks the
page association. The prior checks of existence and reference order also
charge one pass in the embedded, sequential and random-access
organizations; the last one verifies both the header index and the availability
when processing bodies. The cumulative fixtures fail/pass at 34/35 and
471/472. 6945/6948 library tests (3 ignored) passed; JBG-14 and the rest
of the matrix remain partial.

CCF-05: a RED test found that `Rows=100` with EOD after one row
reserved memory for the hundred declared rows. The output now grows per
decoded row and adjusts its geometric growth to the Allocation
budget: one T.4 row fails/passes at 88/89 total bytes of scratch and
output; three T.6 rows fail/pass at 90/91. 6946/6949 library tests
(3 ignored) passed. CCF-05 continues partial for the other limits and
contract combinations.

CCF-04: with `EncodedByteAlign=true`, the path requires that row codes
start on a byte boundary after a mandatory or optional EOL. The
RED test accepted the second code at bit 39; after the change the
check passes at bit 40 and the misaligned case is rejected, also through the
public filter path. The synthetic recovery fixture was aligned per
its parameter. Poppler 24.02.0 extracts the same image from both test PDFs,
so it is not a negative oracle; the generator and hashes are recorded in the
audit. CCF-04 remains partial.

CCF-06: the bounded public path passes two orders of three filters,
`ASCIIHexDecode → RunLengthDecode → CCITTFaxDecode` and
`RunLengthDecode → ASCIIHexDecode → CCITTFaxDecode`. Both 8-pixel white strips
produce `0xff` with the CCITT parameters at index 2 and fail if moved
to index 1. The larger intermediate measures three bytes: limit 2 fails,
limit 3 passes. 6942/6945 library tests (3 ignored) passed;
the matrix remains partial for the other orders and filters.
The two reproducible PDFs pass `qpdf --check` and Poppler 24.02.0 extracts
PNG scanlines `00 ff` of 8×1. Hashes and procedure are recorded in the
audit; the generator's previous PDFs keep their hashes.

Progress in this session: bit 7 of Page information now returns
transparency for a page without regions, even when the default pixel is
black. The budget counts 5 bytes per output pixel on color pages of known
and striped heights; the PDF adapter rejects the color output.
In that first increment, regions composed onto a color page were
explicitly rejected until coverage and palette were implemented.
The RED test produced `e0 e0` instead of transparent coverage. After the
change, 120 JBIG2 tests, 41 public contracts, 6921 library tests
(3 ignored), format, Clippy and `git diff --check` passed. The next
work is color-region composition and a differential corpus for the
partial matrix rows.

Later progress: immediate colored generic regions 38/39 already
resolve IDs from the default set or from referred palettes 54 and
compose REPLACE over a transparent background. Passing are a 2×1 red MMR
case, a referred palette, a replacement that erases coverage and rejections for
missing page/file color capability, invalid operator and ID without palette.
After the negative ID test and the layer-table charge,
122 JBIG2 tests, 41 public contracts, 6923 library tests
(3 ignored), format, Clippy and `git diff --check` passed. JBG-11/12 remain partial: colored
intermediate and text regions, T.45 IDs and a differential color oracle are
missing. The additional regression for colored unknown length passed: without an
explicit length there is no reliable boundary for the final foreground ID.

Next color increment: the bounded parser separates the text's final section
and decodes its T.45 IDs with NCOMP=1, COMPLEN=1, NVALS equal to instances,
short/long runs, exact boundaries and memory/work budget. Two
normative parser tests and the reference matrix pass; colored
text regions still return an explicit error before rendering.
Original T.88 §7.4.3.1.1 encodes SBCOMBOP in two bits for four operators,
while Amendment 3 §6.4.2 prescribes REPLACE for colored text without adding
a fifth code to that field. The integration needs a normative vector of
colored text or clarification of the consolidated edition before fixing the
interpretation of those bits. Source: T.88 (2000)/Amd.3 and T.45 §2.1.
After this increment, 6926 library tests (3 ignored), 41 JBIG2
contracts, format, Clippy and `git diff --check` passed. A public
segment test demonstrates that wrong NVALS is rejected and that the valid
path reaches the explicit error of the pending composition.

Final evidence: the public CCITT path recovers a damaged T.4 strip with
`DamagedRowsBeforeError=1` and rejects the same strip with limit 0 or an
insufficient output limit. The valid case matches Poppler; the damaged
case does not, and Poppler gives the same bitmap for both recovery limits. A
reproducible generator preserves the three variants. libtiff 4.5.1 generated and
verified a Group 3 1D corpus of 167 rows with termination runs
0–63 and makeup in multiples of 64 up to 2560, with black complements; the
bounded decoder matches for both polarities.
79 CCITT tests, 6916/6919 library tests (3 ignored), format, library
Clippy and `git diff --check` passed. CCF-01/04 remain partial;
the matrix and report contain the details and checksums.

JBG-11: the rejection of the valid bit 5 of `Page information` was
corrected. A page without auxiliary regions now admits that capability, while an
intermediate region requires the bit to be active. The test failed in RED and passes
in GREEN; 116 JBIG2 tests, 6917/6920 library tests (3 ignored),
format, Clippy and `git diff --check` passed. Full auxiliary
composition and the color extension remain pending.
A second RED showed that an MMR intermediate region without refinement left
as a valid page although it kept an auxiliary buffer pending. The standalone
path with `End of page` and the embedded PDF path now reject that case.
117 JBIG2 tests, 6918/6921 library tests (3 ignored), format,
Clippy and `git diff --check` passed. JBG-11 remains partial for the other combinations.
The 40 JBIG2 contracts pass after correcting a fixture's page flag to
`0x26`, a fixture that does contain an intermediate region; `0x06` omitted the
permission for the auxiliary buffer required by T.88 §7.4.8.5.
A minimal reproducible PDF with segments 48→40→42 produces the black
pixel `0x80` in Poppler 24.02.0. The frozen stream produces `0x7f` via
`decode_stream_with_limit`, with PDF polarity and the exact one-byte limit;
the 41 JBIG2 contracts pass. See checksums in the matrix.
A variant with an intermediate MMR generic region 36→42 also matches
Poppler (`0x80` in PBM) and the public path (`0x7f` in PDF polarity);
the same contract verifies both strings.

- Git state: `develop` at `ad3685d91e4ff180323a3ef7313d655bb39fb222`;
  1586 `.log` paths deleted at the user's explicit request, 15 paths
  modified and none untracked at the initial handoff. There are now 20
  modified paths and 44 untracked, mainly new fixtures for
  #882. No staging, commit, push or
  branch change was made. Besides #882 there are documentation changes for other issues;
  preserve them and do not attribute individual authorship without checking.
- CCITT: fixes are implemented and tested for exact T.6 EOFB,
  `EncodedByteAlign` padding, EOD with `Rows` known or unknown and
  `EndOfBlock=false`, and the memory budget when EOB prevails over
  `Rows`. `EncodedByteAlign` between rows was also fixed when `Rows=0`
  and `EndOfBlock=false`: the regression failed before and passes after, including
  the rejections of non-null padding and unaligned rows. The T.4/T.6 uncompressed
  extension works on the 2D path when
  it exits the mode within the same row; reserved selectors are
  rejected. Input from 1D works when it exits the mode on the same row. In
  Group 4, patterns and exit codes may cross rows with preserved state; the exit code with no pixels at the end of a row is
  consumed before the next one starts. In Group 3, T.4 requires EOL when closing each row:
  codes that emit pixels beyond the boundary are rejected, but the exit
  code with no pixels after completing the row is accepted. The initial color of
  each row is reset. There is a differential oracle for patterns within a row;
  the T.6 crossing still lacks one that backs it.
  An additional differential test compares 12 rows for each of 11 widths
  (1–64) against the `fax` encoder and decoder, both polarities of
  `BlackIs1` and padding of unaligned rows. It passes; the extension that crosses
  rows still lacks an independent oracle.
  A five-pixel T.6 strip generated by `fax` and wrapped in
  `ASCIIHexDecode` validates on the public path the index of `DecodeParms`,
  both `BlackIs1` polarities and the zero padding of an unaligned row.
  libtiff 4.5.1 accepted a control TIFF T.6, but reported
  `Uncompressed data (not supported)` for the crossing with `T6Options=2`;
  [OxideAV](https://github.com/OxideAV/oxideav-tiff/blob/master/src/ccitt.rs)
  limits its uncompressed patterns to the row width. Neither validates that
  crossing as a positive oracle.
- JBIG2: `F01_200_TT9/TT10` match their BMPs byte for byte and
  `jbig2dec` 0.20 once EOF is added in temporary copies. `TT1` still has
  contradictory oracles; `TT2` also fails in `jbig2dec` and does not justify a
  speculative change. `TT3` and other export runs fail in IAEX with
  negative values; `jbig2dec` also reports out-of-range exportation, but
  differs from the reference bitmap. The sample software does not apply the
  IAEX values it reads, so its BMP does not validate those exportations. The
  embedded Annex H fixture does have pixel agreement with `jbig2dec`;
  a new test confirms that alternating exportations preserve the bitmap
  and the order of each selected symbol. That test covers the selector, does
  not validate IAEX and does not resolve the contradictory vectors. Two additional Huffman
  fixtures import three symbols from Annex H and select the first or
  the second via B.1 runs. The public path reproduces two distinct
  images obtained with Poppler 24.02.0. Two other fixtures export both
  symbols; text IDs 0 and 1 reproduce their respective images, which
  verifies the Huffman order end to end. Three positive IAEX
  fixtures use imported symbols and runs `[0,2,1]`/`[1,2]` encoded by the
  ITU 2018 MQ encoder, calibrated against H.2; the public path matches
  Poppler and, for the first two, the equivalent Huffman images.
  Two other fixtures create new 1×1 arithmetic symbols, black and white,
  and export them in order with IAEX `[0,2]`; the public path matches
  Poppler. Two additional fixtures test consecutive height classes
  (1×1 and 1×2) and show the black pixel of the second class in the next
  row; Poppler and the public path match. More variants of
  height, refinement/aggregation are missing and the contradictory oracles
  must be resolved before altering the strict path.
  In page composition the `u32` to `i32` cast of `x/y` was fixed:
  `u32::MAX` no longer appears on the opposite edge. The regression failed before the
  change and passes after; it also passes with an immediate MMR generic
  region via `decode_embedded`. JBG-11/JBG-14 remain partial.
  The strict path also checks the page bit that allows refinement
  regions: types 40/42/43 are rejected when it is disabled. The
  regression failed before and passes after; the valid fixture activates the bit and the
  35 JBIG2 contracts pass. JBG-04/JBG-11 remain partial.
  Without a page-operator override, the strict path now checks that
  direct regions declare the default operator. An MMR region with
  `REPLACE` against an `OR` page failed in RED and is now rejected; the variant
  that declares `OR` decodes. JBG-11 remains partial.
  An 18-combination table checks via `decode_embedded` the five
  region operators over white and black background, with an override or with the four
  default page operators. It includes the pixels not covered by
  the region and compares visible bits, since the padding is not part of the image.
  Another public vector composes three immediate MMR regions: `REPLACE`, an
  overlapping `XOR` and `OR` clipped at the right edge; it yields `[0x40, 0]` in 2×2.
  On pages of unknown height, the regions of a later stripe
  now prepare their growth before composing. The test of a region
  in the second stripe failed in RED by losing the pixel and passes after. The
  per-height output reservation avoids charging it twice at `End of Stripe`:
  four exact bytes pass and a limit of three fails with `Output`.
  The two temporal limits of T.88 §7.4.10 are also validated: a later
  region may not touch closed rows and an earlier region may not
  reach rows under the next marker. Two cases failed in RED and are now
  rejected with specific errors; the valid region of the second stripe
  keeps passing.
  T.88 §7.4.9 requires `End of Page` to close the segments associated with the
  page. An optional extension associated after that marker was accepted as a
  valid image; the regression failed in RED and is now rejected when processing
  the segment. In sequential and random-access standalone, increasing order of
  segment numbers is now required, with gaps allowed. Both descending
  cases failed in RED; an out-of-order embedded stream remains valid.
  The `End of Page` validation moved to the data pass to also cover
  random-access; its trailing extension was accepted in RED and is now rejected.
  Standalone fixtures with `End of Page` numbered after `End of File`
  and the positive profiles with descending numbers were renumbered so they
  keep testing normatively valid cases.
  In embedded streams, an immediate region number 2 referring to intermediate
  region number 1, physically stored afterwards, failed in RED. Now
  bodies are read in physical order and processed by segment number;
  the work of sorting them is charged to the budget. The regression produces the
  expected pixel and the 38 JBIG2 contracts pass. JBG-01 remains partial.
  On the bounded PDF path, ISO 32000-1 §7.4.7 forbids `End of Page` and
  `End of File` and separates global segments into `JBIG2Globals`. A page
  valid without `End of Page` failed in RED. Finalization at stream end
  now works, including a page of unknown height with `End of
  Stripe`; the markers and globals outside their stream are rejected.
  Annex H without the final marker matches byte for byte on the bounded PDF path
  with `annex-h-samples.bin` and respects the exact output limit.
  JBG-13 remains partial for lack of a broad differential PDF corpus.
  An immediate refinement without an intermediate reference must compose with
  `REPLACE` even when the page does not allow operator override. A white
  pixel over a black background failed in RED and now stays white. In a later
  stripe of an unknown-height page, the unmaterialized rows of
  the reference must use the page background: the TPGRON case failed in RED
  with `[0x80, 0]` and now produces `[0x80, 0x80]`. JBG-04/JBG-11 remain
  partial for incomplete normative and differential coverage.
  Do not incorporate external corpus without a checked license.
- Most recent validation: `cargo test --offline --jobs 1 -p oxidize-pdf
  --features compression --quiet` finished with code 0 after the new case:
  library 6875 passes, 0 failures and 3 ignored; integration and doctests
  also passed. `cargo fmt --all -- --check` and `git diff --check` passed.
  `cargo clippy --offline --jobs 1 -p oxidize-pdf --features compression
  --lib -- -D warnings` passed before adding this test and was not repeated.
  After the new differential test, the library finished with 6876 passes,
  0 failures and 3 ignored; its 21 focused CCITT cases also passed,
  `cargo fmt --all -- --check` and `git diff --check`. The preceding full
  integration-suite run predates that last test.
  The `generate_reference.py` generator now keeps the end-of-page segments in
  the `.jb2` streams when regenerating; the earlier fixtures stayed byte for
  byte equal to the versioned ones. The 31 `issue_882_jbig2_contracts`
  integration contracts passed after the two one-symbol export cases; 32/32
  pass after the two new multi-symbol Huffman export cases. After adding three
  arithmetic IAEX variants, the 33/33 contracts, `cargo fmt --all -- --check`
  and `git diff --check` passed.
  With the two new arithmetic symbols, 34/34 JBIG2 contracts passed,
  `cargo fmt --all -- --check` and `git diff --check`.
  After the height-class cases, 35/35 JBIG2 contracts passed,
  `cargo fmt --all -- --check` and `git diff --check`.
  After the CCITT chain test, the full library passed 6877 tests,
  with 0 failures and 3 ignored; format and `git diff --check` also passed.
  After the coordinate fix, the two focused regressions passed, the
  full library (6879 passes, 0 failures, 3 ignored), the 35 JBIG2
  contracts, `cargo fmt --all -- --check`, `git diff --check` and library Clippy
  with `-D warnings`.
  After fixing the alignment with `Rows=0`, the full library passed with
  6880 successes, 0 failures and 3 ignored; format,
  `git diff --check` and library Clippy with `-D warnings` also passed.
  After validating the page-refinements bit, the full library passed
  with 6881 successes, 0 failures and 3 ignored; the 35 JBIG2 contracts,
  format, `git diff --check` and library Clippy with `-D warnings` passed.
  After also validating the direct-region operator, the full
  library passed with 6882 successes, 0 failures and 3 ignored; the 35
  JBIG2 contracts, format, `git diff --check` and library Clippy with
  `-D warnings` passed.
  The 18-combination operator table passed in its focused test; format
  and `git diff --check` passed. The preceding full suite predates
  this test expansion, which did not change production code.
  The focused test of three overlapping and clipped regions passed; the full
  suite has not yet been rerun after adding it.
  After the early stripe-growth fix, 6885 library tests passed,
  0 failures and 3 ignored, the 35 JBIG2 contracts, format,
  `git diff --check` and library Clippy with `-D warnings`.
  After validating both temporal `End of Stripe` limits, 6886
  library tests passed, 0 failures and 3 ignored, the 35 JBIG2 contracts,
  format, `git diff --check` and library Clippy with `-D warnings`.
  After requiring `End of Page` as the last associated segment, 6887
  library tests passed, 0 failures and 3 ignored, the 35 JBIG2 contracts,
  format, `git diff --check` and library Clippy with `-D warnings`.
  After validating the standalone order, 6887 library tests passed, 0
  failures and 3 ignored, the 38 JBIG2 contracts, format, `git diff --check`
  and library Clippy with `-D warnings`.
  After processing the embedded logical order and charging the sorting cost,
  6887 library tests passed, 0 failures and 3 ignored, the 38 JBIG2
  contracts, format, `git diff --check` and library Clippy with `-D warnings`.
  After the PDF-path fix, `cargo test --offline --jobs 1 -p
  oxidize-pdf --features compression --quiet` finished with code 0: the
  library passed 6890 tests, 0 failures and 3 ignored; the 39 JBIG2
  contracts passed, including the Annex H bytes without `End of Page`. Library
  Clippy with `-D warnings` and `git diff --check` also passed.
  After fixing the refinement composition and the reference background in
  later stripes, 6890 library tests passed, 0 failures and 3
  ignored, the 39 JBIG2 contracts, format, `git diff --check` and library
  Clippy with `-D warnings`. The earlier global suite predates these
  two corrections; no later coverage is attributed to it.

**Next action:** expand the differential corpus of the T.4/T.6 extension
and resolve the missing independent oracle for the T.6 crossing: OxiArc and
Poppler reject that case, libtiff does not implement the extension and OxideAV
limits the segment to one row, although T.6 §2.3.1 allows the crossing. Keep CCF-02/03
partial until the matrix is covered with normative and differential vectors.
Then resume the partial JBG rows
without altering `TT1/TT2/TT3` based on contradictory oracles. Run
`cargo test --offline --jobs 1 -p oxidize-pdf --features compression --lib
--quiet` and the relevant contract/differential tests after changes;
reserve the full-suite closeout for when the matrix has no rows
left pending.

**Closeout and temporaries:** no `cargo test`, `cargo run`,
`jbig2dec` or `pdftoppm` processes were left active. Inspection limited to paths
`/tmp/issue882-*`, `/tmp/jbig2dec-master` and
`/tmp/oxidize-merged-remote-branch-candidates.txt`: 7199 files,
7 689 121 133 bytes; cutoff 2026-11-16 22:27:17 UTC. The 198 files
with an mtime before the cutoff (4 405 577 bytes) are extracted corpora/sources
that still serve as evidence or tooling; they were preserved. The rest are
newer than five days and were also preserved. Eligible candidates
to delete: 0; deleted: 0; bytes reclaimed: 0. `cargo-sweep-sweep 0.8.0`:
`cargo sweep --dry-run --time 5 <workspace>`
and `cargo sweep --time 5 <workspace>`
finished without cleaning anything from the workspace `target`. Shared
caches and the rest of `/tmp` were not inspected.

The leftover-material audit was already handled: the 1586 versioned logs
were retired per the user's decision; the branch audit only
identified merged candidates, without deleting them. The historical
manifests remain snapshots of their date. The following sections keep the
research evidence; their earlier states and next actions are
historical and are superseded by this summary.
The already-resolved request to audit leftover material and the expired next
actions were removed from the earlier header; the technical
results were kept in the history and the reports. Permanent
instructions were not edited and the documentation of other plans was not
reconciled.

## Evidence and history

### Continuation 2026-11-21

The provenance of the eight local commits versus `origin/develop` was
audited: 173 changed paths, no untracked files and no prior changes in the
worktree. The added material corresponds to implementation, test contracts,
fixtures or oracles of #882; the modification of a #509 test changes the
filter that must stay without the bounded decoder. Unnecessary or unwanted
material that could be removed without losing evidence was not confirmed; zero
paths deleted. The external differential corpus remains in `/tmp` and was not
copied into the repo.

In `codeStreamTest1_TT2`, segment 1 is a Huffman symbol dictionary
with an MMR collective bitmap. The bounded path fails on the first CCITT row;
`jbig2dec` 0.20 also reports an invalid zero code in the same MMR. The
BMP delivered with the corpus contradicts both decoders. `codeStreamTest1_TT3`
also produces out-of-range exportation warnings in `jbig2dec`, so the
arithmetic reader was not modified based on these disagreeing oracles.

To broaden positive CCITT evidence, a Group 3 2D strip was generated with
libtiff 4.5.1, `T4Options=1`, `FillOrder=MSB-first`, eight known rows of
32 pixels. The bounded public path produced the expected 32 bytes with
`K=2`, `K=4` and `K=8`; an exact-output regression and a 31-byte
limit were added in `ccitt_bounded.rs`. The generator and temporary TIFF stay in
`/tmp`; only the 38 bytes of generated codestream and the expected pixels were
incorporated as test literals. General conformance remains partial.

Verification of this continuation: `cargo fmt --all -- --check` and
`git diff --check` passed; 12/12 `ccitt_bounded::tests` tests, 30/30
`issue_882_jbig2_contracts` contracts and 6864/6864 library tests
(3 ignored) passed with `--offline --jobs 1 --features compression`.
`cargo test --offline --jobs 1 -p oxidize-pdf --features compression --quiet`
finished with code 0, including integration and doctests. The marked structure
matrix test took 123.51 seconds and passed. This verifies regressions of the
current state, but does not close the partial normative CCITT/JBIG2 matrix rows
nor authorize marking `full-suite-closeout` as completed.

Reading T.4 (07/2003), tables 4 and 5, identified one more gap:
the optional uncompressed-mode extension for 2D lines is defined,
but in that pass `row_2d` rejected `maps::Mode::Extension`. It was noted in the matrix;
with `T4Options=3`, libtiff still emitted exactly the same strip as
with `T4Options=1`; enabling the option does not provide a vector of the extension.

Later review of logs: the eight #882 commits add no
`.log` files and there are no untracked logs in the worktree. In `/tmp` there were 19
`issue882-*.log` files; the 18 old test and clippy logs were
retired, with no references from the repository and superseded by the current verification.
`/tmp/issue882-jbig2-reference-build.log` was kept, which records
reference-software warnings relevant to the pending disagreement. The repository also contains
1586 versioned logs from historical work;
they were not attributed to these eight commits nor deleted without reviewing
their provenance and evidentiary value.

Scope correction after the user's observation: the
1586 versioned logs of the repository were inventoried (63 474 278 bytes before cleanup).
19 empty logs without references in nearby reports or manifests were
retired, and 20 identical Kripteia logs that declared 0 files and 0 tests,
likewise without references or inclusion in the #666 delivery inventory.
Total: 39 paths retired, 7700 bytes of content; 1547 logs remain
versioned, 60 of them empty. The remaining empties appear in manifests
or evidence references; the extensive CI, RED/GREEN and final-suite logs
were preserved when their provenance or evidentiary function had not been ruled out.
Searching the documents for the 39 deleted paths found no
broken links; `git diff --check` passed. The first audit limited to local commits
was insufficient to answer the request about the whole repository.

Later user decision: retire all versioned logs without
individual evaluation. The original 1586 `.log` paths were removed from the
current tree and `*.log` was added to `.gitignore`. The historical
manifests that list log paths and hashes are kept as snapshots of their date;
they no longer represent the current inventory. The four direct
Markdown links to logs were fixed so they do not point to retired files. The
historically captured output remains available via `git show` in the
commits that contain it.

### CCITT continuation — T.6 EOFB, 2026-11-21

T.6 §2.4.1.1 defines EOFB as two exact 12-bit words;
§2.4.1.2 limits the following padding to zeros. The bounded Group 4 marker
accepted extra zeros before EOFB and did not check the padding. A
positive regression for a V(0) followed by an exact EOFB and two negatives for
the elongated marker and a one padding bit were added. Both negatives failed in RED;
the fix separates the exact T.6 marker from T.4's flexible EOL and checks
only the bits up to the byte boundary, to preserve reading consecutive
MMR planes of JBIG2. 13/13 focused CCITT tests pass. The matrix and the
test contract were updated; CCITT and JBIG2 remain partial. Later
verification: 6865/6865 library tests passed with
`--features compression` (3 ignored), and 30/30 public JBIG2 contracts
passed; `cargo fmt --all -- --check` and `git diff --check` also passed.

**Processes and cleanup:** no `issue882`, `jbig2dec` or
`cargo run` processes were left active. The inventory inspected 26 concrete `/tmp`
paths created or used for this work (T.88/CCITT corpora and ZIPs, the harness and its
`target`, `jbig2dec` source and build, and reference BMP/PNG/PBM):
1,106,264,665 bytes in total; all had mtimes between 2026-11-18 and
2026-11-20, after the five-day cutoff (2026-11-15 23:52 UTC), and
the tests/data continue to be required evidence. All were preserved;
0 files/directories deleted, 0 bytes reclaimed. `/tmp` was not inspected or
cleaned globally. `cargo-sweep 0.8.0`:
`cargo sweep --dry-run --time 5 <workspace>`
indicated it would clean nothing from `target`; the corresponding run with
`cargo sweep --time 5 ...` also removed no artifacts.

This handoff updates the previous one from 2026-11-20; the 2026-11-19 one stays as
historical. The handoffs of other issues and the full repository
history were not reconciled. There are no pending external requests; the
Vibeduck #882 plan remains active.

State: user-authorized execution in progress. The audit, the
TDD contract, the architecture boundaries and the bounded primitives are
implemented; JBIG2 and CCITT remain incomplete. Evidence:
`docs/reports/2026-11-19-issue-882-coverage-audit.md`; TDD contract:
`docs/reports/2026-11-19-issue-882-test-contract.md`. The goal
expands the issue: cover the normative JBIG2 decoding functions to
avoid errors from standard features not yet implemented, in addition
to adding resource limits. It is not limited to wrapping the existing support.
It does not include encoders.

## Previous handoff — 2026-11-20 (historical)

The `develop` branch was resumed in the same worktree, without a commit. The
valid page contracts were failing because their fixtures lacked an
End-of-Page segment or did not respect its identifier/association; those
fixtures were completed and the ones that already had a closeout were kept. Tests inherited from
earlier code that accepted an empty page, a reserved segment or truncated data now
expect rejection. The historical router also rejects End-of-Stripe for a
nonexistent page.

Evidence in the current state:

- `cargo fmt --all -- --check` and `git diff --check` — passed after adding the palette parser.
- `cargo test --offline -p oxidize-pdf --features compression --lib colour_palette -- --nocapture` — 3/3 passed; includes 8/16/32 precision, extended flags, truncation, inconsistent length, reserved flags, work limit and type-54 routing.
- `cargo test --offline -p oxidize-pdf --features compression --test issue_882_jbig2_contracts` — 30/30 passed after the type-54 integration.
- `cargo test --offline -p oxidize-pdf --features compression --lib parser::filter_impls::ccitt -- --nocapture` — 42/42 passed.
- `cargo test --offline -p oxidize-pdf --features compression --lib` — 6852 passed, 0 failed, 3 ignored.
- The focused JBIG2 tests were run; the budget test was adjusted to count the required End-of-Page. The full `--lib` suite includes that correction.

The coverage matrix was reconciled in `docs/reports/2026-11-19-issue-882-coverage-audit.md`.
The generic refinement segments 40/42/43 are already connected to the bounded
decoder: page/intermediate bitmap selection, templates 0/1,
TPGRON, page association and operator/reference-metadata errors are covered. JBG-04
remains partial until exhaustive normative/differential vectors are added and
interaction with stripes is tested. The type 54 Colour palette (T.88 Amd.3, §7.3 and
§7.4.16) is already parsed and retained with a budget, RGB/sRGB/Adobe RGB spaces and
8/16/32-bit components; reference from regions, T.45
color, color sections and transparent composition are still missing. CCITT/JBIG2 still
require a broad differential corpus.

### QR review and corrections — 2026-11-20

The QR findings were fixed: LZW requires EOD and validates `EarlyChange`
strictly; the bounded MQ paths check termination; references to
palettes from not-yet-supported regions are rejected; palette
samples use fixed arrays; globals and tests were moved out of the large file; and the
shared budget/errors no longer conceptually depend on JBIG2. Dead
legacy methods were also retired and an array `clone` in the
contract test was fixed.

Validation of this pass: `cargo fmt --all`, `cargo check --offline -p
oxidize-pdf --all-targets --features compression`, `cargo clippy --offline -p
oxidize-pdf --all-targets --features compression -- -D warnings` and
`git diff --check` passed. No tests were run in this pass. The complete
normative/differential coverage remains pending.

Continuation: the bounded API now validates `DecodeParms` before dispatch:
it accepts a dictionary for one filter, arrays of the exact length with
dictionary/null entries, or null; it rejects wrong types, still-unresolved
references and length mismatches instead of treating them as missing parameters.
The same static validation (`cargo check` of all targets, Clippy with
`-D warnings` and `git diff --check`) passed without running tests.

Continuation: ASCII85 and RunLength on the bounded path now require their
EOD markers and reject truncation at the end of the input. Verified with
`cargo fmt --all`, `cargo check --all-targets`, Clippy with `-D warnings` and
`git diff --check`; no tests were run.

### QR — 2026-11-20

The QR found and fixed: `DecodeParms` validation initially placed in
the legacy path instead of the bounded one; budget indices dependent on the
implicit order of `LimitKind`; and a production dependency from the JBIG2
decoder toward the PDF dispatcher. The bounded validation also covers the
`/JBIG2Globals` filters; the PDF adapter decodes them and passes bytes to the engine,
which no longer knows the dispatcher. Two no-panic tests now check that property
with an assertion, and the globals tests call the productive helper directly.

An independent correctness/security and maintainability review confirmed the
closure of those findings. `Kripteia analyze`: 96/100, 505 tests in 26 files;
`Kripteia security`: no issues reported. The analysis keeps heuristic
alerts in old CCITT/JBIG2 tests, including two construction
tests and success assertions on generic vectors. `cargo fmt`,
`cargo check --all-targets`, Clippy with `-D warnings` and `git diff --check`
passed. No tests were run, so runtime behavior still
awaits execution; the normative/differential coverage also remains
pending. The worktree remains uncommitted.

### CCITT Group 4 continuation — 2026-11-20

`group4_matches_independent_encoder_and_decoder_for_row_patterns` was
extended with vectors traced to T.6 §§2.2.1, 2.2.3, Table 1 and 2.4.1.1: pass,
horizontal, V(0), VR/VL(1..3), successive reference lines, EOFB and white,
black, alternating and mixed patterns. The `fax` encoder generates each stream;
the `fax` decoder must reconstruct the source rows and `ccitt_bounded` must
deliver the same packed samples. The first disagreement was an expectation of
polarity: the fixture uses 1 = black and requires `BlackIs1 = true`; it was not
a decoder failure.

The 11 encoded streams and the source rows are frozen in
`oxidize-pdf-core/tests/fixtures/issue882/ccitt-t6-group4.json`; SHA-256
`f18d8077ddd9454e4131eee593846f9febdd32a847d7f3c58ed6507f8961f3a1`. The
test also re-encodes the pixels with `fax` to detect encoder
changes, checks the round-trip with the independent `fax` decoder and
compares the exact output bytes of `ccitt_bounded`.

Vector-corpus evidence: the four bounded CCITT tests passed;
the frozen fixture passed its exact comparison. `libtiff/test/images/testfax4.tiff`
was downloaded for temporary analysis (SHA-256
`42df253cef26450582d4810ff237cb1a1725cce9a27afb50ea89aa42b3e172b9`) with its
reference `test/refs/o-testfax4.tiff` (SHA-256
`e0c4d51726bb2b521820a491a809b022ee415a617b26f4eebd7b4e1dd4012461`). The
`fax` decoder matches the LibTIFF LZW reference pixel by pixel. It was
confirmed that horizontal pairs 0+0 and repeated transitions at x=0
are part of the reference state. The decoder was reconstructing that state from
the raster and losing the duplicated transitions; it now keeps the transitions
emitted while decoding the codes. The full TIFF (2453×3369) matches
byte for byte with both reference decoders. A small synthetic regression
was added for the initial Pass with 0+0 transitions. The temporary harness was
retired; sample and reference stay only in `/tmp`, without an accredited
license to copy them into the repo.

### CCITT Group 3 continuation — 2026-11-20

Synthetic vectors were added for Group 3 1D (runs white 3 / black 2 /
white 3) and Group 3 mixed 1D→2D (a 1D reference followed by two V(-1) and V(0)).
The rejection test for 2D on the first row remains. The check of a numeric
cadence of `K` was retired on 2026-11-22: PDF 1.7 §3.3.5 requires
interpreting all positive values alike and the libtiff differential vector
agrees with `K=1`, `2` and `4`.
Focused validation: eight `ccitt_bounded::tests` tests pass; `cargo fmt
--check` and `git diff --check` pass.

Group 4 remains partial for lack of a broad differential corpus. Group 3 1D/2D
and JBIG2 also keep pending normative/differential coverage.

### CCITT continuation and implementation state — 2026-11-20

T.4 allows a variable length of padding zeros before the EOL (§4.1.3);
the artificial rejection after 18 zeros was retired. The conservative work
calculation now reserves up to eight scan steps per byte. Tests were added for
24 padding zeros, `EncodedByteAlign` alignment between rows and the mixed-mode
RTC of six EOL+tag words (§4.2.4). The complete Group 3 1D vector, RTC included,
is also compared pixel by pixel with the independent `fax` decoder.
Current focused validation: `cargo test --offline --jobs 1 -p oxidize-pdf
--features compression --lib ccitt_bounded::tests` — 11/11; `cargo fmt --all
-- --check` and `git diff --check` pass. The matrix was updated, but CCITT remains
partial while a broader differential corpus is missing.

The earlier #882 changes were recorded in `e697fa84` and `f28b5ed6`. The
full suite has no closeout result yet.

Additional JBIG2 verification found that `decode_bounded_byte_filter`
turned Flate allocation/work limits into invalid data when adding PDF
context. The message conversion moved to the PDF dispatcher; the shared
`JBIG2Globals` path keeps the original `ResourceLimit` error. The two
regressions, `issue_637_flate_errors_test` (18/18), internal JBIG2 bounded
tests (22/22), public contracts (30/30) and the CCITT focused test (11/11)
pass. The broad normative/differential corpus and the full suite remain
pending.

### Temporary CCITT Group 3 vector — 2026-11-20

The bounded PDF path was compared with the Group 3 strip of `libtiffpic/g3test.tif`
(1728 × 1103, T4Options 0). The FillOrder 2 strip was inverted per byte and
`libtiff` produced the 238248-byte MSB-first reference. With `K=0`,
`EndOfLine=true`, `EndOfBlock=false`, `Rows=1103` and `BlackIs1=true`, the bounded
decoder delivered exactly the same bytes. TIFF SHA-256:
`d5b2e1a17338133aa95cb8a16d82a171f5b50f7b9ae1a51ab06227dc3daa81d5`; temporary
reference SHA-256:
`d0dabd76bd9147f1e225b7d99242abff278b393b9c8bddf7bf514f633a8d57db`. All the
material stayed in `/tmp`, not incorporated into the repo due to an
unverified license.

## Session handoff — 2026-11-19 (historical)

Branch `develop`, HEAD `83faabd3` (`Merge pull request #883 from
bzsanti/release/5.6.1`). The worktree is left uncommitted and with changes from
this #882 implementation. The authorization was synchronized in Vibeduck;
review 16: audit, contract, architecture and primitives completed;
`implement-jbig2` and `implement-ccitt` in progress; public integration and
conformance closeout pending.

Implementation present in the worktree: a budget shared by the filter
chain; bounded decoding of Flate, LZW, ASCII, predictors, CCITT and
JBIG2; strict CCITT without a 2D-to-1D fallback; JBIG2 page framing and
closeout validation; indirect globals resolved from `/DecodeParms`;
striped pages of unknown height and multipage standalone output ordered by
page number. The focused test
`standalone_decodes_multiple_pages_in_page_number_order` passes.

This does **not** complete T.88: segment type 54/T.45 palettes
and the text color sections, generic refinement regions (40/42/43),
auxiliary page buffers and cross-region/stripe limit validations are still
missing. Color output is not yet integrated. CCITT still lacks a full
corpus and differential comparison. The coverage table keeps pending rows and
must be reconciled when continuing; do not declare the implementation complete
nor close `implement-jbig2`, `implement-ccitt` or `conformance-close` before
resolving them with tests.

Recent validation evidence (2026-11-19):

- `cargo check --offline -p oxidize-pdf --features compression --lib --message-format short` — passed before the latest page-state changes.
- `cargo fmt --all -- --check` — passed after formatting the corrected fixtures.
- `cargo test --offline -p oxidize-pdf --features compression --lib standalone_decodes_multiple_pages_in_page_number_order -- --nocapture` — 1 passed; 6854 filtered out.
- Before adding the closeout/multipage control: CCITT unit tests 39/39, `ccitt_bounded` 3/3, JBIG2 bounded 9/9, PageBuffer 27/27, JBIG2 contracts 29/29 and indirect globals resolution 1/1.
- The full `--lib` suite executed in that phase had 6835 successes and 16 failures. It included inherited tests that accepted corrupt data, 20-byte Page Information fixtures, partial-success expectations and a chain-budget regression. This is a historical result prior to the green validation indicated in the current state.
- The test build warns that `decode_file`, `decode_embedded_stream` and `decode_segments` of the inherited router are unused.

Cleanup at close: `cargo-sweep 0.8.0`; the preview and run of
`cargo sweep --time 5 <workspace>` reported no expired artifacts in the
workspace `target/`. `/tmp/issue882-target` (~5.0 GiB) and
`/tmp/oxidize-jbig2-full` (~5.1 GiB) were preserved: they live outside the
workspace and their content was not clearly disposable. No `cargo test/check`
processes were active at close. No commit, staging, push or branch change was
made.

## Scope decision

Implement complete JBIG2 decoding coverage based on ITU-T T.88 (08/2018),
identical to ISO/IEC 14492:2019, including the incorporated normative
extensions of adaptive templates and colour where applicable. For the PDF
JBIG2Decode filter, also respect the PDF monochrome-image contract. Also
implement CCITT Group 3 1D/2D and Group 4 with PDF parameters. The initial
audit will contrast the normative decoding functions against the existing
code, tests, fixtures and dependencies. No segment, mode or feature counts as
supported if it is silently ignored, recovered as an undeclared partial
output, or lacks evidence.

Normative and technical references:

- ITU-T T.88 (08/2018), status and relationship with ISO/IEC 14492:2019:
  https://www.itu.int/ITU-T/recommendations/rec.aspx?id=13688
- Table of contents of the current T.88 edition (08/2018):
  https://www.itu.int/dms_pubrec/itu-t/rec/t/T-REC-T.88-201808-I%21%21TOC-HTM-E.htm
- Table of contents of T.88 (clause structure):
  https://www.itu.int/dms_pubrec/itu-t/rec/t/T-REC-T.88-200002-S%21%21TOC-HTM-E.htm
- ITU-T T.89, complementary profiles and conformity tests:
  https://www.itu.int/rec/T-REC-T.89-200109-I/en
- Amendment 3 of T.88: colour coding extension, incorporated in the current
  edition per the ITU-T history:
  https://www.itu.int/ITU-T/recommendations/rec.aspx?lang=en&rec=11312
- Adobe PDF Reference 1.7, filters, parameters and PDF semantics:
  https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/pdfreference1.7old.pdf

T.89 and the real corpora are complementary evidence, not substitutes for the
general normative coverage of T.88. The contract covers the decoder; it does
not intend to implement image design/coding. The output format must represent
the T.88 colour extensions without losing them; the monochrome output of
JBIG2Decode is validated separately according to PDF.

## Initial diagnosis of the checkout

On `develop`, `decode_stream_with_limit` rejects CCITT and JBIG2 for lacking
bounded decoders. Unbounded implementations already exist in
`parser/filter_impls/ccitt.rs` and `parser/filter_impls/jbig2.rs`, but they
require normative characterization before being reused. In particular:

- CCITT Group 3 2D currently falls back to the 1D route.
- JBIG2 ignores unknown segment types and, on some parsing or processing
  failures, carries on or finishes with whatever it had decoded.
- The JBIG2 decoder supports globals in its internal structure, but the PDF
  integration must resolve indirect references and decode and limit the global
  stream correctly.
- There are existing segment and bitmap limits, but it has not been shown
  that they cover the full budget nor all intermediate allocations.

These points are preliminary findings, not an exhaustive inventory. Phase 1
must verify them on the implementation HEAD and complete the matrix.

## Phase 1 — Coverage inventory and current architecture

Create a finite requirement → implementation → test → state matrix. Review
the T.88 decoding clauses and the requirements of the PDF filters:

- JBIG2 container: headers, sequential/random organizations, known/unknown
  lengths, references, associations, pages, stripes and terminators.
- All the normative segment types needed for the image functions: symbol
  dictionaries, text regions, patterns, halftone, generic regions, refinement,
  page information and composition.
- Huffman, arithmetic and MMR variants, tables/contexts and all
  normatively valid parameter combinations.
- JBIG2 globals: resolution of PDF references, stream decoding,
  dependencies, reuse and limits.
- CCITT Group 3 1D/2D and Group 4: line codes/modes, EOL, alignment,
  termination, `BlackIs1`, `Columns`, `Rows`, `DamagedRowsBeforeError` and
  recovery allowed by the specification.
- Error contracts: differentiate expressly allowed recovery from
  truncation, invalid references, malformed data and missing support.

Record each row as `pending`, `incomplete` or `demonstrated`, with test and
file references. Do not mark support based on comments, logs, the existence
of a function or a usual corpus. A practical corpus helps discover failures,
but does not demonstrate coverage of all of T.88.

The audit will also include the dispatch of the other PDF image filters
(DCT/JPEG, JPX/JPEG 2000 and the formats present in the project) to detect
relevant gaps. Any additional normative gap is recorded and classified in the
matrix as a necessary part of the objective or as a separate finding with
evidence and consequence; complete coverage of the PDF image standard will not
be claimed without resolving that classification.

## Phase 2 — Bounded contract and RED tests

Fix the API contract before changing codecs. A bounded decoding must return
the complete output within the budget or fail with an explicit error. It must
never escape to an unbounded route nor report success with an inadvertent
partial output.

The limits must propagate through input, output, dimensions, intermediate
memory, segment count/length, globals, references, symbols, contexts and
composition complexity. Validate integers and sizes before reserving memory;
account for a compact input producing large intermediate structures. The limit
tests must be discriminating and check the allocation path, not only the final
`Vec` size.

Add RED tests first for:

1. One positive vector per segment type, coding mode and applicable matrix
   parameter, isolating the function tested.
2. JBIG2 combinations: shared references and dictionaries, multiple pages,
   stripes, composition and streams with `JBIG2Globals`.
3. Distinct CCITT outputs for Group 3 1D, Group 3 2D and Group 4, including
   image sizes and parameters.
4. Filters alone and filter chains in the correct PDF order, with parameters
   associated with the corresponding filter.
5. Empty input when valid, truncation at every structural boundary,
   inconsistent lengths, overflow, nonexistent references, invalid
   parameters, unsupported segment/mode and malformed data.
6. Limits exceeded in output, width/height, area, intermediate memory, segment
   count and size, globals, references and symbol structures.
7. Normative recovery allowed, tested separately from failures that must
   produce an error; the recovery result must be explicit.
8. Differential comparisons against independent implementations and available
   conformity vectors, without computing the oracles with the code under test.

Small synthetic fixtures validate boundaries and parameters; conformity
vectors validate the codec; corpora of real PDFs validate integration. Each
fixture will have origin/license, checksum, the requirement it covers and the
expected output.

## Phase 3 — SOLID design with testable boundaries

Separate the responsibilities that the matrix requires testing independently:

- Container parser: JBIG2 framing and structural validation.
- Segment/page manager: dependencies, references, states and order.
- Entropy coders: Huffman, arithmetic and MMR readers with uniform
  exhaustion and budget contracts.
- Segment decoders: symbol, text, pattern, halftone, generic, refinement and
  the remaining required clauses.
- Composer: pages, stripes, regions, combination operators and validated
  dimensions.
- PDF resolver: `DecodeParms`, indirect references and `JBIG2Globals`.
- Budget context: shared limits and accounting, without letting any stage
  reset or ignore them.

Concrete application of SOLID:

- **SRP:** each component owns one responsibility that can be tested
  separately; do not concentrate parsing, codec, composition and budgets in a
  single function/object.
- **OCP:** adding segments/modes must not require weakening validations or
  modifying the global resource policy.
- **LSP:** all codecs and variants keep the same contracts for errors,
  output and budgets.
- **ISP:** small interfaces for reading, entropy, budget and pixel emission;
  not one generic interface with irrelevant methods.
- **DIP:** orchestration depends on decoding contracts; the
  Huffman/arithmetic/MMR details and PDF resolution stay behind explicit
  boundaries.

Do not introduce abstractions without a matrix requirement that justifies a
boundary. Keep compatibility wrappers for unbounded APIs only if they preserve
their semantics and cannot be used from the bounded route without passing a
budget.

## Phase 4 — Implementation RED → GREEN → REFACTOR

Work in coherent increments and do not advance leaving an acceptance row
without evidence:

1. **Budget and primitives:** bit readers, checked arithmetic, errors and
   bounded allocations. GREEN for overflow, truncation and resource
   exhaustion.
2. **JBIG2 container:** headers, lengths, references and page control. Every
   structural error that invalidates the stream must fail, not end the loop
   and produce an apparently valid page.
3. **Coders:** complete the required Huffman, arithmetic and MMR with unit
   vectors and limits.
4. **Segments:** implement each non-demonstrated matrix row, with prior RED
   tests and its own positives/negatives. No required type is ignored.
5. **Globals and composition:** resolve dependencies and compose the outputs
   per T.88/PDF, with shared limits and integral tests.
6. **CCITT:** complete 1D, 2D and Group 4; replace the 2D→1D fallback with
   the correct decoding and validate parameters/recovery.
7. **Public API:** integrate dispatch, DecodeParms and filter chains into
   `decode_stream_with_limit`; propagate the remaining budget to every stage.
8. **Regression/conformity:** vectors, corpora, differential and adversarial
   resource cases; complete review of every matrix row.

Keep the RED/GREEN/REFACTOR cycle in every increment. A harness failure does
not count as a functional failure. Do not change oracles to accommodate the
implementation's output.

## Closing criteria

- Every decoding clause/row of the scope has an executable test and evidence
  in the final state of the code.
- The matrix contains no ignored requirements, undeclared partials or rows
  pending demonstration.
- JBIG2 and CCITT are decoded through bounded APIs, including the applicable
  parameters, globals and PDF filter chains.
- Invalid/truncated data fails explicitly; recovery exists only where it is
  normative and its result is not confused with complete success.
- The budgets are honored during parsing, decoding, intermediate allocations
  and composition.
- Unit, conformity, differential and regression tests are executed and remain
  referenced in the closing report.
- Findings of other image filters are resolved or documented with a concrete
  scope and consequence; no coverage broader than what the matrix proves is
  asserted.

An implementation closeout is not a merge, publication or release.

### Additional handoff — T.88 text audit

The temporary sample `codeStreamTest1_TT1.jb2` still does not close
conformity: the sample software matches the expected BMP exactly, while
`jbig2dec` reports 6 instances for 5 declared and the bounded decoder exhausts
the stream. The bounded ID table expands the lengths `[1, 1, 0]`, consistent
with §7.4.3.1.7 and B.3; it was not altered from a single contradicting
oracle. Keep `jbig2-conformance` in progress: the TT9/TT10 positive samples
documented below confirm two routes, but they do not resolve the TT1
disagreement nor the complete matrix.

### Continuation 2026-11-21 — two positive JBIG2 samples

Only in `/tmp`, an EOF segment number 3, type 51, page association 0 and
length 0 (11 bytes) was appended at the end of each copy of
`F01_200_TT9.jb2` and `F01_200_TT10.jb2`. The originals remained intact.
With that explicit close, `decode_file` produced for both a page of
1728 × 2339 whose monochrome bitmap matches the reference BMP byte for byte.
`jbig2dec` 0.20 produced a PBM identical to the same BMP, normalizing row
order and polarity; TT10 emitted a warning about the termination marker.
They are therefore positive differential evidence of the existing route, with
that warning recorded, and not a pending decoder fix.

SHA-256 of the original `.jb2` files: TT9
`5df3629622b458ddd3ea5f66e6b124c91ed1d62f815474a55e3138784e911b5d`,
TT10 `b5f2db789f47922a68fe9bffa15dc6e6bdc0dbe40aa9ee7cbe0afbf5e43e59f1`.
The two reference BMPs share SHA-256
`4b8862e3d88c64c7a0a7d8016c603869a07ff21056f59be74631b66a9be7dd49`.
The copies, the outputs and the harness remain in `/tmp`; the license of the
corpus has not been verified to incorporate it into the repository.

### Continuation 2026-11-21 — `EncodedByteAlign`

PDF Reference 1.7, table 3.9, specifies `0` fill bits before the next line
when `EncodedByteAlign=true`. The bounded route skipped those bits without
checking them. A two-row test flips one fill bit without altering the row
codes: it failed in RED and passes after validating the zeros. The decoder
only demands that padding when there is another row or an `EndOfBlock`
marker; with fixed `Rows` and no EOB it reads no padding after the last row.
13/13 CCITT focal tests pass; the normative coverage stays partial.

### Continuation 2026-11-21 — unknown height without EOB

PDF Reference 1.7, table 3.9, allows `Rows=0` and `EndOfBlock=false` to end
at the end of the filter's data. The bounded route rejected that combination.
A positive regression of one and two complete rows failed in RED; the
implementation now stops at EOD only after a complete row and allows the
padding of the final byte. An extra byte with a truncated row produces an
error. 14/14 CCITT focal tests pass; the full matrix remains partial.

### Continuation 2026-11-21 — EOD before `Rows` and budget

PDF Reference 1.7, table 3.9, specifies that with `EndOfBlock=false` the
filter terminates upon reaching `Rows` or EOD, whichever comes first. The
bounded route rejected a complete row with `Rows=2` and a maximum output of
one byte: it assumed it had to produce two rows. The new public test failed
in RED and now accepts the complete row, but rejects an extra byte carrying
an invalid row. The `Rows=0` output reservation was also bounded before
inserting rows.

With `EndOfBlock=true`, EOB prevails over `Rows`. A Group 4 regression of two
rows with `Rows=1` failed in RED when using the exact allocation limit. The
budget now computes the temporary space requested by the two transition
tables and the row, and accounts for all rows permitted by the output limit
when EOB prevails. The test passes with 50 bytes of requested allocation and
rejects 49. CCF-04 and CCF-05 continue partial for the remaining matrix
cases.

The first EOD detection was too early: it stopped Group 4 inside the last
byte although another valid row remained. The suite caught four regressions.
The decoder now attempts the next row and only takes EOD after a complete row
when the remaining final bits are zero fill (at most seven bits); an
additional valid row stays subject to `Rows` and the output limit. The
inherited test that demanded an error after a complete row with `Rows=2` was
adjusted to the PDF EOD contract. Final verification: 15/15 CCITT focal
tests, 6869/6869 library tests with `--features compression` (3 ignored),
`cargo fmt --all -- --check` and `git diff --check` pass.

### Continuation 2026-11-21 — T.4/T.6 uncompressed extension

The tables 4/5 of T.4 and §2.3.1/table 4 of T.6 establish the selector `111`,
raw pixel codes and exits from `0000001T` to `00000000001T`. A Group 3 vector
with a 1D first row and 2D second failed in RED for an unsupported extension.
The `row_2d` route now recognizes the selector and decodes the patterns
inside the row; an exit vector with four whites and `T=1` returns to
horizontal mode and produces exactly `01000011` (0x43). The same
extension/exit sequence passes in Group 4. The reserved selector `110` fails
explicitly.

T.6 allows an uncompressed pattern to cross the end of a row. The current
route lacks the between-rows state needed for that case and rejects it when
the raw code reaches the boundary without leaving the mode; entry from a T.4
1D line also remains pending. Poppler rejected the temporary PDFs with
`Bad two dim code (0001)`, so it does not accredit the positive output. The
test vectors were derived from the ITU tables, and an independent oracle that
supports the extension is required. CCF-02/03 stay partial. Verification:
6870/6870 library tests passed with `--features compression` (3 ignored);
`cargo fmt --all -- --check` and `git diff --check` also passed.

### Continuation 2026-11-22 — uncompressed extension between rows

The T.6 route preserves the uncompressed mode and up to five pending pixels
of a code when a row ends. At this stage it also preserved the colour bit `T`
if an exit code ended exactly at the row boundary; the later differential
comparison corrected that behavior. Three vectors check a five-white pattern
spread across rows, an exit ending at the boundary and an exit whose whites
cross the boundary; both full bitmaps, the output limit and the truncated
entry are verified. T.6 §2.3.1 authorizes concatenating the pixels of both
rows into a single pattern.

The T.4 entry from a 1D row recognizes `000000001111`. One test encodes
white 3, a raw black pixel, an exit with two whites and `T=1`, and the
continuation with a black run; a second 2D row validates the reference
transitions. The row crossing from that 1D route is still explicitly
rejected. The T.4 semantics of between-row crossings, with EOL and mode tag,
require further verification before being implemented. The library suite
passed 6872/6872 tests (3 ignored); format and `git diff --check` passed. The
integration suite has not been run after this change.

### Continuation 2026-11-22 — T.4 row boundary

T.4 §4.2.2 requires an EOL at the end of every row and a tag before the
next; T.6 §2.3.1 expressly allows concatenating the end of one row and the
start of the next into a single uncompressed pattern. Therefore CCF-02 was
refined to demand exact closure before EOL and rejection of patterns that
overflow a Group 3 row; CCF-03 keeps the valid T.6 crossing.
Sources: https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.4-200307-I%21%21PDF-E&lang=e&type=items
and https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.6-198811-I%21%21PDF-E&lang=e&type=items.

One RED test showed that a T.4 exit code with `T=1` ending exactly at the
row boundary wrongly coloured the next 2D row black (`0xF0` versus `0x00`).
The Group 3 route now discards that colour when closing the row; the next row
starts with the imaginary white element that T.4 defines. Entry vectors from
1D and 2D pass in GREEN. The independent differential oracle for this
extension remains pending. The library suite passed 6873/6873 tests
(3 ignored).

### Continuation 2026-11-22 — uncompressed-mode differential corpus

`oxiarc-tiff` 0.4.2 (Apache-2.0, crate SHA-256
`97e2b503a9677aafc3ff46b12dce9d9f21bd0d7c8dd9925b7e02f77e797211c1`)
was executed outside the repository through `compression::encode` and
`compression::decode_into`. Three independent strips of 16 × 4 pixels,
Group 3 1D, Group 3 mixed and Group 4, were frozen in
`uncompressed_rows_match_independent_tiff_encoder`; all three match
`aa55cc33f00f9966`. The temporary probe also confirmed `0x43` for the
extension within a Group 3/4 row and two white rows when the exit code ends
exactly at the boundary. It remains at `/tmp/issue882-oxiarc-probe`.

That corpus detected two previously uncovered defects: Group 3 rejected the
exit code without pixels emitted after the last pixel and before EOL; Group 4
read it as the start of the next row and changed its colour. Both closes are
now consumed at the end of the row. The T.6 route keeps the state when a code
still has pending pixels for the next row. `oxiarc-tiff` rejects that
crossing as `Overrun`, so it is a positive oracle only for the within-row
cases. The library suite passed 6874/6874 tests (3 ignored). The complete
integration suite remains pending since the last extensions. Format, diff and
Clippy with `-D warnings` for the library with `compression` also passed.

### Continuation 2026-11-22 — IAEX diagnosis in the TT3 corpus

The temporary differential probe was repeated against the current worktree.
The strict route obtains `ExportRun = -5` in `codeStreamTest1_TT3`, TT4, TT7,
`codeStreamTest2_TT6` and `codeStreamTest3_TT8`; in TT5 it obtains `-76`.
`text_region/entropy.rs` now includes the type and value of the integer in
the range error, without accepting the invalid data. The T.88 §6.5.10
contract uses EXRUNLENGTH to advance through an array of exported symbols; a
negative length does not define a valid span:
https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items.

`jbig2dec` 0.20 again emitted for TT3 `exporting more symbols than
available (4294967285 > 3), capping` in segment 1 and warned that the text
region referred to no dictionaries and had 6 instances for the declared
count. Its 64 × 56 PBM, SHA-256
`ff3af5d2ad50b984ef6cf597ccde05bb06d29a659340da8bccb67e34b37214dd`,
differs by 34 image bytes from the normalized reference BMP; the BMP has
SHA-256 `5c5b7942f62f400ec7a87632ceed2cb40da1e8b909fb4cd175f8f7470fbd575e`.
This does not prove the corpus invalid nor the bounded decoder correct: both
decoders reach an out-of-range export run, but not the same value. The codec
was not changed on that evidence.
`cargo test --offline --jobs 1 -p oxidize-pdf --features compression --lib
--quiet` passed 6874/6874 tests (3 ignored), and the integration contract
`issue_882_jbig2_contracts` passed 30/30.

The inspection of `Jbig2DEC.cpp` in the A20180829 sample software clarifies
its scope as an oracle: in the symbol-dictionary route it reads two IAEX
values into `tempD1` and `tempD2` (lines 814–815 and 925–926), but never uses
those values afterwards; they are its only references apart from the
declaration. Its encoder also writes two zero-valued IAEX entries on one
route (`Jbig2ENC.cpp` 434–435). Therefore, the sample BMP does not
demonstrate the normative export of TT3's symbols. The next step was to audit
the existing positive vectors and extend IAEX coverage; comparing MQ traces
remains useful if a normative vector contradicts the current decoder.

The embedded fixture `annex-h-globals.jb2` + `annex-h-page.jb2`, already
tested by `public_decode_matches_independent_pixels_and_limits_shared_references`,
was decoded separately with `jbig2dec` 0.20. Its 64 × 56 PBM (SHA-256
`baa8dda5fa5ae1f93d0c89868f9f6a4e2ad2dc247f2fdedaafc289df4564e743`)
matches all 448 pixel bytes of `!annex-h-samples.bin`, the expectation of the
public test. The SHA-256 of globals, page and samples are respectively
`54ddceaeafc868a733bd6249aaab5383f27b0fecc12e299d3460b9835b1bca3a`,
`8842dc34513354a5f4922fb289e395e4bfb7d6ecaee2f1450bc2c9f8e7c62317` and
`7bbdfdb2a5f10f6a54510dfd6f38e68020267c750923d9893ca7c0a06ac87f91`.
This agreement accredits one positive dictionary-and-page path, without
resolving the export combinations of TT3 or the complete JBG-06 matrix.

### Continuation 2026-11-23 — two PDF images with shared `JBIG2Globals`

`generate_jbig2_pdf_shared_globals_oracle.py` was added; it creates a
two-page PDF whose `/JBIG2Decode` XObjects both point to the same indirect
object `/JBIG2Globals 9 0 R`. `qpdf --check` accepts the PDF and Poppler
24.02.0 extracts samples `bf` for 2×1 and `5f,bf` for 3×2. The four
reproducible artifacts and their SHA-256 values are recorded in
`provenance.json`. The public contract reuses the same resolved global stream
for both filters and checks the exact output limits (1/0 and 2/1). The same
contract opens the PDF with `PdfDocument`, resolves the two XObjects and
decodes their streams with `decode_stream_with_limit`, which follows the
indirect reference to global object 9. JBG-13 stays partial: other segment
combinations across streams are missing.

### Continuation 2026-11-23 — filter dispatch budget

The bounded route and the `JBIG2Globals` decoding now charge to the shared
budget the storage of the filter-name list and one Work unit per stage. A
RED/GREEN regression fixes the Allocation boundary of an empty
`ASCIIHexDecode` global at `256 + size_of::<&str>()` and the Work boundary at
4; the existing chain tests were updated with that cost. The 12 focal globals
tests and the whole `--lib` suite pass (6977 correct, 3 ignored). API-06 and
JBG-13 remain partial per the coverage matrix.

### Continuation 2026-11-23 — halftone arithmetic templates

The Annex H subset generator creates halftone template variants 0, 2 and 3,
with and without HENABLESKIP and a shifted grid. The three variants without
skip agree on 448 raster bytes across the public route, Poppler 24.02.0 and
`jbig2dec` 0.20. The variants with skip for templates 2 and 3 match
`jbig2dec`, but Poppler reports leftover bytes and gives different pixels. The
template-0 variant with skip leaves unconsumed arithmetic bytes; the bounded
route rejects it. The hashes and the scope of each probe are recorded in the
audit. JBG-07 continues partial: a sample must encode skipped cells in the
arithmetic stream itself and its output must be contrasted with independent
oracles before closing HENABLESKIP. The 73 public JBIG2 contracts, format,
Clippy with `-D warnings` and `git diff --check` pass. One full package suite
run with `--features compression` emitted no results after several minutes and
was interrupted; it is not recorded as a validation of this state. The library
suite of the current state does finish: 6979 passing tests, 3 ignored, 0
failures (`cargo test --offline --jobs 1 -p oxidize-pdf --features compression
--lib --quiet`). Trimming between one and four final bytes of the template-2
region with skip was tried: Poppler stops warning about leftover bytes when two
are removed, but `jbig2dec` then warns that it cannot find the arithmetic
end marker and its pixels still differ. The trim does not constitute a valid
oracle and was not added to the repository.

### Continuation 2026-11-23 — Flate integration gate

The first global rerun with four jobs reached the integration tests and found
a failure in `caller_limit_cannot_raise_the_absolute_flate_cap`: the bounded
route exhausted Work at 256 MiB through the filter-dispatch charge before
emitting the Output error the assertion expected. The test was adjusted to
accept both limits on that route; the legacy route keeps its exact Output
expectation. The focal test passed. The rerun ended with code 0:
`cargo test --offline --jobs 4 -p oxidize-pdf --features compression --quiet`
passed library, integration and documentation; in the library it was 6979
passing and 3 ignored. The slow integration test
`test_complete_matrix_preserves_nested_shape_actualtext_and_sparse_mcids`
also finished correctly. Format and `git diff --check` pass.

### Continuation 2026-11-23 — CCITT Group 4 differential breadth

The round-trip test with the `fax` encoder and decoder expands its matrix from
11 to 138 widths, twelve varying rows and both polarities for the bounded
route. The focal case passes. A temporary probe enabled libtiff's uncompressed
extension options for the 110-strip corpus but produced identical bytes; it
was not added as an oracle of that extension. The libtiff 4.5.1 reader applied
to a temporary TIFF of the T.6 cross-row extension reported `Uncompressed data
(not supported)`; it also contributes no oracle for the crossing. Format,
Clippy and `git diff --check` pass after widening the widths test.

### Continuation 2026-11-23 — Huffman dictionary close

A public test added a `0x5a` byte to the Huffman dictionary body of the export
fixture and updated the segment length. The decoder accepted it in RED because
`decode_huffman` returned the symbols after the export runs without checking
the reader's final position. It now discards only the remaining bits of the
last byte, as T.88 §7.1 prescribes, and rejects the complete bytes afterwards.
The regression, the original fixture and the 35 focal dictionary tests pass.
`jbig2dec` 0.20 tolerates the extra byte; the rejection is our own strict
validation. The JBG-02 row stays partial.

### Continuation 2026-11-23 — Huffman text region close

The same extra-byte mutation, applied to text region 18 of the export
fixture, failed in RED: `Entropy` only verified the end of arithmetic blocks.
The common close now checks the Huffman reader position, without examining the
padding bits of the last byte. The GREEN test and the original fixtures pass;
the same close covers Huffman dictionaries with refinement. 75 public JBIG2
contracts, 6979 library tests (3 ignored), format, Clippy with `-D warnings`
and `git diff --check` pass. The full global suite with compression was rerun
after the second adjustment and ended with code 0, including integration and
documentation. JBG-04 stays partial.

### Continuation 2026-11-23 — zero-row generic region

An indeterminate-length generic MMR region with zero real rows and no encoded
data remains valid. Inserting one byte before the marker made the route drop
it, because the `height=0` case skipped the decoder. The regression failed in
RED and passes after rejecting encoded data when there are no rows. The three
focal contracts of this family pass. The full suite with compression ended
with code 0 after the change; 6980 library tests passed, 3 were ignored, and
the 75 public JBIG2 contracts hold. Format, Clippy and `git diff --check` also
pass. JBG-03 remains partial for other framing variants.

### Continuation 2026-11-23 — generic MMR close with known length

T.88 §6.2.6 permits an optional EOFB when the block length is known. The
generic MMR route consumed the rows and discarded the rest of the segment. A
public regression added `0x5a` after the bitmap of a 1×1 auxiliary generic
region; it failed in RED and passes by demanding that the remainder be only an
optional EOFB or the last byte's bits, with no extra complete bytes when EOFB
is absent. A variant with the 24-bit EOFB after the row code still decodes the
same pixel. Halftone plane consumption stays separate. 77 public JBIG2
contracts and 6980 library tests (3 ignored) pass. The full suite with
compression ended with code 0 after this change; format, Clippy and
`git diff --check` also pass. JBG-03 stays partial. The auxiliary generator's
`--generic-eofb` mode reproduces the temporary stream (SHA-256
`433404ef66e1af645e491a642afab029b294c8d8dec45ecc24d158082ea5ee86`)
and its PDF (SHA-256
`eac6ea32b3f079f6843cde4521f32eebc9a49c9654f2a82e3740d0f9d1230097`).
`qpdf --check` passes and Poppler 24.02.0 extracts one black pixel. `jbig2dec`
0.20 rejects the intermediate generic segment as unimplemented; the positive
external oracle of this variant is Poppler.

### Continuation 2026-11-23 — mandatory EOFB in MMR planes

T.88 §6.2.6 requires EOFB in halftone grey planes, since each plane's length
is determined by that marker. The libtiff fixtures keep their EOFB. New
mutations of the marker in one-plane and two-plane regions are rejected as
invalid data; the five focal contracts keep passing. The existing route with
`EndOfBlock=true` and `Rows=0` already met that condition. JBG-07 stays
partial for the rest of its variants.

### Continuation 2026-11-23 — patterns MMR without EOFB

T.88 §6.2.6 permits omitting EOFB in pattern dictionaries because the MMR
block length is known from the segment. Public contracts confirm the same
raster when removing the marker from two libtiff dictionaries (2 patterns 1×1
and 16 patterns 4×4) and reject one complete byte added to each block without
EOFB; with EOFB, the remaining byte is skipped. The generator's
`pattern_no_eofb` mode reproduces a PDF that Poppler 24.02.0 renders as P4 2×1
with raster `0x40`, same as the bounded route. The PDF and the temporary
stream have SHA-256
`3dcfdfd999c896c393aa98c4a76a4fa7cb54ae00329280881c170fcdddd2c4f8`
and `d123868d63316e6e536bb6c1208630ce5bb12beee80fbd0df9de4f9be95c12ce`,
respectively. JBG-08 remains partial for the other combinations.

### Continuation 2026-11-23 — raw padding in Huffman dictionaries

T.88 §6.5.9 demands zero padding bits on every row of an uncompressed
collective bitmap (`BMSIZE=0`). A public contract derived from the MMR fixture
builds a Huffman dictionary with table B.1 and raw 2×1 symbol `0x80`; the
raster does not change. The `0x81` mutation of the last byte passed in RED
because the surplus bits were ignored. The bounded route now checks the last
byte of each row and rejects that mutation. A two-row variant accepts second
row `0x00` and rejects `0x01` on that row, even when it falls outside the
visible page. After widening page and region to 2×2, two raw rows
`0x80, 0x80` render both rows and `0x81` on the second is rejected. A third
variant changes the symbol width to eight pixels: it accepts `0xff` without
padding and renders `0xc0` on the two-pixel page. The 77 public JBIG2
contracts, 6980 library tests with compression (3 ignored), format, Clippy and
`git diff --check` pass. JBG-02 remains partial.

### Continuation 2026-11-23 — duplicated profiles in random access

T.88 §7.4.12 allows at most one profiles segment per page. The early
validation caught sequential duplicates, but a random-access file with
profiles 2 and 3 associated to the same page returned `Ok`: all headers were
examined before the profiles map was populated. The public test failed in RED.
`process_profiles` now rejects the duplicate at the start of the data pass,
before reserving the list; the sequential and random cases pass. A two-page
random file with distinct own profiles keeps both pages identical to the
original fixture. The 77 public JBIG2 contracts, 6980 library tests with
compression (3 ignored), format, Clippy and `git diff --check` pass. JBG-12
remains partial.

### Continuation 2026-11-23 — known-length MMR after EOFB

T.88 §6.2.6 distinguishes extra complete bytes without EOFB, which the
bounded route keeps rejecting, from bytes left after EOFB has finished a
block of known length. The `EOFB + 0x5a` case failed in RED and now preserves
the raster of a generic region and of two pattern dictionaries. The JBIG2
close also skips the remaining bits of the last byte; generic regions and
halftone planes with non-null padding bits decode the same bitmap.
Poppler 24.02.0 agrees for the generic region with the trailing byte and for
the generic and halftone non-null paddings. The generator mode
`--generic-eofb-trailer` reproduces PDF SHA-256
`15a01aef6f6ced8ae6544bd2a1872a9c774f611f5eaf293e4f1b05c6854d456d`
and stream SHA-256
`f46f9f6cc80cdedfde9881c88d799599724630199811c9ac4f771d1702c0f3d8`.
77 public JBIG2 contracts, 6980 library tests with compression (3 ignored),
format, Clippy and `git diff --check` pass. JBG-03/JBG-07/JBG-08 continue
partial.

### Continuation 2026-11-23 — Huffman BMSIZE and EOFB

The MMR symbol-dictionary fixture allows varying `BMSIZE` through its custom
Huffman table without altering the rest of the flow. A new public contract
confirms the same raster with a two-byte block without EOFB and with a
six-byte block (`EOFB + 0x5a`), and rejects a three-byte block that adds
`0x5a` without a marker. The T.88 §6.2.6 rule is thus proven on this route in
addition to generic regions and patterns; an external oracle is still missing
for the symbol mutations. 78 public JBIG2 contracts, format and
`git diff --check` pass; JBG-06 stays partial.

### Continuation 2026-11-23 — third CCITT recovery row

The in-house C probe `probe_ccitt_recovery_libtiff.c` places the strips of
`generate_ccitt_recovery_oracle.py` in a TIFF Group 3 1D 8×3. Libtiff 4.5.1
reads `ff 00 00` in the control and in the damaged strip, with a length-9
warning for its second row. It confirms that the third encoded row is white;
it does not apply the PDF substitution of the second row, so it is not a
complete oracle of `ff ff 00`. The MIT source, hashes and result are recorded
in `provenance.json`. CCF-04 stays partial.

### Continuation 2026-11-23 — JBIG2 stripes with zero maximum size

T.88 §7.4.8.6 lets a known-height page declare the `striped` bit without
using `End of stripe`; it also lets the first stripe of an unknown-height page
end at row zero when the declared maximum is zero. A public contract failed in
RED because the bounded route rejected any zero maximum. It now decodes both
cases, rejects a stripe ending at row one and initially allocates a single row
to unknown-height pages, regardless of the declared maximum. With maximum
32 767, the 8×1 page fits an allocation budget of 20 000 bytes. Poppler
confirms the raster of the known-height variant in PDF; the unknown-height one
keeps only the normative check because Poppler reports `invalid width/height`.
79 public JBIG2 contracts pass. JBG-11/JBG-14 remain partial.

### Continuation 2026-11-23 — UCS-2 characters in JBIG2 comments

T.88 §7.4.15.2 defines the two-byte comments as UCS-2. The terminator
validation accepted surrogate units `D800–DFFF` in names and values. A
full-page contract failed in RED and now rejects those cases while accepting
U+0438. The two earlier negative cases were fixed to include a full page and
check the error reason; before, they could pass only because the page was
missing. JBG-12 stays partial. 80 public JBIG2 contracts and 6980 library
tests pass with `compression` (3 ignored), plus format, Clippy and
`git diff --check`.

### Continuation 2026-11-23 — CCITT width and `K` limits

The 110-strip libtiff corpus confirms that `K=i64::MAX` decodes like the other
positive values in Group 3 mixed and that `K=i64::MIN` keeps Group 4, per
PDF 1.7 table 3.9. A T.6 V(0) row of 500 000 pixels failed in RED with
`working buffers exceed the decoder limit` despite the exact scratch
4 500 016, output 62 500 and Work 500 008. The internal 4 MiB cap now applies
only to the budget-less API; `DecodeBudget` governs the public route. The test
checks the exact limit and one less in allocation, output and work.
CCF-02/03/05 stay partial. 6981 library tests with `compression` (3 ignored),
80 public JBIG2 contracts, format, Clippy and `git diff --check` pass.

### Continuation 2026-11-23 — MMR scratch shared with JBIG2

The T.6 helper also rejected a 500 000×1 JBIG2 MMR region after the JBIG2
route had charged its 4 500 016 bytes of scratch to the budget. A public
contract failed in RED with the fixed 4 MiB cap. The helper now receives that
cap explicitly only for budget-less CCITT calls; the JBIG2 region returns
62 500 white bytes and an Allocation limit of 4 000 000 rejects it.
JBG-03/JBG-14 stay partial. 81 public JBIG2 contracts and 6981 library tests
pass with `compression` (3 ignored), plus format, Clippy and
`git diff --check`.

### Continuation 2026-11-23 — three 2×3 MMR patterns

An in-house C generator uses libtiff to encode three 2×3 patterns and two
3×1 MMR planes. The grid selects indices `[2,0,1]` from a dictionary with
`GRAYMAX=2`, a non-power-of-two case. The public route produces native rows
`8c 4c 8c` and PDF samples `73 b3 73`, limit 3 accepted/2 rejected.
`qpdf --check` passes and Poppler 24.02.0 `pdfimages -png` extracts the very
same samples. The stream and the four in-house strips are kept as fixtures;
sources, hashes and oracle scope are recorded in `provenance.json`. A fourth
strip changes the low plane to form the invalid index 3; it is explicitly
rejected without a partial image. JBG-07/JBG-08 stay partial. 82 public
JBIG2 contracts, format, the provenance JSON and `git diff --check` pass; the
last full library run keeps 6981 passing tests and 3 ignored.

### Continuation 2026-11-23 — effective operator on colour pages

The colour page renderer applies REPLACE to its layers. An immediate binary
region with the OR operator on a colour page whose default operator was also
OR reached that route and was returned as if it were REPLACE. A check of the
effective operator was added before composing, plus a case that demands an
explicit rejection. Colour regions with REPLACE keep their verified pixels and
coverage. JBG-11 and full coverage of colour operators stay partial. The 56
tests of the bounded JBIG2 module, the 82 public JBIG2 contracts, format and
`git diff --check` pass. No partial commit was made.

### Continuation 2026-11-23 — halftone with an empty grid

Two reproducible fixtures use a dictionary of two MMR patterns and a 0×1 grid
on a 2×1 page. The public contract failed in RED with
`zero bitmap dimension`; the bounded route now returns the default regional
bitmap without creating zero-dimension buffers. A later review of T.88 §6.2.6
and Annex C corrected the MMR case: its bitplane demands EOFB even with no
pixels; the current fixture contains it and the empty payload is rejected. The
arithmetic plane keeps its `ff ac` terminator. Poppler extracts PDF samples
`ff` but warns of three extra bytes for the MMR EOFB; `jbig2dec` rejects the
zero width. The MMR result does not count as a conformant differential oracle
and JBG-07 remains partial. No partial commit was made.

### Continuation 2026-11-23 — halftone syntax in the legacy API

Three incorrect acceptances were removed from the legacy public route:
`GRAYMAX=u32::MAX` no longer panics on `+1`; the halftone header demands the
21 bytes that include both grid-vector components; the reserved operators 5–7
and the MMR template/skip bits are rejected instead of being turned into OR or
decoded. Each defect was first confirmed with a RED test. The bounded route
already validated the segment fields. 25 tests of the halftone module, 58 of
the legacy JBIG2 module and 83 public JBIG2 contracts pass. The full library
passes 6984/6987 tests (3 ignored); Clippy with `-D warnings`, format and
`git diff --check` pass. No partial commit was made.

### Continuation 2026-11-23 — pattern dictionary flags

The public `PatternDictFlags` parser validates the reserved bits,
HDTEMPLATE=0 when HDMMR=1 and positive pattern dimensions per T.88 §7.4.4.1.
Two old flags tests were adjusted to use valid 1×1 patterns. 26 focal tests,
58 legacy-JBIG2 module tests and 83 public contracts pass; Clippy, format and
`git diff --check` pass. JBG-08 stays partial. No partial commit was made.

### Continuation 2026-11-23 — grid without bitplanes and a single pattern

With HNUMPATS=1, HBPP=0: the bounded halftone route now draws the pattern
directly in each cell and stops allocating the plane, index and mask buffers.
A RED test demanded Allocation 129/128 for a 1×1 page, versus the 519 bytes
required before. A 4×1 fixture with a repeated 2×1 MMR pattern produces native
bitmap `50` and PDF samples `af` in Poppler 24.02.0; `qpdf --check` passes.
The Work budget still covers traversal, skip and composition. JBG-07/JBG-14
remain partial. 84 public JBIG2 contracts and 6985 library tests with
`compression` (3 ignored), Clippy, format, JSON validation and
`git diff --check` pass. No partial commit was made.

### Continuation 2026-11-23 — HSKIP mask only when used

The bounded route now allocates the HSKIP mask only if HENABLESKIP=1. A RED
test fixed the Allocation limit at 544/543 for two MMR patterns in a 1×1
grid; 673 bytes were needed before. The 13 halftone focal tests and the 84
public JBIG2 contracts pass, also the arithmetic cases with skip. JBG-07/JBG-14
remain partial. The full library passes 6985 tests with `compression` (3
ignored); Clippy with `-D warnings`, format and `git diff --check` pass. No
partial commit was made.

### Continuation 2026-11-23 — reference corners in legacy text

Comparison with T.88 §7.4.3.1.1 revealed that the legacy text-region route read
REFCORNER as 0=BOTTOMLEFT, 1=TOPRIGHT, 2=BOTTOMLEFT, 3=BOTTOMRIGHT, while the
normative encoding is 0=BOTTOMLEFT, 1=TOPLEFT, 2=BOTTOMRIGHT, 3=TOPRIGHT. It
also subtracted the full width and height and passed the transposed axes in
inverted order. Four placement tests failed in RED; they now check the four
corners, the width/height difference minus one and a transposed case. They
pass in GREEN, together with 6989 library tests (3 ignored), format and
`git diff --check`. The bounded route already used the normative TOPLEFT=1;
this fix alone does not close the pending text variants nor demonstrate
conformance of the whole legacy route. No partial commit was made.

### Continuation 2026-11-23 — four Huffman corners against two oracles

A public contract derives from segment 3 of the Annex H Huffman subset the
four REFCORNER variants, changing only bits 4–5 of byte 61. The flags are
big endian (`0c09`): byte 60 is the high byte and modifying it changes
`SBDSOFFSET`, not REFCORNER. The first mutation used that byte by mistake; its
conclusions about REFCORNER were withdrawn and the four hashes are kept in an
`SBDSOFFSET` contract, with offsets 3/7/11/15 matching across `jbig2dec`,
Poppler and the bounded route. With the correct byte, `jbig2dec` 0.20 and
Poppler 24.02.0 agree on the 448 bytes of each bitmap. The SHA-256 values are
registered in the audit and pass in
`huffman_text_reference_corners_match_jbig2dec_and_poppler`. The bounded route
produces the four variants; the pairs 0/2 and 1/3 yield the same bitmap
because T.88 compensates the CURS lead of right corners with the reference-point
displacement. The vector adds JBG-05 differential evidence. JBG-05 remains
partial for the other required variants. No partial commit was made.

### Continuation 2026-11-23 — transposed Huffman corners

The public contract activates TRANSPOSED on segment 3 of the Annex H Huffman
subset and walks the four corners. The bounded route reproduces the four
`jbig2dec` 0.20 results by changing bit 6 of byte 61. Poppler 24.02.0 differs
in all four cases and warns of invalid syntax on corners 1/3; it is not a
positive oracle for these variants. The four results group into two bitmaps by
the normative CURS compensation on top/bottom corners. The audit keeps the
hashes and the discrepancy. JBG-05 stays partial for strips, tables and other
combinations. No partial commit was made.

### Continuation 2026-11-23 — signed SBDSOFFSET

The Annex H Huffman contract extends SBDSOFFSET to −16, −8, −1 and 0. The
bounded route matches `jbig2dec` 0.20 on 448 bytes for all four; Poppler
24.02.0 matches for −16, −1 and 0 but differs on five bytes for −8. The audit
keeps the SHA-256 values and notes that −8 lacks differential consensus. The
equalities between REFCORNER pairs are now explained by the normative CURS
update, not by clipping. JBG-05 stays partial. No partial commit was made.

### Continuation 2026-11-23 — strip sizes and CURT in Huffman

The `huffman-export-first` subset was re-encoded for LOGSBSTRIPS=0/1/2/3 and
CURT=0/1/2/3. Each stream updates the CURT width in bits and the segment
length; mutating only the flag misaligned the entropy and both external
decoders reported errors. `jbig2dec` 0.20 and Poppler 24.02.0 accept the four
re-encoded streams and agree on the six rows of 6 bits. The bounded route
reproduces their expected 24 bytes in the public contract
`huffman_text_strip_sizes_and_within_strip_offsets_match_two_oracles`. JBG-05
stays partial for multi-instance strips, transposition with non-zero CURT and
other variants. No partial commit was made.

### Continuation 2026-11-23 — two instances and a strip change

The Huffman text derived from `huffman-export-first` now has three instances
in a 12×12 region: two share the first four-row strip with CURT=0/1 and DS=1;
the third arrives after DS=OOB and DT=1. The bitstream `00 00 a4 00 08` and
the segment length are built in the public contract. `jbig2dec` 0.20 and
Poppler 24.02.0 agree on the 24 bitmap bytes; `qpdf --check` accepts the
derived PDF. The test
`huffman_text_multiple_instances_cross_strip_boundary_match_two_oracles`
reproduces those bytes. JBG-05 stays partial for transposition with non-zero
CURT, other operators and tables. No partial commit was made.

### Continuation 2026-11-23 — transposed text with CURT and several strips

The same three-instance Huffman stream now activates TRANSPOSED. `jbig2dec`
0.20 and Poppler 24.02.0 agree, without warnings, on the 12×12 bitmap of 24
bytes (`ff00 8880 8880 8880 ff00 8800 8800 8800 7800 4400 4400 4400`). The
bounded route reproduces the exact bytes; `qpdf --check` accepts the temporary
PDF. The contract already checks both orientations, non-zero CURT and the
strip jump. JBG-05 stays partial for other operators, tables and combinations.
No partial commit was made.

### Continuation 2026-11-23 — internal operators of Huffman text

The three-instance 12×12 vector was derived with SBCOMBOP=OR/AND/XOR/XNOR in
both orientations. `jbig2dec` 0.20 and Poppler 24.02.0 agree on the eight
24-byte bitmaps, with no warnings; the public contract keeps their SHA-256s
and the bounded route reproduces them. AND leaves the bitmap at zero; XOR and
XNOR exercise the overlap between symbols. JBG-05 stays partial for tables,
default pixel and arithmetic variants. No partial commit was made.

### Continuation 2026-11-23 — initial pixel of Huffman text

The matrix of three instances and four operators was extended to
SBDEFPIXEL=1, keeping the two orientations. `jbig2dec` 0.20 and Poppler
24.02.0 agree on the eight 12×12 bitmaps with no warnings; the bounded route
reproduces the eight SHA-256s and keeps the row padding bits at zero. JBG-05
stays partial for other tables, arithmetic regions and broader refinement. No
partial commit was made.

### Continuation 2026-11-23 — standard FS/DS/DT selection

The three-instance Huffman text was re-encoded for the 18 combinations of
FS=B.6/B.7, DS=B.8/B.9/B.10 and DT=B.11/B.12/B.13. Each variant encodes
FS=0, DS=1, OOB and DT=1 with its own table and updates the selectors and the
segment length. `jbig2dec` 0.20 and Poppler 24.02.0 accept all of them without
warnings and produce the same 12×12 bitmap; the bounded route matches the 24
bytes. JBG-05 remains partial for value ranges, refinement roles and the
arithmetic route. No partial commit was made.

### Continuation 2026-11-23 — refinement delta tables

The `refinement-negative-delta-0` fixture was re-encoded with the 16
B.14/B.15 selections of RDW/RDH/RDX/RDY, keeping the values −1/1/−1/1 and
the arithmetic refinement bytes. Poppler 24.02.0 accepts the 16 PDFs without
warnings and delivers the same 10×10 bitmap;
`huffman_text_refinement_delta_selectors_match_poppler_pixels` passes with
the bounded route. `jbig2dec` 0.20 already rejects the base fixture with
`unpopulated huffman table entry`, so this evidence relies on a single
external oracle and does not close JBG-05. No partial commit was made.

### Continuation 2026-11-23 — arithmetic refinement with two oracles

The original `annex-h-refinement` reference does pass in `jbig2dec` 0.20 and
Poppler 24.02.0. Its text flags were derived for SBCOMBOP=OR/AND/XOR/XNOR and
SBDEFPIXEL=0/1: both decoders agree on the eight 37×8 bitmaps, without
warnings, and the bounded route reproduces their SHA-256s and row padding.
The segment contains four instances, one refined. The synthetic two-symbol
variant also did not resolve `jbig2dec`'s rejection of the other fixture; no
specific cause is asserted. JBG-05 stays partial. No partial commit was made.

### Continuation 2026-11-23 — corners of the refined arithmetic text

The original refined segment of Annex H was derived for the four REFCORNER
corners with and without TRANSPOSED. `jbig2dec` 0.20 and the bounded route
agree on the eight 37×8 bitmaps. Poppler 24.02.0 agrees only on the four
non-transposed ones; with TRANSPOSED it extracts an empty image and warns of
invalid combine syntax on corners 1/3. The contract keeps the `jbig2dec`
hashes and the audit separates the cases with and without differential
consensus. JBG-05 stays partial. No partial commit was made.

### Continuation 2026-11-23 — libtiff CCITT prefixes and polarity

The corpus of 150 independent libtiff strips now also checks prefixes of 1,
6 and 12 rows with `EndOfBlock=false` and `BlackIs1=false` for widths 1, 9
and 33, with and without alignment where applicable. The expectation inverts
only the pixels of each row and keeps the last byte's padding bits at zero.
The exact cuts and one byte below the limit pass for Group 3 1D, mixed and
Group 4. The focal test passes; CCF-04/05 stay partial for the contract's
other variants. No partial commit was made.

### Continuation 2026-11-23 — libtiff Group 3 1D runs

An original project C generator, MIT-licensed, produces 206 libtiff Group 3
1D strips of 2561×1: one initial white or black run of length 1–63, then
each multiple of 64 up to 2560. The focal test compares the 206 bitmaps with
the source pixels; it passes and the regeneration of the strip list is
identical. `provenance.json` records license and hashes. One additional T.4
case covers zero black between white 3 and white 5, and a 2D row that Passes
over the duplicated transitions; both rows come out white. CCF-01 stays
partial for verification of the emitted make-up words and more EOL/EOB
variants. No partial commit was made.

### Continuation 2026-11-23 — consecutive RTC words

T.4 §4.1.4/§4.2.4 requires six consecutive EOLs in Group 3 1D, or six
EOL+1 in mixed mode. The bounded route accepted fill zeros between those
words. A RED regression showed it for `K=0`; now only padding before the
first EOL is allowed and the remaining five words are required exactly,
including the tag 1s when `K>0`. The regression passes for both modes and the
48 CCITT focal tests. CCF-01/02 stay partial and no partial commit was made.

### Continuation 2026-11-23 — comment extension flags

T.88 §7.4.14 distinguishes the `Necessary` and `Dependent` flags from the
format ID. The bounded route took the full value as type and skipped comment
validation when `Dependent=1`; a RED regression confirmed it. Now formats
0x20000000/02 are recognized with both flag combinations. The public contract
validates one- and two-byte complete and incomplete comments in the three
additional states, and keeps the typed error for an unknown necessary
extension. JBG-12 stays partial. No partial commit was made.

### Continuation 2026-11-23 — embedded profiles out of physical order

A public contract places `Page information` number 1 before the global
profile number 0 in the bytes of an embedded stream, and closes the page with
segment number 2. The route accepts the full page after processing by logical
order, per T.88 §7.1 for embedded organization. JBG-01/JBG-12 continue
partial; no partial commit was made.

### Continuation 2026-11-23 — finite MQ termination and page growth

`MQDecoder::new_strict` was reviewed against the 266 finite cases of the
external ITU encoder. The corpus includes valid sequences terminated in a
single byte `ff`, so a two-byte minimum-length rule would reject valid
inputs. The corpus focal test passes. The unknown-height route reserves the
accumulated output before growing, and its exact/one-less limit test also
passes. The audit records these boundaries; JBG-10/JBG-14 stay partial for
the other variants. No partial commit was made.

### Continuation 2026-11-23 — optional EOFB in known-size MMR

T.88 §6.2.6 note 2 allows an MMR block whose size is known to omit EOFB or
to skip the remaining bytes when EOFB is present. A focal test checks both
positive forms and rejects a leftover byte without EOFB. The case passes;
JBG-03/CCF-03 continue partial for other variants and oracles. No partial
commit was made.

### Continuation 2026-11-23 — single consumer of an intermediate region

A public contract applies T.88 §7.3.1 to a type-36 intermediate generic
region referred by two type-40 refinements. The second is rejected with the
non-extension duplicate-consumer cause; the valid chain with two extensions
and one refinement still passes. JBG-02/JBG-04 remain partial for the other
reference and refinement combinations. No partial commit was made.

### Continuation 2026-11-23 — arithmetic generic context coordinates

A RED regression showed that `x = u32::MAX` became `-1` when forming the
context and read pixel `(0,0)` of a small bitmap through the normal
template. The context came out 64 instead of zero. The sampling widens
coordinates to `i64`, checks bounds and passes for the normal and extended
templates. JBG-03/JBG-14 stay partial for extreme-page oracles and the other
variants. No partial commit was made.

### Continuation 2026-11-23 — halftone positions outside `i32` range

Pattern composition truncated grid positions computed in `i64` to `i32`.
`Bitmap::combine_i64` now clips the overlap without that conversion; both
halftone routes use it. A focal case of 8 355 969 cells outside a 1×1
region, whose last X exceeds `i32::MAX`, returns the expected white bitmap.
Direct composition also passes with extreme offsets. JBG-07/JBG-14 continue
partial for the other grids and oracles. No partial commit was made.

### Continuation 2026-11-23 — T.6 uncompressed in the public API

The normative T.6 vector of an uncompressed-mode exit crossing two rows was
added to the `decode_stream_with_limit` contract: it produces `20 10` with
`BlackIs1=true`, `d0 e0` with `false`, passes with Output 2 and fails with
1. A temporary probe confirmed that libtiff 4.5.1 declares the uncompressed
mode unsupported; Poppler 24.02.0 rejects the same strip inside a
syntactically valid PDF. These decoders are not used as positive oracles for
the row crossing. CCF-03/05 stay partial; no partial commit was made.

### Continuation 2026-11-23 — profiles without refinement

The F.5/F.7/F.8 tables of T.88 forbid refinement in profiles 5, 7 and 8. A
RED public contract showed that a type 42 under global profile 5 produced a
valid page. The strict route now validates types 40/42/43 against global and
page profiles, even when a page profile arrives after the segment or is
processed in a random-access file. The same template 1 passes under profiles
1–4. JBG-12 stays partial for the rest of the Annex F restrictions; no
partial commit was made.

### Continuation 2026-11-23 — per-profile generic coding restrictions

A RED public contract showed that MMR passed under profile 2 despite tables
F.2–F.8. The strict route keeps the generic coding flags in metadata and
checks MMR versus arithmetic, the template size and the extension against the
global and page profiles. Validation reaches late page profiles in both
organizations. The focal test passes with 10- and 16-pixel MMR and arithmetic
examples. JBG-12 stays partial for the remaining Annex F restrictions; no
partial commit was made.

### Continuation 2026-11-23 — HSKIP and segments allowed per profile

The F.3–F.8 tables forbid the halftone skip mask and F.8 limits profile 8 to
generic coding. Two RED public contracts showed that a halftone with
`HSKIP=1` under profile 3 and an MMR halftone without skip under profile 8
were accepted. The decoder validates both rules in the segment and when a
late page profile arrives; a random-access case also covers the second
order. 100 public JBIG2 contracts pass. Other Annex F restrictions and
matrix rows remain; no partial commit was made.

### Continuation 2026-11-23 — two stripes in profiles 6/7/8

A RED public contract showed that a page declared striped without boundaries
was accepted under profile 6. Document-close validation now requires two
real stripes for 6/7/8, both with known height and with height determined by
the last `End of stripe`. The contract covers internal boundaries, a
boundary only at the end and a late page profile. JBG-12 stays partial for
the other Annex F restrictions; no partial commit was made.

### Continuation 2026-11-23 — immediate regions in profiles 6/7

A RED public contract with an intermediate generic region accepted under
profile 1 showed that profiles 6/7 rejected it by another rule, without
applying the F.6/F.7 restriction on immediate regions. Header and late
profile validation now rejects the intermediate types 4/20/36/40, also in
random-access organization. JBG-12 continues partial for other Annex F
restrictions; no partial commit was made.

### Continuation 2026-11-23 — region classes per stripe in profiles 6/7

A RED public contract accepted Huffman text and generic MMR in the same
stripe under profile 7. `PageBuffer` now records text versus
generic/halftone per stripe and the close validates that mix against global
and page profiles, including late ones. The contracts accept the same
regions in distinct stripes and also cover text with MMR halftone. JBG-12
stays partial for the remaining restrictions and no partial commit was made.

### Continuation 2026-11-23 — numerical mode of symbols and text

A RED public contract accepted a Huffman dictionary under profile 2. The
bounded route now validates `uses_huffman` in symbol dictionaries and text
regions against profiles 2–8 and keeps the mode in metadata for late page
profiles. The Huffman fixtures pass under profiles 4/5 and the arithmetic
dictionaries under profile 2; incompatible modes fail. JBG-12 stays partial
for other variants and the rest of the matrix; no partial commit was made.

### Continuation 2026-11-23 — refinement instances in profiles 6/7

A RED public contract accepted `REFAGGNINST=2` under a late profile 7. The
dictionary route now checks the value while decoding if the profile is active
and reports multiple-aggregation metadata for profiles declared afterwards.
The one-instance Huffman fixture passes and the two-instance one fails in
both orders. An equivalent corpus is still missing for profile 6 with
arithmetic coding; JBG-12 stays partial and no partial commit was made.

### Continuation 2026-11-23 — profile 8 AT vertical range

A RED public contract accepted the extended generic template with an AT at
`Y=−32` under profile 8. The route records that data per segment and requires
`Y≥−31` both with an active global profile and with a late page profile;
`Y=−31` passes and `Y=−32` still passes under profile 1. JBG-12 and the
matrix stay partial; no partial commit was made.

### Continuation 2026-11-23 — profiles in patterns and halftone planes

T.88 §6.7.5 and Annex C invoke the generic-region procedure for halftone
patterns and planes. A RED public contract accepted MMR patterns under
profile 2. Both routes now validate MMR/arithmetic and template against
active and late profiles. The MMR and arithmetic fixtures check rejections
under 2 and 4 and acceptances under 1/4. JBG-12/JBG-07 stay partial for
further variants; no partial commit was made.

The previous `HSKIP` fixture mixes MMR patterns and arithmetic planes; it
now fails earlier on generic coding under profiles 2–7. A separate contract
with arithmetic patterns and plane on template 1 demonstrates the specific
`HSKIP` rejection under profile 3, also with a late profile in embedded and
random organization. The same page passes under profile 1.

### Continuation 2026-11-23 — direct-symbol templates per profile

T.88 §6.5.8.1 uses the generic procedure for symbol bitmaps without
aggregation. A RED public contract accepted a 16-pixel template 0 under
profile 3. Dictionary validation now applies the generic rule in that case
and keeps the template for late profiles. The two-symbol arithmetic fixture
fails under 3 with template 0 and passes under 1/2; a template-1 variant
with one AT passes under 3. JBG-02/JBG-12 stay partial; no partial commit
was made.

### Continuation 2026-11-23 — template 0 refinement and profiles

A RED contract exposed that the refinement region with template 0 consumed
four AT pairs instead of the two defined by T.88 §7.4.7.3. The read was
fixed and the acceptance of a 1×1 flow was checked under profiles 1/2. The
Annex F restriction of the 10-pixel template in profiles 3/4/6 applies to
the refinement procedures of regions, text and symbols, including late
profiles; the contract also covers random organization. The 111 public
JBIG2 contracts pass. JBG-12 stays partial for pending normative and
differential variants; no partial commit was made.

### Continuation 2026-11-23 — full suite after the refinement fix

`cargo test -p oxidize-pdf --quiet` ended with code 0 on the current
worktree. The library ran 7001 tests (6998 passing, 3 ignored), the 111
public JBIG2 contracts passed and the package integration and documentation
tests also finished without failures. The test
`complete_matrix_preserves_nested_shape_actualtext_and_sparse_mcids` took
121.56 s and passed. The result validates package regression with its
default features (`compression`, `external-images`); on its own it does not
demonstrate the pending normative/differential rows of the matrix. No
partial commit was made.

### Continuation 2026-11-23 — internal text refinement oracle

The public contract
`profile_three_rejects_thirteen_pixel_text_refinement_before_numerical_coding`
compares the full bitmaps of two 12×12 refined-text pages with their
independent Poppler samples under profile 1. Profile 3 rejects template 0
by the Annex F rule. The corpus's template-1 variant uses Huffman
numerical data and is rejected by that profile-3 rule; an arithmetic
template-1 positive is still missing. The 112 public JBIG2 contracts pass;
JBG-05/JBG-12 continue partial. No partial commit was made.

### Continuation 2026-11-23 — template bit without text refinement

T.88 §7.4.3.1.1 requires `SBRTEMPLATE=0` when `SBREFINE=0`. A mutation of
the refined-symbols Huffman fixture kept a text region valid except for that
bit; the decoder accepted it in RED and returned the same page.
`process_text_region` now rejects that header before reading entropy. The
113 public JBIG2 contracts pass. JBG-05 stays partial for pending text
combinations; no partial commit was made.

### Continuation 2026-11-23 — Huffman dictionary flags without aggregation

T.88 §7.4.2.1.1 reserves selectors and context flags when `SDHUFF=1` and
`SDREFAGG=0`. A public contract starts from a valid Huffman dictionary that
exports symbols and changes, in isolation, `SDHUFFAGGINST`, `Bitmap coding
context used` and the reserved selector `SDHUFFDH=2`. All three cases are
rejected. The second failed in RED with an indirect missing-context error;
the route now validates the flags before looking up retained contexts and
returns the structural error. 114 public JBIG2 contracts pass. JBG-06 stays
partial for the remaining symbol variants and oracles; no partial commit
was made.

### Continuation 2026-11-23 — arithmetic text probe under profile 3

A variant of `annex-h-refinement-page.jb2` was tried in `/tmp` that set
`SDRTEMPLATE=1` in its local arithmetic dictionary and removed the four AT
bytes of template 0. The PDF structure passed `qpdf --check`, but
`pdfimages`/Poppler reported `NULL bitmap in readTextRegion` and
`readSymbolDictSeg reports syntax error`. Changing only the header does not
re-encode the symbol entropy; that variant is not a positive oracle and was
not added to the repository. Closing this case requires a template-1
arithmetic block generated and validated independently.

### Continuation 2026-11-23 — configuration without `compression`

`cargo test -p oxidize-pdf --no-default-features --lib --quiet` ended with
nine failures. One was the #882 CCITT→Flate chain contract, which requires
`compression`; the other eight belong to extraction, read or write tests
outside #882. That contract and one filter Flate test were made conditional
on the feature. Afterwards,
`cargo test -p oxidize-pdf --no-default-features --lib --no-run --quiet`
compiled without warnings, the 13 `bounded_ccitt` tests available without
the feature passed and the 94 filter tests with default features passed.
The full suite without features was not rerun after the change and is not
declared green; the full suite with default features still carries the
result predating this test modification. No partial commit was made.

### Continuation 2026-11-23 — probe with the TT6 encoder

The T.88 sample software accepts `-sym -Param -Template 1` and emits a
template-1 arithmetic dictionary. A temporary copy of the modified TT6 was
repaired to retain the dictionary and refer to it from the text; Poppler
accepted the standalone dictionary once its MQ termination was completed,
but the text reported `invalid width/height`. The dictionary was also tried
with the refined text of Annex H; Poppler left the page blank and reported
leftover bytes. No result demonstrates a profile-3 positive. The copies
remain in `/tmp`, without fixture or commit. The next probe needed a
complete arithmetic flow that an independent decoder processes without
error, and to contrast its pixels before extending the public contract.

### Continuation 2026-11-23 — refined-text positive under profile 3

Comparison with the original Annex H dictionary showed its exported
symbols measure 6×6, 6×6 and 14×6. The probe's own bitmaps altered the
contexts of the arithmetic text, even when Poppler produced a raster. The
three bitmaps already present in the Annex H fixture were transcribed and
re-encoded with generic template 1 using the T.88 sample encoder in
`/tmp`; the repository generator keeps the dictionary, completes its MQ
termination and verifies that Poppler processes the PDF without
diagnostics. The new public contract decodes the 37×8 page under profile 3
and compares the 40 bytes with Poppler. The focal test passes. The other
JBG-05/JBG-12 variants and the global close of #882 remain open; no partial
commit was made.

### Continuation 2026-11-23 — transposed refined text

The `SBTTRANSPOSED` flag on the original 37×8 region produced
`Invalid JBIG2 combine` in Poppler, so it was not taken as an oracle. After
widening page and region to 37×37, Poppler extracted 185 bytes without
diagnostics. The generator created the page, the PDF and the samples; the
public contract compares the bounded route's 185 bytes with Poppler under
profile 3 and passes. JBG-05 stays partial for other placement and coding
variants. No partial commit was made.

### Continuation 2026-11-23 — refined-text corner

In the non-transposed 37×8 page, `SBREFCORNER=1` was changed to 0.
Poppler 24.02.0 extracted a different raster without diagnostics; the
bounded route matches byte for byte under profile 3. The generator adds the
page, PDF and samples for the new variant. JBG-05 still has other corners,
operators, strips and tables pending; no partial commit was made.

## Mandatory closing sequence — 2026-11-23

This section governs #882 when it resumes. The source of the requirements is
`docs/reports/2026-11-19-issue-882-test-contract.md`; the current evidence
and its limits are in `docs/reports/2026-11-19-issue-882-coverage-audit.md`.
Approved tests and commits do not substitute for closing a criterion.

**Rule:** there is only one active criterion: the first ID in the table that
is not demonstrated. It is not changed, and another is not started, until all
its cases, oracles and the relevant regression are completed. A block is
investigated and recorded within the current criterion; it does not authorize
skipping it. Changing the order or the scope requires an explicit decision
from the user and an update of this list and of Vibeduck. Progress commits may
be made in coherent increments, including the present deletions.

The indicated dependencies are functional; **each row additionally depends on
the previous one** by the advance rule. `Pendiente` means the current evidence
does not demonstrate the complete contract, even though partial implementation
and tests exist. To mark a row `Demostrado`, the cases, the oracle, the
applicable hashes and the execution over the current state will be recorded
here. A later counterexample reopens the affected row before continuing.

| Order | ID | Functional dependency | State and known gap/block | Closing evidence |
|---:|---|---|---|---|
| 1 | CCF-01 | None | Demonstrated on 2026-11-23; see the five evidence rows below. | 206 libtiff strips with a codeword inventory, six composite strips, a T.4 zero-black vector, RTC/EOL/rows/fill and 51 green focal tests. |
| 2 | JBG-01 | None | Demonstrated on 2026-11-23; see the five evidence rows below. | Organizations and flags, normative headers, retention, determined/indeterminate lengths and `jbig2dec` pixels. |
| 3 | JBG-02 | JBG-01 | Demonstrated on 2026-11-24; see the five evidence rows below. | Valid/invalid references of §7.3.1, numbering limits and exact errors. |
| 4 | JBG-09 | JBG-01/02 | Demonstrated on 2026-11-24; see the five evidence rows below. | 498 normative vectors, type 53, escapes and invalid references. |
| 5 | JBG-10 | JBG-01/02/09 | Demonstrated on 2026-11-29; see the five evidence rows below. | Annex A/E, reset/persistence, prediction and truncation with an oracle. |
| 6 | CCF-02 | CCF-01/JBG-10 | Demonstrated on 2026-11-29; see the five evidence rows below. | Pass/H/V, K, row errors and pixels against an independent decoder. |
| 7 | CCF-03 | CCF-02 | Demonstrated on 2026-11-29; see the four evidence rows below. | Pass/H/V, exact EOFB, rows and the T.6 crossing against a separate table-4 decoder. |
| 8 | CCF-04 | CCF-01/02/03 | Demonstrated on 2026-11-29; see the four evidence rows below. | Eight defaults/types/ranges, recovery, 2D reference, RTC/alignment and EOD; 59 internal tests and 18 public focal tests green. |
| 9 | CCF-05 | CCF-01/02/03/04 | Demonstrated on 2026-11-29; see the four evidence rows below. | Exact boundaries of input, scratch, output, work and recovery; maximum dimensions and EOD. |
| 10 | CCF-06 | CCF-01/02/03/04/05 | Demonstrated on 2026-11-29; see the three evidence rows below. | Single filter, chains and orders, per-index/per-reference parameters, polarity, limits and the Poppler raster. |
| 11 | JBG-03 | JBG-01/02/10, CCF-03 | Closed: templates, AT, TP, MMR, dimensions and termination with oracles and limits per route. | Templates 0–3/extended, MMR/MQ, limits and raster per variant. |
| 12 | JBG-08 | JBG-03 | Closed: MMR/MQ 0–3, geometries, counts, separation and limits per route. | MMR/MQ 0–3, collective split, GRAYMAX and overflow; every pattern exact. |
| 13 | JBG-07 | JBG-03/08 | Closed: planes, HSKIP, geometries, operators, references and limits per route. | MMR/MQ and geometries with the normative raster; resolve external discrepancies. |
| 14 | JBG-06 | JBG-03/09/10 | Closed: the four evidence rows below are demonstrated. | Every bitmap and exported order, references/counts/errors and reproducible oracles. |
| 15 | JBG-04 | JBG-03/10 | Closed: the four evidence rows below are demonstrated; 151 public #882 tests green. | Types 40/42/43, templates, TPGRON, geometries and the external raster. |
| 16 | JBG-05 | JBG-04/06/09/10 | Closed: the five evidence rows below, including external rasters, errors and limits per types 4/6/7. | Types 4/6/7, arithmetic/Huffman, OOB, refinement, placement and errors. |
| 17 | JBG-11 | JBG-03/04/05/07 | Closed: the six lower rows demonstrated; page, multipage, stripes, composition and closes with rasters and limits. | Page info first, multipage, composition, EOS/EOP/EOF and exact pixels. |
| 18 | JBG-13 | JBG-01/02/11 | Closed: the four lower rows demonstrate order, references, shared globals, filters, errors and external rasters. | Embedded streams, shared globals, DecodeParms, errors and the external renderer. |
| 19 | JBG-12 | JBG-03/05/07/11 | Closed: five evidence rows demonstrated; an independent RGBA oracle for six regions, 199 public contracts and 149 green JBIG2 internal tests. | Profiles, comments, palettes and composition with the standard and differential evidence. |
| 20 | JBG-14 | JBG-03–13 | Closed: six lower rows; exact/one-less input, output, allocation, work and metadata in eleven routes; 202 public contracts and 149 green JBIG2 internal tests. | Exact/one-less input/output/allocation/work, segments, symbols and contexts. |
| 21 | JBG-15 | JBG-01–14 | Closed: six lower rows; typed prefixes and errors, bounded tolerances and absence of partial success; 203 public contracts and 149 green JBIG2 internal tests. | Typed truncations and only normative repairs; never partial success. |
| 22 | API-03 | CCF-01–06 | Closed: three lower rows; public Group 3/4 filter, exact limit, stride and polarity with `fax`/libtiff oracles; 120 green CCITT tests. | Public CCITT with the exact limit, stride/polarity and the external raster. |
| 23 | API-01 | JBG-01–15 | Closed: `pdf_bounded_jbig2_decodes_annex_h_without_page_end_marker` returns exactly the 448 PDF bytes of the Annex H oracle with limit 448. | Complete JBIG2 page, exact limit and expected bytes. |
| 24 | API-02 | API-01 | Closed: the same Annex H stream fails with limit 447 via a `StreamDecodeError` that identifies `Output`; 203 green public JBIG2 contracts. | The same stream with one-less limit fails before exceeding it. |
| 25 | API-04 | CCF-06, JBG-13 | Closed: ASCIIHex→JBIG2 and Flate→JBIG2 chains with shared globals, the Poppler raster and exact limits 84/83 and 86/85; a single budget verified in dispatch. | Filter chain in PDF order with a single budget. |
| 26 | API-05 | API-04 | Closed: Filter name/array, direct/indirect DecodeParms, typed errors of invalid shapes and cycles; 204 green public JBIG2 contracts. | DecodeParms name/array/indirect, cycles and invalid types. |
| 27 | API-06 | JBG-13, API-05 | Closed: two images share indirect globals, indirect filters are resolved, and exact/one-less combined Input has no double charge on either page. | Valid indirect globals, shared and limited once. |
| 28 | API-07 | API-06 | Closed: absent, corrupt, badly typed, cyclic and over-limit globals give a typed error; after the failure, the valid image decodes without contamination. | Absent/malformed/over-limit globals give a typed error, without partial output. |
| 29 | API-08 | CCF-05, JBG-14 | Closed: extreme dimensions, segments/references and scratch A/W/O fail by the correct resource before reserving memory; 120 CCITT tests and 204 JBIG2 contracts green. | Resources exceeded before allocating in dimensions, segments, references and scratch. |
| 30 | API-09 | JBG-15, API-08 | Closed: truncated prefixes, reserved fields and invalid segments produce typed errors; only CCITT recovery and the admitted JBIG2 tolerances are accepted; 120 CCITT tests and 204 JBIG2 contracts green. | Truncated/malformed/reserved input and authorized recovery recorded. |
| 31 | API-10 | API-09 | Closed: empty stream, truncated prefix, EOP without Page Information and a header without a page return a typed error in the codec and the public filter; no `[0]` output or previous pixels. | Without a complete page an error is returned, never a synthetic `[0]`. |

**Final gate:** the 31 criteria are closed and reconciled with the matrix.
The full package suite with default features, format and Clippy of all
targets passed on the closing state. The global run without default features
reproduces eight pre-existing failures unrelated to #882 caused by tests that
expect Flate without `compression`; the CCITT and JBIG2 focal tests do pass in
that configuration. See the evidence and scope limit at the end.

### CCF-01: checks required to close the active criterion

| Contract case | Current state | Evidence required to close it |
|---|---|---|
| T.4 white and black tables: terminals 0–63 and make-up 64–2560 | Demonstrated: inventory of the words actually emitted in 206 libtiff strips with exact pixels for white terminals 0–63, black 1–63 and make-up of both colors 64–2560; zero black has a T.4 vector with 2D reference. | None. |
| Zero runs, terminal + make-up, multiple make-up and alternation | Demonstrated: six 8193-pixel libtiff strips, the zero-black vector and 60 Group 3 1D strips of 12 rows with alternating patterns (inside the 150-strip corpus). The new generator cross-checks TIFFReadEncodedStrip against the source pixels. | None. |
| EOL and RTC/EOB | Demonstrated: optional/mandatory EOL, six consecutive RTC EOL words, truncated RTC, rejection of intermediate padding and EOB prevailing over Rows; `group3_1d_termination_obeys_eob_rows_and_final_fill` and `group3_rtc_requires_consecutive_eol_words_after_initial_fill`. | None. |
| Alignment and number of rows | Demonstrated: alignment with/without EOL, valid/invalid padding, known and unknown rows, stop by Rows and 1/6/12-row libtiff prefixes. | None. |
| Final bits | Demonstrated: zero padding after the last row without EOB, rejection of a nonzero bit that would start another row, rejection of a truncated RTC and termination at RTC even if the terminal byte contains bits after the marker. [T.4 §4.1.4](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.4-200307-I%21%21PDF-E&lang=e&type=items) defines RTC as the end of image transmission; [PDF 1.7 §3.3.5](https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/pdfreference1.7old.pdf) defines EndOfBlock as the termination that prevails over Rows. | None. |

The regression over this state passed: `cargo test -p oxidize-pdf --lib
ccitt_bounded::tests` (51/51), `cargo test -p oxidize-pdf --lib
bounded_ccitt` (14/14), `cargo fmt --all -- --check` and `git diff --check`.
The composite fixture was regenerated twice identical (`cmp`): SHA-256 of the
generator `0393ca04ea14268fba9f60b6275d357fb3b3079f0fff8b2967ac167bd9f6212e`
and of the fixture `0c0c4d2f7f2a013493dc935c66ccad4606e3a613fdec71812e63fbabf9b2643b`.
The full suite remains reserved for the final gate. JBG-01 was the
criterion activated after this closure.

### JBG-01: checks required to close the active criterion

| Contract case | Current state | Evidence required to close it |
|---|---|---|
| File header and standalone organizations | Demonstrated: the 16 combinations of defined bits 0–3 decode one page in sequential/random organization and with known/unknown count; reserved flags, false counts, descending numbers and EOF that is absent, badly associated, has a body or is followed by data are rejected. Every incomplete prefix fails. The two-page files match `jbig2dec`. | None. |
| Segment headers: short/long references and widths | Demonstrated: short counts 0–4, reserved shapes 5/6, long 5/7/8/15/16/17 with exact retention-byte boundaries, widths 1/2/4 at 256/65536, association 1/4, truncated prefixes and [example 1 of T.88 §7.2.8](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items) field by field. A long file of seven references matches pixel by pixel with `jbig2dec` 0.20. That oracle's failure at 5/6 and 8–14 references is bounded by the normative structural vectors; its rejection is not used as evidence against the parser. | None. |
| Page association and retention | Demonstrated: global/page association 0/1/2, size 1/4 bytes, valid/invalid cross-page references, immediate retention and release that prevents the second use in both organizations. The shared global dictionary keeps the `jbig2dec` raster across two pages; deferred retention only lives through the attached extensions. | None. |
| Payload lengths and boundaries | Demonstrated: exact determined lengths and ±1, every incomplete random prefix, rejection of indeterminate ones in random access, valid MMR/arithmetic indeterminate ones in sequential and embedded, and every marker/row-count cut. `segment_body` leaves the next segment intact; `jbig2dec` 0.20 agrees on the 448 pixel bytes per MMR/arithmetic fixture (hashes in `indeterminate-*.json`). | None. |
| Embedded organization and integral oracle | Demonstrated: the first page of the independent two-page corpus keeps its raster in twelve physical orders of three/four segments, with and without a global reference placed after it in the bytes; logical processing follows the segment number. A refinement vector placed physically before its reference also decodes. | None. |

Regression on the closing state: `cargo test -p oxidize-pdf --lib
jbig2::header::tests` (8/8), `cargo test -p oxidize-pdf --lib
jbig2::bounded::tests` (59/59) and `cargo test -p oxidize-pdf --test
issue_882_jbig2_contracts` (122/122). The full suite remains reserved
for the final gate. The next active criterion is JBG-02.

### JBG-02: checks required to close the active criterion

| Contract case | Current state | Evidence required to close it |
|---|---|---|
| Previous, nonexistent, future and duplicate number reference | Demonstrated: `two_pages_reuse_a_retained_global_pattern_in_both_organizations` accepts the retained global reference and rejects a released reference, a foreign type, a self-reference and a future reference in sequential/random. `embedded_physical_orders_preserve_independent_two_page_sample_pixels` accepts six physical permutations and rejects those three errors by logical order. `maximum_segment_number_and_four_byte_reference_do_not_wrap` distinguishes a nonexistent previous segment, a self and a future one in both organizations. `standalone_random_access_headers_and_data_parts_follow_annex_d` rejects a duplicate number. | None. |
| Types and counts of T.88 §7.3.1 | Demonstrated: `segment_reference_type_matrix_matches_section_7_3_1` exercises types 0, 4/6/7, 16, 20/22/23, 36/38/39, 40/42/43, 48–54 and 62; it includes 4/5 tables for the dictionary, 8/9 for text, zero/one/two in halftone and refinement, forbidden types and reserved types. The public contract rejects a forbidden type before the raster. | None; the content of each family has its own JBG-03–08 criteria. |
| Page association and single use of an intermediate region | Demonstrated: `page_associations_and_single_intermediate_user_match_section_7_3` covers global/own/crossed, mandatory associations and a second user; `segment_reference_type_and_page_rules_are_enforced` and `generic_refinement_segments_decode_against_the_page_buffer` exercise the public flow, including the extensions exception without consuming the region. | None. |
| Segment-number width and limit | Demonstrated: the JBG-01 header tests cover widths 1/2/4 at 256/65536; `maximum_segment_number_and_four_byte_reference_do_not_wrap` decodes `u32::MAX` as an EOF segment, one valid four-byte reference and four invalid references without wrapping in sequential and random. | None. |
| Oracle and regression | Demonstrated: the [ITU-T T.88 §7.3.1 and §7.2.2 standard](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items) grounds types, counts, order and widths. The valid rasters with a retained global pattern match `jbig2dec` 0.20; the `u32::MAX` vector uses the normative structural oracle because that decoder treats the value as a sentinel. Regression: 59/59 internal tests `jbig2::bounded::tests` and 123/123 public contracts `issue_882_jbig2_contracts`. | None. |

JBG-02 is closed with these five rows. The next active criterion is
JBG-09; the full suite remains reserved for the final gate.

### JBG-09: checks required to close the active criterion

| Contract case | Current state | Evidence required to close it |
|---|---|---|
| Standard tables B.1–B.15 | Demonstrated: `annex-b-huffman.json`, extracted directly from T.88, lists 15 tables, 184 rows and 498 vectors, including extremes, midpoints, OOB and 80 values outside the signed32 domain. `annex_b_all_standard_rows_match_normative_vectors` verifies the value and the exact number of bits consumed for every vector. | None. |
| Prefixes, escapes and invalid codes | Demonstrated: every truncated prefix/offset fails; the lower/upper escapes and OOB decode; canonical codes of up to 255 bits are checked. The standard tables have a complete tree. `incomplete_custom_prefix_tree_rejects_unused_code` distinguishes the three assigned words from the fourth invalid complete word. | None. |
| Type-53 segment | Demonstrated: `annex_b4_encoded_example_matches_standard_b1_vectors` reproduces the normative example; `custom_headers_lengths_and_budgets_are_checked` and `custom_flag_widths_and_signed_bounds_follow_annex_b2` cover flags, bounds, lengths, over-matriculation and budget. `public_embedded_validates_annex_b_code_table_segments` checks B.4, each truncation and reserved flags through the public API. | None. |
| Custom-table references and selectors | Demonstrated: `all_eight_text_roles_follow_normative_reference_order`, `dictionary_roles_and_constraints_follow_clause_74216` and `invalid_reference_count_oob_and_reserved_selectors_fail` cover order, absence, excess, OOB and reserved selectors. `custom_text_tables_follow_reference_order_and_render_independent_pixel`, `custom_dictionary_tables_decode_independent_collective_bitmap` and `custom_refinement_tables_match_independent_pixels_for_both_templates` test actual use, reference order and pixels. | None. |
| Oracles and closure | Demonstrated: [ITU-T T.88 Annex B/§7.4.13](https://www.itu.int/rec/T-REC-T.88-201808-I/en) and the manifest with the normative-text hash serve as the integer oracle; the public fixtures keep independent Poppler/`jbig2dec` rasters. Regression of the final state: 17/17 `huffman_bounded` focal tests and 123/123 public contracts `issue_882_jbig2_contracts`. | None. |

JBG-09 is closed with these five rows. The next active criterion is
JBG-10; the full suite remains reserved for the final gate.

### JBG-10: checks required to close the active criterion

| Contract case | Current state | Evidence required to close it |
|---|---|---|
| MQ states and transitions of T.88 Annex E | Demonstrated: `all_mq_probability_states_match_external_itu_transitions` contrasts 188 external cases (47 states × 2 MPS × 2 paths); H.2 verifies 256 decisions, the normal/strict routes and byte stuffing. The public contracts of generic region, text and dictionary exercise those transitions in real segments with independent rasters. | None. |
| IA integers, OOB and IAID of Annex A | Demonstrated: `annex_a_checked_integer_decoder_preserves_full_magnitude` walks the six ranges, sign, OOB and limits; `annex_a_iaid_matches_independent_context_paths` verifies 1/3/9/25 bits, extremes, symbol repetition and exact termination. Width 0, >32 and an insufficient store consume no data; `arithmetic_iaex_exports_multiple_referred_symbols_in_order` and the text/dictionary contracts test their public integration. | None. |
| Context reset and persistence | Demonstrated: `symbol_dictionary_reuses_only_retained_bitmap_contexts` and `symbol_dictionary_reuses_retained_refinement_contexts` compare output with and without SDCONTEXTUSED, require SDCONTEXTRETAINED in the source and reject incompatible contexts. The Annex A integers keep their contexts between values of the same flow, and the text/dictionary decoders create separate stores. | None. |
| Prediction and finite termination | Demonstrated: 266 finite MQ cases from the ITU encoder and H.2 pass; no cut before the flush reproduces H.2 completely. `arithmetic_generic_typical_prediction_matches_independent_encoder_pixels` contrasts eight TPGD rows with the input BMP, rejects disabling prediction, covers each cut before `FF`, accepts a finite flush and `FF AC`. `generic_refinement_segments_decode_against_the_page_buffer` covers TPGRON. | None; geometries, templates and variations of each region close in JBG-03/04. |
| Oracle and regression | Demonstrated: [T.88 Annex A/E](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items), 188 transition traces and 266 finite blocks from the ITU encoder, H.2, independent IA/IAID vectors, and the TPGD BMP from `jbig2enc` 0.29. The limitation of the ITU sample software for TPGD is bounded below; its TT3/TT4/TT5/TT7 are not used as an IAEX export oracle. Final regression: 40/40 `mq_coder` tests, 124/124 public contracts, `cargo fmt --all -- --check` and `git diff --check`. | None. |

JBG-10 is closed with these five rows. The next active criterion is
CCF-02; the full suite remains reserved for the final gate.

TPGD oracle attempt (2026-11-24): the ITU 2018 sample executable encoded
the BMP `Sym000.bmp` (5×8, template 3, TPGDON=1), but its file declared
a region operator different from the default value without enabling the page
override. After fixing only that flag in memory, the real arithmetic block,
after the two AT bytes `(3,-1)`, is `FF 7F 00`: it lacks the termination
required by [T.88 Annex E.2.9](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items).
The rejection by both causes was verified and the original vector was discarded;
the validation is not relaxed to accept it. Replacing only the last `00` with
`FF` or `FF AC` allowed decoding, but produced rows
`00 58 58 F8 F8 78 78 80`, different from the input BMP
`F0 88 88 88 F0 80 80 80`. The sample decoder itself produced
`00 58 58 00 00 B0 B0 00` on the original file. Neither of those
outputs serves as a positive oracle of typical prediction; another
conformant, independent vector is required.

Conforming TPGD oracle: `jbig2enc` 0.29 (`jbig2 -d Sym000.bmp`) produced
`arithmetic-tpgd-jbig2enc.jb2` (SHA-256
`549c0e68966f9fe5c101033a98099e34093499f6ed9408c1b1e71d79c`)
from the ITU sample BMP (SHA-256
`1c5b1e3f67a9eee42d860ebcb5669ba3c4741c1783479d571c3909cbb768395f`).
The encoder wrote EOF associated with page 1; the contract verifies the
original rejection and fixes only that byte to association 0. The MQ block
`08 2E 04 D7 FF AC` and TPGDON remain intact. The public route delivers
the eight rows of the BMP; disabling TPGDON changes the output, the five
cuts before `FF` fail and the finite flush without `AC` reproduces the
same pixels. This evidence replaces the discarded prior attempt.

### CCF-02: checks required to close the active criterion

| Contract case | Current state | Evidence required to close it |
|---|---|---|
| Pass, horizontal and vertical ±0–3 modes | Demonstrated: `group3_2d_all_vertical_offsets_move_both_reference_edges` contrasts the seven T.4 codes with two shifted transitions and exact pixels; `group3_2d_pass_skips_the_reference_black_run` verifies pass and V(0); `group3_mixed_accepts_optional_eol_when_end_of_line_is_false` covers horizontal. The 60 Group 3 2D strips of the libtiff corpus add reference changes, widths, alignment and varied patterns. | None. |
| 1D/2D mix and positive `K` | Demonstrated: `group3_2d_matches_libtiff_mixed_rows` compares eight libtiff rows with `K=1/2/4/8/i64::MAX`; the public route repeats `K=4/i64::MAX`. The reader uses the same tagged path for every `K>0`; `group3_2d_first_row_and_run_lengths_are_checked` requires a 1D first row, and the reserved selector and an unexpected marker are rejected. | None. |
| EOL/EOB and row boundary | Demonstrated: `group3_end_of_block_uses_six_eol_tag_words_for_mixed_mode`, `group3_rtc_requires_consecutive_eol_words_after_initial_fill` and the optional-EOL/fill tests cover markers and alignment. `group3_2d_rejects_vertical_and_horizontal_runs_past_columns` checks overruns, and `group3_uncompressed_exit_at_row_end_resets_next_row_color` tests the white start of the next row. The eight-row libtiff corpus checks closure before every EOL. | None. |
| T.4 uncompressed extension | Demonstrated: `group3_2d_uncompressed_extension_decodes_t4_exit_codes` uses entry, exit, the reserved selector and a pattern that crosses a row per tables 4/5; `group3_uncompressed_exit_at_row_end_resets_next_row_color` verifies the exact exit; `uncompressed_rows_match_independent_tiff_encoder` contrasts four OxiArc rows. | None. |
| Oracle and regression | Demonstrated: [T.4 (07/2003), tables 4/5](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.4-200307-I%21%21PDF-E&lang=e&type=items) for the normative words; libtiff 4.5.1 contributes 60 independent mixed strips and OxiArc 0.4.2 contributes the uncompressed mode. `bounded_ccitt_group3_mixed_rows_match_independent_encoder_in_public_filter` verifies the eight bytes through the PDF filter with exact/one-less limit. Final regression: 54/54 `ccitt_bounded::tests`, the public focal test, format and diff. | None. |

CCF-02 is closed with these five rows. The next active criterion is
CCF-03; the full suite remains reserved for the final gate.

### CCF-03: checks required to close the active criterion

| Contract case | Current state | Pending evidence |
|---|---|---|
| Pass, horizontal, vertical and reference rows | Demonstrated: `group4_matches_independent_encoder_and_decoder_for_row_patterns` explicitly covers pass, horizontal, vertical ±0–3 and successive references; `group4_matches_independent_fax_across_widths_and_changing_rows` contrasts twelve rows at 138 widths and both polarities. `group3_and_group4_match_libtiff_across_widths_and_row_patterns` adds 30 independent T.6 strips. `bounded_ccitt_group4_normative_modes_match_independent_fax_vectors` compares the eleven vectors through the PDF filter with `K=-1/i64::MIN`, both polarities and exact/one-less limit. | None. |
| EOFB, padding and end of row | Demonstrated: [T.6 §2.4.1.1–2](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.6-198811-I%21%21PDF-E&lang=e&type=items) fix two 12-bit words and zero padding afterwards. `group4_eofb_is_exact_at_every_bit_alignment_and_never_pads_a_row` checks eight alignments, the 24 truncated prefixes, exact/one-less limit and non-null padding. `bounded_ccitt_group4_row_termination_does_not_copy_or_pad_input` checks `EndOfBlock=false` with `Rows=1/2/0`, an early EOD without a fictitious row, decoded output different from the compressed byte and rejection of a truncated code/missing EOFB. | None. |
| White, black and mixed rows | Demonstrated: the eleven `fax` vectors span white, black, alternation, mixed patterns and reference changes; their source raster agrees with the independent decoder. The PDF-filter test computes every byte from the black intervals of the manifest and repeats both polarities; the 30 libtiff strips widen the set of widths. | None. |
| T.6 uncompressed extension and row crossing | Demonstrated: [T.6 §2.3.1/table 4](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.6-198811-I%21%21PDF-E&lang=e&type=items) define the codes and the concatenation of pixels across rows. `generate_ccitt_t6_uncompressed_oracle.py` interprets those words over a flat raster, independent of the production decoder's row state, and freezes 14 vectors with the six patterns, the five exit lengths and both tags; three crossing rasters have manual verification. `bounded_ccitt_group4_cross_rows_match_separate_t6_table_decoder` verifies each raster through the PDF filter and the exact/one-less limit. `group4_uncompressed_cross_rows_match_independent_t6_table_encoder` additionally contrasts 36 flows produced from source pixels at nine widths. The oracle separated a real defect: the optional EOL consumed half an EOFB word while the uncompressed code continued; that probe is now skipped during the continuation. Regression: 56/56 CCITT tests, 5/5 public Group 4, format and diff. | None. |

The separate decoder of table 4 is at
`oxidize-pdf-core/tests/fixtures/issue882/generate_ccitt_t6_uncompressed_oracle.py`
(SHA-256 `2325e007896091cecbf4bdf6b317e287c7e0d4f71776dbadf3ac7656a9d387f3`);
the generated manifest `ccitt-t6-uncompressed-oracle.json` has SHA-256
`0fe65230bbc4f37dfa8717cb7b0b69246bee09541e64d45070e1e1c1b014dbe7`.
Its scope is the uncompressed mode of T.6; the basic modes are contrasted
separately with `fax` and libtiff. The negative audit of libtiff 4.5.1,
Poppler 24.02.0, OxideAV, OxiArc 0.4.2 and Ghostscript 10.02.1 is kept
above as a limit of those readers, not as a positive oracle.

CCF-03 is closed with these four rows. The next active criterion is
CCF-04; the full suite remains reserved for the final gate.

### CCF-04: checks required to close the active criterion

| Contract case | Current state | Pending evidence |
|---|---|---|
| Eight parameters: valid values, absent, types and ranges | Demonstrated: `pdf_decode_params_defaults_match_explicit_values` checks the eight defaults over a 1728-pixel T.4 row and the absence of every key. `pdf_decode_params_reject_wrong_types_and_out_of_range_values` rejects three wrong types per key, dimensions outside `u32`/zero and negative recovery. The previous tests cover positive, zero and negative `K` (including the `i64` extremes), both polarities and active booleans. The `K` integers have no forbidden numeric range; booleans accept only two values. The public route rejects a wrongly typed `K`. | None. |
| Bounded recovery and substitution | Demonstrated: `damaged_group3_row_reuses_previous_good_row`, `first_and_consecutive_damaged_rows_use_white_recovery` and `damaged_row_recovery_requires_group3_eol` cover limits 0/1/2, a first white row, a previous valid row, `K<0` and the absence of the EOL/resynchronization marker. `bounded_ccitt_public_filter_recovers_damaged_row_with_exact_limit` contrasts `ff ff 00` of the PDF strip with exact/one-less limit; libtiff separately confirms the first and third rows, and PDF Reference defines the intermediate substitution. Poppler does not apply such substitution and is not used as a positive oracle. | None. |
| 2D reference, aligned EOL and RTC after damage | Demonstrated: `recovered_mixed_row_preserves_reference_through_aligned_eol_and_rtc` combines recovery, a black reference in the next 2D row, aligned EOLs, mixed RTC and `Rows=1` overridden by EOB. The separate tests check 1D/mixed RTC, truncation, unaligned EOL and resynchronization. The integrated test detected an initially unaligned vector: the decoder rejected it and, after fixing the four missing padding bits, produced the three exact rows. | None. |
| EOD, `Rows=0` and alignment padding | Demonstrated: `declared_rows_do_not_preallocate_rows_after_early_eod`, `unknown_rows_without_end_marker_stop_at_input_end`, `unknown_rows_honor_encoded_byte_alignment_between_rows` and the public Group 4 termination route require exact bytes, early end and zero padding. Alignment is also tested with explicit and absent EOL. | None. |

CCF-04 is closed with these four rows. Final regression: 59/59 tests
`ccitt_bounded::tests` and 18/18 public tests `bounded_ccitt_`; format and
`git diff --check`. The next active criterion is CCF-05; the full suite
remains reserved for the final gate.

### CCF-05: checks required to close the active criterion

| Contract case | Current state | Pending evidence |
|---|---|---|
| Dimensions, stride and the height×row product | Demonstrated: `maximum_dimensions_reject_before_geometric_allocation` rejects `Columns=Rows=u32::MAX` with a low budget before reserving the product; `scratch_bytes` uses checked operations and the output is built row by row. `budgeted_group4_allows_wide_row_when_caller_limits_permit` tests a 500 000 width with an exact budget; `group4_accepts_more_than_65535_rows_within_output_budget` passes the 16-bit boundary. `declared_rows_do_not_preallocate_rows_after_early_eod` now uses `Rows=u32::MAX` and allocates only the rows present. | None. |
| Input, scratch and output budget | Demonstrated: `budgeted_ccitt_input_limit_is_exact` accepts one byte with a limit of one and rejects it with a limit of zero. `budgeted_group4_allows_wide_row_when_caller_limits_permit` checks scratch, output, allocation and work with the exact limit and one less, and the legacy limit of the route without a budget. `damaged_group3_row_reuses_previous_good_row` checks recovery scratch at 99/98 bytes and output at 3/2. | None. |
| EOB, EOD and actual work | Demonstrated: `group4_end_marker_overrides_rows_in_allocation_budget` and `group4_budget_charges_actual_output_growth_before_eofb` test that EOB overrides `Rows` and that two rows are charged instead of the allowed maximum. `declared_rows_do_not_preallocate_rows_after_early_eod` accepts an early EOD with `Rows=u32::MAX` and a one-row budget. `final_zero_fill_does_not_charge_a_phantom_row` fixes the work at 8 input bits plus 8 pixels. | None. |
| Exhausted input and damaged recovery | Demonstrated: the truncated-EOFB tests, the 1D/2D rows and `unknown_rows_without_end_marker_stop_at_input_end` reject exhaustion or an incomplete marker. `damaged_row_recovery_requires_group3_eol` rejects damage without a resynchronization marker. `damaged_group3_row_reuses_previous_good_row` accounts for 64 input bits, 24 pixels and 26 search bits: work 114 passes and 113 fails. | None. |

CCF-05 is closed with these four rows. Final regression: 61/61 tests
`ccitt_bounded::tests` and 18/18 public tests `bounded_ccitt_`; format and
`git diff --check`. The next active criterion is CCF-06; the full suite
remains reserved for the final gate.

### CCF-06: checks required to close the active criterion

| Contract case | Current state | Pending evidence |
|---|---|---|
| Single filter, chain and PDF order | Demonstrated: the public Group 3/4 tests exercise a single CCITT; `bounded_ccitt_run_length_chain_uses_third_filter_parameters`, `bounded_ccitt_flate_and_asciihex_chains_keep_filter_order_and_parameters`, `bounded_ccitt_ascii85_and_lzw_chains_keep_filter_order_and_output_limit` and `bounded_lzw_predictor_before_ccitt_uses_its_own_decode_parameters` cover the ASCIIHex/RunLength, Flate/ASCIIHex, ASCII85/LZW and LZW/predictor pairs. Both orders of each pair use distinct intermediate bytes and produce the same expected raster. | None. |
| `DecodeParms` by index and by reference | Demonstrated: `validate_bounded_decode_params` rejects arrays with the wrong length/type and a single dictionary for several filters; the chains test CCITT at index 1/2 and fail when its parameters are moved. `ccitt_decode_parms_resolve_indirect_scalar_values` goes through `PdfDocument` with indirect `Columns` and `EndOfBlock`, exact/one-less limit, and rejects cycles/wrong types. The direct-byte route requires resolved parameters. | None. |
| Polarity, packing, budget and external raster | Demonstrated: `bounded_ccitt_filter_chain_preserves_non_aligned_pixels_and_polarity` compares five `fax` source pixels in both polarities (`a8`/`50`); the chain contracts check the output limit of each intermediate stage and the shared budget. `provenance.json` keeps the LZW/predictor PDF (SHA-256 `3973a1d727beb2282c7d63ffcdf151127d10131fa220b44c39ea8f51ac3a036c`) and the Poppler PNG (SHA-256 `9d7322715dd87d32f164fafb546f534621774d1b07b559723b975289b004c27f`): PDF raster `ff`, LZW `00 98`, predictor `98`; `qpdf --check` accepts the PDF. The two ASCII85/LZW chains also match the Poppler raster. Focal regression: 120/120 `ccitt` tests, format and `git diff --check`. | None. |

CCF-06 is closed with these three rows. The next active criterion is
JBG-03; the full suite remains reserved for the final gate.

### JBG-03: checks required to close the active criterion

| Contract case | Current state | Pending evidence / block |
|---|---|---|
| Arithmetic templates 0–3 and ordinary AT | Demonstrated: the external corpus [Power JBIG-2](https://nico.github.io/power-jbig2-tests/) provides streams from the same 1728×2339 source BMP for templates 0–3, non-nominal AT and TPGDON. `power_jbig2_generic_modes_match_source_bitmap` compares dimensions, 505 224 bytes and the SHA-256 of the native raster decoded by `decode_file` against the top-down source BMP (`8a84537ddb942c80525f17222b91a64810e61285fab298979284ba283979edd6`). The original streams and hashes are in `provenance.json`; only two page associations in 1999 headers are normalized in memory, leaving the compressed payload untouched. | None. |
| Extended template and standalone capability | Demonstrated: `itu_extended_generic_with_twelve_adaptive_pixels_matches_source_bmp` decodes a pure generic-region stream from the ITU T.88 (08/2018) reference encoder, with the twelve AT pairs of `jbig2_Param7.ini`, and compares the 448 bytes of a 64×56 image against the SHA-256 of the source BMP (`975e63be32f6dd9c4367dd25ae268cd5701b888717656236c98c31ee8bb35db4`). The ITU decoder reconstructs the same BMP. The test repairs three header/framing fields omitted by the sample encoder in memory, without changing the MQ payload. `extended_template_indeterminate_region_uses_all_twelve_at_pixels` covers indeterminate length/illegal flags and `standalone_extended_template_requires_file_capability_bit` demands the capability. Source and hashes in `provenance.json`. | None. |
| Typical prediction on/off | Demonstrated: `arithmetic_generic_typical_prediction_matches_independent_encoder_pixels` compares eight rows of the source BMP against `jbig2enc`, shows that turning TPGD off changes the result and tests cuts of the MQ flush. The Power JBIG-2 corpus separately confirms the same image with TPGDON active (`042_8`) and inactive (`042_1`), with changes between rows and an independent source raster. | None. |
| MMR, dimensions and row termination | Demonstrated: `042_3.jb2` from the Power JBIG-2 corpus decodes 1728×2339 MMR pixels with the same SHA-256 as the source BMP (505 224 bytes). `known_length_generic_mmr_accepts_optional_eofb` and `known_length_generic_mmr_rejects_trailing_non_eofb_data` distinguish EOFB, padding and leftover bytes; `indeterminate_generic_regions_decode_actual_rows_and_preserve_next_segment`, `indeterminate_marker_and_row_count_have_exact_byte_boundaries`, `indeterminate_generic_framing_rejects_invalid_boundaries` and the zero-row cases verify termination and the row counter in MMR/MQ. `arithmetic_generic_typical_prediction_matches_independent_encoder_pixels` checks every cut before the finite flush, `FF AC` and the rejection of bytes after the marker. `arithmetic_primitive_has_no_fixed_65535_axis_limit` verifies both axes at 70 000; `generic_primitive_rejects_zero_axes_and_unbounded_pixel_count` covers null dimensions and the extreme product. `arithmetic_primitive_charges_its_own_pixels`, `arithmetic_primitive_reserves_contexts_and_bitmap_at_exact_boundary`, `jbig2_mmr_charges_encoded_input_work` and `mmr_primitive_accounts_for_wide_transition_tables` test exact/one-less limits per route; `budgeted_jbig2_mmr_region_allows_wide_row` exercises a 500 000 width in the public API. MMR shares the T.6 decoder already closed in CCF-03. | None; the global input/output limits and the remaining families are verified in JBG-14. |

JBG-03 is closed: the four rows have an oracle and green tests. Focal
regression: 13/13 public contracts with `generic`, 9/9 primitive tests and 4/4
indeterminate-length cases; format and `git diff --check` pass. JBG-08
is the next criterion in the sequence. The full suite remains reserved
for the final gate.

### JBG-08: checks required to close the active criterion

| Contract case | Current state | Pending evidence / block |
|---|---|---|
| Arithmetic, templates 0–3 | Demonstrated: `annex_h_pattern_dictionary_templates_match_two_decoders` contrasts four page rasters; `annex_h_arithmetic_templates_match_each_pattern_from_two_decoders` checks the 64 individual bitmaps, pixel by pixel, against PBM from Poppler 24.02.0 and jbig2dec 0.20. The generator reproduces a 16×1 matrix of Gray indices with libtiff MMR planes; the rasters, hashes and provenance are in `provenance.json`. | None. |
| MMR and collective-bitmap separation | Demonstrated: `libtiff_mmr_collective_bitmap_splits_into_sixteen_patterns` checks every pixel of 16 4×4 patterns against the source formula; `libtiff_mmr_collective_bitmap_splits_three_rectangular_patterns` separately contrasts three 2×3 patterns (white, black and diagonal) against the source bitmap, including rows that change between patterns. `three_rectangular_patterns_render_non_power_of_two_indices` additionally verifies the external page raster. | None. |
| GRAYMAX, dimensions and overflows | Demonstrated: the dictionaries tested span 1, 2, 3, 16 and 65 536 patterns (`GRAYMAX` 0, 1, 2, 15 and 65 535); `pattern_count_above_16_bits_is_limited_by_resources` and `maximum_graymax_is_a_resource_case` reject excess work and `u32::MAX`. `pattern_dictionary_accepts_maximum_width_and_height` checks 255×255; the flags reject zero, and 1×1, 2×3 and 4×4 verify minimum, rectangular and byte-unaligned dimensions. | None. |
| Termination and budgets | Demonstrated: `libtiff_mmr_pattern_dictionary_matches_two_decoders` tests optional EOFB and trailer; `annex_h_pattern_dictionary_requires_exact_mq_termination` accepts `FF` and `FF AC`, rejects a preceding cut and a following byte. `pattern_dictionary_charges_collective_bitmap_split_work` and `arithmetic_pattern_dictionary_charges_collective_decode_and_split_work` verify exact/one-less work for MMR/MQ; `pattern_dictionary_reserves_each_bitmap_at_exact_allocation_boundary` verifies exact/one-less memory for both. | None; the global budgets of other families belong to JBG-14. |

JBG-08 is closed. Focal regression: 22/22 tests of the bounded module,
9/9 public pattern contracts, four PDFs accepted by `qpdf --check`,
identical PBM between Poppler and jbig2dec for the four templates, format and
`git diff --check`. JBG-07 is the next active criterion; the full suite
remains reserved for the final gate.

### JBG-07: checks required to close the active criterion

| Contract case | Current state | Pending evidence / block |
|---|---|---|
| MMR and arithmetic planes | Demonstrated: the public libtiff contracts cover one, two, three and four MMR planes, two rows, Gray/XOR and non-power-of-two indices. `four_mmr_halftone_planes_render_all_sixteen_arithmetic_patterns` compares four 64×4 pages with PBM identical between Poppler and jbig2dec; it selects every index 0–15. Annex H covers arithmetic templates 0–3, and `arithmetic_halftone_skip_two_planes_selects_third_pattern` covers two arithmetic planes. `empty_halftone_grid_requires_exact_plane_termination_and_work` verifies zero cells, mandatory EOFB, the MQ marker, extra bytes and work 25/26; the routes with cells reject bytes after the last plane and arithmetic cuts. | None. |
| HENABLESKIP and geometry | Demonstrated: there are external rasters for shifted, rotated and fractional grids, an empty skip, partial skip of one and two planes and a full skip. `fractional_rotated_skip_decodes_only_the_visible_cell` fixes the four positions of a 2×2 grid with origin (-128,-128), vector (256,128) and only one visible MQ decision. The cases `arithmetic_halftone_skip_mixed_grid_matches_jbig2dec_and_t88` and `arithmetic_halftone_skip_two_planes_selects_third_pattern` agree with T.88 §6.6.5.1 and jbig2dec. The divergence of Poppler 24.02.0 is attributed to its HSKIP calculation without scaling, documented above and in `provenance.json`; it is not a positive oracle for those cases. | None; the quantitative resource limits appear in the last row. |
| Initial pixel, operators and types 20/22/23 | Demonstrated: `annex_h_halftone_composition_variants_match_poppler_pixels` covers operators and initial 1 in the tiling, and type 22. `overlapping_halftone_patterns_obey_all_combination_truth_tables` and `overlapping_halftone_operators_match_poppler_pixels` check the ten operator/initial pairs with two overlapping 1×1 patterns, selected by a libtiff plane [0,1]. Ten PDFs pass `qpdf --check`; Poppler agrees with the T.88 truth tables and with bounded. jbig2dec differs only in XOR/XNOR with initial 1, identified as an external divergence; its output is not used as a positive oracle for those two cases. `intermediate_halftone_is_consumed_by_immediate_refinement` tests type 20 with Poppler, and the base and overlapping cases exercise type 23. The hashes and the generator are in `provenance.json`. | None. |
| References and limits | Demonstrated: `halftone_region_rejects_non_pattern_and_missing_references` tests, in the public API, a preceding segment of the wrong type and a nonexistent reference; JBG-02 validates structural types and counts. `annex_h_halftone_region_matches_poppler_pixels_and_output_limit` fixes Output 447/448. `mmr_halftone_charges_transition_tables_without_mq_contexts`, `mmr_halftone_charges_encoded_input_and_plane_merge_work`, `fully_skipped_arithmetic_halftone_needs_no_plane_buffers`, `skipped_halftone_grid_charges_mask_and_render_scans`, `empty_halftone_grid_requires_exact_plane_termination_and_work` and `single_pattern_grid_charges_each_overlapping_placement_and_rejects_huge_grid` verify exact/one-less memory and work limits per route, grid scans and composition; a `u32::MAX`×`u32::MAX` grid is rejected before iterating. | None; the global inventory of JBIG2 limits belongs to JBG-14. |

JBG-07 is closed with the four demonstrated rows. The Poppler divergence in
HENABLESKIP and the jbig2dec divergence in XOR/XNOR with initial pixel 1 are
bounded by cases that agree with T.88 and the other external decoder;
their discrepant results were not copied. Focal regression: 29/29 public
halftone contracts, 26/26 tests of the bounded module, ten PDFs accepted
by `qpdf --check`, format, provenance JSON and `git diff --check`.
JBG-06 is the next active criterion. The full suite remains
reserved for the final gate.

### JBG-06: checks required to close the active criterion

| Contract case | Current state | Pending evidence / block |
|---|---|---|
| Arithmetic, height classes and new symbols | Closed: `independent_arithmetic_symbols_keep_each_bitmap_and_export_order` decodes the ITU-encoder dictionaries with two new 1×1 symbols and two height classes (1×1, 1×2), checks their bytes and order, and the pages are contrasted with Poppler. `itu_arithmetic_template_one_symbols_match_source_and_poppler` verifies three new 6×6, 6×6 and 14×6 symbols from the ITU encoder with template 1 and AT=(3,−1), the source bitmaps and the visible positions in Poppler. `annex_h_arithmetic_template_two_symbols_match_poppler` verifies two 6×6 Annex H symbols with template 2 and AT=(2,−1). `arithmetic_template_three_exports_two_independent_bitmaps` and `arithmetic_template_three_symbols_render_independently` verify template 3, AT=(2,−1), two 1×1 bitmaps and the Poppler pages; their MQ uses only context zero. Template 0 uses four AT and the others one; all go through `arithmetic_bitmap`, whose interpretation of templates and AT was closed in JBG-03. The retained contexts are tested by mutation; the arithmetic counts 1, 2 and 3 have direct oracles. | None. |
| Huffman, collective bitmap and sizes | Closed: `custom_dictionary_tables_decode_independent_collective_bitmap`, `custom_dictionary_bitmap_size_decodes_independent_mmr` and `huffman_symbol_mmr_bmsize_distinguishes_eofb_from_trailing_bytes` contrast external rasters and delimitation; `huffman_symbol_dictionary_rejects_trailing_segment_bytes` covers closure. `annex_h_huffman_symbols_keep_each_bitmap_and_import_order` decodes the three Annex H symbols (5×8, 6×6, 6×6) and compares them byte by byte against individual Poppler samples. `custom_huffman_collective_bitmap_matches_raw_and_mmr_oracles` directly decodes the raw-byte and MMR variants with custom tables: the 10|0100 collective bitmap splits into 2×1 and 4×1 symbols, exported in order, with an MMR strip generated by libtiff and pages of each symbol contrasted with Poppler (`huffman_raw_collective_bitmap_splits_two_distinct_symbols`, `huffman_mmr_collective_bitmap_splits_two_distinct_symbols`). `custom_huffman_height_classes_keep_individual_bitmaps` and `huffman_raw_dictionary_advances_height_classes` check two height classes in one dictionary (2×1 and 2×2), individual bitmaps and Poppler pages. `huffman_dictionary_rejects_invalid_collective_geometry_and_sizes` mutates only custom-table bounds and verifies heights 0/>65535, widths 0/>65535, a negative BMSIZE and a truncated MMR block. The raw-byte route tests non-zero row padding; the MMR route tests EOFB and leftover bytes. | None. |
| Refinement, aggregation and references | Closed: `refined_and_aggregated_huffman_symbols_match_poppler_bitmaps` directly decodes the Annex H source symbol and each new symbol: a refined 6×6 with offset (0,0), a refined 6×6 with RDX=-1/RDY=1 and an aggregated 11×6 of two instances. It compares each full bitmap with Poppler, checks the reference by identity, the source/new order and the aggregation flag; `huffman_dictionary_refinement_offsets_match_poppler` validates the two complete pages. `annex_h_arithmetic_refinement_symbols_match_page_crops` decodes an arithmetic dictionary with one referred symbol and two new ones (6×6 and 14×6), export 3/3 and every pixel against the Poppler page. `huffman_refinement_uses_symbol_from_second_referred_dictionary` and its public test import three symbols from two dictionaries, select ID 2 from the second and verify the reference identity and the refined bitmap. `huffman_refined_dictionary_rejects_zero_instances_and_forward_symbol_id` rejects a zero count and a not-yet-available symbol; the low-memory profiles reject multiple aggregation and the retained contexts have separate contracts. The width/height limits are checked before calling `decode_refined_symbol`, as the Huffman row covers. | None. |
| Export and count errors | Closed: `huffman_multi_export_keeps_referred_symbol_order`, `arithmetic_iaex_exports_multiple_referred_symbols_in_order`, `arithmetic_dictionary_exports_two_new_bitmaps_in_order` and `export_runs_preserve_selected_symbol_bitmaps_and_order` cover the selection of referred and own symbols, alternating runs and order. `huffman_refinement_uses_symbol_from_second_referred_dictionary` directly decodes a dictionary with three imported and one new symbol; B.1 runs 2,2 export the third imported and the new one in that order, and `huffman_mixed_referred_and_new_exports_match_poppler` checks both separately. `huffman_import_dictionary_rejects_inconsistent_export_counts` and `arithmetic_import_dictionary_rejects_inconsistent_export_counts` verify excess, deficit and a declaration larger than what is available. `huffman_export_run_cannot_skip_past_available_symbols` rejects a B.1 run of 5 over four symbols; `negative_and_overlong_export_runs_are_rejected` additionally covers the negative run that IAEX can produce. `redundant_zero_runs_are_legal_when_a_later_run_finishes_the_table` tests the permitted zeros; `export_run_work_budget_has_an_exact_boundary` verifies success with two runs and rejection with a limit of one. `normative_u32_symbol_counts_are_limited_by_allocation_budget` and `huffman_u32_symbol_counts_are_limited_before_entropy_reads` bound both routes with 32-bit maximum counts. The TT3 sample corpus remains excluded as a positive IAEX oracle because its decoder ignores those values, as recorded above. | None. |

JBG-06 is closed with the four rows above. Focal regression: 17/17
direct tests of `symbol_dict::bounded::export_tests`, 19/19 public
contracts filtered by `symbol`, 20/20 by `dictionary` and 5/5 by `export_`
(with overlap between filters). The four new refinement and export
PDFs pass `qpdf --check`; their Poppler samples and the source bitmaps
appear with provenance and hashes in `provenance.json`. The TT3 corpus is not
used as an IAEX positive because of the already-bounded divergence. JBG-04
becomes the only active criterion; the full suite remains reserved for the
final gate.

### JBG-04: checks required to close the active criterion

JBG-04 is kept as the only active criterion. The rows below are cases of the
same criterion and close with an exact bitmap and a public test; none of them
alone enables the step to JBG-05.

| Case and dependency | Current state and evidence | Pending for closure |
| --- | --- | --- |
| Arithmetic §6.3: templates 0/1, AT and TPGRON; requires the MQ and generic regions of JBG-03/10 | Closed: `generic_refinement_templates_match_poppler_twelve_by_twelve_pixels` compares the multi-bit raster and composition of seven valid PDFs for templates 0/1 and AT1=(-2,-1), AT2=(1,0), whose bitmap differs from the nominal one. `power_jbig2_typical_refinement_matches_original_source_bitmap` contrasts TPGRON template 0 over 1728×2339 pixels with the original BMP of the Power JBIG-2 encoder and jbig2dec 0.20. `power_jbig2_template_one_typical_refinement_matches_jbig2dec` contrasts template 1 at the same size with jbig2dec and demonstrates that disabling TPGRON changes the bitmap. The latter is a derivation of the Power flow with an intact arithmetic payload, not a result of the Power encoder for template 1. The bit order of the context was fixed in `refinement_bounded.rs`; generators and hashes appear in `provenance.json`. | None. Poppler 24.02.0 is excluded as a TPGRON oracle: its [code](https://skia.googlesource.com/third_party/poppler/+/HEAD/poppler/JBIG2Stream.cc) applies the prediction per pixel although T.88 §6.3.5.5-6 requires deciding LTP once per row. |
| Reference and geometry: page, intermediate region, absent and different dimensions; requires the previous arithmetic case | Closed: `generic_refinement_segments_decode_against_the_page_buffer` covers page/intermediate reference, position in the second stripe and individual rejection of a differing width, height, X, Y and operator; it distinguishes a nonexistent reference from an extension, which has the wrong type. `generic_refinement_shifted_and_clipped_regions_match_oracles` contrasts two passes at the origin and its interior translation for both templates, one pass clipped by edges, and a second pass that takes that page crop as reference. `generic_refinement_clipped_page_reference_matches_jbig2dec_oracle` checks that the 6×5 crop plus outer white matches the reference encoded by libtiff in MMR and that the 12×12 refinement matches pixel by pixel with jbig2dec 0.20; the visible result is translated to the 24×24 border. Poppler 24.02.0 keeps previous bits in `REPLACE` when the second shifted pass ends on a byte boundary and fails on the final white rows of this MMR reference; its direct output is not used as an oracle for those pixels. [T.88 §7.4.7.5](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items) requires equal size, position and operator when a referred region exists; table 35 sets `GRREFERENCEDX/Y` to zero. Generator, bitmaps and hashes are in `provenance.json`. | None. The valid unequal dimensions of symbol refinement belong to JBG-06. |
| Types 40/42/43, composition, stripes and lossless; requires reference and geometry | Closed: `generic_refinement_templates_match_poppler_twelve_by_twelve_pixels` compares against Poppler the page-42 variants, the 36→40→42 chain and the lossless 36→43 for both templates, with an exact 24-byte raster per case and the PDF output. `generic_refinement_shifted_and_clipped_regions_match_oracles` covers composition at interior positions and edges. `generic_refinement_two_stripes_match_poppler_pixels` contrasts 48 bytes of external raster in two bands of a page of unknown height, for both templates. `generic_refinement_segments_decode_against_the_page_buffer` covers the single user of the intermediate, reordering, REPLACE and TPGRON in the second stripe; `auxiliary_refinement_pdf_filter_matches_poppler_oracle` checks a 1×1 bitmap in two PDFs. `lossless_refinement_obeys_reference_and_page_metadata_rules` rejects a different operator, a nonexistent reference and a page that forbids refinements for type 43. [T.88 §7.4.7](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items) establishes that the three types share identical data coding; the lossless mark adds no entropy fields. | None. |
| Invalid inputs and limits; requires the three previous cases | Closed: `generic_refinement_public_decoder_rejects_invalid_flags_geometry_and_entropy` rejects reserved flags, zero width/height, the current or a future AT1, a truncated AT, arithmetic prefixes of 0 to 6 bytes, a corrupt marker, a leftover byte and the absence of end of page for templates 0/1; it accepts the 7-byte FLUSH termination and the explicit `FF AC` with the same bitmap. `generic_refinement_public_budget_boundaries_are_enforced` verifies through the public route a 24-byte output against 23, the exact transition point of the Work budget and the rejection of a 65 536-wide region before allocating the bitmap. `refinement_dimensions_are_checked_before_allocating_pixels` additionally tests the direct limits; the previous public tests reject invalid references and operators. | None. |

The four JBG-04 rows are closed with public tests and exact-bitmap oracles.
The criterion is marked closed after the integrated verification; JBG-05 is
the next one in the list and did not start before this closure.

### JBG-05: checks required to close the active criterion

JBG-05 is the only active criterion. The cases follow the dependency order of
this table; a previous test only demonstrates the pixels and fields that it
actually compares. JBG-11 is not started until the five rows are closed.

| Case and dependency | Current state and evidence | Pending for closure |
| --- | --- | --- |
| Text header and references: types 4/6/7, dictionaries, tables and flags; requires JBG-02/06/09 | Closed: `huffman_text_region_types_parse_the_same_entropy_payload` checks types 6/7 with the same bitmap and type 4 retained as intermediate until a type 42 consumes it; a mutation of the count demonstrates that its entropy is decoded. `custom_text_tables_follow_reference_order_and_render_independent_pixel` verifies table order and OOB capacity; `text_without_refinement_rejects_nonzero_refinement_template` and profiles 3 test flags. `huffman_text_public_header_rejects_invalid_selector_reference_and_count` rejects a reserved bit, FS=2, missing custom FS/DS/DT tables, refinement selectors without SBREFINE, PageInfo as a reference, absence of symbols, incompatible/maximum counts and four truncations of SBNUMINSTANCES. `huffman_refined_text_rejects_reserved_delta_and_missing_size_tables` rejects RDW/RDH/RDX/RDY=2 and a missing custom RSIZE. `arithmetic_text_public_header_rejects_wrong_reference_count_and_truncation` covers PageInfo, absence of symbols, incompatible/maximum counts and four truncations through the arithmetic route. All rejections are typed. | None for headers; the external raster of type-4 composition belongs to the fifth row of this same criterion. |
| Huffman entropy: FS/DS/DT/OOB, refinement deltas and standard/custom tables; requires the header and JBG-09 | Closed: `huffman_text_all_standard_fs_ds_dt_selectors_match_two_oracles` covers 18 selections with FS=0, DS=1, OOB and DT=1; `huffman_text_signed_and_nonzero_standard_values_match_jbig2dec_pixels` contrasts with `jbig2dec` 0.20 other 18 with FS=3, DS=-2, DT=2 and OOB, exact 24-byte raster `00000000000000001e001780154015401fc017a016201620`. `huffman_text_refinement_delta_selectors_match_poppler_pixels` covers 16 B.14/B.15 combinations; `huffman_text_refinement_nondefault_deltas_match_poppler_pixels` contrasts five exact rasters with Poppler 24.02.0 while varying RDW, RDH, RDX and RDY. JBG-09 tests 498 normative vectors of B.1–B.15, with range, sign, OOB and bits consumed. `custom_text_tables_follow_reference_order_and_render_independent_pixel` checks FS/DS/DT through the public API and rejects incompatible OOB capacity; `custom_refinement_tables_match_independent_pixels_for_both_templates` tests custom RDW/RDH/RDX/RDY/RSIZE with two templates and an external raster; `custom_text_refinement_tables_affect_each_selected_role` demonstrates the separate effect of the four deltas with Poppler and typed rejection of RSIZE=0. `huffman_text_region_rejects_trailing_segment_bytes` rejects a leftover byte and the 20 truncated prefixes. The external contrast of termination is bounded: `jbig2dec` 0.20 accepts the leftover byte and terminates with a warning, but exit 0, on prefixes of 18/19 bytes; therefore the strict rejection is grounded on the segment length and the consumption rules of T.88, while the valid exact raster is contrasted externally. | None. |
| Huffman placement: strips, CURT, corners, transposition, SBDSOFFSET, operator and initial pixel; requires Huffman entropy | Closed: `huffman_text_multiple_instances_cross_strip_boundary_match_two_oracles` tests three instances, CURT=0/1, the strip crossing, OOB, transposition, four operators and both initial pixels with external rasters. `huffman_text_strip_sizes_and_within_strip_offsets_match_two_oracles` covers LOGSBSTRIPS=0/1/2/3 and offsets inside the strip; `huffman_text_reference_corners_match_jbig2dec_and_poppler` covers the four corners. `huffman_text_signed_sbdsoffset_matches_jbig2dec` and `huffman_text_sbdsoffset_variants_match_jbig2dec_and_poppler` cover the range with extremes -16/+15. `huffman_text_symbol_clipping_at_region_edges_matches_jbig2dec` compares exact rasters when clipping symbols at the left/right/top/bottom. `huffman_text_rejects_accumulated_coordinate_overflow` rejects a coordinate outside `i32` after accumulating FS; the public header tests reject instance mismatches. | None. |
| Arithmetic entropy and per-instance refinement: IAID, integers, RI, templates/AT and geometry; requires JBG-04/06/10 | Closed: `annex_h_text_trace_matches_normative_iaid_ri_and_refinement_values` reproduces [T.88 H.1](https://www.itu.int/rec/T-REC-T.88-201808-I/en): IDs 1/0/1/2 with a two-bit IAID, RI=0/0/1/0, RDW=-1, RDH=2, RDX=1, RDY=-2 and a refined 5×8 bitmap; `arithmetic_refined_text_operators_and_default_match_two_oracles` and `arithmetic_refined_text_corners_and_transposition_match_jbig2dec` contrast the raster of the four instances. Annex H uses **refinement template 1** (flags `8c12`); template 1 of the dictionary re-encoded in `profile_three_decodes_arithmetic_template_one_refined_text` is an additional property of the dictionary, not a test of text template 0. `sample_mq_encoder_text_trace_crosses_strips_with_two_bit_iaid` and `arithmetic_text_two_strips_and_three_iaid_values_match_two_oracles` test two strips, IDs 0/1/2/1 and the exact raster SHA-256 `3da33dd2a79cb5c684ae90a60da7f400a31ef2b1377e320339d4366412156a9d` with `jbig2dec` 0.20 and Poppler 24.02.0 without warnings. The MQ sequence is reproduced with `encode_arithmetic_text_multistrip.cpp` and the [official T.88 software](https://www.itu.int/rec/T-REC-T.88-201808-I/en): ZIP SHA-256 `c9e7fc74d4792653de258be4f77c05d639ced4518dd57cc5a6ddfda541e2d181`, FLUSH output `a97131893cff`, and an explicit AC marker. `arithmetic_text_entropy_requires_complete_mq_and_no_trailing_data` rejects the 13 incomplete prefixes and a leftover byte; FF alone preserves the raster, although Poppler warns of an overread. `arithmetic_text_refinement_template_zero_and_adaptive_pixels_match_two_oracles` tests template 0 with the nominal AT (-1,-1;-1,-1) and the shifted one (-2,-1;0,0), and native SHA-256 `b4808b8cad01a10e426a955fd02d4d3da6525fb2951681911a4ed91e37131276` identical to Poppler 24.02.0 and jbig2dec 0.20, both without warnings. `encode_arithmetic_text_refinement.cpp` also reproduces Annex H.1 byte for byte in template 1 (`a95c8bf4c37d966a28e5768fff`), and corrects B2/B1/B0 of the previous row to the next reference row in the experimental template 0 according to T.88 Figure 12; without that correction the two oracles fail. `generate_arithmetic_text_refinement.py` generates the streams and differential PDFs. `arithmetic_text_refinement_offsets_and_geometry_match_two_oracles` varies RDX/RDY in templates 0/1 and tests the refined 7×6 geometry (RDW=1, RDH=0) besides the normative 5×8; Poppler 24.02.0 and jbig2dec 0.20 agree without warnings with the four native SHA-256 (`b4808b8cad01a10e426a955fd02d4d3da6525fb2951681911a4ed91e37131276` for the offset and `46c98a3b99e76939a271ceb48ff4f7239853e2d0462a1d6b5d314fc791c44beb` for 7×6). `arithmetic_text_template_zero_rejects_invalid_and_truncated_adaptive_pixels` covers the current/future RA1, 8 header prefixes, 13 MQ prefixes, flush without AC and a leftover byte. `arithmetic_text_refinement_rejects_zero_dimensions_in_both_templates` rejects zero width/height encoded by the ITU encoder; jbig2dec 0.20 rejects them too. `arithmetic_text_rejects_out_of_range_symbol_id_and_refinement_flag` rejects ID=3 and RI=2 through both templates. | None. |
| Composition of types 4/6/7 and public limits; requires the four previous rows | Closed: `immediate_arithmetic_text_types_and_page_clipping_match_two_oracles` verifies types 6/7 at the origin and at (3,2) with clipping at the right/bottom, rasters SHA-256 `b4808b8cad01a10e426a955fd02d4d3da6525fb2951681911a4ed91e37131276` and `12d722000d59829c7e2fe9753cea8466012f2d2ccc266d9c1f2a7586dcfebb49` identical to Poppler 24.02.0 and jbig2dec 0.20 without warnings. `intermediate_arithmetic_text_is_drawn_only_after_refinement_consumes_it` tests type 4 retained as a reference for type 42, whose MQ is reproduced by the ITU encoder in `encode_text_intermediate_refinement_copy.cpp`; both external oracles produce white without a consumer and the normative raster after consuming it. The bounded decoder rejects the auxiliary buffer without a consumer at page end. `arithmetic_text_types_have_exact_public_resource_boundaries` checks exact/one less for input/output/allocation/work in types 4/6/7; `arithmetic_text_types_reject_instance_mismatch_and_truncation_without_partial_page` rejects counts 0/5 and 13 MQ prefixes in the three types. `generate_arithmetic_text_composition.py` allows repeating the contrast. 171 public JBIG2 contracts, 36 text unit tests, format, Clippy with `-D warnings` and `git diff --check` pass. | None. |

### JBG-11: checks required to close the active criterion

Close each row completely before starting the next one. The existing tests are
initial evidence; their name alone does not demonstrate all the cases of the row.

| Case and dependency | Current state and evidence | Pending for closure |
| --- | --- | --- |
| PageInfo: order, flags, dimensions, resolution, known/unknown height and initial value; requires JBG-01 | Closed: `page_information_all_flags_preserve_resolution_and_background` tests the 256 values of T.88 §7.4.8.5, initial pixel 0/1 and transparent background in colour. `page_information_rejects_zero_dimensions_even_when_striped` detected in RED that a zero striped height was rejected too late; `bounded.rs` now rejects it at PageInfo, like jbig2dec 0.20. `page_information_unknown_height_requires_striping_and_final_end_row` requires the striped bit and at least one EOS per T.88 §7.4.9; the EOS with final row 2 produces 8×3 bytes `000000`, equal to jbig2dec. `page_information_order_length_and_packed_dimension_boundaries` covers the forbidden global association, duplicates, 18/20-byte bodies, the width limit, resolution 0/`u32::MAX` and 9-bit black rows with zero padding. `page_associated_comment_cannot_precede_page_information` rejects a preceding associated segment. `striped_page_without_stripe_markers_allows_zero_maximum_stripe_size` covers known/unknown height and the zero maximum size. 175 public contracts, 59 JBIG2 internal tests, format, Clippy with `-D warnings` and `git diff --check` pass. jbig2dec accepts an unknown height without EOS; that case is rejected by the explicit text of T.88 §7.4.9. | None. |
| Multipage: association, logical order, sequential/random and retention; requires the PageInfo row and JBG-02 | Closed: `two_page_files_match_independent_decoder_in_both_organizations` compares both rasters with jbig2dec 0.20 in sequential/random and exact limits of output, pages and segments. `two_pages_reuse_a_retained_global_pattern_in_both_organizations` verifies the retained global reference, release, forbidden types and the exact limit of references. `two_page_output_follows_page_associations_in_both_organizations` swaps associations and requires pages returned in numeric order with each external raster joined to its number; `two_page_declared_count_matches_both_file_organizations` accepts known count 2/unknown and rejects 0/1/3/`u32::MAX`. `embedded_physical_orders_preserve_independent_two_page_sample_pixels` tests physical orders and references by logical number. 177 public JBIG2 contracts pass, Clippy `-D warnings`, format and diff. | None. |
| Stripes and EOS: growth, maximum size, final height and limits; requires PageInfo | Closed: `striped_page_without_stripe_markers_allows_zero_maximum_stripe_size` covers a known-height page without EOS and an unknown height with a zero maximum, which T.88 allows if the first end row is zero. `striped_page_maximum_and_end_row_boundaries_follow_t88` tests one and two stripes, exact/one-less maximum size, repeated/decreasing EOS, outside the height and overflow. `generic_refinement_two_stripes_match_poppler_pixels` compares the 48 bytes of both templates with Poppler; `striped_refinement_rejects_region_crossing_or_revisiting_closed_stripes` rejects a close before the bottom edge and the modification of a closed stripe; `end_of_stripe_body_and_final_region_order_are_enforced` requires the 4-byte EOS body and that no region follows the final EOS. `striped_unknown_height_charges_exact_public_resource_limits` tests exact/one less of input/output/segments/pages/allocation/work. 181 public contracts pass, Clippy `-D warnings`, format and diff. jbig2dec 0.20 produces 8×2 for two EOS with end rows 0 and 2, while T.88 §7.4.9 requires 8×3; it also rejects the zero maximum by trying to reserve an empty image. The normative rule and the Poppler oracle are used for the two-stripe rasters. | None. |
| Region composition: operators, priority, clipping and page restrictions; requires multipage and stripes | Closed: `mixed-composition-page.jb2` combines arithmetic text, Annex H halftone and an MMR generic region with real overlap. `generate_mixed_page_composition.py` reproduces 22 variants and their PDFs; `pdfimages` of Poppler 24.02.0 and jbig2dec 0.20 accept all of them. `mixed_text_halftone_generic_operators_order_and_clipping_match_external_pixels` verifies OR/AND/XOR/XNOR/REPLACE, background 0/1, priority when reversing the order, right clipping and full 37×8 rasters. `mixed_page_enforces_operator_override_and_colour_composition` tests operator permission and rejection of a non-REPLACE operator on a colour page, followed by acceptance with the three REPLACE regions. Poppler differs from the normative AND in one pixel; both oracles omit the initial black background in the cases with value 1. Those three rasters are fixed by the T.88 truth table and by the previous background contract. 183 public contracts pass, format, Clippy `-D warnings`, diff and exact equivalence of the regenerated fixture. | None. |
| EOP/EOF and absence of partial output; requires the four previous rows | Closed: `two_page_files_and_embedded_page_reject_every_truncated_prefix` rejects all incomplete prefixes of the two-page sequential/random files and of the mixed embedded flow, even when a previous page already finished. `end_markers_close_pages_once_before_standalone_eof` rejects EOF before EOP and a duplicate EOP in the file and the embedded stream; the previous tests cover associations, non-empty bodies, later data and extensions after EOP. `pdf_stream_without_eop_requires_complete_final_region` verifies the implicit close demanded by PDF, the filter polarity and the rejection of each truncation inside the last region. `Jbig2Decoder::decode` was corrected: the public API now admits a PDF flow without EOP, as documented, preserving the rejection of truncated prefixes. 186 public contracts, 145 JBIG2 internal tests, format, Clippy `-D warnings` and diff pass. | None. |
| Regression and integrated evidence of the criterion; requires the five previous rows | Closed: on the final JBG-11 code 186 public contracts and 145 JBIG2 internal tests pass. `cargo fmt --all -- --check`, Clippy with `-D warnings` and `git diff --check` pass. The 37×8 composition rasters were compared with Poppler and jbig2dec; the precise discrepancies are recorded in the composition row and the stripe ones in its row. The complete/incomplete prefixes were verified in both organizations and in the PDF filter. Clean state after `e626bb7c` and `b5e570b6`; all five previous rows are closed. | None. |

### JBG-13: checks required to close the active criterion

Close each row before starting the next one. The PDF integration cases that
also belong to API-05/06 serve as evidence, but their complete close-out will
happen in the order of those criteria.

| Case and dependency | Current state and evidence | Pending for closure |
| --- | --- | --- |
| Order and references between the page stream and JBIG2Globals; requires JBG-01/02/11 | Closed: `pdf_globals_cross_stream_order_retention_and_associations_are_checked` uses the global pattern 0 and the page region that refers to it; it confirms the native byte `40` (inverse of Poppler's `bf`), the same raster with a reversed physical order, a specific error for a released global, a duplicate number, a global with a page association, a region associated to a page without PageInfo and a global segment inside the page stream. `embedded_physical_orders_preserve_independent_two_page_sample_pixels` covers six physical orders and illegal numeric references. Focal test, format and Clippy `-D warnings` green. | None. |
| Two or more PDF images with shared globals and filter parameters; requires the previous row | Closed: the three previous contracts test two XObjects with the same global 9, direct globals, filtered globals with a predictor and an indirect `/Filter`. `two-page-shared-pdf-mixed-filters.pdf` adds `ASCIIHexDecode → JBIG2Decode` and `FlateDecode → JBIG2Decode` chains with indexed `DecodeParms`; the shared global combines Flate, a PNG predictor, a filter name and indirect parameters. `shared_globals_decode_two_distinct_image_filter_chains` requires the two exact PDF outputs `bf` and `5fbf` and checks reference 9 at index 1 of both XObjects. `qpdf --check`, `pdfimages` of Poppler 24.02.0, 6 public focal globals tests, format, Clippy `-D warnings`, provenance JSON and diff pass. | None. |
| Absence, corruption, cycles and limits of globals without partial output; requires the two previous rows | Closed: `pdf_globals_failures_are_typed_and_do_not_poison_later_images` tests an omitted global, an object of integer type, a truncated stream and the indirect cycle 9↔10; it requires a specific error and, after each failure in the same document, the valid image again produces `bf`. `two-page-shared-pdf-cyclic-globals.pdf` is an intentionally invalid fixture (qpdf warns about the two indirect-reference bodies) and its provenance/SHA are recorded. `two_pdf_images_reuse_one_jbig2_globals_stream` verifies output limits 1/0 and 2/1; `shared_jbig2_globals_resolve_indirect_filter_parameters` verifies the intermediate limit of the global 23/22. 7 public focal globals tests pass, format, Clippy `-D warnings`, provenance JSON and diff. | None. |
| Regression and differential evidence of JBG-13; requires the three previous rows | Closed: 189 public JBIG2 contracts pass on the final state, Clippy `-D warnings`, format and diff; the 145 JBIG2 internal tests executed when closing JBG-11 still apply because since then only tests, generators and documentation changed. The positive PDF of two chains passes `qpdf --check` and Poppler 24.02.0 extracts the two expected rasters; the SHA-256 of both new PDFs match `provenance.json`. The exact/one-less limits and the negative routes remain in the previous rows. Clean tree after `c9772eb1`, `73a79060` and `ceca42bf`. | None. |

### JBG-12: closure checks

The five rows closed in the order of their dependencies. The colour oracle
was built after the cases verifiable with the standard and the binary fixtures.

| Case and dependency | Current state and evidence | Pending for closure |
| --- | --- | --- |
| Annex F profiles: membership, region/coding restrictions, stripes and limits; requires JBG-03/05/07/11 | Closed: the detailed F.1–F.8 reconciliation below. The new arithmetic stream IAAI=2, a 10-pixel refinement template, an exported symbol and text reproduces under profile 1 the 12 raster bytes of `jbig2dec` 0.20 without warnings; profile 6 fails specifically on `REFAGGNINST` both early and late. `profile_six_accepts_arithmetic_template_one_text_in_two_stripes` demonstrates the complete positive control. 192 public JBIG2 contracts pass, including 24 profile focal ones; strict Clippy, format and diff green. Negative-vector commit `b6193bb5`; the positive control is recorded with this close-out. | None. |
| Extensions, comments and deferred retention; requires JBG-02/11 | Closed against [T.88 §7.2.3, §7.4.14–15](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items): `extension_payloads_and_necessity_follow_sections_7_4_14_and_7_4_15` tests bits 29–31, registered types, Latin-1/UCS-2 comments, the typed error of an unknown necessary extension and the rejection of the missing reserved bit. `multi_byte_comment_uses_ucs2_code_units` tests valid codes and invalid surrogates. `optional_extension_payload_has_exact_public_work_boundary` tests truncated headers, an optional payload of 2 048 bytes, an intact raster and exact/one-less Work. `deferred_non_retain_lives_only_through_attached_extensions` tests the attached chain, an interruption and an expired reference in an embedded stream and a random file. 193 public contracts pass, strict Clippy, format and diff. | None. |
| Palettes and T.45 sections: IDs, precision, references and budgets; requires the two previous rows | Closed against [T.88 Amd. 3, §6.4.12/§6.8.4/§7.4.16](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-201105-S%21Amd3%21PDF-E&lang=e&type=items) and [T.45 §2.1.2](https://www.itu.int/rec/T-REC-T.45-200002-I/en): the 32 default colours contrasted with table AMD3-3; RGB/sRGB/Adobe RGB, CPNCOMP=3 and CPCOMPLEN=1/2/4, NVALS=0 and the exact payload. RUNLEN=0, 255, 260 and 65535, a sum of 65536 in two runs, a huge NVALS rejected by Work before allocating. `t45_text_palette_ids_follow_referred_palette_order_and_boundaries` tests the order of two palettes and ID 33/34; `t45_colours_each_annex_h_text_instance_including_refinement` checks four instances. `t45_wide_palette_and_text_section_have_exact_public_resource_limits` verifies the U32 raster and the public Input/Allocation/Output/Work exact/one-less limits, plus an empty palette out of range. 7 palette tests, 6 T.45-section tests and 195 public JBIG2 contracts pass; strict Clippy, format and diff green. | None. |
| Colour composition: text, binary regions, intermediates and clipping; requires the three previous rows | Closed: `t45_colours_each_annex_h_text_instance_including_refinement` contrasts four colours per instance and coverage with the Annex H raster verified by Poppler; `t45_coloured_text_clips_at_page_right_and_bottom` covers clipping. `colour-composite-page.jb2` contains six text regions in 3×2: red, blue, green and yellow, one black binary region, foreground overlap and one transparent pixel that REPLACE erases. `generate_jbig2_colour_composite_oracle.py` parses the finished stream, obtains six masks with `jbig2dec` 0.20 without diagnostics, separately interprets the T.45 IDs per table AMD3-3 and composes the whole RGBA raster; the public contract compares its exact 24 bytes. The oracle is independent for this stream, not a general T.45 decoder. `coloured_intermediate_generic_refines_to_black_at_region_position` and `coloured_intermediate_text_feeds_bilevel_refinement` cover the binary substitution of the auxiliary buffer per T.88 §6.3/§8.2. The official TT8 is not used as a positive oracle because its entropy remains invalid; the sample decoder is non-deterministic with conformant T.45, as detailed below. 199 public JBIG2 contracts, format and Clippy of the test pass. | None. |
| Regression and integrated evidence of JBG-12; requires the four previous rows | Closed: 199 public JBIG2 contracts and 149 internal tests `parser::filter_impls::jbig2::` pass with `compression`; format, library and test Clippy `-D warnings`, provenance JSON and `git diff --check` green. The generator reproduces the stream SHA-256 `4462411fbaeed79f688e4ece39955ca638270ef17115cc71b43df7c0791f46fc` and the RGBA raster SHA-256 `2b5bb8174a96cd18261eebefe2f1b5f1dbe332b7ac627e07210f27c137a8cd07`; `jbig2dec` 0.20 decodes the six masks without diagnostics. The limits and negatives of profiles, extensions and T.45 remain in the previous rows. | None. |

Colour-oracle research (2026-11-30): the exploratory stream
`/tmp/issue882-itu-color-default-conform.jb2` (SHA-256
`8a3d5c3d2bb8ba5eb39a5a9e392d04a3381a9f7653ca4bb6e2cc33e3a7a38aef`)
declares five T.45 IDs with `NCOMP=1` and `COMPLEN=1`. The ITU sample
decoder terminates without error, but two runs with the same input produce
different BMPs (SHA-256 `696a88f75a3f65dd696cdb55f394c815716e142219c294b530d89347b07c668b`
and `876e32adbeb5994585d90481c41953f27ec420140b3a806262d64199d5b2499d`).
The cause visible in `T45_codec.cpp::T45_Dec` and
`Jbig2DEC.cpp::SymbolAggregate_MQDec/Jbig2_ImageMarg` is that the first reserves
five scalars while the second indexes `Col[textCount*3]` and reads three components
per instance: the last access overruns the array. That BMP is not a reproducible
oracle nor does it validate the palette IDs. The TT8 stream additionally keeps
the entropy discrepancy documented above; repairing only the out-of-bounds
access would not suffice to declare it conformant. The first route was completed
for a new stream conformant with `generate_jbig2_colour_composite_oracle.py`,
as recorded in the composition row.

Profile reconciliation against [T.88 Annex F](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200002-S%21%21PDF-E&lang=e&type=items) and [Amendment 2, table F.8](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-T.88-200306-S%21Amd2%21PDF-E&lang=e&type=items):

| Profile | Rules checked in the public API | Discriminating contracts |
| --- | --- | --- |
| F.1 | No coding restrictions; global list, page membership and validation budget. | `profiles_are_parsed_in_logical_order_and_page_profiles_are_more_restrictive`, `profile_membership_validation_charges_sorting_work_before_comparison`, base of the arithmetic-aggregation oracle. |
| F.2 | Generic coding and arithmetic numerical data; refinement and halftone allowed. | `profiles_enforce_generic_coding_even_when_page_profile_is_late`, `profiles_enforce_symbol_and_text_numerical_coding`, `refinement_template_zero_uses_two_adaptive_pixels_and_respects_profiles`. |
| F.3 | 10/13-pixel generic arithmetic, 10-pixel refinement, no skip, arithmetic data. | `profiles_apply_generic_template_limits_to_direct_symbol_bitmaps`, `profile_three_rejects_thirteen_pixel_text_refinement_before_numerical_coding`, `profile_three_decodes_arithmetic_template_one_refined_text`, `profile_three_rejects_skip_with_compatible_arithmetic_patterns_and_planes`. |
| F.4 | Generic MMR, 10-pixel refinement, no skip, Huffman data. | `profiles_enforce_generic_coding_even_when_page_profile_is_late`, `refinement_template_zero_uses_two_adaptive_pixels_and_respects_profiles`, `profiles_enforce_symbol_and_text_numerical_coding`, `profiles_reject_incompatible_halftone_and_pattern_coding_even_when_late`. |
| F.5 | Generic MMR, no refinement or skip, Huffman data. | `restrictive_profiles_reject_refinement_regions_even_when_declared_late`, `profiles_enforce_symbol_and_text_numerical_coding`, `profiles_reject_incompatible_halftone_and_pattern_coding_even_when_late`. |
| F.6 | Rules of F.3 plus two stripes, immediate regions, text separation and REFAGGNINST=1. | `profile_six_accepts_arithmetic_template_one_text_in_two_stripes`, `low_memory_profiles_require_two_actual_stripes`, `low_memory_profiles_reject_intermediate_regions_before_and_after_declaration`, `low_memory_profile_separates_text_from_generic_regions_by_stripe`, `low_memory_profile_separates_text_from_halftone_regions_by_stripe`, `arithmetic_multiple_aggregation_with_ten_pixel_template_reaches_profile_six_instance_rule`. |
| F.7 | Rules of F.5 plus two stripes, immediate regions, text separation and REFAGGNINST=1. | The same stripe/region contracts and `low_memory_profiles_require_one_instance_per_refined_symbol` with Huffman coding. |
| F.8 | 16-pixel extended generic arithmetic, AT vertical 0…−31, no refinement or other region types, two stripes. | `profile_eight_restricts_extended_generic_at_to_preceding_32_lines`, `profile_eight_rejects_nongeneric_segments_without_halftone_skip`, `low_memory_profiles_require_two_actual_stripes`, `restrictive_profiles_reject_refinement_regions_even_when_declared_late`. |

### JBG-14: exact limits in all routes (closed)

Close one row before starting the next. Each boundary must test the exact
value that allows finishing and the immediately lower value that fails with
`ResourceLimit` of the correct resource, without partial output. The existing
tests may certify a route if they still cover the current state; record the
concrete gaps before adding cases.

| Case and dependency | Current state and evidence | Pending for closure |
| --- | --- | --- |
| Inventory of routes and charges; requires JBG-03–13 | Closed: the matrix below lists every family dispatched by `BoundedDecoder`, the seven resource classes, the existing exact evidence and one concrete fixture or contract for each gap. The cases will be executed by the five following rows, without switching criteria. | None. |
| Input and segment boundaries; requires inventory | Closed: `long_form_seven_references_matches_jbig2dec_page` requires S=11/R=7 and typed errors S=10/R=6; `two_page_files_match_independent_decoder_in_both_organizations` requires exact I/one less in both orders; `embedded_globals_have_exact_combined_input_boundary` requires I equal to closed page + globals for both shared images; `embedded_segment_families_enforce_resource_and_error_contracts` requires exact I/one less in eleven entropy, segment and metadata routes; `encoded_globals_count_toward_combined_input_budget` requires exact I/one less in raw and ASCIIHex globals. The previous truncation contracts cover header/payload prefixes, known and indeterminate length, terminators and entropy. The PDF fixture lacks End of Page; that segment was added only to the native-API case. | None. |
| Output and page boundaries; requires input | Closed: `embedded_segment_families_enforce_resource_and_error_contracts` tests O equal to the public raster/index/coverage bytes and one less in eleven routes; `two_page_files_match_independent_decoder_in_both_organizations` tests O=3/2 and P=2/1 in both orders; `striped_unknown_height_charges_exact_public_resource_limits` and `generic_refinement_two_stripes_match_poppler_pixels` test O=48/47 for two stripes with unknown and known height; `colour_page_output_limit_covers_indices_and_coverage`, `t45_wide_palette_and_text_section_have_exact_public_resource_limits` and `page_output_budget_counts_row_padding_and_checked_colour_dimensions` test colour, palette precision, row padding, exact product/one less and rejection of extreme dimensions before allocating. | None. |
| Allocation and scratch boundaries; requires output | Closed: `embedded_segment_families_enforce_resource_and_error_contracts` tests minimum A/one less in eleven routes, including dictionaries, text, retained MQ contexts, custom Huffman tables, patterns, MMR/MQ planes, the skip mask, refinement, colour, profiles and the auxiliary buffer; `t45_wide_palette_and_text_section_have_exact_public_resource_limits` tests the high-precision palette; `globals_filter_name_storage_and_stage_dispatch_are_budgeted`, `hex_filter_chain_charges_intermediate_storage_and_work` and `lzw_globals_use_shared_work_and_storage_limits` test the storage and scratch of filtered globals with exact A/one less. `globals_hex_storage_is_reserved_before_decoding` tests the reservation before interpreting the content. | None. |
| Work boundaries; requires allocation | Closed: `embedded_segment_families_enforce_resource_and_error_contracts` tests minimum W/one less in eleven decode and composition routes; `segment_reference_validation_charges_each_scan` and `retention_application_charges_reference_and_self_flag_work` test the reference scans with exact W/one less; `profile_membership_validation_charges_sorting_work_before_comparison` tests exact W/one less over 2.048 profiles; `direct_region_composition_charges_clipped_work_before_drawing` tests 100/99 and 25/24 without partial bitmap modification; `arithmetic_text_types_reject_instance_mismatch_and_truncation_without_partial_page` and `optional_extension_payload_has_exact_public_work_boundary` test errors without a partial page and extension payloads with exact W/one less. | None. |
| Regression and integrated evidence of JBG-14; requires the five previous rows | Closed: on the final state 202/202 public contracts of `issue_882_jbig2_contracts` and 149/149 internal tests `parser::filter_impls::jbig2` pass; `cargo fmt --all --check`, library and contract Clippy with `-D warnings`, and `git diff --check` pass. No fixtures were added: the new cases reuse already-versioned streams and oracles; the two PDF streams without End of Page are completed only inside the native-API tests. | None. |

Inventory closed on state `7140355b` for the first row. `I/O/A/W` mean
`Input`/`Output`/`Allocation`/`Work`; `S/R/P` mean
`Segments`/`References`/`Pages`. A cell without an exact test remains
pending although there is a rejection with an arbitrary limit or an internal
test that only inspects the charge.

| Route | Exact boundaries already demonstrated | Verifiable gap |
| --- | --- | --- |
| Embedded and standalone input, metadata 48/49/50/51 and S/R/P | `public_decode_applies_each_resource_limit_and_returns_owned_pixels` demonstrates I/O for the minimal page; `standalone_checks_page_count_reserved_flags_and_explicit_limits` demonstrates I/O/S/P for the minimal file; `two_page_files_match_independent_decoder_in_both_organizations` demonstrates exact O/S/P on two sequential and random-access pages; `two_pages_reuse_a_retained_global_pattern_in_both_organizations` demonstrates R=2/1 in both orders. The active input row added typed S=11/10 and R=7/6 for `long-header-seven-references.jb2`, and the exact combined I for `two-page-shared-pdf-globals.jb2` and its two pages. | Random-access and filtered globals: exact A/W of metadata and reference work, using `two-page-shared-pattern-random.jb2` and `two-page-shared-pdf-predictor.pdf`. |
| Symbol dictionary type 0, export, aggregation and contexts | JBG-06 demonstrates rasters/errors; `profiles_apply_generic_template_limits_to_direct_symbol_bitmaps` bounds W in one route. | Exact/one-less I/O/A/W using `annex-h-refinement-globals.jb2` (MQ), `huffman-export-first-globals.jb2` (Huffman), `arithmetic-profile6-multiple-aggregation-page.jb2` (aggregation) and `context-reuse-globals.jb2` (contexts), with their respective pages. |
| Text types 4/6/7 | `arithmetic_text_types_have_exact_public_resource_boundaries` demonstrates exact/one-less I/O/A/W for the three arithmetic routes; `t45_wide_palette_and_text_section_have_exact_public_resource_limits` demonstrates I/O/A/W on high-precision T.45 text. | I/O/A/W of Huffman with `custom-text-page.jb2` and `huffman-export-first-page.jb2`; per-instance refinement and multiple symbols with `annex-h-refinement-page.jb2`; T.45 IDs with `colour-composite-page.jb2`. |
| Patterns and halftone types 16/20/22/23 | `annex_h_halftone_region_matches_poppler_pixels_and_output_limit` demonstrates O; JBG-07/08 demonstrate MQ/MMR rasters, planes and skip. | I/A/W of `annex-h-halftone-page.jb2` (MQ), `mmr-halftone-two-planes-page.jb2` (MMR) and `arithmetic-halftone-skip-mixed-page.jb2` (skip); O for intermediates with the JBG-07 fixture. |
| Generic types 36/38/39 and refinement 40/42/43 | `generic_refinement_public_budget_boundaries_are_enforced` demonstrates O/W in templates 0 and 1; JBG-03/04 demonstrate external raster and truncations. | I/A of `generic-refinement-page-template-0-page.jb2` and template 1; I/O/A/W of generic MQ in `arithmetic-tpgd-jbig2enc.jb2` and MMR in `jbig2-auxiliary-generic-page.jb2`; copy/clip with `generic-refinement-interior-template-1-page.jb2`. |
| Page, stripes and colour 48/50/54 | `striped_unknown_height_charges_exact_public_resource_limits` demonstrates I/O/A/W in unknown height; `colour_page_output_limit_covers_indices_and_coverage` demonstrates O and `t45_wide_palette_and_text_section_have_exact_public_resource_limits` demonstrates I/O/A/W in one colour route. | Multiple pages with `two-page-random.jb2`, known stripes with `generic-refinement-stripes-template-1-page.jb2`, RGB layers/clipping with `colour-composite-page.jb2`, and auxiliary buffers with `jbig2-auxiliary-generic-page.jb2`: exact A/W and extreme dimensions before allocating. |
| Tables 53, profiles 52, extensions 62 and palettes 54 | `optional_extension_payload_has_exact_public_work_boundary` demonstrates W; `t45_wide_palette_and_text_section_have_exact_public_resource_limits` demonstrates I/O/A/W of one palette; there is a W charge in profiles and deferred retention. | Huffman tables of `custom-text-globals.jb2`, late profile of `profiles_enforce_generic_coding_even_when_page_profile_is_late`, comment of `extension_payloads_and_necessity_follow_sections_7_4_14_and_7_4_15`, multiple palettes of `t45_text_palette_ids_follow_referred_palette_order_and_boundaries`: exact A/W/S/R. |
| Filtered globals and PDF chains | The internal tests `globals_filter_name_storage_and_stage_dispatch_are_budgeted`, `hex_filter_chain_charges_intermediate_storage_and_work` and `lzw_globals_use_shared_work_and_storage_limits` test concrete A/W boundaries. | I/O/A/W of direct/indirect globals in `two-page-shared-pdf-mixed-filters.pdf` and `two-page-shared-pdf-predictor.pdf`, through the public API and with a single budget; no double charge or bypass. |

### JBG-15: errors, tolerances and absence of partial success (closed)

Close each row in order. A rejection must check the typed variant of
`DecodeError`, not just `is_err()` or the message text. The admitted format
exceptions are tested with a positive stream and the precise limit of what is
admitted; a truncated prefix must not turn into a valid page.

| Case and dependency | Current state and evidence | Pending for closure |
| --- | --- | --- |
| Inventory of error routes and exceptions; requires JBG-14 | Closed: the matrix below identifies for each family a positive fixture, the current rejection and the typed gap. `DecodeError` separates `InvalidData`, `ResourceLimit`, `AllocationFailed` and `UnknownNecessaryExtension`. The implicit PDF close, the optional known-length MMR EOFB and non-necessary extensions are the exceptions already covered by positive and negative tests; the other mutations are treated as errors. | None. |
| Prefixes and headers of all families; requires inventory | Closed: `embedded_segment_families_enforce_resource_and_error_contracts` tests each prefix of eleven symbol/text/pattern/halftone/generic/refinement/colour/profile/auxiliary pages and the mandatory globals of Huffman and MQ contexts, all with `InvalidData`. `two_page_files_and_embedded_page_reject_every_truncated_prefix` checks every cut of two standalone files and one embedded stream with a typed error, even if the first page already finished. The sweep detected that one arithmetic fixture can decode without its attached globals; therefore the globals requirement is limited to references actually needed. | None. |
| Malformed data per family; requires prefixes | Closed: `embedded_segment_families_enforce_resource_and_error_contracts` rejects reserved type 55 in eleven families with `InvalidData`; `standalone_checks_page_count_reserved_flags_and_explicit_limits` types file flags and counts; `halftone_region_rejects_non_pattern_and_missing_references`, `generic_refinement_public_decoder_rejects_invalid_flags_geometry_and_entropy`, `arithmetic_text_types_reject_instance_mismatch_and_truncation_without_partial_page`, `huffman_symbol_dictionary_rejects_trailing_segment_bytes` and `huffman_text_region_rejects_trailing_segment_bytes` test references, geometry, entropy and trailers per route; `known_length_generic_mmr_rejects_trailing_non_eofb_data` now requires `InvalidData` for the foreign trailer; `extension_payloads_and_necessity_follow_sections_7_4_14_and_7_4_15` distinguishes `UnknownNecessaryExtension` from invalid data. | None. |
| Expressly admitted tolerances; requires malformed data | Closed: `known_length_generic_mmr_accepts_optional_eofb` accepts the same raster with and without EOFB, while `known_length_generic_mmr_rejects_trailing_non_eofb_data` requires `InvalidData` for an arbitrary trailer; `extension_payloads_and_necessity_follow_sections_7_4_14_and_7_4_15` accepts an unknown non-necessary extension, rejects a malformed comment with `InvalidData` and an unknown necessary extension with `UnknownNecessaryExtension`; `pdf_stream_without_eop_requires_complete_final_region` accepts the complete PDF stream without EOP and now requires `ParseError::StreamDecodeError` for every cut of the final body. | None. |
| No partial success in API and PDF; requires tolerances | Closed: `two_page_files_and_embedded_page_reject_every_truncated_prefix` requires `InvalidData` at all cuts of two files with two pages, even after finishing the first; `pdf_globals_failures_are_typed_and_do_not_poison_later_images` distinguishes `StreamDecodeError` for absent/corrupt globals, `SyntaxError` for wrong type and `CircularReference` for a cycle, and decodes the original image again after each failure; `reused_decoder_does_not_return_old_pixels_for_a_truncated_stream` requires an error when reusing the decoder and `empty_jbig2_stream_does_not_synthesize_a_page` requires an error for empty input in the native API and the adapter. | None. |
| Regression and integrated evidence of JBG-15; requires the five previous rows | Closed: on the final state 203/203 public contracts `issue_882_jbig2_contracts` and 149/149 internal tests `parser::filter_impls::jbig2` pass; `cargo fmt --all --check`, library and contract Clippy with `-D warnings`, and `git diff --check` pass. No fixtures were added: the new cases reuse already-versioned streams and oracles. | None. |

JBG-15 inventory on state `4d3c6a88`. The positive fixtures
indicated already have a raster or another oracle in the public contracts; a
test that only calls `is_err()` does not yet demonstrate the error variant.

| Family | Positive fixture and existing rejection | Concrete gap |
| --- | --- | --- |
| Headers, order and standalone/embedded closes | `two-page-sequential.jb2`, `two-page-random.jb2`; `two_page_files_and_embedded_page_reject_every_truncated_prefix`, `random_access_payload_boundaries_and_all_prefixes_are_exact`, `end_markers_close_pages_once_before_standalone_eof`. | Type every prefix and verify the first page is not returned if the second fails. |
| MQ/Huffman symbols and text, contexts and tables | `huffman-export-first-page.jb2`, `arithmetic-template1-refined-text-page.jb2`, `context-reuse-page.jb2`; `arithmetic_text_types_reject_instance_mismatch_and_truncation_without_partial_page`, `huffman_symbol_dictionary_rejects_trailing_segment_bytes`, `huffman_text_region_rejects_trailing_segment_bytes`. | Complete page/globals prefixes with `InvalidData`; table and context malformations with the typed variant. |
| MQ/MMR patterns, halftone and skip | `annex-h-halftone-page.jb2`, `mmr-halftone-two-planes-page.jb2`, `arithmetic-halftone-skip-mixed-page.jb2`; `halftone_region_rejects_non_pattern_and_missing_references`, `annex_h_halftone_template0_skip_reuse_rejects_trailing_entropy`. | Complete prefixes and typed MMR/MQ terminators. |
| MQ/MMR generic, refinement and auxiliaries | `jbig2-auxiliary-generic-page.jb2`, `generic-refinement-page-template-1-page.jb2`, `jbig2-auxiliary-refinement-page.jb2`; `known_length_generic_mmr_rejects_trailing_non_eofb_data`, `generic_refinement_public_decoder_rejects_invalid_flags_geometry_and_entropy`. | Complete prefixes and auxiliary-buffer close; distinguish optional EOFB from an invalid trailer. |
| Page, stripes, profiles, colour and extensions | `arithmetic-profile6-multiple-aggregation-page.jb2`, `colour-composite-page.jb2`; `striped_refinement_rejects_region_crossing_or_revisiting_closed_stripes`, `extension_payloads_and_necessity_follow_sections_7_4_14_and_7_4_15`, `t45_text_palette_ids_follow_referred_palette_order_and_boundaries`. | Typed metadata/palette/layer prefixes; preserve `UnknownNecessaryExtension` versus a comment or optional extension. |
| Globals and PDF filter | `two-page-shared-pdf-globals.jb2`, `two-page-shared-pdf-predictor.pdf`; `pdf_globals_failures_are_typed_and_do_not_poison_later_images`, `pdf_stream_without_eop_requires_complete_final_region`. | Cuts in raw/filtered globals and no partial success per image; verify the EOP exception does not accept a truncated body. |

### API-03: public CCITT, limit, stride and polarity (closed)

| Case and dependency | Current state and evidence | Pending for closure |
| --- | --- | --- |
| Group 3/4 and independent raster; requires CCF-01–06 | Closed: `bounded_ccitt_group4_normative_modes_match_independent_fax_vectors` uses eleven `fax` vectors, the Pass/H/V modes, both polarities and exact/one-less limits; `group3_and_group4_match_libtiff_across_widths_and_row_patterns` adds libtiff strips of Group 3 and Group 4; `bounded_ccitt_public_filter_recovers_damaged_row_with_exact_limit` tests bounded Group 3 recovery with an external raster. | None. |
| Unaligned stride, polarity and exact public limit; requires the previous case | Closed: `bounded_ccitt_filter_chain_preserves_non_aligned_pixels_and_polarity` uses five independent pixels encoded by `fax`, expects exactly `a8`/`50` with `BlackIs1=true/false`, and now checks the isolated CCITT filter with limit 1 that passes and 0 that returns `StreamDecodeError`; the ASCIIHex→CCITT chain preserves both results. | None. |
| Integrated regression; requires the two previous cases | Closed: 120/120 library tests filtered by `ccitt` pass, `cargo fmt --all --check`, library Clippy with `-D warnings` and `git diff --check`. No fixtures were added; the five-pixel vector reuses the independent encoder already employed by the test. | None. |

### API-01: complete JBIG2 page and public raster (closed)

`pdf_bounded_jbig2_decodes_annex_h_without_page_end_marker` calls
`decode_stream_with_limit` with a complete Annex H PDF stream and globals,
sets the limit at 448 bytes and compares byte by byte with
`annex-h-samples.bin`. The fixture and the 64×56 raster have SHA-256 hashes
recorded in the previous provenance section; `jbig2dec` 0.20 produced
the same PBM. The focal test passed on `5ac719b0`. The PDF stream ends after
the final region, without an explicit EOP, per the contract already closed in JBG-13.

### API-02: one-less limit on the same stream (closed)

The same contract `pdf_bounded_jbig2_decodes_annex_h_without_page_end_marker`
checks that limit 447 returns `ParseError::StreamDecodeError` with
`Output limit exceeded (447)`. `decode_stream_with_limit` sets
`DecodeBudget.max_output_bytes=447` before calling the codec, and Page Information
reserves Output before allocating the bitmap. On the final state 203/203
public JBIG2 contracts, format, Clippy with `-D warnings` and diff pass.

### API-04: PDF order and single chain budget (closed)

`shared_globals_decode_two_distinct_image_filter_chains` opens a real PDF with
two images sharing `JBIG2Globals`: ASCIIHex→JBIG2 and Flate→JBIG2. The
PDF bytes `bf` and `5f bf` match the raster extracted by Poppler. The minimum
limit of each complete chain is 84 and 86 bytes respectively; 83 and 85
return a limit error at the stage that exceeds it. The shared Flate/predictor
global has boundary 23/22 in
`shared_jbig2_globals_resolve_indirect_filter_parameters`.
`decode_stream_with_limit` creates a single `DecodeBudget` and passes it through each
stage; the copy used by JBIG2 shares the counter through `Rc<RefCell<_>>`.
The CCITT/ASCIIHex chain contracts in CCF-06 cover the other codec.
Regression on the final state: 203/203 JBIG2 contracts, 120/120
CCITT tests, format, Clippy `-D warnings` and diff.

### API-05: direct and indirect Filter and DecodeParms (closed)

`two_pdf_images_reuse_one_jbig2_globals_stream` demonstrates Filter as a name
and DecodeParms as a dictionary; `shared_globals_decode_two_distinct_image_filter_chains`
demonstrates Filter and DecodeParms as arrays with the parameters at the JBIG2 index.
`shared_jbig2_globals_resolve_indirect_filter_parameters` and
`shared_jbig2_globals_resolve_indirect_filter_name` exercise real indirect
references of the PDF. `pdf_filter_and_decode_parms_shapes_have_typed_errors`
rejects a non-name Filter, DecodeParms of wrong type, a dictionary used with
two filters, an array of incorrect length, an invalid element and an indirect cycle
with `SyntaxError` or `CircularReference` as appropriate. Already-versioned PDFs
were reused; no fixtures were added. Final regression: 204/204 public
JBIG2 contracts, 149/149 internal tests, format, Clippy `-D warnings` and diff.

### API-06: shared indirect globals and single budget (closed)

`two_pdf_images_reuse_one_jbig2_globals_stream` and the contracts
`shared_jbig2_globals_resolve_indirect_filter_parameters` and
`shared_jbig2_globals_resolve_indirect_filter_name` decode two images
that share the same global object, even with Filter and DecodeParms
indirect in that stream. `shared_jbig2_globals_input_is_charged_once_per_pdf_image`
adds an ASCIIHex chain over the globals and tests, for each of the
two pages, that exact Input is encoded page + encoded global;
one less returns `ResourceLimit::Input`. The test reuses versioned
fixtures and calls the codec with the same `DecodeBudget`, so it detects
a double charge when passing the already-decoded globals. Final regression:
204/204 public JBIG2 contracts, focal internal test, format, Clippy
`-D warnings` and diff.

### API-07: globals errors without partial output (closed)

`pdf_globals_failures_are_typed_and_do_not_poison_later_images` tests
absence and corrupt stream with `StreamDecodeError`, wrong type with
`SyntaxError`, and reference cycle with `CircularReference`; after each
failure, the original image again produces `bf`. In
`shared_jbig2_globals_resolve_indirect_filter_parameters`, the Flate/predictor
global fails with `StreamDecodeError` for limit 22 and the same image
produces the expected bytes with 23, on both pages. No failure returns
an output `Vec`. 204/204 public JBIG2 contracts and 149/149 internal
JBIG2 tests pass; format, Clippy `-D warnings` and diff are clean.

### API-08: resource excess before allocating memory (closed)

`maximum_dimensions_reject_before_geometric_allocation` uses
`Columns=Rows=u32::MAX` in CCITT and checks `Allocation limit` before the
bitmap. `budgeted_group4_allows_wide_row_when_caller_limits_permit` tests
a row of 500 000 pixels: exact A/W/O pass and one less returns the
corresponding typed error, including the adapter's output limit. In JBIG2,
`page_output_budget_counts_row_padding_and_checked_colour_dimensions` rejects
the extreme dimension product; `long_form_seven_references_matches_jbig2dec_page`
tests S=11/10 and R=7/6; `embedded_segment_families_enforce_resource_and_error_contracts`
tests exact A/W and one less in eleven routes. Page Information reserves Output
before building the bitmap; `DecodeBudget` reserves allocations before
`try_reserve`. On the final state 120/120 CCITT tests and 204/204
JBIG2 contracts pass; format, Clippy `-D warnings` and diff.

### API-09: invalid input and bounded recovery (closed)

`two_page_files_and_embedded_page_reject_every_truncated_prefix` checks
all incomplete prefixes of sequential, random and PDF streams, with
typed error even after a first complete page.
`standalone_checks_page_count_reserved_flags_and_explicit_limits` rejects
reserved flags and inconsistent page counts.
`embedded_segment_families_enforce_resource_and_error_contracts` rejects
reserved segments and the incomplete prefixes of eleven families.
`extension_payloads_and_necessity_follow_sections_7_4_14_and_7_4_15`
rejects unknown necessary extensions and admits optional ones;
`pdf_stream_without_eop_requires_complete_final_region` bounds the single
EOP omission admitted by the PDF route. In CCITT,
`bounded_ccitt_public_filter_recovers_damaged_row_with_exact_limit` compares
the recovered raster with the oracle, requires `DamagedRowsBeforeError=1` and
checks the exact limit of three bytes; zero allowed rows or two bytes
of limit return `StreamDecodeError`.
`bounded_ccitt_rejects_unaligned_codes_after_explicit_eol` checks the typed
error for badly aligned codes. On the final state 120/120 CCITT tests
and 204/204 JBIG2 contracts pass; format, Clippy `-D warnings` and diff.

### API-10: absence of a complete page (closed)

`empty_jbig2_stream_does_not_synthesize_a_page` checks the typed rejection
of an empty stream in the codec and the public filter with a limit; it also rejects a
header prefix, an End of Page without Page Information and an autonomous-file
header that declares a page but contains no segments. None
returns the old synthetic byte `[0]`. `reused_decoder_does_not_return_old_pixels_for_a_truncated_stream`
checks that a reused decoder fails when receiving a truncated stream after
a valid page, without returning the previous pixels.
`two_page_files_and_embedded_page_reject_every_truncated_prefix` rejects each
incomplete prefix, even after a complete page. On the final
state 204/204 public JBIG2 contracts, format, Clippy `-D warnings`
and diff pass. The 31 criteria remain closed; the final gate of full
suite and evidence reconciliation follows.

### Final gate: reconciliation and validation of #882

The closing matrix contains exactly 31 CCF/JBG/API rows, all closed, with no
pending, active or blocked row. `cargo test -p oxidize-pdf --quiet` ended with
code 0 on `9a11aa4c`: 7056 library tests and all package integration and
documentation tests, including the 204 public JBIG2 contracts.
`cargo clippy -p oxidize-pdf --all-targets -- -D warnings`, `cargo fmt --all
--check` and `git diff --check` ended with code 0 on the same state.

As an additional check, `cargo test -p oxidize-pdf --no-default-features
--lib --quiet` reproduced the eight failures unrelated to #882 already
described in «configuration without `compression`»: 7028 tests passed, eight
failed and three ignored. The eight tests assume Flate in extraction, reading
or writing. In that same configuration, `cargo test -p oxidize-pdf
--no-default-features --lib ccitt --quiet` passed 119/119 and the `jbig2`
filter passed 158/158. Therefore the #882 close-out is verified in the default
configuration and in the codecs without features; the global suite without
features keeps that test debt outside the scope of #882.

### CI fix of PR #889

The 16 C/C++ generators historically used to build oracles were removed from
the repository: project policy forbids such files even inside
`tests/fixtures`. The binary data, hashes and historical provenance of the
oracles are preserved. The Python refinement generator now reuses the
already-versioned MMR strip and verifies that its source bitmap matches. This
fix changes no fixture bytes. The internal colour and page-operator flags are
stored in `PageBuffer` to keep the original public shape of `PageInfo` and
pass SemVer.
