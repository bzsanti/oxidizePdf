"""Derive a finite template-1 TPGRON vector from Power JBIG-2's 042_24.

Run: python3 derive_power_template1_tpgron.py

The source entropy stream is unchanged. The type-42 refinement header changes
from template 0 to template 1; the four template-0 AT bytes are removed and
its random-access data length adjusted. Two legacy page associations are
normalized. jbig2dec 0.20 supplies the independent output raster hash recorded
in provenance.json.
"""

from hashlib import sha256
from pathlib import Path


ROOT = Path(__file__).resolve().parent
SOURCE = ROOT / "042_24.jb2"
OUTPUT = ROOT / "power-refinement-template1-tpgron.jb2"

stream = bytearray(SOURCE.read_bytes())
assert sha256(stream).hexdigest() == "4911335aa6515ac9105e4318d02ba3796b3e15675af4b92bd589d727a3221d09"
assert stream[8] == 0  # Random-access organization.
assert stream[58:66] == bytes([0, 0, 0, 4, 42, 0x20, 3, 1])
assert int.from_bytes(stream[66:70], "big") == 24_045
assert stream[14581] == 2  # Template 0 + TPGRON.
assert stream[14582:14586] == bytes([255] * 4)  # Template-0 AT coordinates.

stream[19] = 0  # Comment extension is global.
stream[87] = 0  # End-of-file is global.
stream[66:70] = (24_041).to_bytes(4, "big")
stream[14581] = 3  # Template 1 + TPGRON.
del stream[14582:14586]

assert sha256(stream).hexdigest() == "031777b5120947f8f4ba113408fe81c31d499efb587a6d80af9705686ae98f4c"
OUTPUT.write_bytes(stream)
