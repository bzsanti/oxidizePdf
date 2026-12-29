//! Direct JPX (`/JPXDecode`) code-path fuzz target (T6 pattern for #950).
//!
//! Feeds arbitrary bytes straight into the bounded public JPX decode entry
//! point — codestream/JP2 container parsing, packet/EBCOT/MQ Tier-1,
//! IDWT (5/3 and 9/7), MCT/RCT, PPM/PPT, POC, RGN and sub-sampling — with
//! the same output/allocation budget as the PDF pipeline. A clean `Err` is
//! valid; any panic, abort, OOM or overflow is a bug.
#![no_main]

use libfuzzer_sys::fuzz_target;
use oxidize_pdf::parser::filters::decode_stream_with_limit;
use oxidize_pdf::parser::objects::{PdfDictionary, PdfName, PdfObject};
use oxidize_pdf::parser::ParseOptions;

fn jpx_dict() -> PdfDictionary {
    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JPXDecode".into())),
    );
    dict
}

fuzz_target!(|data: &[u8]| {
    if data.is_empty() {
        return;
    }
    let _ = decode_stream_with_limit(data, &jpx_dict(), &ParseOptions::default(), 1 << 24);
});
