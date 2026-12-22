use flate2::read::ZlibDecoder;
use std::fs;
use std::io::Read;

fn main() {
    // Read the problematic PDF
    let pdf_path = "test-pdfs/Cold_Email_Hacks.pdf";
    let pdf_data = fs::read(pdf_path).expect("Failed to read the PDF");

    // Find the XRef stream at offset 0x44acc (281,292)
    let xref_offset = 0x44acc;
    let xref_data = &pdf_data[xref_offset..];

    if let Some(stream_start) = find_stream_start(xref_data) {
        if let Some(stream_end) = find_stream_end(&xref_data[stream_start..]) {
            let stream_data = &xref_data[stream_start..stream_start + stream_end];

            // Decode with standard zlib
            if let Ok(decoded) = try_standard_zlib_decode(stream_data) {
                println!("Stream decoded successfully: {} bytes", decoded.len());

                // Convert to a string to see whether it is text
                if let Ok(text) = String::from_utf8(decoded.clone()) {
                    println!("\n🎉 THE STREAM IS READABLE TEXT:");
                    println!("{}", &text[..std::cmp::min(500, text.len())]);
                    if text.len() > 500 {
                        println!("\n[...truncated, total {} chars]", text.len());
                        println!("\nLast 200 chars:");
                        println!("{}", &text[text.len().saturating_sub(200)..]);
                    }
                } else {
                    println!("\n🔍 The stream contains binary data:");
                    analyze_binary_data(&decoded);
                }

                // Analyze to understand why oxidize-pdf fails with Predictor 12
                analyze_predictor_issue(&decoded);
            }
        }
    }
}

fn analyze_binary_data(data: &[u8]) {
    println!("First 100 bytes as hex:");
    for (i, chunk) in data[..std::cmp::min(100, data.len())]
        .chunks(16)
        .enumerate()
    {
        print!("{:04x}: ", i * 16);
        for &byte in chunk {
            print!("{:02x} ", byte);
        }
        print!(" | ");
        for &byte in chunk {
            if byte.is_ascii_graphic() || byte == b' ' {
                print!("{}", byte as char);
            } else {
                print!(".");
            }
        }
        println!();
    }
}

fn analyze_predictor_issue(data: &[u8]) {
    println!("\n--- Analysis of the Predictor 12 problem ---");

    // This stream was successfully decoded with standard zlib
    // The problem must be that oxidize-pdf tries to apply the predictor AFTER
    // decompression, but this stream may not use a predictor at all.

    println!("✅ The zlib stream decodes perfectly");
    println!("❌ But oxidize-pdf fails with 'All FlateDecode strategies failed'");

    // Check whether it contains the expected XRef object
    if let Ok(text) = String::from_utf8(data.to_vec()) {
        if text.contains("obj") || text.contains("xref") || text.contains("trailer") {
            println!("🔍 The stream contains typical PDF object definitions");
        } else {
            println!("🤔 The stream does not seem to contain standard PDF objects");
        }
    }

    // The problem could be:
    // 1. oxidize-pdf assumes it must ALWAYS apply the predictor when specified
    // 2. But this specific stream may be mislabeled or may not really use a predictor
    // 3. Or the Predictor 12 parameter is being misinterpreted

    println!("\n🔍 Problem hypothesis:");
    println!("1. The stream decodes perfectly with standard zlib");
    println!("2. oxidize-pdf sees 'Predictor 12' in the stream dictionary");
    println!("3. oxidize-pdf tries to apply the PNG predictor AFTER decompression");
    println!("4. But this stream does NOT use a predictor, or uses a different configuration");
    println!("5. That is why the predictor post-processing fails");
}

fn find_stream_start(data: &[u8]) -> Option<usize> {
    let stream_marker = b"stream";
    for i in 0..data.len().saturating_sub(stream_marker.len()) {
        if &data[i..i + stream_marker.len()] == stream_marker {
            let mut pos = i + stream_marker.len();
            if pos < data.len() && data[pos] == b'\r' {
                pos += 1;
            }
            if pos < data.len() && data[pos] == b'\n' {
                return Some(pos + 1);
            }
        }
    }
    None
}

fn find_stream_end(data: &[u8]) -> Option<usize> {
    let endstream_marker = b"endstream";
    (0..data.len().saturating_sub(endstream_marker.len()))
        .find(|&i| &data[i..i + endstream_marker.len()] == endstream_marker)
}

fn try_standard_zlib_decode(data: &[u8]) -> Result<Vec<u8>, std::io::Error> {
    let mut decoder = ZlibDecoder::new(data);
    let mut result = Vec::new();
    decoder.read_to_end(&mut result)?;
    Ok(result)
}
