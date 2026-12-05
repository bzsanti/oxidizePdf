"""Probe the invalid official TT8 sample after normalizing its T.45 colour IDs.

Usage: python3 probe_t88_colour_oracle.py ITU_CONFORMANCE.zip COLOR.jb2 OUTPUT.rgb BILEVEL.jb2
The source archive remains external to this repository. OUTPUT.rgb is top-down
RGB extracted from the sample's 24-bit BMP for differential inspection. The
resulting stream still has invalid text entropy; it is not a positive oracle.
"""

from hashlib import sha256
from pathlib import Path
import sys
from zipfile import ZipFile


SOURCE_HASH = "04e7837975421075d23116584c82520dc011198e3cfbb2eeb3e01fada5d6b30b"
ARCHIVE_DIR = "JBIG2_ConformanceData-A20180829/"
SIGNATURE = bytes.fromhex("974a42320d0a1a0a")


def segments(data: bytes) -> list[tuple[int, int, int, bytes]]:
    position = 13
    result = []
    while position < len(data):
        number = int.from_bytes(data[position : position + 4], "big")
        kind = data[position + 4] & 63
        refs = data[position + 5] >> 5
        if refs > 4:
            raise ValueError("unexpected long-form references")
        header_end = position + 6 + refs
        page = data[header_end]
        size = int.from_bytes(data[header_end + 1 : header_end + 5], "big")
        body_start = header_end + 5
        body_end = body_start + size
        if body_end > len(data):
            raise ValueError("truncated segment")
        result.append((number, kind, page, data[body_start:body_end]))
        position = body_end
    return result


def segment(number: int, kind: int, page: int, body: bytes, refs: tuple[int, ...] = ()) -> bytes:
    if number > 255 or any(ref > 255 for ref in refs) or len(refs) > 4:
        raise ValueError("segment number exceeds short-form layout")
    retention = (len(refs) << 5) | ((1 << (len(refs) + 1)) - 1)
    return (
        number.to_bytes(4, "big")
        + bytes((kind, retention))
        + bytes(refs)
        + bytes((page,))
        + len(body).to_bytes(4, "big")
        + body
    )


def bmp_rgb(data: bytes) -> bytes:
    if data[:2] != b"BM" or int.from_bytes(data[28:30], "little") != 24:
        raise ValueError("expected uncompressed 24-bit BMP")
    width = int.from_bytes(data[18:22], "little", signed=True)
    height = int.from_bytes(data[22:26], "little", signed=True)
    offset = int.from_bytes(data[10:14], "little")
    if (width, height) != (38, 8) or int.from_bytes(data[30:34], "little") != 0:
        raise ValueError("unexpected sample bitmap")
    stride = (width * 3 + 3) & ~3
    output = bytearray()
    for y in range(height - 1, -1, -1):
        row = data[offset + y * stride : offset + y * stride + width * 3]
        if len(row) != width * 3:
            raise ValueError("truncated sample bitmap")
        for x in range(0, len(row), 3):
            output.extend((row[x + 2], row[x + 1], row[x]))
    return bytes(output)


def main() -> None:
    if (
        len(sys.argv) != 5
        or not sys.argv[2].endswith(".jb2")
        or not sys.argv[3].endswith(".rgb")
        or not sys.argv[4].endswith(".jb2")
    ):
        raise SystemExit(
            "usage: probe_t88_colour_oracle.py ITU_CONFORMANCE.zip COLOR.jb2 OUTPUT.rgb BILEVEL.jb2"
        )
    with ZipFile(sys.argv[1]) as archive:
        source = archive.read(ARCHIVE_DIR + "codeStreamTest3_TT8.jb2")
        bitmap = archive.read(ARCHIVE_DIR + "codeStreamTest3_TT8_TT00.bmp")
    if sha256(source).hexdigest() != SOURCE_HASH or source[:8] != SIGNATURE:
        raise SystemExit("unexpected TT8 source")
    parts = segments(source)
    if [(number, kind, page, len(body)) for number, kind, page, body in parts] != [
        (0, 48, 1, 19),
        (1, 0, 1, 32),
        (2, 7, 1, 66),
        (3, 39, 1, 54),
        (4, 49, 1, 0),
    ]:
        raise SystemExit("unexpected TT8 segment layout")
    page = bytearray(parts[0][3])
    page[16] = 0xC1  # Colour page, REPLACE default operator.
    dictionary = bytearray(parts[1][3])
    dictionary[29:31] = bytes.fromhex("39df")  # Correct IAEX export run [0, 2].
    text = bytearray(parts[2][3])
    text[16] = 0x0C  # Colour extension and REPLACE.
    section_size = int.from_bytes(text[-4:], "big")
    section = text[-section_size:-4]
    if section[:6] != bytes.fromhex("030100000005") or len(section) != 26:
        raise SystemExit("unexpected TT8 T.45 colour section")
    colours = []
    encoded_ids = bytearray()
    for start in range(6, len(section), 4):
        if section[start] != 1:
            raise SystemExit("unexpected TT8 colour run")
        colour = bytes(section[start + 1 : start + 4])
        if colour not in colours:
            colours.append(colour)
        encoded_ids.extend((1, 32 + colours.index(colour)))
    palette = bytes((0, 3, 1)) + len(colours).to_bytes(4, "big") + b"".join(colours)
    new_section = bytes((1, 1)) + (len(encoded_ids) // 2).to_bytes(4, "big") + encoded_ids
    text = text[:-section_size] + new_section + (len(new_section) + 4).to_bytes(4, "big")
    generic = bytearray(parts[3][3])
    generic[16] = 4  # REPLACE, as the original colour page requires.
    repaired = (
        source[:8]
        + bytes((9,))
        + source[9:13]
        + segment(0, 48, 1, page)
        + segment(1, 0, 1, dictionary)
        + segment(2, 54, 1, palette)
        + segment(3, 7, 1, text, (1, 2))
        + segment(4, 39, 1, generic)
        + segment(5, 49, 1, b"")
        + segment(6, 51, 0, b"")
    )
    if sha256(repaired).hexdigest() != "0a3b77cb760074e591d7c87d8de800befda494fa904eac14682eacee97ba098e":
        raise SystemExit("unexpected transformed TT8 stream")
    bilevel_page = bytearray(page)
    bilevel_page[16] = 0x41
    bilevel_text = bytearray(parts[2][3])
    bilevel_text[16] = 4
    bilevel_text = bilevel_text[:-section_size]
    bilevel = (
        source[:8]
        + bytes((1,))
        + source[9:13]
        + segment(0, 48, 1, bilevel_page)
        + segment(1, 0, 1, dictionary)
        + segment(2, 7, 1, bilevel_text, (1,))
        + segment(3, 39, 1, generic)
        + segment(4, 49, 1, b"")
        + segment(5, 51, 0, b"")
    )
    if sha256(bilevel).hexdigest() != "7a4d04fcabf8df1fa1c001a56feb67a134594312f3c6eb4ce3bc7410b68db584":
        raise SystemExit("unexpected bilevel TT8 probe")
    Path(sys.argv[2]).write_bytes(repaired)
    Path(sys.argv[3]).write_bytes(bmp_rgb(bitmap))
    Path(sys.argv[4]).write_bytes(bilevel)
    print(f"stream_sha256={sha256(repaired).hexdigest()}")
    print(f"rgb_sha256={sha256(bmp_rgb(bitmap)).hexdigest()}")
    print(f"bilevel_sha256={sha256(bilevel).hexdigest()}")


if __name__ == "__main__":
    main()
