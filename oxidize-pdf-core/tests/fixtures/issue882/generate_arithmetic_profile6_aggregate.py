"""Rebuild the F.6 two-instance arithmetic aggregation oracle.

Usage: python3 generate_arithmetic_profile6_aggregate.py ENCODER JBIG2DEC
ENCODER is encode_arithmetic_profile6_aggregate.cpp linked against the official
ITU-T T.88 Annex K sample implementation. JBIG2DEC supplies an independent
full-page raster. Neither executable nor its source is vendored here.
"""

from pathlib import Path
from subprocess import run
import sys
import tempfile


ROOT = Path(__file__).resolve().parent
NAME = "arithmetic-profile6-multiple-aggregation"


def segment(source: bytes, start: int, end: int, body: bytes) -> bytes:
    header = source[start:end]
    assert len(header) == 12
    return header[:8] + len(body).to_bytes(4, "big") + body


def main() -> None:
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    encoder = Path(sys.argv[1]).resolve(strict=True)
    jbig2dec = Path(sys.argv[2]).resolve(strict=True)
    source = (ROOT / "annex-h-refinement-page.jb2").read_bytes()
    globals_data = (ROOT / "annex-h-refinement-globals.jb2").read_bytes()
    assert len(source) == 134 and len(globals_data) == 33
    assert source[30:42].hex() == "000000110021100300000020"
    assert source[74:86].hex() == "000000120720110300000025"
    assert source[-11:].hex() == "fffffffe31000300000000"

    dictionary_entropy = run([str(encoder)], check=True, capture_output=True).stdout
    text_entropy = run([str(encoder), "text"], check=True, capture_output=True).stdout
    assert dictionary_entropy.hex() == "4fc940d9f9b5c3ff"
    assert text_entropy.hex() == "a9459fff"

    info = bytearray(source[:30])
    info[11:15] = (12).to_bytes(4, "big")
    info[15:19] = (6).to_bytes(4, "big")
    # 0x1802: arithmetic, refinement aggregation, generic template 2,
    # ten-pixel refinement template 1; one new symbol, two exported symbols.
    dictionary_body = (
        bytes.fromhex("180202ff")
        + (2).to_bytes(4, "big")
        + (1).to_bytes(4, "big")
        + dictionary_entropy
        + bytes.fromhex("ac")  # MQ_flush already ended with FF.
    )
    text_body = bytearray(source[86:109])
    text_body[:4] = (12).to_bytes(4, "big")
    text_body[4:8] = (6).to_bytes(4, "big")
    text_body[19:23] = (1).to_bytes(4, "big")
    text_body = bytes(text_body) + text_entropy + bytes.fromhex("ac")
    page = (
        bytes(info)
        + segment(source, 30, 42, dictionary_body)
        + segment(source, 74, 86, text_body)
        + source[-11:]
    )

    with tempfile.TemporaryDirectory() as temporary:
        stream = Path(temporary) / "aggregate.jb2"
        raster = Path(temporary) / "aggregate.pbm"
        stream.write_bytes(globals_data + page)
        result = run(
            [str(jbig2dec), "-e", "-t", "pbm", "-o", str(raster), str(stream)],
            check=True,
            capture_output=True,
        )
        assert not result.stderr, result.stderr
        pbm = raster.read_bytes()
        assert pbm[:8] == b"P4\n12 6\n"
        native = pbm[8:]
        assert len(native) == 12 and any(native)

    (ROOT / f"{NAME}-page.jb2").write_bytes(page)
    (ROOT / f"{NAME}-samples.bin").write_bytes(native)


if __name__ == "__main__":
    main()
