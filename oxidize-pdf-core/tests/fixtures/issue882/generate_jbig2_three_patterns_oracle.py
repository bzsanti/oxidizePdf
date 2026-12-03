"""Wrap three libtiff MMR patterns and Gray-code planes in JBIG2/PDF."""

# SPDX-License-Identifier: MIT

import sys
from pathlib import Path

from generate_jbig2_halftone_subset_oracle import make_pdf
from generate_jbig2_mmr_halftone_oracle import segment


def main() -> None:
    if len(sys.argv) != 2 or not sys.argv[1].endswith(".pdf"):
        raise SystemExit("usage: generate_jbig2_three_patterns_oracle.py OUTPUT.pdf")
    directory = Path(__file__).parent
    pattern_mmr = (directory / "mmr-three-patterns-2x3-collective.mmr").read_bytes()
    high = (directory / "mmr-three-patterns-grid-high-3x1.mmr").read_bytes()
    low = (directory / "mmr-three-patterns-grid-low-3x1.mmr").read_bytes()
    page = (6).to_bytes(4, "big") + (3).to_bytes(4, "big") + bytes(8) + bytes([0x62, 0, 0])
    patterns = bytes([1, 2, 3]) + (2).to_bytes(4, "big") + pattern_mmr
    region = (
        (6).to_bytes(4, "big")
        + (3).to_bytes(4, "big")
        + bytes(8)
        + bytes([0, 1])  # OR, MMR.
        + (3).to_bytes(4, "big")
        + (1).to_bytes(4, "big")
        + bytes(8)  # Grid origin (0, 0).
        + (512).to_bytes(2, "big")
        + bytes(2)  # Grid vector (2, 0) in 8.8 fixed point.
        + high
        + low
    )
    stream = (
        segment(0, 48, page)
        + segment(1, 16, patterns)
        + segment(2, 23, region, reference=1)
    )
    output = Path(sys.argv[1])
    output.write_bytes(make_pdf(stream, width=6, height=3))
    output.with_suffix(".jb2").write_bytes(stream + segment(3, 49, b""))


if __name__ == "__main__":
    main()
