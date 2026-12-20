use flate2::read::ZlibDecoder;
use std::fs;
use std::io::Read;

fn main() {
    // Read the problematic PDF
    let pdf_path = "test-pdfs/Cold_Email_Hacks.pdf";
    let pdf_data = fs::read(pdf_path).expect("Failed to read the PDF");

    // Find the XRef stream at offset 0x44acc (281,292)
    let xref_offset = 0x44acc;
    if pdf_data.len() <= xref_offset {
        println!(
            "ERROR: PDF too small to contain XRef at offset {}",
            xref_offset
        );
        return;
    }

    // Read from the offset until the stream is found
    let xref_data = &pdf_data[xref_offset..];
    println!(
        "Looking for the XRef stream at offset 0x{:x} ({})",
        xref_offset, xref_offset
    );

    // Show the object context
    let context = &xref_data[..std::cmp::min(200, xref_data.len())];
    println!("Object context (first 200 bytes):");
    for (i, chunk) in context.chunks(16).enumerate() {
        print!("{:04x}: ", i * 16);
        for &byte in chunk {
            if byte.is_ascii_graphic() || byte == b' ' {
                print!("{} ", byte as char);
            } else {
                print!("{:02x} ", byte);
            }
        }
        println!();
    }

    // Find the start of the stream after the "stream" line
    if let Some(stream_start) = find_stream_start(xref_data) {
        println!(
            "\n✅ Found start of stream at relative offset: {}",
            stream_start
        );

        // Find the end of the stream
        if let Some(stream_end) = find_stream_end(&xref_data[stream_start..]) {
            println!(
                "✅ Found end of stream at relative offset: {}",
                stream_start + stream_end
            );

            let stream_data = &xref_data[stream_start..stream_start + stream_end];
            println!("Compressed stream size: {} bytes", stream_data.len());

            // Show the first bytes of the stream
            println!(
                "First 20 bytes of the stream: {:02x?}",
                &stream_data[..std::cmp::min(20, stream_data.len())]
            );

            // Try decoding with standard zlib
            println!("\n--- Trying standard zlib decoding ---");
            match try_standard_zlib_decode(stream_data) {
                Ok(decoded) => {
                    println!(
                        "✅ Standard zlib SUCCESS! Decoded size: {} bytes",
                        decoded.len()
                    );
                    println!(
                        "First 50 decoded bytes: {:02x?}",
                        &decoded[..std::cmp::min(50, decoded.len())]
                    );

                    // Analyze whether it has the expected XRef stream format
                    analyze_xref_stream(&decoded);
                }
                Err(e) => println!("❌ Standard zlib failed: {}", e),
            }

            // Try raw deflate decoding
            println!("\n--- Trying raw deflate decoding ---");
            match try_raw_deflate_decode(stream_data) {
                Ok(decoded) => {
                    println!(
                        "✅ Raw deflate SUCCESS! Decoded size: {} bytes",
                        decoded.len()
                    );
                    println!(
                        "First 50 decoded bytes: {:02x?}",
                        &decoded[..std::cmp::min(50, decoded.len())]
                    );
                }
                Err(e) => println!("❌ Raw deflate failed: {}", e),
            }
        } else {
            println!("❌ ERROR: Could not find the end of the stream (endstream)");
        }
    } else {
        println!("❌ ERROR: Could not find the start of the stream");
    }
}

fn find_stream_start(data: &[u8]) -> Option<usize> {
    // Look for "stream\n" or "stream\r\n"
    let stream_marker = b"stream";

    for i in 0..data.len().saturating_sub(stream_marker.len()) {
        if &data[i..i + stream_marker.len()] == stream_marker {
            // Verify that a \n or \r\n follows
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
    // Look for "endstream"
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

fn try_raw_deflate_decode(data: &[u8]) -> Result<Vec<u8>, std::io::Error> {
    use flate2::read::DeflateDecoder;
    let mut decoder = DeflateDecoder::new(data);
    let mut result = Vec::new();
    decoder.read_to_end(&mut result)?;
    Ok(result)
}

fn analyze_xref_stream(data: &[u8]) {
    println!("\n--- Analysis of the decoded XRef stream ---");

    if data.len() < 10 {
        println!("Stream too small to be a valid XRef");
        return;
    }

    println!("Total size: {} bytes", data.len());

    // XRef streams with Predictor 12 have a row structure
    // Try to detect the predictor pattern by analyzing possible row sizes
    for row_size in [5, 6, 7, 8, 9, 10, 11, 12, 15, 20] {
        if data.len().is_multiple_of(row_size) {
            println!(
                "\n🔍 Trying row size: {} (total {} rows)",
                row_size,
                data.len() / row_size
            );

            let mut predictor_counts = std::collections::HashMap::new();
            let num_rows = std::cmp::min(data.len() / row_size, 20); // Only analyze the first 20 rows

            for row in 0..num_rows {
                let predictor_byte = data[row * row_size];
                *predictor_counts.entry(predictor_byte).or_insert(0) += 1;
            }

            println!("  Predictor bytes found: {:?}", predictor_counts);

            // Valid PNG predictors are 0, 1, 2, 3, 4
            let valid_predictors: Vec<_> = predictor_counts.keys().filter(|&&b| b <= 4).collect();

            if !valid_predictors.is_empty() {
                println!(
                    "  ✅ Contains valid PNG predictors (0-4): {:?}",
                    valid_predictors
                );
            }
        }
    }
}
