use oxidize_pdf::{PdfDocument, PdfReader};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pdf_path = "test-pdfs/Cold_Email_Hacks.pdf";

    if !Path::new(pdf_path).exists() {
        println!("❌ PDF not found: {}", pdf_path);
        return Ok(());
    }

    println!("📄 Extracting text from multiple pages of the PDF Cold_Email_Hacks.pdf");
    println!("=====================================================================");

    let reader = PdfReader::open(pdf_path)?;
    let document = PdfDocument::new(reader);

    let total_pages = document.page_count()?;
    println!("📊 Total pages in the document: {}", total_pages);

    // Try extracting text from the first pages to find one that works
    let pages_to_try = [0, 1, 2, 3, 4, 5, 10, 13, 20, 25, 30]; // Page 14 is index 13

    for &page_idx in &pages_to_try {
        if page_idx >= total_pages {
            continue;
        }

        let page_num = page_idx + 1;
        println!("\n🔍 Trying to extract text from page {}...", page_num);

        match document.extract_text_from_page(page_idx) {
            Ok(page_text) => {
                let text = &page_text.text;
                if text.trim().is_empty() {
                    println!(
                        "   ⚠️  Page {} is empty or has no extractable text",
                        page_num
                    );
                } else {
                    println!("   ✅ Page {} - Text extracted successfully!", page_num);

                    let trimmed_text = text.trim();
                    println!("   📊 Statistics:");
                    println!("      • Characters: {}", trimmed_text.len());
                    println!("      • Words: {}", trimmed_text.split_whitespace().count());
                    println!("      • Lines: {}", trimmed_text.lines().count());

                    // If it is page 14, show the full content
                    if page_idx == 13 {
                        println!("\n📄 FULL CONTENT OF PAGE 14:");
                        println!("======================================");
                        println!("{}", text);
                        println!("======================================");
                    } else {
                        // For other pages, show only a preview
                        let preview_len = std::cmp::min(200, trimmed_text.len());
                        let preview = &trimmed_text[..preview_len];
                        println!(
                            "   📝 Preview: \"{}{}\"",
                            preview,
                            if trimmed_text.len() > 200 { "..." } else { "" }
                        );
                    }

                    // If we found page 14, show additional information
                    if page_idx == 13 && !page_text.fragments.is_empty() {
                        println!("\n📝 Text fragments (page 14):");
                        for (i, fragment) in page_text.fragments.iter().take(10).enumerate() {
                            println!(
                                "   {}. '{}' at ({:.1}, {:.1})",
                                i + 1,
                                fragment.text.trim().chars().take(50).collect::<String>(),
                                fragment.x,
                                fragment.y
                            );
                        }
                        if page_text.fragments.len() > 10 {
                            println!(
                                "   ... and {} more fragments",
                                page_text.fragments.len() - 10
                            );
                        }
                    }
                }
            }
            Err(e) => {
                println!("   ❌ Error on page {}: {}", page_num, e);

                // If it is page 14, provide specific information
                if page_idx == 13 {
                    println!("   💡 For page 14 specifically:");
                    println!("      • The PDF opens correctly (Issue #47 resolved)");
                    println!(
                        "      • The error is due to object references that require reconstruction"
                    );
                    println!("      • This is an implementation problem, not PDF corruption");
                }
            }
        }
    }

    println!("\n🏁 Multiple extraction test completed!");
    Ok(())
}
