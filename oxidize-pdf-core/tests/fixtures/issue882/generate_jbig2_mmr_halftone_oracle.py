"""Create JBIG2 halftones with Group 4 planes and bounded grid variants.

Run the adjacent C generator first to create the .mmr strips.
Usage: python3 generate_jbig2_mmr_halftone_oracle.py OUTPUT.pdf [pattern_no_eofb|two_planes|three_planes|grid_2x2|grid_3x2|shifted_grid_3x2|rotated_grid_3x2|fractional_grid_3x2|two_planes_grid_3x2|zero_grid_mmr|zero_grid_arithmetic|arithmetic_skip_mixed|single_pattern_grid|colour_capable|colour_capable_immediate]
Writes OUTPUT.jb2 with End of Page and a PDF with the embedded stream.
"""

from pathlib import Path
import sys

from generate_jbig2_halftone_subset_oracle import make_pdf


def segment(number: int, kind: int, body: bytes, reference: int | None = None) -> bytes:
    header = number.to_bytes(4, "big") + bytes([kind, 0x23 if reference is not None else 1])
    if reference is not None:
        header += bytes([reference])
    return header + bytes([1]) + len(body).to_bytes(4, "big") + body


def main() -> None:
    if (
        len(sys.argv) not in (2, 3)
        or not sys.argv[1].endswith(".pdf")
        or (
            len(sys.argv) == 3
            and sys.argv[2]
            not in (
                "pattern_no_eofb",
                "two_planes",
                "three_planes",
                "grid_2x2",
                "grid_3x2",
                "shifted_grid_3x2",
                "rotated_grid_3x2",
                "fractional_grid_3x2",
                "two_planes_grid_3x2",
                "zero_grid_mmr",
                "zero_grid_arithmetic",
                "arithmetic_skip_mixed",
                "single_pattern_grid",
                "colour_capable",
                "colour_capable_immediate",
            )
        )
    ):
        raise SystemExit(
            "usage: generate_jbig2_mmr_halftone_oracle.py OUTPUT.pdf [pattern_no_eofb|two_planes|three_planes|grid_2x2|grid_3x2|shifted_grid_3x2|rotated_grid_3x2|fractional_grid_3x2|two_planes_grid_3x2|zero_grid_mmr|zero_grid_arithmetic|arithmetic_skip_mixed|single_pattern_grid|colour_capable|colour_capable_immediate]"
        )
    mode = sys.argv[2] if len(sys.argv) == 3 else "one_plane"
    mmr = Path(__file__).with_name("mmr-halftone-plane-2x1.mmr").read_bytes()
    shifted_grid = mode == "shifted_grid_3x2"
    rotated_grid = mode == "rotated_grid_3x2"
    fractional_grid = mode == "fractional_grid_3x2"
    geometric_grid = shifted_grid or rotated_grid or fractional_grid
    arithmetic_skip = mode == "arithmetic_skip_mixed"
    if arithmetic_skip:
        page_width = 1
    elif mode == "single_pattern_grid":
        page_width = 4
    elif fractional_grid:
        page_width = 5
    elif geometric_grid:
        page_width = 4
    elif mode in ("grid_3x2", "two_planes_grid_3x2"):
        page_width = 3
    else:
        page_width = 2
    page_height = 4 if fractional_grid else 3 if geometric_grid else 1
    empty_grid = mode in ("zero_grid_mmr", "zero_grid_arithmetic")
    if empty_grid:
        grid_width = 0
    elif mode == "single_pattern_grid" or arithmetic_skip:
        grid_width = 2
    else:
        grid_width = 3 if geometric_grid else page_width
    grid_height = 2 if geometric_grid else page_height
    if mode == "pattern_no_eofb":
        # The first nibble codes the two pattern pixels; the remaining
        # 24 bits in the libtiff strip are EOFB, optional at known length.
        assert mmr == bytes.fromhex("50010010")
        pattern_mmr = mmr[:1]
        other_planes = b""
        gray_max = 1
    elif mode == "two_planes":
        pattern_mmr = Path(__file__).with_name("mmr-halftone-patterns-4x1.mmr").read_bytes()
        other_planes = Path(__file__).with_name("mmr-halftone-zero-2x1.mmr").read_bytes()
        gray_max = 3
    elif mode == "three_planes":
        pattern_mmr = Path(__file__).with_name("mmr-halftone-patterns-8x1.mmr").read_bytes()
        other_planes = mmr + mmr
        gray_max = 7
    elif mode == "two_planes_grid_3x2":
        pattern_mmr = Path(__file__).with_name("mmr-halftone-patterns-4x1.mmr").read_bytes()
        mmr = Path(__file__).with_name("mmr-halftone-grid-3x2.mmr").read_bytes()
        other_planes = Path(__file__).with_name("mmr-halftone-grid-3x2-low.mmr").read_bytes()
        gray_max = 3
        page_height = 2
        grid_height = 2
    elif empty_grid:
        pattern_mmr = mmr
        # The empty bitplane still has its required entropy terminator.
        mmr = b"\xff\xac" if mode == "zero_grid_arithmetic" else b"\x00\x10\x01"
        other_planes = b""
        gray_max = 1
    elif arithmetic_skip:
        pattern_mmr = mmr
        mmr = bytes.fromhex("ffac")
        other_planes = b""
        gray_max = 1
    elif mode == "single_pattern_grid":
        pattern_mmr = mmr
        mmr = b""  # HBPP=0: no grid bitplanes for one pattern.
        other_planes = b""
        gray_max = 0
    elif mode in ("grid_2x2", "grid_3x2", "shifted_grid_3x2", "rotated_grid_3x2", "fractional_grid_3x2"):
        pattern_mmr = mmr
        mmr_name = "grid_3x2" if geometric_grid else mode
        mmr = Path(__file__).with_name(f"mmr-halftone-{mmr_name.replace('_', '-')}.mmr").read_bytes()
        other_planes = b""
        gray_max = 1
        if not geometric_grid:
            page_height = 2
            grid_height = 2
    else:
        pattern_mmr = mmr
        other_planes = b""
        gray_max = 1
    page = (
        page_width.to_bytes(4, "big")
        + page_height.to_bytes(4, "big")
        + bytes(8)
        + bytes([0xe2 if mode.startswith("colour_capable") else 0x62, 0, 0])
    )
    pattern_width = 2 if mode == "single_pattern_grid" else 1
    patterns = bytes([1, pattern_width, 1]) + gray_max.to_bytes(4, "big") + pattern_mmr
    region_flags = 8 if arithmetic_skip else 0 if mode == "zero_grid_arithmetic" else 1
    offset_x = -256 if arithmetic_skip else 512 if rotated_grid else 256 if shifted_grid or fractional_grid else 0
    offset_y = 512 if rotated_grid else 256 if shifted_grid or fractional_grid else 0
    vector_x = 0 if rotated_grid else 384 if fractional_grid else 512 if mode == "single_pattern_grid" else 256
    vector_y = 256 if rotated_grid else 128 if fractional_grid else 0
    region = (
        page_width.to_bytes(4, "big")
        + page_height.to_bytes(4, "big")
        + bytes(8)
        + bytes([4 if mode.startswith("colour_capable") else 0, region_flags])
        # REPLACE on a colour-capable page; otherwise OR.
        + grid_width.to_bytes(4, "big")
        + grid_height.to_bytes(4, "big")
        + offset_x.to_bytes(4, "big", signed=True)
        + offset_y.to_bytes(4, "big", signed=True)
        + vector_x.to_bytes(2, "big")
        + vector_y.to_bytes(2, "big")
        + mmr
        + other_planes
    )
    stream = (
        segment(0, 48, page)
        + segment(1, 16, patterns)
        + segment(2, 22 if mode == "colour_capable_immediate" else 23, region, reference=1)
    )
    output = Path(sys.argv[1])
    output.write_bytes(make_pdf(stream, width=page_width, height=page_height))
    output.with_suffix(".jb2").write_bytes(stream + segment(3, 49, b""))


if __name__ == "__main__":
    main()
