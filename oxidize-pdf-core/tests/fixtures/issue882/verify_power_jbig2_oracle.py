"""Recompute the source raster oracle from Power JBIG-2's original ZIP.

Usage: python3 verify_power_jbig2_oracle.py /path/to/jb2streams.zip
Source: https://nico.github.io/power-jbig2-tests/
"""

import hashlib
import json
from pathlib import Path
import struct
import sys
import zipfile


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit("usage: verify_power_jbig2_oracle.py jb2streams.zip")
    archive_path = Path(sys.argv[1])
    provenance = json.loads(Path(__file__).with_name("provenance.json").read_text())
    expected = provenance["fixtures"]["power-jbig2-generic-templates"]
    assert digest(archive_path.read_bytes()) == expected["archive_sha256"]
    with zipfile.ZipFile(archive_path) as archive:
        bmp = archive.read("042.bmp")
        assert digest(bmp) == expected["source_bmp_sha256"]
        assert bmp[:2] == b"BM"
        offset = struct.unpack_from("<I", bmp, 10)[0]
        width, height = struct.unpack_from("<ii", bmp, 18)
        planes, bits = struct.unpack_from("<HH", bmp, 26)
        compression = struct.unpack_from("<I", bmp, 30)[0]
        assert [width, height] == expected["source_dimensions"]
        assert (planes, bits, compression) == (1, 1, 0)
        assert bmp[54:62] == b"\xff\xff\xff\x00\x00\x00\x00\x00"
        stride = ((width + 31) // 32) * 4
        row_bytes = (width + 7) // 8
        rows = [bmp[offset + y * stride : offset + y * stride + row_bytes] for y in range(height)]
        assert all(len(row) == row_bytes for row in rows)
        raster = b"".join(reversed(rows))
        assert digest(raster) == expected["source_top_down_native_raster_sha256"]
        for name, checksum in expected["stream_sha256"].items():
            assert digest(archive.read(name)) == checksum, name
            assert digest(Path(__file__).with_name(name).read_bytes()) == checksum, name
    print(f"{width}x{height} native raster: {digest(raster)}")


if __name__ == "__main__":
    main()
