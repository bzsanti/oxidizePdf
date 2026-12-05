"""Generate immediate arithmetic text regions at page edges for differential decoding.

Usage: python3 generate_arithmetic_text_composition.py OUTPUT_DIR ENCODER
The encoded text body is the checked-in T.88 Annex H.1 variant with a
three-symbol dictionary; ENCODER is encode_text_intermediate_refinement_copy.cpp
built against the official T.88 sample software.
"""

from pathlib import Path
import subprocess
import sys

from generate_arithmetic_template1_refined_text import pdf


ROOT = Path(__file__).resolve().parent
SOURCE = ROOT / "arithmetic-template1-refined-text-page.jb2"
GLOBALS = ROOT / "annex-h-refinement-globals.jb2"


def main() -> None:
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    target = Path(sys.argv[1])
    encoder = Path(sys.argv[2]).resolve(strict=True)
    target.mkdir(parents=True, exist_ok=True)
    source = SOURCE.read_bytes()
    assert source[79] == 7
    assert source[95:103] == bytes(8)
    globals_data = GLOBALS.read_bytes()
    for kind in (6, 7):
        for name, x, y in (("center", 0, 0), ("bottom-right", 3, 2)):
            page = bytearray(source)
            page[79] = kind
            page[95:99] = x.to_bytes(4, "big", signed=True)
            page[99:103] = y.to_bytes(4, "big", signed=True)
            stem = f"type{kind}-{name}"
            (target / f"{stem}.jb2").write_bytes(page)
            (target / f"{stem}.pdf").write_bytes(pdf(page[:-11], globals_data))
    intermediate = bytearray(source)
    intermediate[27] |= 0x22  # Page permits refinement and auxiliary buffers.
    intermediate[79] = 4
    intermediate[80] = 0x23  # Retain the text region for the next segment.
    (target / "type4-unconsumed.jb2").write_bytes(intermediate)
    (target / "type4-unconsumed.pdf").write_bytes(pdf(intermediate[:-11], globals_data))
    entropy = subprocess.run([str(encoder)], check=True, capture_output=True).stdout
    body = source[87:104] + bytes([1]) + entropy + bytes.fromhex("ac")
    header = (19).to_bytes(4, "big") + bytes([42, 0x23, 18, 3]) + len(body).to_bytes(4, "big")
    consumed = intermediate[:-11] + header + body + intermediate[-11:]
    (target / "type4-consumed.jb2").write_bytes(consumed)
    (target / "type4-consumed.pdf").write_bytes(pdf(consumed[:-11], globals_data))


if __name__ == "__main__":
    main()
