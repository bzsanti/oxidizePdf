"""Generate ten 1x1 JBIG2/PDF halftones with two overlapping patterns.

Usage: python3 generate_jbig2_halftone_overlap_oracle.py OUTPUT_PREFIX
Writes OUTPUT_PREFIX-{or,and,xor,xnor,replace}-{0,1}.{pdf,jb2}.
The existing libtiff Group 4 strip encodes a white and a black 1x1 pattern;
the same strip selects indices [0,1] on a 2x1 grid with zero vector.
"""

# SPDX-License-Identifier: MIT

from pathlib import Path
import sys

from generate_jbig2_halftone_subset_oracle import make_pdf
from generate_jbig2_mmr_halftone_oracle import segment


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit("usage: generate_jbig2_halftone_overlap_oracle.py OUTPUT_PREFIX")
    source = Path(__file__).with_name("mmr-halftone-plane-2x1.mmr").read_bytes()
    page = (1).to_bytes(4, "big") * 2 + bytes(8) + bytes([0x40, 0, 0])
    pattern = bytes([1, 1, 1, 0, 0, 0, 1]) + source
    for operator, label in enumerate(("or", "and", "xor", "xnor", "replace")):
        for initial in (0, 1):
            region = (
                (1).to_bytes(4, "big") * 2
                + bytes(8)
                + bytes([0, 1 | (operator << 4) | (initial << 7)])
                + (2).to_bytes(4, "big")
                + (1).to_bytes(4, "big")
                + bytes(8)
                + bytes(4)  # Zero grid vector: both patterns land at (0,0).
                + source
            )
            stream = (
                segment(0, 48, page)
                + segment(1, 16, pattern)
                + segment(2, 23, region, reference=1)
            )
            path = Path(f"{sys.argv[1]}-{label}-{initial}")
            path.with_suffix(".pdf").write_bytes(make_pdf(stream, width=1, height=1))
            path.with_suffix(".jb2").write_bytes(stream + segment(3, 49, b""))


if __name__ == "__main__":
    main()
