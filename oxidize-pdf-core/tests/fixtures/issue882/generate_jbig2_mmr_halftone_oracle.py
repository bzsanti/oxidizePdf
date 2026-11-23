"""Create JBIG2 halftones with Group 4 planes and bounded grid variants.

Run the adjacent C generator first to create the .mmr strips.
Usage: python3 generate_jbig2_mmr_halftone_oracle.py OUTPUT.pdf [two_planes|three_planes|grid_2x2|grid_3x2|two_planes_grid_3x2|colour_capable|colour_capable_immediate]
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
                "two_planes",
                "three_planes",
                "grid_2x2",
                "grid_3x2",
                "two_planes_grid_3x2",
                "colour_capable",
                "colour_capable_immediate",
            )
        )
    ):
        raise SystemExit(
            "usage: generate_jbig2_mmr_halftone_oracle.py OUTPUT.pdf [two_planes|three_planes|grid_2x2|grid_3x2|two_planes_grid_3x2|colour_capable|colour_capable_immediate]"
        )
    mode = sys.argv[2] if len(sys.argv) == 3 else "one_plane"
    mmr = Path(__file__).with_name("mmr-halftone-plane-2x1.mmr").read_bytes()
    page_width = 3 if mode in ("grid_3x2", "two_planes_grid_3x2") else 2
    page_height = 1
    if mode == "two_planes":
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
    elif mode in ("grid_2x2", "grid_3x2"):
        pattern_mmr = mmr
        mmr = Path(__file__).with_name(f"mmr-halftone-{mode.replace('_', '-')}.mmr").read_bytes()
        other_planes = b""
        gray_max = 1
        page_height = 2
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
    patterns = bytes([1, 1, 1]) + gray_max.to_bytes(4, "big") + pattern_mmr
    region = (
        page_width.to_bytes(4, "big")
        + page_height.to_bytes(4, "big")
        + bytes(8)
        + bytes([4 if mode.startswith("colour_capable") else 0, 1])
        # REPLACE on a colour-capable page; otherwise OR. MMR halftone plane.
        + page_width.to_bytes(4, "big")
        + page_height.to_bytes(4, "big")
        + bytes(8)
        + (256).to_bytes(2, "big")
        + bytes(2)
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
