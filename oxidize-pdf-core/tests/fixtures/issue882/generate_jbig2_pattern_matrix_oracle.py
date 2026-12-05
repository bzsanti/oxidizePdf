"""Display each Annex H arithmetic pattern once using independent MMR Gray planes.

First run the adjacent C plane generator with /tmp/pattern-matrix-plane as its
prefix, then copy its four .mmr outputs into this directory. Then:
python3 generate_jbig2_pattern_matrix_oracle.py OUTPUT.pdf TEMPLATE
TEMPLATE is 0, 1, 2 or 3. Writes OUTPUT.jb2 and a PDF for pdfimages.
"""

# SPDX-License-Identifier: MIT

from pathlib import Path
import sys

from generate_jbig2_halftone_subset_oracle import make_pdf
from generate_jbig2_mmr_halftone_oracle import segment


def main() -> None:
    if len(sys.argv) != 3 or not sys.argv[1].endswith(".pdf") or sys.argv[2] not in "0123":
        raise SystemExit("usage: generate_jbig2_pattern_matrix_oracle.py OUTPUT.pdf TEMPLATE")
    template = int(sys.argv[2])
    directory = Path(__file__).parent
    annex = (directory / "annex-h-halftone-page.jb2").read_bytes()
    if len(annex) != 244 or annex[131:138] != bytes([6, 4, 4, 0, 0, 0, 15]):
        raise ValueError("Annex H pattern segment changed")
    pattern = bytes([template << 1]) + annex[132:159]
    planes = b"".join(
        (directory / f"pattern-matrix-plane-{bit}.mmr").read_bytes()
        for bit in range(3, -1, -1)
    )
    page = (64).to_bytes(4, "big") + (4).to_bytes(4, "big") + bytes(8) + bytes([0x40, 0, 0])
    region = (
        (64).to_bytes(4, "big")
        + (4).to_bytes(4, "big")
        + bytes(8)
        + bytes([0, 1])  # OR, MMR halftone planes.
        + (16).to_bytes(4, "big")
        + (1).to_bytes(4, "big")
        + bytes(8)  # Grid origin (0, 0).
        + (1024).to_bytes(2, "big")
        + bytes(2)  # Grid vector (4, 0) in 8.8 fixed point.
        + planes
    )
    stream = (
        segment(0, 48, page)
        + segment(1, 16, pattern)
        + segment(2, 23, region, reference=1)
    )
    output = Path(sys.argv[1])
    output.write_bytes(make_pdf(stream, width=64, height=4))
    output.with_suffix(".jb2").write_bytes(stream + segment(3, 49, b""))


if __name__ == "__main__":
    main()
