"""Combine independently encoded text, halftone, and MMR generic regions.

Usage: python3 generate_mixed_page_composition.py OUTPUT_DIR
The page uses checked-in T.88 Annex H text/halftone streams and a 2x1 MMR
region from the two-page oracle. Segment numbers and associations are changed
without modifying encoded region payloads.
"""

from pathlib import Path
import sys

from generate_arithmetic_template1_refined_text import pdf


ROOT = Path(__file__).resolve().parent


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    target = Path(sys.argv[1])
    target.mkdir(parents=True, exist_ok=True)
    text = (ROOT / "arithmetic-template1-refined-text-page.jb2").read_bytes()
    halftone_source = (ROOT / "annex-h-halftone-page.jb2").read_bytes()
    two_page = (ROOT / "two-page-sequential.jb2").read_bytes()
    assert text[79] == 7 and text[124:128] == bytes.fromhex("fffffffe")
    assert halftone_source[124] == 16 and halftone_source[163] == 23
    pattern = bytearray(halftone_source[120:159])
    pattern[:4] = (19).to_bytes(4, "big")
    pattern[6] = 3
    for name, before, operator, initial, x, y in [
        ("base", False, 0, 0, 35, 7),
        ("clip", False, 4, 0, 36, 7),
        *[
            (f"{'before' if before else 'after'}-{operator}-{initial}",
             before, operator, initial, 22, 0)
            for before in (False, True)
            for operator in range(5)
            for initial in (0, 1)
        ],
    ]:
        halftone = bytearray(halftone_source[159:233])
        halftone[:4] = (21 if before else 20).to_bytes(4, "big")
        halftone[6] = 19
        halftone[7] = 3
        halftone[20:28] = bytes(8)  # Move the 32×36 grid onto the 37×8 page.
        generic = bytearray(two_page[43:76])
        assert generic[4] == 38 and generic[6] == 1
        generic[:4] = (20 if before else 21).to_bytes(4, "big")
        generic[6] = 3
        generic[19:23] = x.to_bytes(4, "big")
        generic[23:27] = y.to_bytes(4, "big")
        generic[27] = operator
        page = bytearray(text[:124])
        page[27] |= 0x40 | (initial << 2)
        page.extend(pattern)
        page.extend(generic if before else halftone)
        page.extend(halftone if before else generic)
        page.extend(text[124:])
        (target / f"mixed-{name}.jb2").write_bytes(page)
        (target / f"mixed-{name}.pdf").write_bytes(pdf(page[:-11], b""))


if __name__ == "__main__":
    main()
