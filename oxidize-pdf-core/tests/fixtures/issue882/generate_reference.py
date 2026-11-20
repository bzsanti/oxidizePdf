"""Build embedded subsets of T.88 Annex H; extract expected pixels with Poppler.

Usage: python3 generate_reference.py [path/to/annex-h.jbig2]
Source: https://raw.githubusercontent.com/ArtifexSoftware/jbig2dec/master/annex-h.jbig2
Only standardized test bytes are used, no decoder code is imported.
"""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

root = Path(__file__).resolve().parent
data = (Path(sys.argv[1]) if len(sys.argv) > 1 else root / "annex-h-source.jbig2").read_bytes()
segments = {}
position = 13
while position < len(data):
    start = position
    number = int.from_bytes(data[position:position + 4], "big")
    flags = data[position + 4]
    refs = data[position + 5] >> 5
    assert refs <= 4
    position += 6 + refs * (1 if number <= 256 else 2 if number <= 65536 else 4)
    page_offset = position - start
    position += 4 if flags & 64 else 1
    length = int.from_bytes(data[position:position + 4], "big")
    position += 4 + length
    segments[number] = (data[start:position], page_offset)


def stream(extra, body):
    return f"<< {extra} /Length {len(body)} >>\nstream\n".encode() + body + b"\nendstream"


def pdf(main, globals_data, width=64, height=56):
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Resources << /XObject << /Im 5 0 R >> >> /Contents 4 0 R >>".encode(),
        stream("", f"q {width} 0 0 {height} 0 0 cm /Im Do Q".encode()),
        stream(f"/Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceGray /BitsPerComponent 1 /Filter /JBIG2Decode /DecodeParms << /JBIG2Globals 6 0 R >>", main),
        stream("", globals_data),
    ]
    result = bytearray(b"%PDF-1.4\n")
    offsets = []
    for number, obj in enumerate(objects, 1):
        offsets.append(len(result))
        result.extend(f"{number} 0 obj\n".encode() + obj + b"\nendobj\n")
    xref = len(result)
    result.extend(b"xref\n0 7\n0000000000 65535 f \n")
    for offset in offsets:
        result.extend(f"{offset:010} 00000 n \n".encode())
    result.extend(f"trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n".encode())
    return result


manifest = {"source": __doc__.split("Source: ")[1].splitlines()[0],
            "source_sha256": hashlib.sha256(data).hexdigest(), "fixtures": {}}
def save_reference(name, globals_data, main, width, height, origin):
    (root / f"{name}-globals.jb2").write_bytes(globals_data)
    (root / f"{name}-page.jb2").write_bytes(main)
    document = root / f"{name}-subset.pdf"
    document.write_bytes(pdf(main, globals_data, width, height))
    with tempfile.TemporaryDirectory() as temporary:
        prefix = str(Path(temporary) / "reference")
        result = subprocess.run(["pdfimages", str(document), prefix], check=True, capture_output=True)
        assert not result.stderr, result.stderr
        pbm = Path(prefix + "-000.pbm").read_bytes()
        header = f"P4\n{width} {height}\n".encode()
        assert pbm.startswith(header)
        samples = bytes(byte ^ 255 for byte in pbm[len(header):])
        assert len(samples) == ((width + 7) // 8) * height
        (root / f"{name}-samples.bin").write_bytes(samples)
    manifest["fixtures"][name] = {"origin": origin, "samples_sha256": hashlib.sha256(samples).hexdigest()}

for name, global_ids, page_ids, width, height in [
    ("annex-h", [0, 9], [8, 10, 11], 64, 56),
    ("annex-h-huffman", [0, 2], [1, 3, 4, 5, 6], 64, 56),
    ("annex-h-halftone", [0, 9], [8, 10, 11, 12, 13], 64, 56),
    ("annex-h-refinement", [16], [15, 17, 18], 37, 8),
]:
    globals_data = bytearray()
    for number in global_ids:
        segment, page_offset = segments[number]
        segment = bytearray(segment)
        segment[page_offset] = 0
        globals_data.extend(segment)
    main = b"".join(segments[number][0] for number in page_ids)
    save_reference(name, globals_data, main, width, height, {"global_segments": global_ids, "page_segments": page_ids})

def packed(bits):
    bits += "0" * ((-len(bits)) % 8)
    return int(bits, 2).to_bytes(len(bits) // 8, "big")


def segment(number, kind, page, body, references=(), retain_current=False):
    retention = 1 if retain_current else 0
    return (number.to_bytes(4, "big") + bytes([kind, len(references) << 5 | retention])
            + bytes(references) + bytes([page]) + len(body).to_bytes(4, "big") + body)


# Fixed codewords from T.88 B.1/B.2/B.4/B.6/B.8/B.11/B.14.
# Pixel expectations come only from Poppler, never from oxidize-pdf.
arithmetic = bytes.fromhex("010203040506ffac")
page = segment(15, 48, 3, (6).to_bytes(4, "big") * 2 + bytes(11))
region_info = (6).to_bytes(4, "big") * 2 + bytes(9)
globals_data = segments[16][0]
code_lengths = packed("0000" + "0001" + "0000" * 33 + "0")
text_start = "00" + "000000000" + "0"  # DT=1 twice, FS=0, symbol 0.
for template in [0, 1]:
    flags = (0x0013 | template << 15).to_bytes(2, "big")
    at = bytes.fromhex("ffffffff") if template == 0 else b""
    header = region_info + flags + bytes(2) + at + (1).to_bytes(4, "big")
    # RI=1; RDW=RDH=RDX=RDY=0; RSIZE=8; refinement; DS=OOB.
    body = header + code_lengths + packed(text_start + "1" + "0000" + "01000") + arithmetic + packed("01")
    main = page + segment(18, 7, 3, body, [16])
    save_reference(f"huffman-refined-text-{template}", globals_data, main, 6, 6,
                   "Hand-assembled T.88 standard Huffman codes and terminated arithmetic refinement, reference symbol from Annex H segment 16")

# Huffman dictionary: DH=6, DW=6, aggregation count=1, symbol=0,
# RDX=RDY=0, RSIZE=8. Then DW=OOB and export runs 1,1.
dictionary_header = (0x1003).to_bytes(2, "big") + (1).to_bytes(4, "big") * 2
dictionary_data = packed("1110010" + "1110011" + "00001" + "0" + "00" + "01000") + arithmetic + packed("111111" + "00001" + "00001")
dictionary = segment(17, 0, 3, dictionary_header + dictionary_data, [16], retain_current=True)
text_header = region_info + (0x11).to_bytes(2, "big") + bytes(2) + (1).to_bytes(4, "big")
text = segment(18, 7, 3, text_header + code_lengths + packed(text_start + "01"), [17])
save_reference("huffman-refined-symbol", globals_data, page + dictionary + text, 6, 6,
               "Hand-assembled T.88 Huffman refinement dictionary and text; reference symbol from Annex H segment 16")

# Two instances aggregated into an 11x6 new symbol. Fixed-width symbol IDs;
# RI=0 for both instances, DS=0 between them and OOB at the strip end.
aggregate_bits = "1110010" + "11110000000" + "00010"
aggregate_bits += "00" + "000000000" + "0" + "0" + "000" + "0" + "0" + "01"
aggregate_bits += "111111" + "00001" + "00001"
aggregate_dictionary = segment(17, 0, 3, dictionary_header + packed(aggregate_bits), [16], retain_current=True)
aggregate_page = segment(15, 48, 3, (11).to_bytes(4, "big") + (6).to_bytes(4, "big") + bytes(11))
aggregate_header = (11).to_bytes(4, "big") + (6).to_bytes(4, "big") + bytes(9) + (0x11).to_bytes(2, "big") + bytes(2) + (1).to_bytes(4, "big")
aggregate_text = segment(18, 7, 3, aggregate_header + code_lengths + packed(text_start + "01"), [17])
save_reference("huffman-aggregate-symbol", globals_data, aggregate_page + aggregate_dictionary + aggregate_text, 11, 6,
               "Hand-assembled T.88 Huffman aggregation of two instances from Annex H segment 16")

# Larger output and nonzero offsets make context-template changes observable.
# B.15 encodes RDW=RDH=6 as 11110101; B.14 encodes RDX=-1/RDY=1.
wide_page = segment(15, 48, 3, (12).to_bytes(4, "big") * 2 + bytes(11))
wide_info = (12).to_bytes(4, "big") * 2 + bytes(9)
for name, template, at in [
    ("refinement-wide-template-0", 0, bytes.fromhex("ffffffff")),
    ("refinement-wide-template-1", 1, b""),
    ("refinement-wide-adaptive", 0, bytes.fromhex("feff0101")),
]:
    header = wide_info + (0x13 | template << 15).to_bytes(2, "big") + (0x0140).to_bytes(2, "big") + at + (1).to_bytes(4, "big")
    body = header + code_lengths + packed(text_start + "1" + "11110101" * 2 + "101" + "110" + "01000") + arithmetic + packed("01")
    save_reference(name, globals_data, wide_page + segment(18, 7, 3, body, [16]), 12, 12,
                   "Hand-assembled T.88 refinement, 6x6 reference expanded to12x12; RDX=-1,RDY=1; nominal or explicit non-nominal AT")

# Odd negative dimension delta exercises floor division in reference offsets.
negative_page = segment(15, 48, 3, (10).to_bytes(4, "big") * 2 + bytes(11))
negative_info = (10).to_bytes(4, "big") * 2 + bytes(9)
for template in [0, 1]:
    at = bytes.fromhex("ffffffff") if template == 0 else b""
    header = negative_info + (0x13 | template << 15).to_bytes(2, "big") + bytes(2) + at + (1).to_bytes(4, "big")
    body = header + code_lengths + packed(text_start + "1" + "101110101110" + "01000") + arithmetic + packed("01")
    save_reference(f"refinement-negative-delta-{template}", globals_data, negative_page + segment(18, 7, 3, body, [16]), 10, 10,
                   "T.88 B.14 DW=-1,DH=1,DX=-1,DY=1; independent correctness-review counterexample")

manifest["poppler"] = subprocess.run(["pdfimages", "-v"], capture_output=True, text=True).stderr
(root / "provenance.json").write_text(json.dumps(manifest, indent=2) + "\n")
