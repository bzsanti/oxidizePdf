use oxidize_pdf::{PdfDocument, PdfReader};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pdf_path = "test-pdfs/Cold_Email_Hacks.pdf";

    if !Path::new(pdf_path).exists() {
        println!("❌ PDF not found: {}", pdf_path);
        return Ok(());
    }

    println!("🔍 Investigating Resources of parent object 134");
    println!("==============================================");

    let reader = PdfReader::open(pdf_path)?;
    let document = PdfDocument::new(reader);

    // Get page 14 (index 13)
    let _page = document.get_page(13)?;
    println!("📄 Page 14 loaded successfully");

    // Try to get the page tree root (113) first
    println!("🔍 Investigating page tree root (113)...");
    match document.get_object(113, 0) {
        Ok(root_obj) => {
            println!("✅ Object 113 (page tree root) found");
            if let Some(root_dict) = root_obj.as_dict() {
                println!("📊 Page tree root has {} entries", root_dict.0.len());

                if let Some(resources_obj) = root_dict.get("Resources") {
                    println!("🎯 Found Resources in page tree root!");
                    match resources_obj {
                        oxidize_pdf::PdfObject::Dictionary(resources_dict) => {
                            println!("📝 Resources has {} entries:", resources_dict.0.len());
                            for (key, _value) in resources_dict.0.iter() {
                                println!("  - {}", key.0);
                            }

                            // Check for Font specifically
                            if let Some(font_obj) = resources_dict.get("Font") {
                                println!("🔤 Font dictionary found!");
                                if let Some(font_dict) = font_obj.as_dict() {
                                    println!(
                                        "📚 Font dictionary has {} fonts:",
                                        font_dict.0.len()
                                    );
                                    for (font_name, font_ref) in font_dict.0.iter() {
                                        println!("  📖 {} -> {:?}", font_name.0, font_ref);
                                    }
                                }
                            } else {
                                println!("❌ No Font dictionary in the root's Resources");
                            }
                        }
                        _ => println!("❌ Resources is not a dictionary"),
                    }
                } else {
                    println!("❌ No Resources in the page tree root");
                    println!("📋 Keys available in root:");
                    for (key, _value) in root_dict.0.iter() {
                        println!("  - {}", key.0);
                    }
                }
            }
        }
        Err(e) => {
            println!("❌ Error accessing object 113: {}", e);
        }
    }

    println!("\n🔍 Investigating parent object 134...");
    // Try to get the parent object (134) directly
    match document.get_object(134, 0) {
        Ok(parent_obj) => {
            println!("✅ Object 134 (parent) found");
            if let Some(parent_dict) = parent_obj.as_dict() {
                println!("📊 Parent object has {} entries", parent_dict.0.len());

                // Look for Resources in parent
                if let Some(resources_obj) = parent_dict.get("Resources") {
                    println!("🎯 Found Resources in parent!");
                    match resources_obj {
                        oxidize_pdf::PdfObject::Dictionary(resources_dict) => {
                            println!("📝 Resources has {} entries:", resources_dict.0.len());
                            for (key, _value) in resources_dict.0.iter() {
                                println!("  - {}", key.0);
                            }

                            // Check for Font specifically
                            if let Some(font_obj) = resources_dict.get("Font") {
                                println!("🔤 Font dictionary found!");
                                if let Some(font_dict) = font_obj.as_dict() {
                                    println!(
                                        "📚 Font dictionary has {} fonts:",
                                        font_dict.0.len()
                                    );
                                    for (font_name, font_ref) in font_dict.0.iter() {
                                        println!("  📖 {} -> {:?}", font_name.0, font_ref);
                                    }
                                }
                            } else {
                                println!("❌ No Font dictionary in the parent's Resources");
                            }
                        }
                        _ => println!("❌ Resources is not a dictionary"),
                    }
                } else {
                    println!("❌ No Resources in the parent object");
                    println!("📋 Keys available in parent:");
                    for (key, _value) in parent_dict.0.iter() {
                        println!("  - {}", key.0);
                    }
                }
            } else {
                println!("❌ Object 134 is not a dictionary");
            }
        }
        Err(e) => {
            println!("❌ Error accessing object 134: {}", e);
        }
    }

    Ok(())
}
