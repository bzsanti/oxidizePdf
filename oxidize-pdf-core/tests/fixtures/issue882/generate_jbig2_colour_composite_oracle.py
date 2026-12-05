"""Build a conforming T.45 page and an independent RGBA oracle.

Usage: LD_LIBRARY_PATH=... python3 generate_jbig2_colour_composite_oracle.py /path/to/jbig2dec

The six one-symbol regions reuse a verified bilevel text stream. The oracle
parses the completed page, asks jbig2dec to decode each region's bilevel mask,
then decodes its T.45 ID and composites the raster independently.
It never invokes the oxidize-pdf decoder.
"""

from hashlib import sha256
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory


ROOT = Path(__file__).parent
SOURCE_PAGE_HASH = "8d97a123a69d114147383665aba037feb6c743a6a60761ccd7025a584f7608f1"
SOURCE_GLOBALS_HASH = "2617fa1499d050f2ce2dd66882f90b307473ff3fc6158a588cad7e09c2426571"
PLACEMENTS = (
    (1, 0, 1, 4),  # Red.
    (0, 0, 2, 6),  # Blue foreground; transparent second pixel clears red.
    (0, 0, 1, 5),  # Green replaces blue.
    (2, 0, 1, 6),  # Blue remains visible elsewhere.
    (2, 1, 1, 7),  # Yellow.
    (0, 1, 1, None),  # Bilevel black on the colour-capable page.
)
# T.88 Amendment 3, Table AMD3-3. Only the IDs used by this stream are needed.
DEFAULT_RGB = {
    4: (255, 0, 0),
    5: (0, 255, 0),
    6: (0, 0, 255),
    7: (255, 255, 0),
}


def segment(
    number: int, x: int, y: int, width: int, colour_id: int | None, header: bytes, body: bytes
) -> bytes:
    output_header = bytearray(header)
    output_header[:4] = number.to_bytes(4, "big")
    output_body = bytearray(body)
    output_body[0:4] = width.to_bytes(4, "big")
    output_body[8:12] = x.to_bytes(4, "big")
    output_body[12:16] = y.to_bytes(4, "big")
    output_body[16] = 0x0C if colour_id is not None else 0x04  # External REPLACE.
    if colour_id is not None:
        output_body.extend((1, 1, 0, 0, 0, 1, 1, colour_id, 0, 0, 0, 12))
    output_header[-4:] = len(output_body).to_bytes(4, "big")
    return bytes(output_header) + bytes(output_body)


def parse_segments(data: bytes) -> list[tuple[int, bytes, bytes]]:
    position = 0
    result = []
    while position < len(data):
        start = position
        if position + 11 > len(data):
            raise ValueError("truncated JBIG2 segment header")
        number = int.from_bytes(data[position : position + 4], "big")
        flags = data[position + 4]
        references = data[position + 5] >> 5
        if references > 4 or number > 255 or flags & 0x40:
            raise ValueError("unsupported segment header in colour oracle")
        position += 6 + references
        if data[position] != 1:
            raise ValueError("unexpected page association")
        position += 1
        length = int.from_bytes(data[position : position + 4], "big")
        position += 4
        end = position + length
        if end > len(data):
            raise ValueError("truncated JBIG2 segment body")
        result.append((flags & 63, data[start:position], data[position:end]))
        position = end
    return result


def split_t45(body: bytes) -> tuple[bytes, int]:
    section_length = int.from_bytes(body[-4:], "big")
    if section_length < 10 or section_length > len(body):
        raise ValueError("invalid T.45 section length")
    section = body[-section_length:-4]
    if section[:2] != bytes((1, 1)) or int.from_bytes(section[2:6], "big") != 1:
        raise ValueError("unsupported T.45 component or instance count")
    offset = 6
    ids = []
    while len(ids) < 1:
        run = section[offset]
        offset += 1
        if run == 0:
            run = int.from_bytes(section[offset : offset + 2], "big")
            offset += 2
        colour_id = section[offset]
        offset += 1
        ids.extend([colour_id] * run)
    if len(ids) != 1 or offset != len(section):
        raise ValueError("invalid T.45 run")
    return body[:-section_length], ids[0]


def decode_pbm(data: bytes, width: int, height: int) -> list[bool]:
    header = f"P4\n{width} {height}\n".encode("ascii")
    row_bytes = (width + 7) // 8
    if not data.startswith(header) or len(data) != len(header) + row_bytes * height:
        raise ValueError("unexpected jbig2dec PBM")
    pixels = []
    for y in range(height):
        row = data[len(header) + y * row_bytes : len(header) + (y + 1) * row_bytes]
        if width % 8 and row[-1] & ((1 << (8 - width % 8)) - 1):
            raise ValueError("nonzero PBM padding bits")
        pixels.extend(bool(row[x // 8] & (0x80 >> (x % 8))) for x in range(width))
    return pixels


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit("usage: generate_jbig2_colour_composite_oracle.py JBIG2DEC")
    decoder = Path(sys.argv[1]).resolve()
    version = subprocess.run([decoder, "-V"], capture_output=True, text=True, check=True).stdout.strip()
    if version != "jbig2dec 0.20":
        raise SystemExit(f"unverified external decoder: {version}")
    source = (ROOT / "custom-text-page.jb2").read_bytes()
    globals_data = (ROOT / "custom-text-globals.jb2").read_bytes()
    if sha256(source).hexdigest() != SOURCE_PAGE_HASH or sha256(globals_data).hexdigest() != SOURCE_GLOBALS_HASH:
        raise SystemExit("source fixture hash changed")
    if len(source) != 100 or source[4] != 48 or source[34] != 7 or source[93] != 49:
        raise SystemExit("unexpected source layout")

    page = bytearray(source[:30])
    page[11:15] = (3).to_bytes(4, "big")
    page[15:19] = (2).to_bytes(4, "big")
    page[27] = 0xC0  # Colour capable, default operator override.
    text_header, text_body = source[30:45], source[45:89]
    end_page = bytearray(source[89:])
    end_page[:4] = (12).to_bytes(4, "big")

    coloured_segments = [
        segment(6 + index, x, y, width, colour_id, text_header, text_body)
        for index, (x, y, width, colour_id) in enumerate(PLACEMENTS)
    ]
    stream = bytes(page) + b"".join(coloured_segments) + bytes(end_page)
    decoded_segments = parse_segments(stream)
    if [kind for kind, _, _ in decoded_segments] != [48, 7, 7, 7, 7, 7, 7, 49]:
        raise ValueError("unexpected colour page segment sequence")
    page_header, page_body = decoded_segments[0][1:]
    width = int.from_bytes(page_body[:4], "big")
    height = int.from_bytes(page_body[4:8], "big")
    if (width, height) != (3, 2) or page_body[16] != 0xC0:
        raise ValueError("unexpected colour page geometry or flags")
    binary_page = bytearray(page_body)
    binary_page[16] &= 0x7F
    rgba: list[tuple[int, int, int, int]] = [(0, 0, 0, 0)] * (width * height)
    with TemporaryDirectory(prefix="issue882-colour-oracle-") as temporary:
        directory = Path(temporary)
        globals_path = directory / "globals.jb2"
        globals_path.write_bytes(globals_data)
        for index, (_, region_header, region_body) in enumerate(decoded_segments[1:-1]):
            region_width = int.from_bytes(region_body[:4], "big")
            region_height = int.from_bytes(region_body[4:8], "big")
            x = int.from_bytes(region_body[8:12], "big")
            y = int.from_bytes(region_body[12:16], "big")
            region_flags = region_body[16]
            if region_flags not in (0x04, 0x0C):
                raise ValueError("unsupported colour region combination operator")
            if int.from_bytes(region_body[21:25], "big") != 1:
                raise ValueError("only one-symbol text regions are supported by this oracle")
            if region_flags & 8:
                binary_body, colour_id = split_t45(region_body)
                colour = DEFAULT_RGB[colour_id]
            else:
                binary_body, colour = region_body, (0, 0, 0)
            binary_body = bytearray(binary_body)
            binary_body[16] &= 0xF7
            binary_header = bytearray(region_header)
            binary_header[-4:] = len(binary_body).to_bytes(4, "big")
            binary_path = directory / f"mask-{index}.jb2"
            binary_path.write_bytes(
                page_header + bytes(binary_page) + bytes(binary_header) + bytes(binary_body)
                + decoded_segments[-1][1] + decoded_segments[-1][2]
            )
            output_path = directory / f"mask-{index}.pbm"
            result = subprocess.run(
                [decoder, "-e", "-o", output_path, globals_path, binary_path],
                capture_output=True,
                text=True,
                check=True,
            )
            if result.stdout.strip() or result.stderr.strip():
                raise ValueError(f"external decoder reported a diagnostic for mask {index}")
            mask = decode_pbm(output_path.read_bytes(), width, height)
            expected_mask = [pixel == y * width + x for pixel in range(width * height)]
            if mask != expected_mask:
                raise ValueError(f"independent mask {index} differs from its region position")
            for local_y in range(region_height):
                for local_x in range(region_width):
                    global_x, global_y = x + local_x, y + local_y
                    if global_x < width and global_y < height:
                        pixel = global_y * width + global_x
                        rgba[pixel] = (*colour, 255) if mask[pixel] else (0, 0, 0, 0)

    expected = bytes(component for pixel in rgba for component in pixel)
    (ROOT / "colour-composite-page.jb2").write_bytes(stream)
    (ROOT / "colour-composite-oracle.rgba").write_bytes(expected)
    print(f"stream_sha256={sha256(stream).hexdigest()}")
    print(f"rgba_sha256={sha256(expected).hexdigest()}")
    print(f"rgba={expected.hex()}")


if __name__ == "__main__":
    main()
