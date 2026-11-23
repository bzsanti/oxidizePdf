"""Wrap the Annex H pattern dictionary and halftone region in a tiny PDF.

Run: python3 generate_jbig2_halftone_subset_oracle.py /tmp/halftone.pdf [VARIANT]
Then: pdfimages /tmp/halftone.pdf /tmp/halftone
The extracted PBM raster is 64x56 and has 448 bytes. The adjacent .jb2 file
contains the same page stream plus its End of Page segment.
Variants: base, type22, and, xor, xnor, replace, default1,
default1_and, shift_left, shift_up, skip_noop, shift_left_skip,
shift_up_skip, shift_both_skip. Only halftone header fields change.
pattern_template0, pattern_template1, pattern_template2 and
pattern_template3 change only the pattern dictionary template selector.
pattern_mmr replaces the dictionary's arithmetic bitmap with the raw Group 4
strip produced by generate_jbig2_mmr_patterns.c.
rotated_small, rotated_large, fractional_origin and rotated_fractional
change the grid vector and origin while keeping compressed data unchanged.
halftone_template0, halftone_template2 and halftone_template3 change only
the halftone arithmetic template. Their *_skip variants also shift the grid
left and up so HENABLESKIP omits cells.
"""

from pathlib import Path
import sys


def make_pdf(stream: bytes, width: int = 64, height: int = 56) -> bytes:
    content = f"q {width} 0 0 {height} 0 0 cm /Im Do Q\n".encode()
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 "
        + str(width).encode()
        + b" "
        + str(height).encode()
        + b"] /Resources << /XObject << /Im 4 0 R >> >> /Contents 5 0 R >>",
        b"<< /Type /XObject /Subtype /Image /Width "
        + str(width).encode()
        + b" /Height "
        + str(height).encode()
        + b" /BitsPerComponent 1 /ColorSpace /DeviceGray /Filter /JBIG2Decode /Length "
        + str(len(stream)).encode()
        + b" >>\nstream\n"
        + stream
        + b"\nendstream",
        b"<< /Length "
        + str(len(content)).encode()
        + b" >>\nstream\n"
        + content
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
    if len(sys.argv) not in (2, 3) or not sys.argv[1].endswith(".pdf"):
        raise SystemExit(
            "usage: generate_jbig2_halftone_subset_oracle.py OUTPUT.pdf [VARIANT]"
        )
    source = Path(__file__).with_name("annex-h-halftone-page.jb2").read_bytes()
    if (
        len(source) != 244
        or source[120:124] != (12).to_bytes(4, "big")
        or source[159:163] != (13).to_bytes(4, "big")
    ):
        raise ValueError("Annex H page fixture changed; recheck segment boundaries")
    isolated = bytearray(source[:30] + source[120:])
    variants = {
        "base": (23, 0x02, 0, 0),
        "type22": (22, 0x02, 0, 0),
        "and": (23, 0x12, 0, 0),
        "xor": (23, 0x22, 0, 0),
        "xnor": (23, 0x32, 0, 0),
        "replace": (23, 0x42, 0, 0),
        "default1": (23, 0x82, 0, 0),
        "default1_and": (23, 0x92, 0, 0),
        "shift_left": (23, 0x02, -1024, 0),
        "shift_up": (23, 0x02, 0, -1024),
        "skip_noop": (23, 0x0A, 0, 0),
        "shift_left_skip": (23, 0x0A, -1024, 0),
        "shift_up_skip": (23, 0x0A, 0, -1024),
        "shift_both_skip": (23, 0x0A, -1024, -1024),
        "halftone_template0": (23, 0x00, 0, 0),
        "halftone_template2": (23, 0x04, 0, 0),
        "halftone_template3": (23, 0x06, 0, 0),
        "halftone_template0_skip": (23, 0x08, -1024, -1024),
        "halftone_template2_skip": (23, 0x0C, -1024, -1024),
        "halftone_template3_skip": (23, 0x0E, -1024, -1024),
    }
    pattern_templates = {
        "pattern_template0": 0,
        "pattern_template1": 2,
        "pattern_template2": 4,
        "pattern_template3": 6,
    }
    vector_variants = {
        "rotated_small": (1024, 128, 0, 0),
        "rotated_large": (768, 256, 0, 0),
        "fractional_origin": (1024, 0, 128, -128),
        "rotated_fractional": (896, 192, -256, 384),
    }
    variant = sys.argv[2] if len(sys.argv) == 3 else "base"
    if (
        variant not in variants
        and variant not in pattern_templates
        and variant not in vector_variants
        and variant != "pattern_mmr"
    ):
        raise SystemExit(f"unknown variant: {variant}")
    if (isolated[41], isolated[73], isolated[98]) != (6, 23, 0x02):
        raise ValueError("Annex H segment headers changed; recheck field offsets")
    segment_type, flags, grid_x, grid_y = variants.get(variant, variants["base"])
    isolated[41] = pattern_templates.get(variant, 6)
    isolated[73] = segment_type
    isolated[98] = flags
    isolated[107:111] = grid_x.to_bytes(4, "big", signed=True)
    isolated[111:115] = grid_y.to_bytes(4, "big", signed=True)
    if variant in vector_variants:
        vector_x, vector_y, origin_x, origin_y = vector_variants[variant]
        isolated[107:111] = origin_x.to_bytes(4, "big", signed=True)
        isolated[111:115] = origin_y.to_bytes(4, "big", signed=True)
        isolated[115:117] = vector_x.to_bytes(2, "big")
        isolated[117:119] = vector_y.to_bytes(2, "big")
    if variant == "pattern_mmr":
        mmr = Path(__file__).with_name("pattern-mmr-4x4x16.mmr").read_bytes()
        pattern_payload = bytes([1, 4, 4]) + (15).to_bytes(4, "big") + mmr
        pattern_header = bytearray(isolated[30:41])
        pattern_header[7:11] = len(pattern_payload).to_bytes(4, "big")
        isolated = bytearray(isolated[:30] + pattern_header + pattern_payload + isolated[69:])
    output = Path(sys.argv[1])
    output.write_bytes(make_pdf(isolated[:-11]))
    output.with_suffix(".jb2").write_bytes(isolated)


if __name__ == "__main__":
    main()
