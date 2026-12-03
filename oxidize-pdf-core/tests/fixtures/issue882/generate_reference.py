"""Build Annex H subsets and derived JBIG2 fixtures; extract pixels with Poppler.

Usage: python3 generate_reference.py [path/to/annex-h.jbig2]
Source: https://raw.githubusercontent.com/ArtifexSoftware/jbig2dec/master/annex-h.jbig2
Source segments come from Annex H; derived streams use hand-assembled codes or
documented output of the ITU 2018 sample MQ encoder. No decoder code is imported.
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
def save_reference(name, globals_data, main, width, height, origin, page_number=3):
    # The page stream must close explicitly; preserve the end-of-page
    # segment in the checked-in Annex H subsets on regeneration.
    page_stream = main + (0xffff_fffe).to_bytes(4, "big") + bytes([49, 0, page_number]) + bytes(4)
    (root / f"{name}-globals.jb2").write_bytes(globals_data)
    (root / f"{name}-page.jb2").write_bytes(page_stream)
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
    page_number = segments[page_ids[0]][0][segments[page_ids[0]][1]]
    save_reference(name, globals_data, main, width, height,
                   {"global_segments": global_ids, "page_segments": page_ids}, page_number)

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

# The same refined symbol with nonzero reference displacement: B.15 codes
# RDX=-1 as 100 and RDY=1 as 101. The arithmetic refinement bytes are fixed
# length and remain in place; Poppler supplies the resulting bitmap oracle.
offset_data = packed("1110010" + "1110011" + "00001" + "0" + "100" + "101" + "01000")
offset_data += arithmetic + packed("111111" + "00001" + "00001")
offset_dictionary = segment(17, 0, 3, dictionary_header + offset_data, [16], retain_current=True)
save_reference("huffman-refined-symbol-offset", globals_data,
               page + offset_dictionary + text, 6, 6,
               "Hand-assembled T.88 Huffman refinement dictionary, RDX=-1 and RDY=1 via B.15, fixed-length arithmetic bitmap and Annex H segment 16 reference; Poppler pixels")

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

# Annex H segments 0 and 2 export one and two distinct symbols respectively.
# A new Huffman dictionary imports all three and selects one with B.1 export
# runs. The same text segment renders symbol ID 0, making the selected bitmap
# observable in the page image. B.1 codes 00000, 00001, 00010 encode 0, 1, 2.
export_globals = bytearray()
for number in [0, 2]:
    global_segment, page_offset = segments[number]
    global_segment = bytearray(global_segment)
    global_segment[page_offset] = 0
    export_globals.extend(global_segment)

# Segment 16's 6x6 reference bitmap equals the third symbol exported by
# Annex H segments 0/2. Import both dictionaries and refine symbol ID 2,
# which requires a two-bit Huffman ID and export runs 3,1.
ref2_data = packed("1110010" + "1110011" + "00001" + "10" + "00" + "01000")
ref2_data += arithmetic + packed("111111" + "00011" + "00001")
ref2_dictionary = segment(17, 0, 3,
                          dictionary_header + ref2_data, [0, 2], retain_current=True)
save_reference("huffman-refined-second-dictionary", export_globals,
               page + ref2_dictionary + text, 6, 6,
               "Annex H segments 0 and 2 supply three referred symbols; a Huffman refinement dictionary selects symbol ID 2 from the second dictionary, then exports its new 6x6 bitmap via B.1 runs 3,1; Poppler pixels")
for name, selected, runs in [
    ("huffman-export-first", 0, "00000" + "00001" + "00010"),
    ("huffman-export-second", 1, "00001" + "00001" + "00001"),
    ("huffman-export-third", 2, "00010" + "00001"),
]:
    header = (1).to_bytes(2, "big") + (1).to_bytes(4, "big") + (0).to_bytes(4, "big")
    dictionary = segment(17, 0, 3, header + packed(runs), [0, 2], retain_current=True)
    save_reference(name, export_globals, page + dictionary + text, 6, 6,
                   f"Annex H segments 0/2 import three symbols into a Huffman dictionary with zero new symbols; B.1 export runs select symbol {selected}; rendered pixels from Poppler")

# Export source symbols 0 and 1 in that order. A two-symbol Huffman ID table
# assigns one-bit codes 0 and 1, so two otherwise identical text regions can
# show both selected bitmaps independently.
pair_header = (1).to_bytes(2, "big") + (2).to_bytes(4, "big") + (0).to_bytes(4, "big")
pair_dictionary = segment(17, 0, 3,
                          pair_header + packed("00000" + "00010" + "00001"),
                          [0, 2], retain_current=True)
pair_lengths = packed("0000" + "0001" + "0000" * 33 + "00")
# Export both the referred ID 2 and its new refined derivative ID 3 from
# one dictionary. B.1 runs 2,2 select the two consecutive symbols.
mixed_header = (0x1003).to_bytes(2, "big") + (2).to_bytes(4, "big") + (1).to_bytes(4, "big")
mixed_data = packed("1110010" + "1110011" + "00001" + "10" + "00" + "01000")
mixed_data += arithmetic + packed("111111" + "00010" + "00010")
mixed_dictionary = segment(17, 0, 3,
                           mixed_header + mixed_data, [0, 2], retain_current=True)
for symbol_id in [0, 1]:
    mixed_text = segment(18, 7, 3,
                         text_header + pair_lengths +
                         packed("00" + "000000000" + str(symbol_id) + "01"), [17])
    save_reference(f"huffman-mixed-export-pair-{symbol_id}", export_globals,
                   page + mixed_dictionary + mixed_text, 6, 6,
                   f"Annex H segments 0/2 provide three symbols; a Huffman refinement dictionary adds one and B.1 runs 2,2 export referred ID 2 then new ID 3; text renders exported ID {symbol_id}; Poppler pixels")
for symbol_id in [0, 1]:
    pair_text = segment(18, 7, 3,
                        text_header + pair_lengths +
                        packed("00" + "000000000" + str(symbol_id) + "01"), [17])
    save_reference(f"huffman-export-pair-{symbol_id}", export_globals,
                   page + pair_dictionary + pair_text, 6, 6,
                   f"Annex H symbols 0/1 exported in order via B.1 runs 0,2,1; two-symbol Huffman text renders exported ID {symbol_id}; Poppler pixels")

# The four-byte and three-byte MQ streams below were generated by the ITU 2018
# sample MQ encoder (MQ_codec.cpp SHA-256
# 2d791097946adbfd3dbc210ed9a0055a9d8367c2a9db7626959b32105c0054f0).
# The encoder reproduces the Annex H.2 control stream exactly. IAEX contexts
# start at 12*512; integer codewords for runs 0, 1, 2 are 0000, 0001, 0010.
# These import-only dictionaries isolate IAEX from bitmap arithmetic coding.
arith_at = bytes([3, 255, 253, 255, 2, 254, 254, 254])
arith_header = bytes(2) + arith_at + (2).to_bytes(4, "big") + bytes(4)
for case, symbol_id, mq_hex, runs in [
    (0, 0, "a23fffac", "0,2,1"),
    (1, 1, "a23fffac", "0,2,1"),
    (2, 1, "8dffac", "1,2"),
]:
    arith_dictionary = segment(17, 0, 3, arith_header + bytes.fromhex(mq_hex),
                               [0, 2], retain_current=True)
    arith_text = segment(18, 7, 3,
                         text_header + pair_lengths +
                         packed("00" + "000000000" + str(symbol_id) + "01"), [17])
    name = f"arithmetic-export-pair-{case}"
    save_reference(name, export_globals, page + arith_dictionary + arith_text,
                   6, 6,
                   f"Annex H imported symbols; IAEX runs {runs} encoded by ITU 2018 MQ encoder calibrated against H.2; text renders exported ID {symbol_id}; Poppler pixels")
    manifest["fixtures"][name]["mq_hex"] = mq_hex
    manifest["fixtures"][name]["mq_reference_source_sha256"] = "2d791097946adbfd3dbc210ed9a0055a9d8367c2a9db7626959b32105c0054f0"

# IADH=1, IADW=1, bitmap pixel=1, IADW=0, bitmap pixel=0, IADW=OOB,
# IAEX runs 0,2. The same calibrated ITU MQ encoder emits 943a64bfffac.
# This checks two newly generated 1x1 bitmaps and their export order.
new_symbol_mq = "943a64bfffac"
new_symbol_header = bytes(2) + arith_at + (2).to_bytes(4, "big") * 2
new_symbol_dictionary = segment(17, 0, 3,
                                new_symbol_header + bytes.fromhex(new_symbol_mq),
                                retain_current=True)
for symbol_id in [0, 1]:
    new_symbol_text = segment(18, 7, 3,
                              text_header + pair_lengths +
                              packed("00" + "000000000" + str(symbol_id) + "01"), [17])
    name = f"arithmetic-new-symbol-pair-{symbol_id}"
    save_reference(name, b"", page + new_symbol_dictionary + new_symbol_text,
                   6, 6,
                   f"Two new arithmetic 1x1 symbols (black then white), IAEX runs 0,2 from ITU 2018 MQ encoder calibrated against H.2; text renders ID {symbol_id}; Poppler pixels")
    manifest["fixtures"][name]["mq_hex"] = new_symbol_mq
    manifest["fixtures"][name]["mq_reference_source_sha256"] = "2d791097946adbfd3dbc210ed9a0055a9d8367c2a9db7626959b32105c0054f0"

# The two 1x1 symbols exercise only generic context zero, so the calibrated
# MQ payload is valid with template 3 and its single AT pixel as well.
template3_header = (0x0c00).to_bytes(2, "big") + bytes([2, 255]) + (2).to_bytes(4, "big") * 2
template3_dictionary = segment(17, 0, 3,
                               template3_header + bytes.fromhex(new_symbol_mq),
                               retain_current=True)
for symbol_id in [0, 1]:
    template3_text = segment(18, 7, 3,
                             text_header + pair_lengths +
                             packed("00" + "000000000" + str(symbol_id) + "01"), [17])
    name = f"arithmetic-template3-symbol-pair-{symbol_id}"
    save_reference(name, b"", page + template3_dictionary + template3_text,
                   6, 6,
                   f"ITU 2018 MQ stream for two 1x1 symbols (black, white), all generic context zero; template 3 AT=(2,-1); text renders ID {symbol_id}; Poppler pixels")
    manifest["fixtures"][name]["mq_hex"] = new_symbol_mq
    manifest["fixtures"][name]["mq_reference_source_sha256"] = "2d791097946adbfd3dbc210ed9a0055a9d8367c2a9db7626959b32105c0054f0"

# Two height classes: IADH=1/IADW=1/black pixel/IADW=OOB, then
# IADH=1/IADW=1/white pixel/black pixel/IADW=OOB; IAEX=0,2.
# Both pixels in the second 1x2 symbol use zero generic context because its
# first row is white. The calibrated ITU encoder emits 93fb082fffac.
height_class_mq = "93fb082fffac"
height_class_dictionary = segment(17, 0, 3,
                                  new_symbol_header + bytes.fromhex(height_class_mq),
                                  retain_current=True)
for symbol_id in [0, 1]:
    height_class_text = segment(18, 7, 3,
                                text_header + pair_lengths +
                                packed("00" + "000000000" + str(symbol_id) + "01"), [17])
    name = f"arithmetic-height-classes-{symbol_id}"
    save_reference(name, b"", page + height_class_dictionary + height_class_text,
                   6, 6,
                   f"Two arithmetic height classes: 1x1 black and 1x2 white/black; IAEX runs 0,2 from ITU 2018 MQ encoder calibrated against H.2; text renders ID {symbol_id}; Poppler pixels")
    manifest["fixtures"][name]["mq_hex"] = height_class_mq
    manifest["fixtures"][name]["mq_reference_source_sha256"] = "2d791097946adbfd3dbc210ed9a0055a9d8367c2a9db7626959b32105c0054f0"

# Annex H segment 9 is an arithmetic dictionary with two new symbols and
# generic template 2 (AT=2,-1). Render each exported symbol independently.
arithmetic_annex_globals = bytearray(segments[9][0])
arithmetic_annex_globals[segments[9][1]] = 0
for symbol_id in [0, 1]:
    annex_text = segment(18, 7, 3,
                         text_header + pair_lengths +
                         packed("00" + "000000000" + str(symbol_id) + "01"), [9])
    save_reference(f"arithmetic-annex-h-symbol-{symbol_id}", arithmetic_annex_globals,
                   page + annex_text, 6, 6,
                   f"Annex H segment 9 arithmetic symbol dictionary, template 2 AT=(2,-1); Huffman text renders exported symbol ID {symbol_id}; Poppler pixels")

# A custom Huffman dictionary with one height class: DW=2 twice yields
# symbols 2x1 and 4x1. The raw collective bitmap 100100 splits as 10|0100.
raw_pair_globals = bytearray((root / "custom-dictionary-mmr-globals.jb2").read_bytes())
raw_pair_globals[68] = 0x47
raw_pair_globals.pop(71)
raw_pair_globals[77] = 0x3d
raw_pair_globals[72:76] = (19).to_bytes(4, "big")
raw_pair_globals[91] = 0x80
del raw_pair_globals[92:96]
raw_pair_globals[78:82] = (2).to_bytes(4, "big")
raw_pair_globals[82:86] = (2).to_bytes(4, "big")
raw_pair_globals[90] = 0x10
raw_pair_globals.insert(91, 0)
raw_pair_globals[92] = 0x90
raw_pair_globals[94] = 0x80
for symbol_id in [0, 1]:
    raw_pair_text = segment(18, 7, 3,
                            text_header + pair_lengths +
                            packed("00" + "000000000" + str(symbol_id) + "01"), [4])
    save_reference(f"huffman-raw-collective-pair-{symbol_id}", raw_pair_globals,
                   page + raw_pair_text, 6, 6,
                   f"Independently assembled T.88 custom Huffman tables, BMSIZE=0 raw collective bitmap 10|0100 (2x1,4x1); text renders exported symbol ID {symbol_id}; Poppler pixels")

# The same two-symbol collective bitmap encoded as Group 4 by libtiff. The
# custom BMSIZE table encodes the seven-byte strip length instead of five.
mmr_pair_globals = bytearray((root / "custom-dictionary-mmr-globals.jb2").read_bytes())
mmr_pair_globals[36] = 7
mmr_pair_globals[40] = 8
mmr_pair_globals[73:77] = (24).to_bytes(4, "big")
mmr_pair_globals[79:83] = (2).to_bytes(4, "big")
mmr_pair_globals[83:87] = (2).to_bytes(4, "big")
mmr_payload = (root / "huffman-collective-pair.mmr").read_bytes()
assert len(mmr_payload) == 7
mmr_pair_globals[87:] = bytes.fromhex("8000000010") + mmr_payload + bytes.fromhex("0080")
assert len(mmr_pair_globals) == 101
for symbol_id in [0, 1]:
    mmr_pair_text = segment(18, 7, 3,
                            text_header + pair_lengths +
                            packed("00" + "000000000" + str(symbol_id) + "01"), [4])
    save_reference(f"huffman-mmr-collective-pair-{symbol_id}", mmr_pair_globals,
                   page + mmr_pair_text, 6, 6,
                   f"Independently assembled T.88 custom Huffman dictionary with libtiff Group 4 6x1 collective bitmap 10|0100 (2x1,4x1); text renders exported symbol ID {symbol_id}; Poppler pixels")

# Two height classes in one raw Huffman dictionary: DH=1 each time, DW=2,
# one symbol per class, giving 2x1 (10) and 2x2 (10/01) bitmaps.
height_pair_globals = bytearray(raw_pair_globals)
height_pair_globals[72:76] = (25).to_bytes(4, "big")
height_pair_globals[86:] = bytes.fromhex(
    "800000002080" + "80000000208040" + "0080"
)
assert len(height_pair_globals) == 101
for symbol_id in [0, 1]:
    height_pair_text = segment(18, 7, 3,
                               text_header + pair_lengths +
                               packed("00" + "000000000" + str(symbol_id) + "01"), [4])
    save_reference(f"huffman-raw-height-classes-{symbol_id}", height_pair_globals,
                   page + height_pair_text, 6, 6,
                   f"Independently assembled T.88 custom Huffman dictionary, two height classes 1 and 2, raw 2x1 and 2x2 bitmaps; text renders exported symbol ID {symbol_id}; Poppler pixels")

manifest["poppler"] = subprocess.run(["pdfimages", "-v"], capture_output=True, text=True).stderr
(root / "provenance.json").write_text(json.dumps(manifest, indent=2) + "\n")
