"""Build 12x12 generic refinement region oracles for both T.88 templates.

The terminated arithmetic bytes are from the ITU sample encoder stream used
by generate_reference.py. The three streams exercise page-reference type 42,
intermediate type 40 followed by type 42, and lossless type 43. The pixel
oracles come from Poppler, independently of oxidize-pdf. A second-pass
variant exercises a non-default adaptive template. Poppler's TPGRON path
does not follow the row-level procedure in T.88, so it is not used as an
oracle for prediction. The two-pass page-reference oracle is rendered at the
origin and translated to an interior position. Poppler's REPLACE combination
retains old bits when a shifted region ends on a byte boundary, so its direct
render of the shifted two-pass variant is not an oracle. The edge variant uses
one pass to exercise composition clipping. A second edge pass uses a libtiff
MMR encoding of the clipped first-pass page slice at the origin; jbig2dec
decodes the independent page-reference pair.

Run from any directory: python3 generate_jbig2_refinement_region_oracle.py
Requires pdfimages, qpdf and jbig2dec 0.20. JBIG2DEC can name its executable.
The checked-in MMR reference strip is reused when regenerating the PDF, JB2
and sample files.
"""

import os
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parent

def segment(n, k, body, refs=()):
    retention = len(refs) << 5 | (1 << (len(refs) + 1)) - 1
    return n.to_bytes(4, 'big') + bytes([k, retention]) + bytes(refs) + bytes([1]) + len(body).to_bytes(4, 'big') + body

def make_pdf(data, size):
    w, h = size
    content = f'q {w} 0 0 {h} 0 0 cm /Im0 Do Q\n'.encode()
    objects = [
        b'<< /Type /Catalog /Pages 2 0 R >>',
        b'<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
        f'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>'.encode(),
        f'<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /BitsPerComponent 1 /ColorSpace /DeviceGray /Filter /JBIG2Decode /Length {len(data)} >>\nstream\n'.encode() + data + b'\nendstream',
        f'<< /Length {len(content)} >>\nstream\n'.encode() + content + b'endstream',
    ]
    pdf = bytearray(b'%PDF-1.4\n%\x80\x80\x80\x80\n')
    offsets = [0]
    for n, obj in enumerate(objects, 1):
        offsets.append(len(pdf))
        pdf.extend(f'{n} 0 obj\n'.encode() + obj + b'\nendobj\n')
    xref = len(pdf)
    pdf.extend(f'xref\n0 {len(offsets)}\n0000000000 65535 f \n'.encode())
    for offset in offsets[1:]:
        pdf.extend(f'{offset:010d} 00000 n \n'.encode())
    pdf.extend(b'trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n' + str(xref).encode() + b'\n%%EOF\n')
    return pdf

def render_case(name, data, size):
    page_width, page_height = size
    page = ROOT / f'{name}-page.jb2'
    pdf = ROOT / f'{name}-subset.pdf'
    page.write_bytes(data)
    pdf.write_bytes(make_pdf(data, size))
    syntax = subprocess.run(['qpdf', '--check', str(pdf)], check=True, capture_output=True)
    if b'No syntax or stream encoding errors' not in syntax.stdout:
        raise RuntimeError(syntax.stdout.decode() + syntax.stderr.decode())
    with tempfile.TemporaryDirectory() as temporary:
        prefix = str(Path(temporary) / 'oracle')
        result = subprocess.run(['pdfimages', str(pdf), prefix], check=True, capture_output=True)
        if result.stderr:
            raise RuntimeError(result.stderr.decode())
        pbm = Path(prefix + '-000.pbm').read_bytes()
        header = f'P4\n{page_width} {page_height}\n'.encode()
        if not pbm.startswith(header):
            raise RuntimeError('unexpected Poppler bitmap dimensions')
        samples = pbm[len(header):]
        if len(samples) != (page_width + 7) // 8 * page_height:
            raise RuntimeError('unexpected Poppler bitmap length')
        return samples

for template in (0, 1):
    w = h = 12
    page_info = w.to_bytes(4,'big') + h.to_bytes(4,'big') + bytes(8) + bytes([0x62,0,0])
    region = w.to_bytes(4,'big') + h.to_bytes(4,'big') + bytes(8) + bytes([4])
    refinement = region + bytes([template]) + (bytes.fromhex('ffffffff') if template == 0 else b'') + bytes.fromhex('010203040506ffac')
    data = segment(0,48,page_info) + segment(1,42,refinement)
    generic = region + bytes([1]) + bytes.fromhex('fff0')
    cases = {
        'page': data,
        'chain': segment(0, 48, page_info)
        + segment(1, 36, generic)
        + segment(2, 40, refinement, (1,))
        + segment(3, 42, refinement, (2,)),
        'lossless': segment(0, 48, page_info[:-3] + bytes([0x63, 0, 0]))
        + segment(1, 36, generic)
        + segment(2, 43, refinement, (1,)),
    }
    if template == 0:
        adaptive = region + bytes([0, 0xfe, 0xff, 1, 0]) + bytes.fromhex('010203040506ffac')
        cases['adaptive'] = segment(0, 48, page_info) + segment(1, 36, generic) + segment(2, 40, refinement, (1,)) + segment(3, 42, adaptive, (2,))
    striped_info = w.to_bytes(4, 'big') + (0xffffffff).to_bytes(4, 'big') + bytes(8) + bytes([0x62, 0x80, 12])
    second_region = w.to_bytes(4, 'big') + h.to_bytes(4, 'big') + (0).to_bytes(4, 'big') + (12).to_bytes(4, 'big') + bytes([4])
    second_refinement = second_region + bytes([template]) + (bytes.fromhex('ffffffff') if template == 0 else b'') + bytes.fromhex('010203040506ffac')
    cases['stripes'] = segment(0, 48, striped_info) + segment(1, 42, refinement) + segment(2, 50, (11).to_bytes(4, 'big')) + segment(3, 42, second_refinement) + segment(4, 50, (23).to_bytes(4, 'big'))
    for variant, x, y in [('origin', 0, 0), ('interior', 4, 3), ('edge', 18, 19)]:
        shifted_page_info = (24).to_bytes(4, 'big') * 2 + bytes(8) + bytes([0x62, 0, 0])
        shifted_region = (12).to_bytes(4, 'big') * 2 + x.to_bytes(4, 'big') + y.to_bytes(4, 'big') + bytes([4])
        shifted_refinement = shifted_region + bytes([template]) + (bytes.fromhex('ffffffff') if template == 0 else b'') + bytes.fromhex('010203040506ffac')
        cases[variant] = segment(0, 48, shifted_page_info) + segment(1, 42, shifted_refinement)
        if variant != 'edge':
            cases[variant] += segment(2, 42, shifted_refinement)
    for variant, data in cases.items():
        page_width = 24 if variant in ('origin', 'interior', 'edge') else 12
        page_height = 24 if variant in ('origin', 'interior', 'edge', 'stripes') else 12
        name = f'generic-refinement-{variant}-template-{template}'
        samples = render_case(name, data, (page_width, page_height))
        if variant == 'interior':
            origin = (ROOT / f'generic-refinement-origin-template-{template}-samples.bin').read_bytes()
            translated = bytearray(len(samples))
            for row in range(12):
                for col in range(12):
                    source = origin[row * 3 + col // 8] >> (7 - col % 8) & 1
                    translated[(row + 3) * 3 + (col + 4) // 8] |= source << (7 - (col + 4) % 8)
            samples = bytes(translated)
        (ROOT / f'{name}-samples.bin').write_bytes(samples)

    edge = (ROOT / f'generic-refinement-edge-template-{template}-samples.bin').read_bytes()
    clipped_reference = bytearray(24)
    for row in range(5):
        for col in range(6):
            source = edge[(row + 19) * 3 + (col + 18) // 8] >> (7 - (col + 18) % 8) & 1
            clipped_reference[row * 2 + col // 8] |= source << (7 - col % 8)
    reference_name = f'generic-refinement-edge-reference-template-{template}'
    reference_source = ROOT / f'{reference_name}-reference.bin'
    if reference_source.read_bytes() != clipped_reference:
        raise RuntimeError('checked-in MMR reference no longer matches clipped page')
    checked_page = (ROOT / f'{reference_name}-page.jb2').read_bytes()
    page_info_segment = segment(0, 48, page_info)
    mmr_header = checked_page[len(page_info_segment):len(page_info_segment) + 11]
    if len(mmr_header) != 11 or mmr_header[:7] != bytes.fromhex('00000001260101'):
        raise RuntimeError('unexpected checked-in MMR reference header')
    mmr_body_size = int.from_bytes(mmr_header[7:11], 'big')
    mmr_body_start = len(page_info_segment) + 11
    mmr_body = checked_page[mmr_body_start:mmr_body_start + mmr_body_size]
    if not mmr_body.startswith(region + bytes([1])):
        raise RuntimeError('unexpected checked-in MMR reference geometry')
    mmr = mmr_body[len(region) + 1:]
    reference_data = page_info_segment + segment(1, 38, region + bytes([1]) + mmr) + segment(2, 42, refinement)
    poppler_samples = render_case(reference_name, reference_data, (12, 12))
    with tempfile.TemporaryDirectory() as temporary:
        temporary = Path(temporary)
        standalone = temporary / 'reference.jb2'
        pbm = temporary / 'reference.pbm'
        standalone.write_bytes(bytes.fromhex('974a42320d0a1a0a0100000001') + reference_data + segment(3, 49, b'') + segment(4, 51, b''))
        subprocess.run([os.environ.get('JBIG2DEC', 'jbig2dec'), '-t', 'pbm', '-o', str(pbm), str(standalone)], check=True, capture_output=True)
        data = pbm.read_bytes()
        if not data.startswith(b'P4\n12 12\n') or len(data) != 33:
            raise RuntimeError('unexpected jbig2dec bitmap dimensions')
        reference_samples = data[9:]
    if poppler_samples[:10] != reference_samples[:10]:
        raise RuntimeError('visible rows differ between Poppler and jbig2dec')
    (ROOT / f'{reference_name}-reference.bin').write_bytes(clipped_reference)
    (ROOT / f'{reference_name}-samples.bin').write_bytes(reference_samples)

    edge_region = (12).to_bytes(4, 'big') * 2 + (18).to_bytes(4, 'big') + (19).to_bytes(4, 'big') + bytes([4])
    edge_refinement = edge_region + bytes([template]) + (bytes.fromhex('ffffffff') if template == 0 else b'') + bytes.fromhex('010203040506ffac')
    edge_data = cases['edge'] + segment(2, 42, edge_refinement)
    double_name = f'generic-refinement-edge-double-template-{template}'
    render_case(double_name, edge_data, (24, 24))
    clipped_result = bytearray(72)
    for row in range(5):
        for col in range(6):
            source = reference_samples[row * 2 + col // 8] >> (7 - col % 8) & 1
            clipped_result[(row + 19) * 3 + (col + 18) // 8] |= source << (7 - (col + 18) % 8)
    (ROOT / f'{double_name}-samples.bin').write_bytes(clipped_result)
