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
one pass to exercise composition clipping.

Run from any directory: python3 generate_jbig2_refinement_region_oracle.py
Requires pdfimages and qpdf. The checked-in PDF, JB2 and sample files are
regenerated together.
"""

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
    for variant, x, y in [('origin', 0, 0), ('interior', 4, 3), ('edge', 18, 19)]:
        shifted_page_info = (24).to_bytes(4, 'big') * 2 + bytes(8) + bytes([0x62, 0, 0])
        shifted_region = (12).to_bytes(4, 'big') * 2 + x.to_bytes(4, 'big') + y.to_bytes(4, 'big') + bytes([4])
        shifted_refinement = shifted_region + bytes([template]) + (bytes.fromhex('ffffffff') if template == 0 else b'') + bytes.fromhex('010203040506ffac')
        cases[variant] = segment(0, 48, shifted_page_info) + segment(1, 42, shifted_refinement)
        if variant != 'edge':
            cases[variant] += segment(2, 42, shifted_refinement)
    for variant, data in cases.items():
        page_width = page_height = 24 if variant in ('origin', 'interior', 'edge') else 12
        name = f'generic-refinement-{variant}-template-{template}'
        page = ROOT / f'{name}-page.jb2'
        pdf = ROOT / f'{name}-subset.pdf'
        page.write_bytes(data)
        pdf.write_bytes(make_pdf(data,(page_width,page_height)))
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
            if variant == 'interior':
                origin = (ROOT / f'generic-refinement-origin-template-{template}-samples.bin').read_bytes()
                translated = bytearray(len(samples))
                for row in range(12):
                    for col in range(12):
                        source = origin[row * 3 + col // 8] >> (7 - col % 8) & 1
                        translated[(row + 3) * 3 + (col + 4) // 8] |= source << (7 - (col + 4) % 8)
                samples = bytes(translated)
            (ROOT / f'{name}-samples.bin').write_bytes(samples)
