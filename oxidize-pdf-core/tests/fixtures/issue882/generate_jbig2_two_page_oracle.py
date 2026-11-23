"""Generate the same two-page JBIG2 document in both file organizations.

Usage: python3 generate_jbig2_two_page_oracle.py OUTPUT_PREFIX [shared_pattern]
The page rasters are 2x1: 0x40 and 3x2: 0xa0,0x40.
The MMR strips come from generate_jbig2_mmr_halftone_plane.c.
shared_pattern makes both halftone pages refer to one page-0 pattern dictionary.
"""

from pathlib import Path
import sys


FILE_ID = b"\x97JB2\r\n\x1a\n"


def header(number: int, kind: int, page: int, length: int, reference: int | None) -> bytes:
    references = bytes([0x23, reference]) if reference is not None else bytes([1])
    return (
        number.to_bytes(4, "big")
        + bytes([kind])
        + references
        + bytes([page])
        + length.to_bytes(4, "big")
    )


def page_info(width: int, height: int) -> bytes:
    return width.to_bytes(4, "big") + height.to_bytes(4, "big") + bytes(11)


def generic_region(width: int, height: int, mmr: bytes) -> bytes:
    return (
        width.to_bytes(4, "big")
        + height.to_bytes(4, "big")
        + bytes(8)
        + bytes([0, 1])  # OR, MMR.
        + mmr
    )


def halftone_region(width: int, height: int, mmr: bytes) -> bytes:
    return (
        width.to_bytes(4, "big")
        + height.to_bytes(4, "big")
        + bytes(8)
        + bytes([0, 1])  # OR, MMR.
        + width.to_bytes(4, "big")
        + height.to_bytes(4, "big")
        + bytes(8)
        + (256).to_bytes(2, "big")
        + bytes(2)
        + mmr
    )


def main() -> None:
    if len(sys.argv) not in (2, 3) or (len(sys.argv) == 3 and sys.argv[2] != "shared_pattern"):
        raise SystemExit("usage: generate_jbig2_two_page_oracle.py OUTPUT_PREFIX [shared_pattern]")
    source = Path(__file__).parent
    first = (2, 1, (source / "mmr-halftone-plane-2x1.mmr").read_bytes())
    second = (3, 2, (source / "mmr-halftone-grid-3x2.mmr").read_bytes())
    if len(sys.argv) == 3:
        patterns = bytes([1, 1, 1]) + (1).to_bytes(4, "big") + first[2]
        segments = [
            (0, 16, 0, patterns, None),
            (1, 48, 1, page_info(first[0], first[1]), None),
            (2, 23, 1, halftone_region(*first), 0),
            (3, 49, 1, b"", None),
            (4, 48, 2, page_info(second[0], second[1]), None),
            (5, 23, 2, halftone_region(*second), 0),
            (6, 49, 2, b"", None),
            (7, 51, 0, b"", None),
        ]
    else:
        segments = [
            (1, 48, 1, page_info(first[0], first[1]), None),
            (2, 38, 1, generic_region(*first), None),
            (3, 49, 1, b"", None),
            (4, 48, 2, page_info(second[0], second[1]), None),
            (5, 38, 2, generic_region(*second), None),
            (6, 49, 2, b"", None),
            (7, 51, 0, b"", None),
        ]
    prefix = Path(sys.argv[1])
    for sequential, suffix in [(True, "sequential"), (False, "random")]:
        output = bytearray(FILE_ID + bytes([1 if sequential else 0]) + (2).to_bytes(4, "big"))
        for number, kind, page, body, reference in segments:
            output.extend(header(number, kind, page, len(body), reference))
            if sequential:
                output.extend(body)
        if not sequential:
            for _, _, _, body, _ in segments:
                output.extend(body)
        prefix.with_name(f"{prefix.name}-{suffix}.jb2").write_bytes(output)


if __name__ == "__main__":
    main()
