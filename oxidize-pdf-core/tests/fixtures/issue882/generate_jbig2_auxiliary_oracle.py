"""Generate a 1x1 PDF with JBIG2 intermediate and immediate refinements.

Run: python3 generate_jbig2_auxiliary_oracle.py /tmp/issue882-auxiliary.pdf
Then: pdftoppm -r 72 -mono -singlefile INPUT.pdf OUTPUT
The PBM raster byte should be 0x80 (one black pixel).
The embedded stream is also written as OUTPUT.jb2 for checksum inspection.
Pass --generic after OUTPUT.pdf to use a single intermediate generic MMR region.
Pass --generic-eofb to include the optional T.6 EOFB after that region's row.
Pass --generic-eofb-trailer to include one more byte after EOFB.
Pass --halftone to use an intermediate halftone region backed by the project's
16-pattern MMR dictionary, then refine it onto the page.
This generator is original code for issue #882.
"""

from pathlib import Path
import sys


def segment(number, kind, page, body, retention=0, reference=None):
    prefix = number.to_bytes(4, "big") + bytes([kind, retention])
    if reference is not None:
        prefix += bytes([reference])
    return prefix + bytes([page]) + len(body).to_bytes(4, "big") + body


if len(sys.argv) not in (2, 3) or (len(sys.argv) == 3 and sys.argv[2] not in ("--generic", "--generic-eofb", "--generic-eofb-trailer", "--halftone")):
    raise SystemExit("usage: generate_jbig2_auxiliary_oracle.py OUTPUT.pdf [--generic|--generic-eofb|--generic-eofb-trailer|--halftone]")
generic_trailer = len(sys.argv) == 3 and sys.argv[2] == "--generic-eofb-trailer"
generic_eofb = len(sys.argv) == 3 and sys.argv[2] in ("--generic-eofb", "--generic-eofb-trailer")
generic = len(sys.argv) == 3 and sys.argv[2] in ("--generic", "--generic-eofb", "--generic-eofb-trailer")
halftone = len(sys.argv) == 3 and sys.argv[2] == "--halftone"

page_info = (
    (1).to_bytes(4, "big")
    + (1).to_bytes(4, "big")
    + bytes(8)
    + bytes([0x62 if halftone else 0x66, 0, 0])
)
refinement = (
    (1).to_bytes(4, "big")
    + (1).to_bytes(4, "big")
    + bytes(8)
    + bytes([4, 1, 0xff, 0xac])
)
generic_mmr = bytes([0x80, 0x08, 0x00, 0x80]) if generic_eofb else b"\x80"
if generic_trailer:
    generic_mmr += b"\x5a"
generic_region = (
    (1).to_bytes(4, "big")
    + (1).to_bytes(4, "big")
    + bytes(8)
    + bytes([4, 1])
    + generic_mmr
    # REPLACE, MMR, one white row; optional EOFB follows the one-bit row code.
)
encoded = segment(0, 48, 1, page_info)
if halftone:
    pattern_dict = bytes([1, 4, 4, 0, 0, 0, 15]) + Path(__file__).with_name("pattern-mmr-4x4x16.mmr").read_bytes()
    halftone_region = (
        refinement[:-3]
        + bytes([0])
        + (1).to_bytes(4, "big") * 2
        + bytes(8)
        + (256).to_bytes(2, "big")
        + bytes(2)
        + bytes([0xff, 0xac])
    )
    encoded += segment(1, 16, 1, pattern_dict, retention=1)
    encoded += segment(2, 20, 1, halftone_region, retention=0x23, reference=1)
    encoded += segment(3, 42, 1, refinement, retention=0x23, reference=2)
else:
    encoded += segment(1, 36, 1, generic_region, retention=1)
if generic:
    encoded += segment(2, 42, 1, refinement, retention=0x23, reference=1)
elif not halftone:
    encoded += segment(2, 40, 1, refinement, retention=0x23, reference=1)
    encoded += segment(3, 42, 1, refinement, retention=0x23, reference=2)
content = b"q 1 0 0 1 0 0 cm /Im0 Do Q\n"
objects = [
    b"<< /Type /Catalog /Pages 2 0 R >>",
    b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1 1] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>",
    b"<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 1 /ColorSpace /DeviceGray /Filter /JBIG2Decode /Length "
    + str(len(encoded)).encode()
    + b" >>\nstream\n"
    + encoded
    + b"\nendstream",
    b"<< /Length " + str(len(content)).encode() + b" >>\nstream\n" + content + b"endstream",
]
pdf = bytearray(b"%PDF-1.4\n%\x80\x80\x80\x80\n")
offsets = [0]
for number, body in enumerate(objects, 1):
    offsets.append(len(pdf))
    pdf.extend(f"{number} 0 obj\n".encode() + body + b"\nendobj\n")
xref = len(pdf)
pdf.extend(f"xref\n0 {len(offsets)}\n".encode())
pdf.extend(b"0000000000 65535 f \n")
for offset in offsets[1:]:
    pdf.extend(f"{offset:010d} 00000 n \n".encode())
pdf.extend(b"trailer\n<< /Size " + str(len(offsets)).encode() + b" /Root 1 0 R >>\nstartxref\n" + str(xref).encode() + b"\n%%EOF\n")
output = Path(sys.argv[1])
output.write_bytes(pdf)
output.with_suffix(".jb2").write_bytes(encoded)
