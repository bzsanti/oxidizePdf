"""Create a two-page PDF whose JBIG2 images share one globals stream.

Usage: python3 generate_jbig2_pdf_shared_globals_oracle.py OUTPUT.pdf [--predictor-globals] [--indirect-global-filter] [--mixed-image-filters] [--cyclic-globals]
Writes adjacent -globals.jb2, -page1.jb2 and -page2.jb2 streams.
The expected PDF samples are page 1: bf, page 2: 5f bf.
"""

from pathlib import Path
import sys
import zlib

from generate_jbig2_two_page_oracle import header, halftone_region, page_info


def segment(number: int, kind: int, page: int, body: bytes, reference: int | None = None) -> bytes:
    return header(number, kind, page, len(body), reference) + body


def stream_object(data: bytes, extra: bytes = b"") -> bytes:
    return (
        b"<< /Length "
        + str(len(data)).encode()
        + extra
        + b" >>\nstream\n"
        + data
        + b"\nendstream"
    )


def make_pdf(
    globals_data: bytes,
    first: bytes,
    second: bytes,
    predictor_globals: bool = False,
    indirect_global_filter: bool = False,
    mixed_image_filters: bool = False,
    cyclic_globals: bool = False,
) -> bytes:
    images = [(2, 1, first), (3, 2, second)]
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R 6 0 R] /Count 2 >>",
    ]
    for (width, height, data), image_number, content_number in zip(
        images, (4, 7), (5, 8)
    ):
        objects.append(
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 "
            + str(width).encode()
            + b" "
            + str(height).encode()
            + b"] /Resources << /XObject << /Im "
            + str(image_number).encode()
            + b" 0 R >> >> /Contents "
            + str(content_number).encode()
            + b" 0 R >>"
        )
        if mixed_image_filters:
            if image_number == 4:
                data = data.hex().encode() + b">"
                filter_value = b"[/ASCIIHexDecode /JBIG2Decode]"
            else:
                data = zlib.compress(data)
                filter_value = b"[/FlateDecode /JBIG2Decode]"
            decode_parms = b"[null << /JBIG2Globals 9 0 R >>]"
        else:
            filter_value = b"/JBIG2Decode"
            decode_parms = b"<< /JBIG2Globals 9 0 R >>"
        image_dict = (
            b" /Type /XObject /Subtype /Image /Width "
            + str(width).encode()
            + b" /Height "
            + str(height).encode()
            + b" /BitsPerComponent 1 /ColorSpace /DeviceGray"
            b" /Filter " + filter_value + b" /DecodeParms " + decode_parms
        )
        objects.append(stream_object(data, image_dict))
        content = f"q {width} 0 0 {height} 0 0 cm /Im Do Q\n".encode()
        objects.append(stream_object(content))
    if cyclic_globals:
        objects.extend([b"10 0 R", b"9 0 R"])
    elif predictor_globals:
        encoded = zlib.compress(b"\x00" + globals_data)
        filter_value = b"11 0 R" if indirect_global_filter else b"/FlateDecode"
        objects.append(
            stream_object(
                encoded, b" /Filter " + filter_value + b" /DecodeParms 10 0 R"
            )
        )
        objects.append(
            b"<< /Predictor 15 /Columns "
            + str(len(globals_data)).encode()
            + b" /Colors 1 /BitsPerComponent 8 >>"
        )
        if indirect_global_filter:
            objects.append(b"/FlateDecode")
    else:
        objects.append(stream_object(globals_data))
    pdf = bytearray(b"%PDF-1.4\n%\x80\x80\x80\x80\n")
    offsets = [0]
    for number, body in enumerate(objects, 1):
        offsets.append(len(pdf))
        pdf.extend(f"{number} 0 obj\n".encode() + body + b"\nendobj\n")
    xref = len(pdf)
    pdf.extend(f"xref\n0 {len(offsets)}\n".encode())
    pdf.extend(b"0000000000 65535 f \n")
    for offset in offsets[1:]:
        pdf.extend(f"{offset:010d} 00000 n \n".encode())
    pdf.extend(
        b"trailer\n<< /Size "
        + str(len(offsets)).encode()
        + b" /Root 1 0 R >>\nstartxref\n"
        + str(xref).encode()
        + b"\n%%EOF\n"
    )
    return bytes(pdf)


def main() -> None:
    flags = sys.argv[2:]
    if (
        len(sys.argv) not in (2, 3, 4, 5, 6)
        or not sys.argv[1].endswith(".pdf")
        or len(flags) != len(set(flags))
        or set(flags) - {"--predictor-globals", "--indirect-global-filter", "--mixed-image-filters", "--cyclic-globals"}
        or ("--indirect-global-filter" in flags and "--predictor-globals" not in flags)
        or ("--cyclic-globals" in flags and set(flags) != {"--cyclic-globals"})
    ):
        raise SystemExit(
            "usage: generate_jbig2_pdf_shared_globals_oracle.py OUTPUT.pdf [--predictor-globals] [--indirect-global-filter] [--mixed-image-filters] [--cyclic-globals]"
        )
    source = Path(__file__).parent
    mmr_first = (source / "mmr-halftone-plane-2x1.mmr").read_bytes()
    mmr_second = (source / "mmr-halftone-grid-3x2.mmr").read_bytes()
    patterns = bytes([1, 1, 1]) + (1).to_bytes(4, "big") + mmr_first
    globals_data = segment(0, 16, 0, patterns)
    first = segment(1, 48, 1, page_info(2, 1)) + segment(
        2, 23, 1, halftone_region(2, 1, mmr_first), 0
    )
    second = segment(4, 48, 1, page_info(3, 2)) + segment(
        5, 23, 1, halftone_region(3, 2, mmr_second), 0
    )
    output = Path(sys.argv[1])
    output.write_bytes(
        make_pdf(
            globals_data,
            first,
            second,
            "--predictor-globals" in flags,
            "--indirect-global-filter" in flags,
            "--mixed-image-filters" in flags,
            "--cyclic-globals" in flags,
        )
    )
    for label, data in [("globals", globals_data), ("page1", first), ("page2", second)]:
        output.with_name(f"{output.stem}-{label}.jb2").write_bytes(data)


if __name__ == "__main__":
    main()
