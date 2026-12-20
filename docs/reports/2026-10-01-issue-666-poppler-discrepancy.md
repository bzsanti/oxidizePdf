# #666 — ToUnicode discrepancy with Poppler resolved

Issue: #666 — test(text): build normative encoding and glyph-spacing contract batteries — https://github.com/bzsanti/oxidizePdf/issues/666

Conclusion: the warnings and text loss observed are explained by two
numeric limits of Poppler 24.02.0. They do not require correcting the CID fixtures nor
changing their expectation. The extraction is contrasted with MuPDF 1.26.10,
accessed through PyMuPDF 1.26.5. The matrix was not widened and production was not modified.

## Concrete cause

The official code of the installed version configures the ToUnicode reading of
CID fonts at 16 bits in [GfxFont.cc, line 1786](https://gitlab.freedesktop.org/poppler/poppler/-/blob/poppler-24.02.0/poppler/GfxFont.cc#L1786).
The parser therefore computes a maximum of 0xFFFF and emits the warning when exceeding it,
but keeps attempting to store the mapping. Independently, the storage
discards codes greater than 0xFFFFFF. Both conditions are in
[CharCodeToUnicode.cc, lines 298, 334 and 472](https://gitlab.freedesktop.org/poppler/poppler/-/blob/poppler-24.02.0/poppler/CharCodeToUnicode.cc#L298).

In the original fixture, C00001 exceeds the first limit but not the second:
it warns and keeps é. E0000001 exceeds both: it warns and discards the fi sequence.
Poppler's result: ABé instead of ABéfi. The glyph map does work, which
explains why the earlier rasters matched despite the lost text.
It is not an out-of-BMP Unicode problem: the lost target here is `fi`.

## Normative contrast

PDF 32000-1:2008 §9.10.3 requires a codespacerange consistent with the Encoding and UTF-16BE
targets; the one-byte limit quoted there corresponds to simple fonts. These
fixtures are Type0 with their own CMaps. The CMaps specification admits
multibyte codes and describes three- and four-byte ranges; it does not justify the
numeric limits above. References: [PDF 32000-1](https://developer.adobe.com/document-services/docs/assets/35e4369068f86065372c18787171a17e/PDF_ISO_32000-1.pdf)
and [Adobe Technical Note 5014](https://adobe-type-tools.github.io/font-tech-notes/pdfs/5014.CIDFont_Spec.pdf),
§7 and appendix A (printed page 90 for multibyte ranges).

The source codes stay within their codespaces, without overlapping; the
Encoding and descendant collections coincide; CID/GID/ToUnicode keep
the declared associations. No fixture error explaining the warnings was
found. This resolves the concrete discrepancy; it does not certify all the
PDF contracts of the matrix.

## Minimal experiment

Nine PDFs derived from the same fixture, each with a single code, CID 17,
GID 2 and ToUnicode target `fi`. Only Encoding,
ToUnicode and page content are updated; the independent reader rewrites the xref/lengths.
All pass qpdf --check. The complete outputs, including line breaks and
form feeds added by the CLI tools, are preserved in JSON.

| Source code | Bytes | Poppler 24.02.0 | MuPDF 1.26.10 | oxidize base |
| --- | ---: | --- | --- | --- |
| 41 | 1 | fi, no warning | fi | fi |
| 0041 | 2 | fi, no warning | fi | fi |
| 000041 | 3 | fi, no warning | fi | fi |
| 00000041 | 4 | fi, no warning | fi | fi |
| FFFF | 2 | fi, no warning | fi | fi |
| 010000 | 3 | fi, with warning | fi | fi |
| FFFFFF | 3 | fi, with warning | fi | fi |
| 01000000 | 4 | no text, with warning | fi | fi |
| E0000001 | 4 | no text, with warning | fi | fi |

This separates length from numeric value and tests both thresholds. Poppler returns
exit 0 even when it loses text: its exit code alone is not enough to validate.
The Rust probe demands exact equality with `fi` on the nine PDFs and ends with exit 0,
over base 48d8b8f8bbf08b2976fd739e6c2462c9552a3cc6 with no product changes.

In addition, MuPDF reads the five original PDFs of increment 5 without warnings:
cidchar/cidrange/Identity-H/swapped GIDs → ABéfi; MacExpert → ,.ﬁ.
This externally confirms both the long codes and U+FB01 without the
ligature normalization observed in pdftotext.

## Decision and evidence

Keep the tests and expectations. For these cases, Poppler remains as
the raster contrast and as a reader with a known limit; MuPDF provides the
independent extraction contrast. Do not generalize the limitation to other versions
without checking them. There is no oxidize-pdf product change to make for this
discrepancy, and no corrective product issue is created because of it.

Evidence: [directory](2026-10-01-issue-666-poppler-evidence/), with versions,
original results, the nine minimal PDFs, the generator, the public Rust probe and
the hashes/URLs of the official sources inspected. PyMuPDF was installed only in
/tmp for this investigation; no dependency is added to the product nor to cargo test.
The permanent suite stays at 58 tests, with its previous REDs. TASKS, plan and
manifest are left updated; the general work remains pending.
