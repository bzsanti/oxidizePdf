# #666 — C08, dictionary and inheritance progress

C08 remains active; this is not a phase closure. Reading and validation of CIDSystemInfo from the stream dictionary is resolved. The PostScript program does not yet contribute Registry/Ordering/Supplement: that is the next mandatory work, before the final QR, aggregate/corpus and U06.

## Contracts and evidence

Public reproduction: a stream Encoding declared Adobe/Japan1 with an Adobe/GB1 font produced 啊 for CID940. RED 3/1 in red-dictionary.log. Now the present stream metadata must have Registry/Ordering strings and a non-negative integer Supplement, resolving indirect references; incompatible known collections and malformed values do not authorize Unicode fallback. CID940 and advance 600 are kept; explicit ToUnicode Z always wins. Absent metadata keeps the historical recovery.

EncodingCMap distinguishes invalid_collection from an absent collection. Inheritance propagates invalidity and detects a collection conflict between child/parent; the invalid state is not lost when inheriting a known collection. A named GB1 parent with supplement 99 stays valid: cumulative supplements do not require equality. A Japan1 parent and a GB1 child are incompatible even though a child entry remaps the CID. Codes, glyphs and metrics are not altered.

Three new tests: direct/indirect metadata (including null, invalid types/signs and absent fields), inheritance with a compatible/incompatible named parent, and an incompatible CID0 that must preserve U+FFFD. The last one passes since its first execution; cid0-control.log is not RED nor does it demonstrate a new defect.

The recovery consumer had an incoherent fixture: it declared a private collection and expected Japan1 Unicode. Only its Registry/Ordering in dictionary/program was changed to Adobe/Japan1 to keep the positive truncation control and its expectations `A�`/`�`/`A`. consumers.log with the earlier failure is kept; the contract is not relaxed nor an external oracle recalibrated.

## Partial review

Manual inspection of parse_encoding_stream, declare_collection/inherit and compatible_cid_ordering through the two consumers. No new program-execution flow; only reading resolved objects. Depth 16 and the 8MiB limit are unchanged. Static parsing of metadata inside the program is still pending, avoiding unexecuted procedures, misleading strings/comments and conflicts with the dictionary.

## Test quality (Kripteia)

Encoding 93/12, extraction 91/10, contract 90/6. Reviewed wrappers: check_embedded invokes PdfReader, TextExtractor and ResolvedFontResource with literal expectations and both ParseOptions. The score is not interpreted as closure of the full contract.

## Security analysis (Kripteia Security)

No alerts in three scopes. No PostScript execution, new dependencies nor allocations by Supplement; indirect references go through document.resolve. Validation proportional to the increment: 69/69 in six targets and Clippy -D warnings. Phase QR and aggregate/corpus still pending until program parsing is finished.
