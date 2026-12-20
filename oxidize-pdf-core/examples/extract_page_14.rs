use oxidize_pdf::{PdfDocument, PdfReader};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pdf_path = "test-pdfs/Cold_Email_Hacks.pdf";

    // Check that the PDF exists
    if !Path::new(pdf_path).exists() {
        println!("❌ PDF not found: {}", pdf_path);
        return Ok(());
    }

    println!("📄 Extracting text from page 14 of the PDF Cold_Email_Hacks.pdf");
    println!("================================================================");

    // Open the PDF
    let reader = PdfReader::open(pdf_path)?;
    let document = PdfDocument::new(reader);

    // Check the total number of pages
    let total_pages = document.page_count()?;
    println!("📊 Total pages in the document: {}", total_pages);

    if total_pages < 14 {
        println!(
            "❌ The document only has {} pages. Cannot extract page 14.",
            total_pages
        );
        return Ok(());
    }

    // Extract text from page 14 (index 13, since counting starts at 0)
    println!("\n🔍 Extracting text from page 14...");
    match document.extract_text_from_page(13) {
        Ok(page_text) => {
            let text = &page_text.text;

            if text.trim().is_empty() {
                println!("⚠️  Page 14 appears to be empty or contains no extractable text.");
            } else {
                println!("\n📄 TEXT OF PAGE 14:");
                println!("========================");
                println!("{}", text);
                println!("========================");

                // Statistics
                let trimmed_text = text.trim();
                println!("\n📊 Statistics for the extracted text:");
                println!("   • Total characters: {}", text.len());
                println!(
                    "   • Characters (excluding whitespace): {}",
                    trimmed_text.len()
                );
                println!("   • Words: {}", trimmed_text.split_whitespace().count());
                println!("   • Lines: {}", trimmed_text.lines().count());
                println!(
                    "   • Non-empty lines: {}",
                    trimmed_text
                        .lines()
                        .filter(|line| !line.trim().is_empty())
                        .count()
                );

                // Text fragments if available
                if !page_text.fragments.is_empty() {
                    println!("\n📝 Additional information:");
                    println!("   • Text fragments found: {}", page_text.fragments.len());

                    // Show a few fragments as an example
                    for (i, fragment) in page_text.fragments.iter().take(5).enumerate() {
                        println!(
                            "   Fragment {}: '{}' at position ({:.1}, {:.1})",
                            i + 1,
                            fragment.text.trim(),
                            fragment.x,
                            fragment.y
                        );
                    }

                    if page_text.fragments.len() > 5 {
                        println!(
                            "   ... and {} more fragments",
                            page_text.fragments.len() - 5
                        );
                    }
                }
            }
        }
        Err(e) => {
            println!("❌ Error extracting text from page 14: {}", e);
            println!("💡 This may be due to:");
            println!("   - Encrypted or protected content");
            println!("   - Non-standard text formatting");
            println!("   - Scanned images that require OCR");
            return Err(e.into());
        }
    }

    println!("\n✅ Extraction completed successfully!");
    Ok(())
}
