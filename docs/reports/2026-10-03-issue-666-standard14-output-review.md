# #666 — Standard14 and API equivalence

Seven Standard14 contracts GREEN and six output contracts GREEN. 224 PDFs:
14 implicit metrics, 14 explicit overrides and 196 change/return pairs.
Sources of truth: original unmodified Adobe AFM with license,
14 hashes and mirror revision 0675784d24b28a55c607cad6b74596ce19ce333c.
The original Adobe link returned 404; provenance is recorded in provenance.json.

MuPDF 1.26.10/Poppler 24.02.0 confirm 448 texts; MuPDF 224 geometries, qpdf 224 PDFs,
with no exceptions nor notices. Zapf uses explicit ToUnicode to isolate metrics from
MuPDF's distinct aNN→Unicode interpretation; the earlier probe is preserved.
The previous encodings battery still covers the implicit Zapf mapping.
The first probe used Tr2, which produces two draw traces (fill and stroke);
the final fixtures alternate 0/1 without altering positions nor expectations.

Page/document/extractor APIs, by default and configured, with/without layout:
Standard14, Type1/PFB/CFF, symbolic/non-symbolic TrueType, CID-CFF and Type3;
exact text, fragment concatenation, finite geometry and isolation of
/F1 across pages. CIDFontType2 and additional Form cases remain pending.

Regeneration of 226 Standard14 files and 10 TJ/Tz identical. Three input
mutations detected (displayed code, explicit width and font selection),
three controls pass; originals/fixtures/product intact. Reproducible script
standard14-mutations.py and adjacent results. This is not a product mutation.

Kripteia Standard14: 100/7; APIs 98/6; security with no alerts. Python scanner 0 tests:
the regeneration/comparison and manual review provide independent evidence.
AFM is preserved as binary in .gitattributes to keep hashes/CRLF.
No new product dependencies. #666 is not marked complete nor is CI asserted.
