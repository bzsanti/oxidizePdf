"""Repair TT3/TT4/TT7 export and segment metadata for differential oracles.

Usage: python3 repair_t88_symbol_oracles.py ITU_CONFORMANCE.zip TT3|TT4|TT7 OUTPUT.jb2
The ITU archive is supplied separately; no third-party bitmap is stored here.
"""

from hashlib import sha256
from pathlib import Path
import sys
from zipfile import ZipFile


HASHES = {
    "TT3": (
        "23341708b770936cd199bbfa7a4f7be41b7b0257b38532a3e678710bac46012b",
        "e43a4b52708eb0b8fe8e4bdbfaddf80c5c4995d3b863341b6f547025003d77a9",
    ),
    "TT4": (
        "872ef6cb28c55b5e7d9f7d04c834896f4b06e52819254b3e2596d022dcc06305",
        "23d7d6cc8d6e9969c5eb482755c7b0e6a081e0e3d421a9025a8bf7dff5e13032",
    ),
    "TT7": (
        "afa20c52a9fc0c4b33c867338b4447e0be7d402a814fadf52f414ed4d4f08a82",
        "b8cc3c15fd7c1f15b979b9ccb83d27616028f1bfe300363043c1d4bfff5868a2",
    ),
}


def main() -> None:
    if len(sys.argv) != 4 or sys.argv[2] not in HASHES or not sys.argv[3].endswith(".jb2"):
        raise SystemExit(
            "usage: repair_t88_symbol_oracles.py ITU_CONFORMANCE.zip TT3|TT4|TT7 OUTPUT.jb2"
        )
    mode = sys.argv[2]
    member = f"JBIG2_ConformanceData-A20180829/codeStreamTest1_{mode}.jb2"
    source_hash, repaired_hash = HASHES[mode]
    with ZipFile(sys.argv[1]) as archive:
        source = archive.read(member)
    if sha256(source).hexdigest() != source_hash:
        raise SystemExit("unexpected source digest")
    repaired = bytearray(source)
    if (
        len(repaired) < 98
        or repaired[8] != 1
        or repaired[48] != 0
        or repaired[90] != 0x7F
        or repaired[92:98] != bytes.fromhex("000000020700")
    ):
        raise SystemExit("unexpected segment layout")

    # Retain the symbol dictionary for the following text region.
    if mode == "TT7":
        # T.88 Amd. 2 requires the file capability bit for 12 AT pixels.
        repaired[8] |= 4
    repaired[48] = 1
    # The sample encoder wrote IAEX [0,0] for three symbols. Its corrected
    # second run [3] changes this MQ byte; the rest of the block is identical.
    repaired[90] = 0x27
    # Refer the text region to dictionary segment 1.
    repaired[97] = 0x23
    repaired.insert(98, 1)
    # The standalone bounded API requires the explicit End of File segment.
    repaired.extend(bytes.fromhex("0000000533010000000000"))
    if sha256(repaired).hexdigest() != repaired_hash:
        raise SystemExit("unexpected repaired digest")
    Path(sys.argv[3]).write_bytes(repaired)


if __name__ == "__main__":
    main()
