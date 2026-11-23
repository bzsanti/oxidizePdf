#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Generate a standalone JBIG2 page with a seven-reference long-form header."""

import argparse
from pathlib import Path


def segment(number: int, kind: int, page: int, body: bytes, refs=()) -> bytes:
    header = number.to_bytes(4, "big") + bytes([kind])
    if len(refs) >= 5:
        header += (0xE0000000 | len(refs)).to_bytes(4, "big")
        header += bytes([(1 << (len(refs) + 1)) - 1])
    else:
        header += bytes([(len(refs) << 5) | ((1 << (len(refs) + 1)) - 1)])
    header += bytes(refs) + bytes([page]) + len(body).to_bytes(4, "big")
    return header + body


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("output", type=Path)
    args = parser.parse_args()

    data = bytearray(b"\x97JB2\r\n\x1a\n\x01\x00\x00\x00\x01")
    for number in range(1, 8):
        data += segment(number, 62, 0, (0x40000000 | number).to_bytes(4, "big"))
    data += segment(8, 62, 0, (0x40000008).to_bytes(4, "big"), (1, 2, 3, 4, 5, 6, 7))
    page_info = b"".join(value.to_bytes(4, "big") for value in (8, 1, 300, 300))
    page_info += b"\x00\x00\x00"
    data += segment(9, 48, 1, page_info)
    data += segment(10, 49, 1, b"")
    data += segment(11, 51, 0, b"")
    args.output.write_bytes(data)


if __name__ == "__main__":
    main()
