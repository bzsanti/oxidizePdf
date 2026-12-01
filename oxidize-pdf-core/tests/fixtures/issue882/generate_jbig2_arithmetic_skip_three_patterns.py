"""Generate a two-plane arithmetic halftone with one skipped grid cell.

Usage: python3 generate_jbig2_arithmetic_skip_three_patterns.py OUTPUT.pdf
Writes OUTPUT.jb2 with End of Page and an embedded-stream PDF.
"""

# SPDX-License-Identifier: MIT

import sys
from pathlib import Path

from generate_jbig2_halftone_subset_oracle import make_pdf
from generate_jbig2_mmr_halftone_oracle import segment


def main() -> None:
    if len(sys.argv) != 2 or not sys.argv[1].endswith(".pdf"):
        raise SystemExit(
            "usage: generate_jbig2_arithmetic_skip_three_patterns.py OUTPUT.pdf"
        )
    directory = Path(__file__).parent
    collective = (directory / "mmr-three-patterns-2x3-collective.mmr").read_bytes()
    page = (2).to_bytes(4, "big") + (3).to_bytes(4, "big") + bytes(8) + bytes([0x62, 0, 0])
    patterns = bytes([1, 2, 3]) + (2).to_bytes(4, "big") + collective
    region = (
        (2).to_bytes(4, "big")
        + (3).to_bytes(4, "big")
        + bytes(8)
        + bytes([0, 8])  # External OR; arithmetic HENABLESKIP.
        + (2).to_bytes(4, "big")
        + (1).to_bytes(4, "big")
        + (-512).to_bytes(4, "big", signed=True)
        + bytes(4)
        + (512).to_bytes(2, "big")
        + bytes(2)
        + bytes.fromhex("ffac")
    )
    stream = segment(0, 48, page) + segment(1, 16, patterns)
    stream += segment(2, 23, region, reference=1)
    output = Path(sys.argv[1])
    output.write_bytes(make_pdf(stream, width=2, height=3))
    output.with_suffix(".jb2").write_bytes(stream + segment(3, 49, b""))


if __name__ == "__main__":
    main()
