use oxidize_pdf::{PdfDocument, PdfReader};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pdf_path = "test-pdfs/Cold_Email_Hacks.pdf";

    if !Path::new(pdf_path).exists() {
        println!("❌ PDF not found: {}", pdf_path);
        return Ok(());
    }

    println!("🔍 Investigating font encoding in the PDF");
    println!("===========================================");

    let reader = PdfReader::open(pdf_path)?;
    let document = PdfDocument::new(reader);

    // Try to access the internal reader to investigate fonts
    println!("📄 PDF opened successfully");
    println!("📊 Total pages: {}", document.page_count()?);

    // Extract text from page 14 and analyze the raw bytes
    println!("\n🔍 Extracting text from page 14 to analyze encoding...");
    match document.extract_text_from_page(13) {
        Ok(page_text) => {
            let text = &page_text.text;
            println!("\n📝 Extracted text ({} characters):", text.len());
            println!("=====================================");

            // Show the first characters in different formats
            let first_chars: String = text.chars().take(50).collect();
            println!("Text: \"{}\"", first_chars);

            // Show the raw bytes
            let first_bytes = &text.as_bytes()[..std::cmp::min(50, text.len())];
            println!("Raw bytes: {:?}", first_bytes);

            // Show Unicode codes
            let first_codes: Vec<u32> = text.chars().take(20).map(|c| c as u32).collect();
            println!("Unicode codes: {:?}", first_codes);

            // Try different decodings
            println!("\n🔄 Trying alternative decodings:");

            // ROT13
            let rot13_text: String = text
                .chars()
                .take(50)
                .map(|c| match c {
                    'A'..='Z' => char::from(((c as u8 - b'A' + 13) % 26) + b'A'),
                    'a'..='z' => char::from(((c as u8 - b'a' + 13) % 26) + b'a'),
                    _ => c,
                })
                .collect();
            println!("ROT13: \"{}\"", rot13_text);

            // Shift -3 (Caesar cipher)
            let shift3_text: String = text
                .chars()
                .take(50)
                .map(|c| match c {
                    'A'..='Z' => char::from(((c as u8 - b'A' + 26 - 3) % 26) + b'A'),
                    'a'..='z' => char::from(((c as u8 - b'a' + 26 - 3) % 26) + b'a'),
                    _ => c,
                })
                .collect();
            println!("Shift -3: \"{}\"", shift3_text);

            // Fragments if available
            if !page_text.fragments.is_empty() {
                println!("\n📝 Fragment analysis:");
                for (i, fragment) in page_text.fragments.iter().take(5).enumerate() {
                    println!("Fragment {}: \"{}\"", i + 1, fragment.text.trim());
                    let fragment_bytes = fragment.text.as_bytes();
                    println!(
                        "  Bytes: {:?}",
                        &fragment_bytes[..std::cmp::min(20, fragment_bytes.len())]
                    );
                }
            }
        }
        Err(e) => {
            println!("❌ Error: {}", e);
        }
    }

    Ok(())
}
