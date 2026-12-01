#!/usr/bin/env python3
"""Generate the known-height, zero-maximum-stripe JBIG2 PDF oracle."""

# SPDX-License-Identifier: MIT

import sys
from pathlib import Path


def segment(number: int, kind: int, body: bytes) -> bytes:
    return (
        number.to_bytes(4, "big")
        + bytes([kind, 0, 1])
        + len(body).to_bytes(4, "big")
        + body
    )


page_info = (
    (8).to_bytes(4, "big")
    + (1).to_bytes(4, "big")
    + bytes(8)
    + bytes([0, 0x80, 0])
)
encoded = segment(0, 48, page_info)
content = b"q 8 0 0 1 0 0 cm /Im0 Do Q\n"
objects = [
    b"<< /Type /Catalog /Pages 2 0 R >>",
    b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
    b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 8 1] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>",
    b"<< /Type /XObject /Subtype /Image /Width 8 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 1 /Filter /JBIG2Decode /Length "
    + str(len(encoded)).encode()
    + b" >>\nstream\n"
    + encoded
    + b"\nendstream",
    b"<< /Length " + str(len(content)).encode() + b" >>\nstream\n" + content + b"endstream",
]
pdf = bytearray(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n")
offsets = [0]
for number, body in enumerate(objects, 1):
    offsets.append(len(pdf))
    pdf.extend(f"{number} 0 obj\n".encode() + body + b"\nendobj\n")
xref = len(pdf)
pdf.extend(f"xref\n0 {len(offsets)}\n0000000000 65535 f \n".encode())
for offset in offsets[1:]:
    pdf.extend(f"{offset:010d} 00000 n \n".encode())
pdf.extend(
    b"trailer\n<< /Size "
    + str(len(offsets)).encode()
    + b" /Root 1 0 R >>\nstartxref\n"
    + str(xref).encode()
    + b"\n%%EOF\n"
)
output = Path(sys.argv[1])
output.write_bytes(pdf)
output.with_suffix(".jb2").write_bytes(encoded)
