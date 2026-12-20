# CLAUDE.local.md - Quick Reference

## 🔍 Search Patterns
```bash
# Find implementation
grep -r "impl.*StructName" src/
# Find trait usage  
grep -r "trait.*TraitName" src/
# Find TODOs
grep -r "TODO\|FIXME" src/
```

## 📁 Key Files (when needed)
- **Parser**: `src/parser/document.rs` (1886 lines)
- **Writer**: `src/writer/pdf_writer.rs` (3912 lines) 
- **Graphics**: `src/graphics/pdf_image.rs` (2006 lines)
- **OCR**: `src/text/ocr.rs` (1879 lines)

## 🐛 Common Issues & Solutions
- **PNG tests failing**: Non-critical, compression data issues
- **Encrypted PDFs**: Expected failures, not supported
- **Borrow checker**: Use blocks `{ }` to limit scope

## 📊 Performance Checks
```bash
# Run benchmarks
cargo bench
# Profile with release build
cargo build --release && time ./target/release/oxidize-pdf
# Check binary size
du -h target/release/oxidize-pdf
```

## 🔗 lib.rs Feed Issues
Check: https://lib.rs/~bzsanti/dash.xml

## 💡 Context Optimization Tips
- Use Grep before Read
- Read specific line ranges
- Keep this file under 50 lines
- Reference docs/ instead of copying
- strategic analyses are always confidential and must be stored in the .private directory
- When working on oxidize-pdf:
1. ALWAYS read .private/roadmap_detailed_executable.md FIRST
2. Do NOT implement anything that is not in that roadmap
3. If a feature seems necessary but is not listed:
   - Ask the human
   - Do not implement it without confirmation
- Always read the .private/ROADMAP_MASTER.md file at the start of the session. Update the ROADMAP_MASTER.md file with the project's progress