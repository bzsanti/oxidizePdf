"""Generate a profile-3 arithmetic text-refinement oracle.

Usage: python3 generate_arithmetic_template1_refined_text.py PATH_TO_T88_SAMPLE_ENCODER

The three symbol bitmaps, text region and page information are transcribed
from the checked-in Annex H refinement subset. The ITU
sample encoder is needed only to encode the new symbol dictionary; its source
and original sample bitmaps are not copied into this repository.
"""

from hashlib import sha256
from pathlib import Path
from struct import pack
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parent
NAME = "arithmetic-template1-refined-text"
PATTERNS = [
    ["011110", "000001", "011111", "100001", "100001", "011111"],
    ["011110", "100001", "100000", "100000", "100001", "011110"],
    ["01111000011110", "00000100100001", "01111100100000", "10000100100000", "10000100100001", "01111100011110"],
]
PARAMETERS = """-sym -Seg 1
-sym -file -numClass -HeightClass 1 -WidthClass 3
-sym -file -numSymbol 3
-sym -file -Height 6
-sym -file -Width 6 -Simple 0 Sym000.bmp
-sym -file -Width 6 -Simple 1 Sym001.bmp
-sym -file -Width 14 -Simple 2 Sym002.bmp
-sym -file -EndOfHeightClass
-sym -Param -Huff 0
-sym -Param -Huff_DH 0
-sym -Param -Huff_DW 0
-sym -Param -Huff_BM 0
-sym -Param -Huff_BMSize 0
-sym -Param -Template 1
-sym -Param -RefAGG 0
"""


def bitmap(rows: list[str]) -> bytes:
    width, height = len(rows[0]), len(rows)
    stride = ((width + 31) // 32) * 4
    raster = bytearray()
    for row in reversed(rows):
        assert len(row) == width
        packed = row.ljust(((width + 7) // 8) * 8, "0")
        raster.extend(int(packed, 2).to_bytes(len(packed) // 8, "big"))
        raster.extend(bytes(stride - len(packed) // 8))
    offset = 14 + 40 + 8
    header = b"BM" + pack("<IHHI", offset + len(raster), 0, 0, offset)
    info = pack("<IiiHHIIiiII", 40, width, height, 1, 1, 0, len(raster), 0, 0, 2, 2)
    return header + info + bytes.fromhex("ffffffff00000000") + raster


def pdf_stream(extra: bytes, body: bytes) -> bytes:
    return b"<< " + extra + b" /Length " + str(len(body)).encode() + b" >>\nstream\n" + body + b"\nendstream"


def pdf(page: bytes, globals_data: bytes, height: int = 8) -> bytes:
    width = 37
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 37 {height}] /Resources << /XObject << /Im 5 0 R >> >> /Contents 4 0 R >>".encode(),
        pdf_stream(b"", f"q 37 0 0 {height} 0 0 cm /Im Do Q".encode()),
        pdf_stream(f"/Type /XObject /Subtype /Image /Width 37 /Height {height} /ColorSpace /DeviceGray /BitsPerComponent 1 /Filter /JBIG2Decode /DecodeParms << /JBIG2Globals 6 0 R >>".encode(), page),
        pdf_stream(b"", globals_data),
    ]
    result = bytearray(b"%PDF-1.4\n")
    offsets = []
    for number, obj in enumerate(objects, 1):
        offsets.append(len(result))
        result.extend(f"{number} 0 obj\n".encode() + obj + b"\nendobj\n")
    xref = len(result)
    result.extend(b"xref\n0 7\n0000000000 65535 f \n")
    for offset in offsets:
        result.extend(f"{offset:010} 00000 n \n".encode())
    result.extend(f"trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n".encode())
    return bytes(result)


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    encoder = Path(sys.argv[1]).resolve(strict=True)
    annex_page = (ROOT / "annex-h-refinement-page.jb2").read_bytes()
    globals_data = (ROOT / "annex-h-refinement-globals.jb2").read_bytes()
    assert sha256(annex_page).hexdigest() == (
        "94492b87a496a236c8e0ed315f155a9a7eb7d45ac92ffcbf60caf29c548353f2"
    )
    assert sha256(globals_data).hexdigest() == (
        "7ad25fde4d403ad09370482fb7a8614c59ce2a13205fd1f5d6966c38b20f8297"
    )
    assert annex_page[74:78] == (18).to_bytes(4, "big")
    assert annex_page[-11:-7] == (0xffff_fffe).to_bytes(4, "big")
    with tempfile.TemporaryDirectory() as temporary:
        work = Path(temporary)
        for number, rows in enumerate(PATTERNS):
            (work / f"Sym{number:03}.bmp").write_bytes(bitmap(rows))
        (work / "blank.bmp").write_bytes(bitmap(["0" * 64] * 56))
        (work / "symbols.ini").write_text(PARAMETERS)
        subprocess.run(
            [str(encoder), "-i", "blank", "-f", "bmp", "-o", "symbols", "-F", "jb2", "-ini", "symbols.ini"],
            cwd=work,
            check=True,
            capture_output=True,
        )
        encoded = (work / "symbols.jb2").read_bytes()
        assert encoded[:13] == bytes.fromhex("974a42320d0a1a0a0100000001")
        assert encoded[43:50] == bytes.fromhex("00000001000001")
        size = int.from_bytes(encoded[50:54], "big")
        dictionary = bytearray(encoded[43:54 + size])
        assert dictionary[-1] == 0xff
        dictionary[:4] = (17).to_bytes(4, "big")
        dictionary[5] = 1  # Retain for the following text region.
        dictionary[6] = 3
        dictionary[-1:] = bytes.fromhex("ffac")
        dictionary[7:11] = (size + 1).to_bytes(4, "big")
        page = annex_page[:30] + dictionary + annex_page[74:-11]
        document = pdf(page, globals_data)
        source = work / "oracle.pdf"
        source.write_bytes(document)
        subprocess.run(["qpdf", "--check", str(source)], check=True, capture_output=True)
        decoded = subprocess.run(["pdfimages", str(source), str(work / "oracle")], check=True, capture_output=True)
        assert not decoded.stderr, decoded.stderr
        pbm = (work / "oracle-000.pbm").read_bytes()
        header = b"P4\n37 8\n"
        assert pbm.startswith(header)
        samples = bytes(byte ^ 255 for byte in pbm[len(header):])
        assert len(samples) == 40 and any(samples)
        assert samples == (ROOT / "annex-h-refinement-samples.bin").read_bytes()

        transposed_page = bytearray(page)
        text_offset = transposed_page.find(bytes.fromhex("0000001207201103"))
        assert text_offset > 0
        assert transposed_page[text_offset + 29:text_offset + 31] == bytes.fromhex("8c12")
        transposed_page[15:19] = (37).to_bytes(4, "big")
        transposed_page[text_offset + 16:text_offset + 20] = (37).to_bytes(4, "big")
        transposed_page[text_offset + 29:text_offset + 31] = bytes.fromhex("8c52")
        transposed_document = pdf(transposed_page, globals_data, 37)
        transposed_source = work / "transposed.pdf"
        transposed_source.write_bytes(transposed_document)
        subprocess.run(["qpdf", "--check", str(transposed_source)], check=True, capture_output=True)
        transposed_decoded = subprocess.run(
            ["pdfimages", str(transposed_source), str(work / "transposed")],
            check=True,
            capture_output=True,
        )
        assert not transposed_decoded.stderr, transposed_decoded.stderr
        transposed_pbm = (work / "transposed-000.pbm").read_bytes()
        transposed_header = b"P4\n37 37\n"
        assert transposed_pbm.startswith(transposed_header)
        transposed_samples = bytes(byte ^ 255 for byte in transposed_pbm[len(transposed_header):])
        assert len(transposed_samples) == 185 and any(transposed_samples)

        corner_page = bytearray(page)
        corner_page[text_offset + 30] = 0x02  # SBREFCORNER=0 without transposition.
        corner_document = pdf(corner_page, globals_data)
        corner_source = work / "corner0.pdf"
        corner_source.write_bytes(corner_document)
        subprocess.run(["qpdf", "--check", str(corner_source)], check=True, capture_output=True)
        corner_decoded = subprocess.run(
            ["pdfimages", str(corner_source), str(work / "corner0")],
            check=True,
            capture_output=True,
        )
        assert not corner_decoded.stderr, corner_decoded.stderr
        corner_pbm = (work / "corner0-000.pbm").read_bytes()
        assert corner_pbm.startswith(header)
        corner_samples = bytes(byte ^ 255 for byte in corner_pbm[len(header):])
        assert len(corner_samples) == 40 and corner_samples != samples

    (ROOT / f"{NAME}-page.jb2").write_bytes(page + annex_page[-11:])
    (ROOT / f"{NAME}-subset.pdf").write_bytes(document)
    (ROOT / f"{NAME}-samples.bin").write_bytes(samples)
    (ROOT / f"{NAME}-transposed-page.jb2").write_bytes(transposed_page + annex_page[-11:])
    (ROOT / f"{NAME}-transposed-subset.pdf").write_bytes(transposed_document)
    (ROOT / f"{NAME}-transposed-samples.bin").write_bytes(transposed_samples)
    (ROOT / f"{NAME}-corner0-page.jb2").write_bytes(corner_page + annex_page[-11:])
    (ROOT / f"{NAME}-corner0-subset.pdf").write_bytes(corner_document)
    (ROOT / f"{NAME}-corner0-samples.bin").write_bytes(corner_samples)


if __name__ == "__main__":
    main()
