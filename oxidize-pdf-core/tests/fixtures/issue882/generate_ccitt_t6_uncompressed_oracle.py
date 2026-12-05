"""Decode selected T.6 Table 4 words independently and freeze cross-row rasters.

Run from any directory: python3 generate_ccitt_t6_uncompressed_oracle.py
The decoder treats image pixels as one continuous sequence, then splits them
into rows. It does not share the production decoder's row state or bit reader.
"""

import json
from pathlib import Path


ENTRY = "0000001111"
EOFB = "000000000001000000000001"
PATTERNS = {
    "1": "1",
    "01": "01",
    "001": "001",
    "0001": "0001",
    "00001": "00001",
    "000001": "00000",
}
EXITS = {
    "00000010": (0, 0),
    "00000011": (0, 1),
    "000000010": (1, 0),
    "000000011": (1, 1),
    "0000000010": (2, 0),
    "0000000011": (2, 1),
    "00000000010": (3, 0),
    "00000000011": (3, 1),
    "000000000010": (4, 0),
    "000000000011": (4, 1),
}


def reference_decode(words: list[str], width: int, rows: int) -> tuple[str, str]:
    """Interpret official Table 4 as a prefix-free dictionary over flat pixels."""
    wire = ENTRY + "".join(words) + EOFB
    pixels = ""
    offset = len(ENTRY)
    exits = 0
    while exits == 0:
        match = next(
            ((code, value) for code, value in PATTERNS.items() if wire.startswith(code, offset)),
            None,
        )
        if match is not None:
            code, value = match
            pixels += value
            offset += len(code)
            continue
        match = next(
            ((code, value) for code, value in EXITS.items() if wire.startswith(code, offset)),
            None,
        )
        if match is None:
            raise ValueError(f"unknown Table 4 word at bit {offset}")
        code, (white_count, _next_colour) = match
        pixels += "0" * white_count
        offset += len(code)
        exits += 1
    if wire[offset:] != EOFB or len(pixels) != width * rows:
        raise ValueError("wrong EOFB or raster dimensions")
    packed = "".join(
        f"{int(pixels[y * width : (y + 1) * width][x : x + 8].ljust(8, '0'), 2):02x}"
        for y in range(rows)
        for x in range(0, width, 8)
    )
    encoded = wire.ljust((len(wire) + 7) // 8 * 8, "0")
    return f"{int(encoded, 2):0{len(encoded) // 4}x}", packed


def main() -> None:
    vectors = [
        ("five-whites-cross-two-rows", 4, 2, ["000001", "1", "0000000010"], "0040"),
        ("exit-four-whites-cross-row", 4, 2, ["0001", "000000000010"], "1000"),
        ("five-whites-cross-three-rows", 2, 3, ["000001", "1", "00000010"], "000040"),
        (
            "every-image-pattern",
            4,
            5,
            ["1", "01", "001", "0001", "00001", "000001", "00000010"],
            None,
        ),
    ]
    for white_count in range(5):
        for tag in range(2):
            exit_word = next(
                code for code, value in EXITS.items() if value == (white_count, tag)
            )
            vectors.append(
                (f"exit-{white_count}-whites-tag-{tag}", 1, white_count + 1, ["1", exit_word], None)
            )

    records = []
    for name, width, rows, words, hand_checked in vectors:
        encoded, raster = reference_decode(words, width, rows)
        if hand_checked is not None and raster != hand_checked:
            raise AssertionError(f"{name}: expected {hand_checked}, got {raster}")
        records.append(
            {
                "name": name,
                "width": width,
                "rows": rows,
                "words": words,
                "encoded_hex": encoded,
                "raster_hex": raster,
            }
        )
    output = Path(__file__).with_name("ccitt-t6-uncompressed-oracle.json")
    output.write_text(
        json.dumps(
            {
                "standard": "ITU-T T.6 (11/88) §2.3.1/Table 4 and §2.4.1.1",
                "oracle": "independent flat-pixel Table 4 decoder in generate_ccitt_t6_uncompressed_oracle.py",
                "vectors": records,
            },
            indent=2,
        )
        + "\n"
    )


if __name__ == "__main__":
    main()
