# 📋 TESTING METHODOLOGY - JPEG Extraction Problem

## 🎯 Objective
**oxidize-pdf must extract JPEGs that work exactly the same as those extracted by `pdfimages`**

## ⚠️ Detected Problem
- The JPEG images extracted by oxidize-pdf are malformed
- Tesseract/Leptonica reports: "Corrupt JPEG data: 17 extraneous bytes before marker 0xc4"
- The reference image (pdfimages) works correctly with Tesseract

## 🔬 VERIFICATION PHASES (Sequential)

### **PHASE 1: Reference Extraction** ✅
```bash
# Create a directory for the reference image
mkdir -p /tmp/reference

# Extract the image with pdfimages (standard tool)
pdfimages -j -f 1 -l 1 "tests/fixtures/malformed_with_indirect_refs.pdf" /tmp/reference/sample
```
**Expected output**: `/tmp/reference/sample-000.jpg` (correct reference image)

### **PHASE 2: Extraction with oxidize-pdf** ✅
```bash
# Run our extractor on the test PDF
cd /Users/santifdezmunoz/Documents/repos/BelowZero/oxidize-pdf
cargo run --features ocr-tesseract --example test_jpeg_verification
```
**Expected output**: `oxidize-pdf-core/examples/results/extracted_1169x1653.jpg`

### **PHASE 3: Verification of Tesseract Processing** 🔍
```bash
# Test the reference image (must work)
tesseract /tmp/reference/fis2-000.jpg stdout 2>ref.err
echo "Reference errors: $(grep -c 'Corrupt' ref.err || echo 0)"

# Test the oxidize-pdf image (currently fails)
tesseract oxidize-pdf-core/examples/results/extracted_1169x1653.jpg stdout 2>oxidize.err
echo "Oxidize errors: $(grep -c 'Corrupt' oxidize.err || echo 0)"

# Show the specific errors
echo "=== REFERENCE ERRORS ==="
cat ref.err
echo "=== OXIDIZE ERRORS ==="
cat oxidize.err
```
**GATE**: If oxidize has errors and the reference does not → **FAIL**, go to PHASE 6

### **PHASE 4: Pixel Comparison** 🖼️
```bash
# Convert both to raw format to compare exact pixels
convert /tmp/reference/fis2-000.jpg -depth 8 rgb:ref.raw
convert oxidize-pdf-core/examples/results/extracted_1169x1653.jpg -depth 8 rgb:oxidize.raw

# Compare pixels byte by byte
echo "Comparing pixels..."
if cmp -s ref.raw oxidize.raw; then
    echo "✅ PIXELS IDENTICAL"
else
    echo "❌ PIXELS DIFFERENT"
    echo "First 20 differences:"
    cmp -l ref.raw oxidize.raw | head -20
fi

# Cleanup
rm -f ref.raw oxidize.raw
```
**GATE**: If pixels differ → investigate the cause

### **PHASE 5: OCR Text Comparison** 📝
```bash
# Extract text from the reference image
tesseract /tmp/reference/fis2-000.jpg stdout 2>/dev/null > ref_text.txt

# Extract text from the oxidize-pdf image
tesseract oxidize-pdf-core/examples/results/extracted_1169x1653.jpg stdout 2>/dev/null > oxidize_text.txt

# Compare the extracted text
echo "Comparing OCR text..."
if diff -q ref_text.txt oxidize_text.txt >/dev/null; then
    echo "✅ OCR TEXT IDENTICAL"
else
    echo "❌ OCR TEXT DIFFERENT"
    echo "Differences:"
    diff ref_text.txt oxidize_text.txt
fi

# Show statistics
echo "Characters in reference: $(wc -c < ref_text.txt)"
echo "Characters in oxidize: $(wc -c < oxidize_text.txt)"
```
**GATE**: If the text differs → **FAIL**

### **PHASE 6: Analysis of Structural Differences** 🔬
```bash
echo "=== JPEG STRUCTURE ANALYSIS ==="

# Verify file existence
ls -la /tmp/reference/fis2-000.jpg
ls -la oxidize-pdf-core/examples/results/extracted_1169x1653.jpg

# Compare sizes
echo "Reference size: $(wc -c < /tmp/reference/fis2-000.jpg) bytes"
echo "Oxidize size: $(wc -c < oxidize-pdf-core/examples/results/extracted_1169x1653.jpg) bytes"

# Analyze the first 200 bytes of each image
echo "=== JPEG STRUCTURE - REFERENCE ==="
xxd -l 200 /tmp/reference/fis2-000.jpg > ref_structure.txt
cat ref_structure.txt

echo "=== JPEG STRUCTURE - OXIDIZE ==="
xxd -l 200 oxidize-pdf-core/examples/results/extracted_1169x1653.jpg > oxidize_structure.txt
cat oxidize_structure.txt

# Compare structures
echo "=== STRUCTURE DIFFERENCES ==="
diff ref_structure.txt oxidize_structure.txt || echo "No differences in the first 200 bytes"

# Look for specific JPEG markers
echo "=== JPEG MARKERS ==="
echo "Reference - Markers:"
xxd /tmp/reference/fis2-000.jpg | grep -E "ff[cd][0-9a-f]" | head -10

echo "Oxidize - Markers:"
xxd oxidize-pdf-core/examples/results/extracted_1169x1653.jpg | grep -E "ff[cd][0-9a-f]" | head -10

# Cleanup
rm -f ref_structure.txt oxidize_structure.txt ref_text.txt oxidize_text.txt ref.err oxidize.err
```

## ✅ **SUCCESS CRITERIA**
1. **PHASE 3**: Both images processable by Tesseract **WITH NO ERRORS** ✓
2. **PHASE 4**: Identical or visually equivalent pixels ✓
3. **PHASE 5**: Identical OCR text ✓

## ❌ **KNOWN CURRENT STATE**
- **PHASE 3**: ❌ **FAILS** - oxidize-pdf produces "Corrupt JPEG data: 17 extraneous bytes before marker 0xc4"
- **PHASE 4**: ⏸️ Not applicable until PHASE 3 is resolved
- **PHASE 5**: ⏸️ Not applicable until PHASE 3 is resolved

## 🎯 **IDENTIFIED PROBLEM**
In PHASE 3: Tesseract/Leptonica detects corruption in the oxidize-pdf JPEG but NOT in the pdfimages one.

**Specific error**: `Corrupt JPEG data: 17 extraneous bytes before marker 0xc4`

This indicates there are 17 extra bytes before the Huffman Table marker (0xFFC4) that should not be there.

## 📊 **NEXT ACTION**
Run **PHASE 6** to identify the exact structural differences between:
- The JPEG extracted by pdfimages (correct)
- The JPEG extracted by oxidize-pdf (corrupt)

## 🔧 **FULL EXECUTION SCRIPT**
```bash
#!/bin/bash
echo "🧪 RUNNING THE FULL JPEG TESTING METHODOLOGY"
echo "=================================================="

# PHASE 1
echo "PHASE 1: Extracting the reference image..."
mkdir -p /tmp/reference
pdfimages -j -f 1 -l 1 "tests/fixtures/malformed_with_indirect_refs.pdf" /tmp/reference/sample

# PHASE 2
echo "PHASE 2: Extracting with oxidize-pdf..."
cd /Users/santifdezmunoz/Documents/repos/BelowZero/oxidize-pdf
cargo run --features ocr-tesseract --example test_jpeg_verification >/dev/null 2>&1

# PHASES 3-6
echo "PHASE 3: Verifying Tesseract processing..."
# [PHASE 3 commands]

echo "PHASE 4: Comparing pixels..."
# [PHASE 4 commands]

echo "PHASE 5: Comparing OCR text..."
# [PHASE 5 commands]

echo "PHASE 6: Analyzing structural differences..."
# [PHASE 6 commands]

echo "🏁 Methodology completed"
```

---

## 📊 **DEBUGGING PROGRESS**

### ✅ **CONFIRMED FINDINGS**

#### **Exact Problem Identified:**
- **Reference (pdfimages)**: 38,262 bytes ✅
- **Oxidize-pdf**: 38,279 bytes ❌ (+17 extra bytes)
- **Tesseract error**: "Corrupt JPEG data: 17 extraneous bytes before marker 0xc4"

#### **Exact Location of the Problem:**
- **EOI should be at**: position 0x9574 (38260 decimal)
- **Reference**: `28a2 8a28 a28a 28af ffd9` (correct)
- **Oxidize**: `28a2 8a28 a28a 28a2 8a28 a28a 28a2 8a28 afff d9` (17 duplicated bytes)

#### **Root Cause:**
The parser is **duplicating 17 bytes of data** before reaching the EOI marker. The problem is NOT the detection of the EOI; rather there is **earlier data duplication**.

### ❌ **FIX ATTEMPT #1 - FAILED**
- **Modification**: `src/parser/objects.rs` lines 611-646
- **Objective**: Detect the EOI before adding bytes to the buffer
- **Result**: ❌ Still produces 38,279 bytes
- **Reason for the failure**: The fix detects the EOI at position 38279, but the duplication happens BEFORE

### 🔍 **DUPLICATION ANALYSIS**
The exact duplication is:
```
Duplicated bytes: 28a2 8a28 a28a 28a2 8a28 (17 bytes)
```

These bytes appear TWICE in the stream, suggesting:
1. **Double-read of the stream** at some point
2. **Buffer corruption** during parsing
3. **Incorrect reference** to the stream data

### 🎯 **NEXT ACTION REQUIRED**
Investigate whether the problem lies in:
1. ❓ Resolution of indirect references for the stream length
2. ❓ Multiple reads of the same stream object
3. ❓ Buffer management in the lexer

### 📊 **CURRENT PROGRESS - 2025-01-18**

#### **✅ ADVANCES ACHIEVED:**

##### **1. Byte-Loss Problem Resolved:**
- **Before**: 37,057 bytes (cut off prematurely)
- **After**: 38,280 bytes (reads until the real endstream)
- **Reference**: 38,262 bytes (difference of only 18 bytes)

##### **2. Improvement in Endstream Detection:**
- **Problem identified**: `lexer.peek_token()` lost bytes while searching for "endstream"
- **Solution implemented**: Manual byte-by-byte detection on lines 611-649 of `src/parser/objects.rs`
- **Result**: The parser now reads the full stream until the real "endstream" marker

##### **3. Testing Infrastructure Established:**
- Complete verification methodology documented
- Comparison test with pdfimages implemented
- Reproducible process with `cargo run --example test_jpeg_verification`

#### **❌ PROBLEMS STILL UNRESOLVED:**

##### **1. JPEG Still Corrupt - CRITICAL**
```bash
$ tesseract extracted_1169x1653.jpg -
Corrupt JPEG data: 17 extraneous bytes before marker 0xc4
Error in pixReadStreamJpeg: read error at scanline 0
```

##### **2. OCR Does Not Work**
- **Extracted text**: `"ti  fh Fe esight alia  t -En ray sy*  em  S+ 7y"`
- **Status**: Completely illegible, not valid text
- **Cause**: The corrupt JPEG cannot be processed correctly

##### **3. Structural Differences with the Reference**
- **Binary comparison**: Files differ starting at byte 87
- **Implication**: The internal JPEG data is fundamentally different
- **Hypothesis**: Problem in the extraction pipeline, not only in the stream parser

#### **🔍 TECHNICAL ANALYSIS:**

##### **The Current Fix Is Partial:**
- ✅ Resolves the byte loss at the end of the stream
- ❌ Does NOT resolve the internal JPEG corruption
- ⚠️ Necessary but insufficient improvement

##### **Real Outstanding Problem:**
The 17 extra bytes before the 0xc4 marker indicate that:
1. There is additional data in the stream that should not be there
2. Or some processing/filtering of the DCTDecode stream is missing
3. Or we are reading the wrong object of the PDF

#### **🎯 NEXT REQUIRED STEPS:**
1. **Investigate the DCTDecode pipeline**: Are additional filters applied?
2. **Compare with pdfimages**: How exactly does it process the stream?
3. **Analysis of JPEG markers**: Identify exactly where the 17 extra bytes are
4. **Verify the correct object**: Are we extracting the correct stream from the PDF?

#### **⚠️ HONEST FINAL STATE:**
- **Problem**: Partially diagnosed and improved
- **Solution**: 30% complete (progress in size, internal data fails)
- **Testing**: Complete methodology, clear evidence of the remaining problem
- **Documentation**: Current state documented honestly

**❌ THE PROBLEM IS NOT RESOLVED - OCR STILL FAILING**

---

**FUNDAMENTAL RULE**: The images must be **functionally identical** - same pixels, same behavior with Tesseract, same OCR text extracted.
