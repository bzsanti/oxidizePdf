"""Build Annex H.1 text pages with MQ refinement encoded by ITU T.88 sample software.

Usage: python3 generate_arithmetic_text_refinement.py ENCODER OUTPUT_DIR
ENCODER is encode_arithmetic_text_refinement.cpp built against the official
T.88 (2018) sample source. Output is for differential decoding only.
"""

from pathlib import Path
import subprocess
import sys

from generate_arithmetic_template1_refined_text import pdf


ROOT = Path(__file__).resolve().parent
SOURCE = ROOT / "arithmetic-template1-refined-text-page.jb2"
GLOBALS = ROOT / "annex-h-refinement-globals.jb2"


def page(payload: bytes, template: int, at: tuple[int, int, int, int]) -> bytes:
    source = SOURCE.read_bytes()
    assert source[75:83] == bytes.fromhex("0000001207201103")
    assert source[104:106] == bytes.fromhex("8c12")
    assert source[124:128] == bytes.fromhex("fffffffe")
    body = bytearray(source[87:104])
    body.extend(bytes.fromhex("0c12") if template == 0 else bytes.fromhex("8c12"))
    if template == 0:
        body.extend(bytes(value & 255 for value in at))
    body.extend((4).to_bytes(4, "big"))
    body.extend(payload)
    body.extend(bytes.fromhex("ac"))  # Explicit MQ termination marker.
    header = bytearray(source[75:87])
    header[8:12] = len(body).to_bytes(4, "big")
    return source[:75] + header + body + source[124:]


def main() -> None:
    if len(sys.argv) != 3:
        raise SystemExit(__doc__)
    encoder = Path(sys.argv[1]).resolve(strict=True)
    target = Path(sys.argv[2])
    target.mkdir(parents=True, exist_ok=True)
    globals_data = GLOBALS.read_bytes()
    for name, template, at, delta in [
        ("template1", 1, (-1, -1, -1, -1), (-1, 2, 1, -2)),
        ("template0-default-at", 0, (-1, -1, -1, -1), (-1, 2, 1, -2)),
        ("template0-nondefault-at", 0, (-2, -1, 0, 0), (-1, 2, 1, -2)),
        ("template1-offset", 1, (-1, -1, -1, -1), (-1, 2, 2, -1)),
        ("template0-offset", 0, (-2, -1, 0, 0), (-1, 2, 2, -1)),
        ("template1-geometry", 1, (-1, -1, -1, -1), (1, 0, 0, 0)),
        ("template0-geometry", 0, (-2, -1, 0, 0), (1, 0, 0, 0)),
        ("template1-zero-width", 1, (-1, -1, -1, -1), (-6, 2, 1, -2)),
        ("template0-zero-width", 0, (-2, -1, 0, 0), (-6, 2, 1, -2)),
        ("template1-zero-height", 1, (-1, -1, -1, -1), (-1, -6, 1, -2)),
        ("template0-zero-height", 0, (-2, -1, 0, 0), (-1, -6, 1, -2)),
    ]:
        encoded = subprocess.run(
            [str(encoder), str(template), *(str(value) for value in at + delta)],
            check=True,
            capture_output=True,
        ).stdout
        stream = page(encoded, template, at)
        (target / f"{name}.jb2").write_bytes(stream)
        (target / f"{name}.pdf").write_bytes(pdf(stream[:-11], globals_data))
    for template in (0, 1):
        for defect in ("invalid-id", "invalid-ri"):
            encoded = subprocess.run(
                [str(encoder), str(template), defect], check=True, capture_output=True
            ).stdout
            name = f"template{template}-{defect}"
            stream = page(encoded, template, (-1, -1, -1, -1))
            (target / f"{name}.jb2").write_bytes(stream)
            (target / f"{name}.pdf").write_bytes(pdf(stream[:-11], globals_data))


if __name__ == "__main__":
    main()
