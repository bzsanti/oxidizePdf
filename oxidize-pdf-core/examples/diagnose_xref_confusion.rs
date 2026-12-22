use std::fs;

fn main() {
    let pdf_path = "test-pdfs/Cold_Email_Hacks.pdf";
    let pdf_data = fs::read(pdf_path).expect("Failed to read the PDF");

    println!("🧩 Detailed diagnosis of the XRef confusion");
    println!("===============================================");

    // Analyze both XRef streams we know exist
    analyze_xref_position(&pdf_data, 230, "First XRef stream (offset 230)");
    analyze_xref_position(&pdf_data, 929062, "Second XRef stream (offset 929062)");

    // Also the object that oxidize-pdf is trying to process
    analyze_problematic_object(&pdf_data);
}

fn analyze_xref_position(pdf_data: &[u8], offset: usize, name: &str) {
    println!("\n--- {} ---", name);

    if pdf_data.len() <= offset {
        println!("❌ Offset out of range");
        return;
    }

    let context = &pdf_data[offset..std::cmp::min(offset + 1000, pdf_data.len())];

    // Find the object dictionary
    if let Some(dict_start) = find_pattern(context, b"<<") {
        if let Some(dict_end) = find_pattern(&context[dict_start..], b">>") {
            let dict_bytes = &context[dict_start..dict_start + dict_end + 2];
            let dict_str = String::from_utf8_lossy(dict_bytes);
            println!("📖 Dictionary: {}", dict_str.trim());

            // Extract key information
            let has_filter = dict_str.contains("/Filter");
            let has_flate = dict_str.contains("FlateDecode");
            let has_predictor = dict_str.contains("/Predictor");
            let has_columns = dict_str.contains("/Columns");

            println!(
                "   Filter: {} | FlateDecode: {} | Predictor: {} | Columns: {}",
                has_filter, has_flate, has_predictor, has_columns
            );

            // Extract the stream length if available
            if let Some(length_start) = dict_str.find("/Length") {
                let after_length = &dict_str[length_start + "/Length".len()..];
                if let Ok(number_match) = after_length
                    .chars()
                    .skip_while(|c| !c.is_ascii_digit())
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse::<usize>()
                {
                    println!("   Stream Length: {} bytes", number_match);

                    // Find the actual stream
                    if let Some(stream_start) = find_stream_start(context) {
                        if stream_start + number_match <= context.len() {
                            let stream_data = &context[stream_start..stream_start + number_match];
                            println!("   Stream found: {} bytes", stream_data.len());
                            println!(
                                "   First 20 bytes: {:02x?}",
                                &stream_data[..std::cmp::min(20, stream_data.len())]
                            );
                        } else {
                            println!("   ❌ Stream truncated in the context");
                        }
                    } else {
                        println!("   ❌ 'stream' not found");
                    }
                }
            }
        }
    }
}

fn analyze_problematic_object(pdf_data: &[u8]) {
    println!("\n--- Analysis of the problematic object ---");
    println!("Where exactly do those 200 bytes come from?");

    // We know oxidize-pdf reads 200 bytes that cannot be decoded with zlib
    // These must be data that oxidize-pdf reads from some specific offset

    // The failing 200 bytes start with: [01, 00, 00, 0f, 00, 01, 00, 00, d8, 00...]
    let target_pattern = [0x01, 0x00, 0x00, 0x0f, 0x00, 0x01, 0x00, 0x00, 0xd8, 0x00];

    println!(
        "🔍 Searching for the problematic 200-byte pattern: {:02x?}",
        &target_pattern
    );

    for (i, window) in pdf_data.windows(target_pattern.len()).enumerate() {
        if window == target_pattern {
            println!("✅ Pattern found at offset: 0x{:x} ({})", i, i);

            // Show the context before the pattern to understand which object it is
            let context_start = i.saturating_sub(200);
            let context_end = std::cmp::min(i + 300, pdf_data.len());
            let context = &pdf_data[context_start..context_end];

            // Find the object that contains this stream
            let context_str = String::from_utf8_lossy(context);

            if let Some(obj_match) = context_str.rfind(" obj") {
                let before_obj = &context_str[..obj_match];
                if let Some(num_start) = before_obj.rfind(char::is_numeric) {
                    let before_num = &before_obj[..num_start + 1];
                    if let Some(space_pos) = before_num.rfind(' ') {
                        let obj_spec = &before_obj[space_pos + 1..];
                        println!("📍 Found inside object: {}", obj_spec);
                    }
                }
            }

            // Show the dictionary if present
            if let Some(dict_start) = context_str.rfind("<<") {
                if let Some(dict_end) = context_str[dict_start..].find(">>") {
                    let dict = &context_str[dict_start..dict_start + dict_end + 2];
                    println!("📖 Object dictionary: {}", dict);
                }
            }

            break;
        }
    }
}

fn find_pattern(data: &[u8], pattern: &[u8]) -> Option<usize> {
    (0..data.len().saturating_sub(pattern.len())).find(|&i| &data[i..i + pattern.len()] == pattern)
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
