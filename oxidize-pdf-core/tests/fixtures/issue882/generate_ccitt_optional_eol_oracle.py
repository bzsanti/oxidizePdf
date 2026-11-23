"""Generate Group 3/4 and chained-filter PDF probes for an independent renderer.

Run: python3 generate_ccitt_optional_eol_oracle.py /tmp/issue882-optional-eol
Then: pdfimages -png INPUT.pdf OUTPUT
The 8x2 PNGs have one-bit scanlines: white (ff), black (00).
The six three-filter PDFs extract one white 8x1 scanline (ff).
"""

import base64
import sys
import zlib
from pathlib import Path


def bits(value: str) -> bytes:
    return bytes(
        int(value[index : index + 8].ljust(8, "0"), 2)
        for index in range(0, len(value), 8)
    )


def lzw_literals(data: bytes) -> bytes:
    """Encode a short PDF LZW stream using clear, literal, and EOD codes."""
    codes = [256, *data, 257]
    return bits("".join(f"{code:09b}" for code in codes))


ROW_1D_WHITE = "1" + "10011"
ROW_2D_BLACK = "0" + "001" + "00110101" + "000101"
G4_WHITE = "1"
G4_BLACK = "001" + "00110101" + "000101"
EOL = "000000000001"
CONTENT = b"q 8 0 0 2 0 0 cm /Im0 Do Q\n"


def make_pdf(
    encoded: bytes,
    end_of_line: bool,
    byte_align: bool = False,
    k: int = 2,
    rows: int = 2,
    filter_chain: bool = False,
    reverse_chain: bool = False,
    flate_chain: bool = False,
    chain_filters: bytes | None = None,
    lzw_predictor_chain: bool = False,
) -> bytes:
    filter_start = (
        (
            (
                b"/Filter [/ASCIIHexDecode /FlateDecode /CCITTFaxDecode] "
                if reverse_chain
                else b"/Filter [/FlateDecode /ASCIIHexDecode /CCITTFaxDecode] "
            )
            if flate_chain
            else (
                b"/Filter [/RunLengthDecode /ASCIIHexDecode /CCITTFaxDecode] "
                if reverse_chain
                else b"/Filter [/ASCIIHexDecode /RunLengthDecode /CCITTFaxDecode] "
            )
        )
        + b"/DecodeParms [null null <<"
        if filter_chain
        else b"/Filter /CCITTFaxDecode /DecodeParms <<"
    )
    if chain_filters is not None:
        filter_start = b"/Filter [" + chain_filters + b" /CCITTFaxDecode] /DecodeParms [null null <<"
    if lzw_predictor_chain:
        filter_start = (
            b"/Filter [/LZWDecode /CCITTFaxDecode] /DecodeParms "
            b"[<< /Predictor 15 /Columns 1 /Colors 1 /BitsPerComponent 8 >> <<"
        )
    filter_end = b">>]" if filter_chain else b">>"
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        (
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 8 2] "
            b"/Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>"
        ),
        (
            b"<< /Type /XObject /Subtype /Image /Width 8 /Height "
            + str(rows).encode()
            + b" "
            b"/BitsPerComponent 1 /ColorSpace /DeviceGray "
            + filter_start
            + b" /K "
            + str(k).encode()
            + b" /Columns 8 /Rows "
            + str(rows).encode()
            + b" "
            b"/EndOfLine "
            + (b"true" if end_of_line else b"false")
            + (b" /EncodedByteAlign true" if byte_align else b"")
            + b" /EndOfBlock false /BlackIs1 false "
            + filter_end
            + b" /Length "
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
        raise SystemExit("usage: generate_ccitt_optional_eol_oracle.py OUTPUT_DIR")
    output = Path(sys.argv[1])
    output.mkdir(parents=True, exist_ok=True)
    for name, encoded, required, byte_align, k in [
        ("optional-without-eol", bits(ROW_1D_WHITE + ROW_2D_BLACK), False, False, 2),
        ("optional-with-eol", bits(EOL + ROW_1D_WHITE + EOL + ROW_2D_BLACK), False, False, 2),
        ("required-without-eol", bits(ROW_1D_WHITE + ROW_2D_BLACK), True, False, 2),
        ("required-with-eol", bits(EOL + ROW_1D_WHITE + EOL + ROW_2D_BLACK), True, False, 2),
        (
            "optional-aligned-without-eol",
            bits(ROW_1D_WHITE + "00" + ROW_2D_BLACK),
            False,
            True,
            2,
        ),
        ("g4-optional-without-eol", bits(G4_WHITE + G4_BLACK), False, False, -1),
        ("g4-optional-with-eol", bits(EOL + G4_WHITE + EOL + G4_BLACK), False, False, -1),
    ]:
        (output / f"{name}.pdf").write_bytes(make_pdf(encoded, required, byte_align, k))
    (output / "asciihex-runlength-ccitt.pdf").write_bytes(
        make_pdf(b"009880>", False, k=0, rows=1, filter_chain=True)
    )
    (output / "runlength-asciihex-ccitt.pdf").write_bytes(
        make_pdf(
            bytes([2, 0x39, 0x38, 0x3E, 128]),
            False,
            k=0,
            rows=1,
            filter_chain=True,
            reverse_chain=True,
        )
    )
    (output / "flate-asciihex-ccitt.pdf").write_bytes(
        make_pdf(
            zlib.compress(b"98>"), False, k=0, rows=1, filter_chain=True, flate_chain=True
        )
    )
    (output / "asciihex-flate-ccitt.pdf").write_bytes(
        make_pdf(
            zlib.compress(b"\x98").hex().encode() + b">",
            False,
            k=0,
            rows=1,
            filter_chain=True,
            reverse_chain=True,
            flate_chain=True,
        )
    )
    ascii85 = base64.a85encode(b"\x98") + b"~>"
    (output / "ascii85-lzw-ccitt.pdf").write_bytes(
        make_pdf(
            base64.a85encode(lzw_literals(b"\x98")) + b"~>",
            False,
            k=0,
            rows=1,
            filter_chain=True,
            chain_filters=b"/ASCII85Decode /LZWDecode",
        )
    )
    (output / "lzw-ascii85-ccitt.pdf").write_bytes(
        make_pdf(
            lzw_literals(ascii85),
            False,
            k=0,
            rows=1,
            filter_chain=True,
            chain_filters=b"/LZWDecode /ASCII85Decode",
        )
    )
    (output / "lzw-predictor-ccitt.pdf").write_bytes(
        make_pdf(
            lzw_literals(b"\x00\x98"),
            False,
            k=0,
            rows=1,
            filter_chain=True,
            lzw_predictor_chain=True,
        )
    )
    (output / "explicit-eol-aligned.pdf").write_bytes(
        make_pdf(bytes([0, 1, 0x98, 0, 1, 0x98]), True, byte_align=True, k=0)
    )
    (output / "explicit-eol-unaligned.pdf").write_bytes(
        make_pdf(bytes([0, 1, 0x98, 0, 3, 0x30]), True, byte_align=True, k=0)
    )


if __name__ == "__main__":
    main()
