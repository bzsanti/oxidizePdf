"""Generate tiny CCITTFax PDF probes for independent renderer comparison.

Run: python3 generate_ccitt_recovery_oracle.py /tmp/issue882-ccitt-oracle
Then: pdftoppm -r 72 -mono -singlefile INPUT.pdf OUTPUT
The raw P4 PBM image has an ASCII header followed by three raster bytes.
"""

from pathlib import Path
import sys


VALID = bytes.fromhex("0013514006600330")  # Black, white, white.
DAMAGED = bytes.fromhex("0013514007fc0066")  # Black, damaged, white.
CONTENT = b"q 8 0 0 3 0 0 cm /Im0 Do Q\n"


def make_pdf(encoded: bytes, damaged_rows: int) -> bytes:
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        (
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 8 3] "
            b"/Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>"
        ),
        (
            b"<< /Type /XObject /Subtype /Image /Width 8 /Height 3 "
            b"/BitsPerComponent 1 /ColorSpace /DeviceGray /Decode [1 0] "
            b"/Filter /CCITTFaxDecode /DecodeParms << /K 0 /Columns 8 /Rows 3 "
            b"/EndOfLine true /EndOfBlock false /BlackIs1 true "
            b"/DamagedRowsBeforeError "
            + str(damaged_rows).encode()
            + b" >> /Length "
            + str(len(encoded)).encode()
            + b" >>\nstream\n"
            + encoded
            + b"\nendstream"
        ),
        b"<< /Length "
        + str(len(CONTENT)).encode()
        + b" >>\nstream\n"
        + CONTENT
        + b"endstream",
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
    pdf.extend(
        b"trailer\n<< /Size "
        + str(len(offsets)).encode()
        + b" /Root 1 0 R >>\nstartxref\n"
        + str(xref).encode()
        + b"\n%%EOF\n"
    )
    return bytes(pdf)


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit("usage: generate_ccitt_recovery_oracle.py OUTPUT_DIR")
    output = Path(sys.argv[1])
    output.mkdir(parents=True, exist_ok=True)
    for name, encoded, damaged_rows in [
        ("valid", VALID, 1),
        ("damaged-limit-0", DAMAGED, 0),
        ("damaged-limit-1", DAMAGED, 1),
    ]:
        (output / f"{name}.pdf").write_bytes(make_pdf(encoded, damaged_rows))


if __name__ == "__main__":
    main()
