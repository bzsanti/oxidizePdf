//! PDF Stream Filters
//!
//! Handles decompression and decoding of PDF streams according to ISO 32000-1 Section 7.4
//!
//! ## Decompression Bomb Protection
//!
//! All decompression functions enforce `MAX_DECOMPRESSED_SIZE` to prevent
//! decompression bombs (a 10KB compressed stream expanding to gigabytes).
//! This is a security-critical limit per OWASP guidelines.

mod byte_stream;
mod flate_budgeted;
mod lzw;
mod output_limit;
mod predictors;
mod recovery;
pub(crate) use byte_stream::decode_simple_budgeted;
pub(crate) use flate_budgeted::decode as decode_flate_budgeted;
pub(crate) use lzw::decode_lzw_budgeted;
pub(crate) use predictors::apply_budgeted as apply_predictor_budgeted;
pub use recovery::{
    decode_stream_with_recovery, FilterRecovery, FlateRecoveryKind, RecoveredStream,
    StreamRecoveryError, StreamRecoveryErrorKind,
};

use super::objects::{PdfDictionary, PdfObject};
use super::{ParseError, ParseOptions, ParseResult};
use std::borrow::Cow;

pub(crate) fn decode_ascii_hex_budgeted(
    data: &[u8],
    max_bytes: usize,
    budget: &mut super::filter_impls::decode_budget::DecodeBudget,
) -> super::filter_impls::jbig2::contracts::DecodeResult<Vec<u8>> {
    use super::filter_impls::decode_budget::invalid;
    use super::filter_impls::jbig2::{contracts::DecodeError, LimitKind};

    let max_work = (data.len() as u64)
        .checked_mul(2)
        .and_then(|n| n.checked_add(1))
        .ok_or(DecodeError::ResourceLimit {
            resource: LimitKind::Work,
            limit: u64::MAX,
        })?;
    budget.reserve(&[(LimitKind::Work, max_work)])?;
    let digit_count = data
        .iter()
        .copied()
        .take_while(|&byte| byte != b'>')
        .filter(|byte| !byte.is_ascii_whitespace())
        .count();
    let output_len = digit_count.div_ceil(2);
    if output_len > max_bytes {
        return Err(DecodeError::ResourceLimit {
            resource: LimitKind::Output,
            limit: max_bytes as u64,
        });
    }
    let mut output = budget.vector(output_len)?;
    let mut digits = data
        .iter()
        .copied()
        .take_while(|&byte| byte != b'>')
        .filter(|byte| !byte.is_ascii_whitespace());
    while let Some(high) = digits.next() {
        let high = hex_digit_value(high).ok_or_else(|| invalid("invalid ASCIIHex digit"))?;
        let low = match digits.next() {
            Some(byte) => hex_digit_value(byte).ok_or_else(|| invalid("invalid ASCIIHex digit"))?,
            None => 0,
        };
        output.push((high << 4) | low);
    }
    Ok(output)
}

// ─── Decompression Limits ──────────────────────────────────────────────────

/// Maximum allowed size of decompressed stream data (256 MB).
///
/// Prevents decompression bombs where a small compressed payload expands
/// to gigabytes of output. A single PDF page rarely exceeds a few MB of
/// decompressed content; 256 MB is generous enough for legitimate documents
/// (e.g., large maps, engineering drawings) while protecting against attacks.
const MAX_DECOMPRESSED_SIZE: usize = 256 * 1024 * 1024;

/// Maximum compression ratio allowed (input:output), applied only to large
/// outputs (see `RATIO_GUARD_MIN_OUTPUT`).
///
/// If `output_size / input_size > MAX_COMPRESSION_RATIO`, the stream is
/// considered a potential decompression bomb. Note this is a *secondary*
/// heuristic: the primary, authoritative bomb guard is the absolute
/// `MAX_DECOMPRESSED_SIZE` cap enforced incrementally during the streaming
/// read. DEFLATE's theoretical maximum single-pass ratio is ~1032:1, so this
/// threshold sits just under it on purpose — it is only meaningful for codecs
/// or layered inputs that can exceed that, and only above the output floor.
const MAX_COMPRESSION_RATIO: usize = 1000;

/// Below this absolute output size, the compression-ratio heuristic is NOT
/// applied. Such outputs cannot exhaust resources (the hard guard is
/// `MAX_DECOMPRESSED_SIZE`), and legitimate, highly-compressible images — e.g.
/// flat-colour diagrams — routinely reach DEFLATE's ~1032:1 maximum while
/// producing only a few MB of output. Enforcing the ratio on them is a false
/// positive that silently dropped real images (issue #286: a 600×603 RGB image
/// whose 1074 FlateDecode bytes legitimately expand to 1_085_400). The ratio
/// guard remains in force for large expansions, where a bomb would actually be
/// dangerous, and the 256 MB absolute cap bounds everything regardless.
const RATIO_GUARD_MIN_OUTPUT: usize = 64 * 1024 * 1024;

/// Check compression ratio and reject suspicious streams.
///
/// Called after successful decompression to catch bombs that stay
/// just under the absolute size limit but have absurd ratios.
fn check_compression_ratio(input_size: usize, output_size: usize) -> Result<(), std::io::Error> {
    // Only police genuinely large expansions. Small/medium outputs are bounded
    // by the absolute MAX_DECOMPRESSED_SIZE cap and cannot be bombs, while
    // legitimate flat images can exceed the ratio at small sizes (issue #286).
    if output_size > RATIO_GUARD_MIN_OUTPUT
        && input_size > 0
        && output_size / input_size > MAX_COMPRESSION_RATIO
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!(
                "Suspicious compression ratio {}:1 (input={}B, output={}B). \
                 Max allowed ratio is {}:1.",
                output_size / input_size,
                input_size,
                output_size,
                MAX_COMPRESSION_RATIO
            ),
        ));
    }
    Ok(())
}

// Import decode functionality from the filter_impls module
use super::filter_impls::ccitt::decode_ccitt;
use super::filter_impls::dct::decode_dct;
use super::filter_impls::jbig2::decode_jbig2;
use super::filter_impls::jpx::decoder::{decode_raster as decode_jpx_raster, plan as plan_jpx};
// Re-export for public use
pub use super::filter_impls::ccitt::decode_ccitt as decode_ccitt_public;
pub use super::filter_impls::dct::{parse_jpeg_info, JpegColorSpace, JpegInfo};
pub use super::filter_impls::jbig2::decode_jbig2 as decode_jbig2_public;

/// JPX error contract: P1 profile boundaries are named as planned work
/// (#950); every other failure is an explicit strict stream error
/// (#637/#638), never a partial raster.
fn jpx_decode_error(error: super::filter_impls::jpx::codestream::JpxError) -> ParseError {
    use super::filter_impls::jpx::codestream::JpxError;
    match error {
        JpxError::Unsupported(feature) => ParseError::StreamDecodeError(format!(
            "JPXDecode profile not supported yet: {feature} (planned in #950)"
        )),
        other => ParseError::StreamDecodeError(format!("JPXDecode: {other}")),
    }
}

/// Decode one `/JPXDecode` stream into PDF raster bytes: row-major pixels,
/// components in SIZ order interleaved per pixel, each sample
/// `ceil(precision/8)` bytes big-endian. P1 covers single-tile, lossless
/// (5/3) Part-1 codestreams (JP2-wrapped or not); every other profile is
/// rejected explicitly, and the shared 256 MiB output ceiling is enforced
/// in the jpx layer.
fn decode_jpx(data: &[u8]) -> ParseResult<Vec<u8>> {
    decode_jpx_raster(data).map_err(jpx_decode_error)
}

/// Supported PDF filters
#[derive(Debug, Clone, PartialEq)]
pub enum Filter {
    /// ASCII hex decode
    ASCIIHexDecode,

    /// ASCII 85 decode
    ASCII85Decode,

    /// LZW decode
    LZWDecode,

    /// Flate decode (zlib/deflate compression)
    FlateDecode,

    /// Run length decode
    RunLengthDecode,

    /// CCITT fax decode
    CCITTFaxDecode,

    /// JBIG2 decode
    JBIG2Decode,

    /// DCT decode (JPEG)
    DCTDecode,

    /// JPX decode (JPEG 2000)
    JPXDecode,

    /// Crypt filter
    Crypt,
}

impl Filter {
    /// Parse filter from name
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "ASCIIHexDecode" => Some(Filter::ASCIIHexDecode),
            "ASCII85Decode" => Some(Filter::ASCII85Decode),
            "LZWDecode" => Some(Filter::LZWDecode),
            "FlateDecode" => Some(Filter::FlateDecode),
            "RunLengthDecode" => Some(Filter::RunLengthDecode),
            "CCITTFaxDecode" => Some(Filter::CCITTFaxDecode),
            "JBIG2Decode" => Some(Filter::JBIG2Decode),
            "DCTDecode" => Some(Filter::DCTDecode),
            "JPXDecode" => Some(Filter::JPXDecode),
            "Crypt" => Some(Filter::Crypt),
            _ => None,
        }
    }
}

/// Decode stream data according to specified filters.
///
/// Flate/LZW predictor failures return [`ParseError::StreamDecodeError`] in all
/// parse modes. Supported predictors are identity (1) and PNG (10–15); TIFF (2)
/// and other values are explicit errors. Use `PdfDocument::decode_stream` when
/// Filter or DecodeParms contains indirect references.
/// FlateDecode requires a complete zlib stream, including its checksum, in all
/// parse modes. Corrupt or truncated input returns [`ParseError::StreamDecodeError`];
/// an empty result is successful only for genuinely empty decoded content.
/// Implicit raw-deflate/gzip/header/partial recovery is not supported by this
/// byte-only API, even when legacy recovery flags are set in `ParseOptions`.
/// Bytes following the first verified zlib stream are ignored, as with the
/// previous zlib decoder. Predictor postprocessing has its own error policy.
pub fn decode_stream(
    data: &[u8],
    dict: &PdfDictionary,
    _options: &ParseOptions,
) -> ParseResult<Vec<u8>> {
    // Get filter(s) from dictionary
    let filters = match dict.get("Filter") {
        Some(PdfObject::Name(name)) => vec![name.as_str()],
        Some(PdfObject::Array(array)) => {
            let mut filter_names = Vec::new();
            for obj in &array.0 {
                if let PdfObject::Name(name) = obj {
                    filter_names.push(name.as_str());
                } else {
                    return Err(ParseError::SyntaxError {
                        position: 0,
                        message: "Invalid filter in array".to_string(),
                    });
                }
            }
            filter_names
        }
        None => {
            // No filter, return data as-is
            return Ok(data.to_vec());
        }
        _ => {
            return Err(ParseError::SyntaxError {
                position: 0,
                message: "Invalid Filter type".to_string(),
            });
        }
    };

    // Get decode parameters
    let decode_params = dict.get("DecodeParms");

    // Apply filters in order
    let mut result = data.to_vec();
    for (i, filter_name) in filters.iter().enumerate() {
        let filter = Filter::from_name(filter_name).ok_or_else(|| ParseError::SyntaxError {
            position: 0,
            message: format!("Unknown filter: {filter_name}"),
        })?;

        // Get decode parameters for this filter
        let filter_params = get_filter_params(decode_params, i);

        result = apply_filter_with_params(&result, filter, filter_params)?;
    }

    Ok(result)
}

/// Decode stream data while enforcing a caller-provided output bound.
///
/// Unfiltered data is copied only when it fits. Expanding filters enforce the
/// bound while producing output; filters without a bounded implementation are
/// rejected rather than allocating an unchecked intermediate buffer.
/// FlateDecode uses the same completion/checksum and compression-ratio policy
/// as [`decode_stream`], with the smaller of `max_bytes` and the 256 MiB hard cap.
/// Reaching a byte limit never converts incomplete Flate data into success.
pub fn decode_stream_with_limit(
    data: &[u8],
    dict: &PdfDictionary,
    _options: &ParseOptions,
    max_bytes: usize,
) -> ParseResult<Vec<u8>> {
    use super::filter_impls::{
        decode_budget::DecodeBudget,
        jbig2::{DecodeLimits, LimitKind},
    };

    let max_bytes = max_bytes.min(MAX_DECOMPRESSED_SIZE);
    let limits = DecodeLimits {
        max_output_bytes: max_bytes as u64,
        ..DecodeLimits::default()
    };
    let mut budget = DecodeBudget::configured(limits, data.len()).map_err(ParseError::from)?;
    let filters = match dict.get("Filter") {
        Some(PdfObject::Name(name)) => {
            budget
                .reserve(&[(LimitKind::Work, 1)])
                .map_err(ParseError::from)?;
            let mut filters = budget.vector(1).map_err(ParseError::from)?;
            filters.push(name.as_str());
            filters
        }
        Some(PdfObject::Array(array)) => {
            if array.0.is_empty() {
                Vec::new()
            } else {
                budget
                    .reserve(&[(LimitKind::Work, array.0.len() as u64)])
                    .map_err(ParseError::from)?;
                let mut filters = budget.vector(array.0.len()).map_err(ParseError::from)?;
                for object in &array.0 {
                    filters.push(
                        object
                            .as_name()
                            .map(|name| name.as_str())
                            .ok_or_else(|| bounded_decode_syntax("Invalid filter in array"))?,
                    );
                }
                filters
            }
        }
        None => {
            if data.len() > max_bytes {
                return Err(ParseError::StreamDecodeError(format!(
                    "stream exceeds limit of {max_bytes} bytes"
                )));
            }
            budget
                .reserve(&[(LimitKind::Output, data.len() as u64)])
                .map_err(ParseError::from)?;
            return budget.copy(data).map_err(ParseError::from);
        }
        _ => return Err(bounded_decode_syntax("Invalid Filter type")),
    };
    if filters.is_empty() {
        if data.len() > max_bytes {
            return Err(ParseError::StreamDecodeError(format!(
                "stream exceeds limit of {max_bytes} bytes"
            )));
        }
        budget
            .reserve(&[(LimitKind::Output, data.len() as u64)])
            .map_err(ParseError::from)?;
        return budget.copy(data).map_err(ParseError::from);
    }
    let decode_params = dict.get("DecodeParms");
    validate_bounded_decode_params(decode_params, filters.len())?;
    let mut result: Option<Vec<u8>> = None;
    for (index, filter_name) in filters.iter().enumerate() {
        let filter = Filter::from_name(filter_name)
            .ok_or_else(|| bounded_decode_syntax(&format!("Unknown filter: {filter_name}")))?;
        let params = get_bounded_filter_params(decode_params, index);
        let input = result.as_deref().unwrap_or(data);
        let decoded = match filter {
            Filter::FlateDecode
            | Filter::ASCIIHexDecode
            | Filter::ASCII85Decode
            | Filter::RunLengthDecode
            | Filter::LZWDecode => {
                decode_pdf_bounded_byte_filter(input, &filter, params, max_bytes, &mut budget)?
            }
            Filter::CCITTFaxDecode => super::filter_impls::ccitt_bounded::decode_with_budget(
                input,
                params,
                max_bytes,
                &mut budget,
            )?,
            Filter::JBIG2Decode => {
                let globals = decode_jbig2_globals(
                    params,
                    MAX_DECOMPRESSED_SIZE.saturating_sub(input.len()),
                    &mut budget,
                )?;
                super::filter_impls::jbig2::bounded::decode_with_budget(
                    input, &globals, max_bytes, &budget,
                )?
            }
            Filter::JPXDecode => {
                // Charge the exact raster and the worst-case internal
                // sample allocation BEFORE any pixel buffer exists in the
                // jpx layer: an adversarial SIZ can claim a huge image
                // with a few header bytes (the #882 bounded pattern).
                let plan = plan_jpx(input).map_err(jpx_decode_error)?;
                budget.reserve(&[
                    (LimitKind::Output, plan.raster_bytes as u64),
                    (LimitKind::Allocation, plan.alloc_bytes),
                    (LimitKind::Work, plan.width.saturating_mul(plan.height)),
                ])?;
                decode_jpx(input)?
            }
            other => {
                return Err(ParseError::StreamDecodeError(format!(
                    "filter {other:?} has no bounded decoder"
                )))
            }
        };
        if decoded.len() > max_bytes {
            return Err(ParseError::StreamDecodeError(format!(
                "decoded stream exceeds limit of {max_bytes} bytes"
            )));
        }
        result = Some(decoded);
    }
    Ok(result.unwrap_or_default())
}

fn decode_bounded_byte_filter(
    input: &[u8],
    filter: &Filter,
    params: Option<&PdfDictionary>,
    max_bytes: usize,
    budget: &mut super::filter_impls::decode_budget::DecodeBudget,
) -> super::filter_impls::jbig2::contracts::DecodeResult<Vec<u8>> {
    let mut decoded = match filter {
        Filter::FlateDecode => decode_flate_budgeted(input, max_bytes, budget)?,
        Filter::ASCIIHexDecode => decode_ascii_hex_budgeted(input, max_bytes, budget)?,
        Filter::ASCII85Decode | Filter::RunLengthDecode => {
            decode_simple_budgeted(input, filter, max_bytes, budget)?
        }
        Filter::LZWDecode => decode_lzw_budgeted(input, params, max_bytes, budget)?,
        _ => {
            return Err(super::filter_impls::decode_budget::invalid(
                "filter is not a byte-stream filter",
            ))
        }
    };
    if matches!(filter, Filter::FlateDecode | Filter::LZWDecode) {
        decoded = apply_predictor_budgeted(decoded, params, budget)?;
    }
    Ok(decoded)
}

fn decode_pdf_bounded_byte_filter(
    input: &[u8],
    filter: &Filter,
    params: Option<&PdfDictionary>,
    max_bytes: usize,
    budget: &mut super::filter_impls::decode_budget::DecodeBudget,
) -> ParseResult<Vec<u8>> {
    use super::filter_impls::jbig2::{DecodeError, LimitKind};

    let result = decode_bounded_byte_filter(input, filter, params, max_bytes, budget);
    if !matches!(filter, Filter::FlateDecode) {
        return result.map_err(ParseError::from);
    }
    result.map_err(|error| match error {
        DecodeError::InvalidData(message) => {
            ParseError::StreamDecodeError(if message.starts_with("FlateDecode") {
                message
            } else {
                format!("FlateDecode: {message}")
            })
        }
        DecodeError::ResourceLimit {
            resource: LimitKind::Output,
            limit,
        } => ParseError::StreamDecodeError(format!(
            "FlateDecode decompressed size exceeds limit of {limit} bytes"
        )),
        DecodeError::ResourceLimit { resource, limit } => ParseError::StreamDecodeError(format!(
            "FlateDecode {resource:?} limit exceeded ({limit})"
        )),
        other => ParseError::from(other),
    })
}

pub(crate) fn decode_jbig2_globals<'a>(
    params: Option<&'a PdfDictionary>,
    remaining_input: usize,
    budget: &mut super::filter_impls::decode_budget::DecodeBudget,
) -> super::filter_impls::jbig2::contracts::DecodeResult<Cow<'a, [u8]>> {
    use super::filter_impls::decode_budget::invalid;
    use super::filter_impls::jbig2::contracts::LimitKind;

    let Some(params) = params else {
        return Ok(Cow::Borrowed(&[]));
    };
    let Some(PdfObject::Stream(stream)) = params.get("JBIG2Globals") else {
        return match params.get("JBIG2Globals") {
            None => Ok(Cow::Borrowed(&[])),
            Some(PdfObject::Reference(..)) => Err(invalid(
                "resolve JBIG2Globals through PdfDocument before decoding",
            )),
            Some(_) => Err(invalid("JBIG2Globals must be a stream")),
        };
    };
    budget.reserve(&[(
        super::filter_impls::decode_budget::LimitKind::Input,
        stream.data.len() as u64,
    )])?;
    if stream.data.len() > remaining_input {
        return Err(invalid("combined encoded input exceeds limit"));
    }
    let filter_objects = match stream.dict.get("Filter") {
        None => return Ok(Cow::Borrowed(&stream.data)),
        Some(PdfObject::Name(name)) => {
            budget.reserve(&[(LimitKind::Work, 1)])?;
            let mut filters = budget.vector(1)?;
            filters.push(name.as_str());
            filters
        }
        Some(PdfObject::Array(array)) => {
            if array.0.is_empty() {
                Vec::new()
            } else {
                budget.reserve(&[(LimitKind::Work, array.0.len() as u64)])?;
                let mut filters = budget.vector(array.0.len())?;
                for object in &array.0 {
                    filters.push(
                        object
                            .as_name()
                            .map(|name| name.as_str())
                            .ok_or_else(|| invalid("invalid JBIG2Globals filter array"))?,
                    );
                }
                filters
            }
        }
        _ => return Err(invalid("invalid JBIG2Globals Filter type")),
    };
    if filter_objects.is_empty() {
        return Ok(Cow::Borrowed(&stream.data));
    }
    validate_bounded_decode_params(stream.dict.get("DecodeParms"), filter_objects.len())?;
    let mut result = Cow::Borrowed(stream.data.as_slice());
    for (index, name) in filter_objects.iter().enumerate() {
        let filter =
            Filter::from_name(name).ok_or_else(|| invalid("unknown JBIG2Globals filter"))?;
        if !matches!(
            filter,
            Filter::FlateDecode
                | Filter::LZWDecode
                | Filter::ASCIIHexDecode
                | Filter::ASCII85Decode
                | Filter::RunLengthDecode
        ) {
            return Err(invalid("JBIG2Globals only support byte-stream filters"));
        }
        let filter_params = get_bounded_filter_params(stream.dict.get("DecodeParms"), index);
        result = Cow::Owned(decode_bounded_byte_filter(
            &result,
            &filter,
            filter_params,
            remaining_input,
            budget,
        )?);
    }
    Ok(result)
}

pub(crate) fn validate_bounded_decode_params(
    decode_params: Option<&PdfObject>,
    filter_count: usize,
) -> ParseResult<()> {
    let Some(decode_params) = decode_params else {
        return Ok(());
    };
    match decode_params {
        PdfObject::Null => Ok(()),
        PdfObject::Dictionary(_) if filter_count == 1 => Ok(()),
        PdfObject::Dictionary(_) => Err(bounded_decode_syntax(
            "DecodeParms must be an array when Filter contains multiple filters",
        )),
        PdfObject::Array(array) if array.0.len() == filter_count => {
            if array
                .0
                .iter()
                .all(|item| matches!(item, PdfObject::Null | PdfObject::Dictionary(_)))
            {
                Ok(())
            } else {
                Err(bounded_decode_syntax(
                    "DecodeParms array entries must be dictionaries or null",
                ))
            }
        }
        PdfObject::Array(_) => Err(bounded_decode_syntax(
            "DecodeParms array length must match Filter array length",
        )),
        _ => Err(bounded_decode_syntax(
            "DecodeParms must be a dictionary, an array, or null",
        )),
    }
}

pub(crate) fn get_bounded_filter_params(
    decode_params: Option<&PdfObject>,
    index: usize,
) -> Option<&PdfDictionary> {
    match decode_params? {
        PdfObject::Dictionary(dict) => Some(dict),
        PdfObject::Array(array) => array.0.get(index).and_then(PdfObject::as_dict),
        PdfObject::Null => None,
        _ => None,
    }
}

fn copy_with_limit(data: &[u8], max_bytes: usize) -> ParseResult<Vec<u8>> {
    if data.len() > max_bytes {
        return Err(ParseError::StreamDecodeError(format!(
            "stream exceeds limit of {max_bytes} bytes"
        )));
    }
    Ok(data.to_vec())
}

fn bounded_decode_syntax(message: &str) -> ParseError {
    ParseError::SyntaxError {
        position: 0,
        message: message.to_string(),
    }
}

/// Apply a single filter to data (legacy function, use apply_filter_with_params)
#[allow(dead_code)]
pub(crate) fn apply_filter(data: &[u8], filter: Filter) -> ParseResult<Vec<u8>> {
    match filter {
        Filter::FlateDecode => decode_flate(data),
        Filter::ASCIIHexDecode => decode_ascii_hex(data),
        Filter::ASCII85Decode => decode_ascii85(data),
        Filter::LZWDecode => decode_lzw(data, None),
        Filter::RunLengthDecode => decode_run_length(data),
        Filter::CCITTFaxDecode => decode_ccitt(data, None),
        Filter::JBIG2Decode => decode_jbig2(data, None),
        Filter::DCTDecode => decode_dct(data),
        Filter::JPXDecode => decode_jpx(data),
        _ => Err(ParseError::SyntaxError {
            position: 0,
            message: format!("Filter {filter:?} not yet implemented"),
        }),
    }
}

/// Decode one complete zlib stream. There is no implicit repair/partial mode:
/// a Vec-only result cannot communicate that recovered bytes are incomplete.
fn decode_flate(data: &[u8]) -> ParseResult<Vec<u8>> {
    decode_flate_with_limit(data, MAX_DECOMPRESSED_SIZE)
}

#[cfg(feature = "compression")]
fn decode_flate_with_limit(data: &[u8], max_bytes: usize) -> ParseResult<Vec<u8>> {
    inflate_bounded(data, max_bytes, true).map_err(|failure| failure.error)
}

#[cfg(feature = "compression")]
struct FlateFailure {
    error: ParseError,
    partial: Vec<u8>,
    resource_limit: bool,
}

/// Both strict and explicit recovery use the same incremental resource guards.
#[cfg(feature = "compression")]
fn inflate_bounded(data: &[u8], max_bytes: usize, zlib: bool) -> Result<Vec<u8>, FlateFailure> {
    use flate2::{Decompress, FlushDecompress, Status};
    let max_bytes = max_bytes.min(MAX_DECOMPRESSED_SIZE);
    let mut decoder = Decompress::new(zlib);
    let mut result = Vec::new();
    let mut buffer = [0u8; 16384];
    loop {
        let input_before = decoder.total_in();
        let output_before = decoder.total_out();
        let status = decoder.decompress(
            &data[input_before as usize..],
            &mut buffer,
            FlushDecompress::None,
        );
        // The decoder may produce bytes on the call that reports corruption.
        // Check limits BEFORE considering these bytes eligible for recovery.
        let written = (decoder.total_out() - output_before) as usize;
        if written > max_bytes.saturating_sub(result.len()) {
            return Err(FlateFailure {
                error: ParseError::StreamDecodeError(format!(
                    "FlateDecode decompressed size exceeds limit of {max_bytes} bytes"
                )),
                partial: Vec::new(),
                resource_limit: true,
            });
        }
        if let Err(error) = check_compression_ratio(data.len(), result.len() + written) {
            return Err(FlateFailure {
                error: ParseError::StreamDecodeError(format!("FlateDecode failed: {error}")),
                partial: Vec::new(),
                resource_limit: true,
            });
        }
        result.extend_from_slice(&buffer[..written]);
        match status {
            Ok(Status::StreamEnd) => return Ok(result),
            Err(error) => {
                return Err(FlateFailure {
                    error: ParseError::StreamDecodeError(format!("FlateDecode failed: {error}")),
                    partial: result,
                    resource_limit: false,
                })
            }
            _ => (),
        }
        if decoder.total_in() == input_before && written == 0 {
            return Err(FlateFailure {
                error: ParseError::StreamDecodeError(
                    "FlateDecode incomplete or truncated zlib stream".into(),
                ),
                partial: result,
                resource_limit: false,
            });
        }
    }
}

#[cfg(not(feature = "compression"))]
fn decode_flate_with_limit(_data: &[u8], _max_bytes: usize) -> ParseResult<Vec<u8>> {
    Err(ParseError::StreamDecodeError(
        "FlateDecode requires the compression feature".to_string(),
    ))
}

/// Decode ASCIIHexDecode data
fn decode_ascii_hex(data: &[u8]) -> ParseResult<Vec<u8>> {
    decode_ascii_hex_with_limit(data, MAX_DECOMPRESSED_SIZE)
}

fn decode_ascii_hex_with_limit(data: &[u8], max_bytes: usize) -> ParseResult<Vec<u8>> {
    let mut result = Vec::new();
    let mut chars = data.iter().filter(|&&b| !b.is_ascii_whitespace());

    loop {
        let high = match chars.next() {
            Some(&b'>') => break, // End marker
            Some(&ch) => ch,
            None => break,
        };

        let low = match chars.next() {
            Some(&b'>') => {
                // Odd number of digits, pad with 0
                b'0'
            }
            Some(&ch) => ch,
            None => b'0', // Pad with 0
        };

        let high_val = hex_digit_value(high).ok_or_else(|| {
            ParseError::StreamDecodeError(format!("Invalid hex digit: {}", high as char))
        })?;
        let low_val = hex_digit_value(low).ok_or_else(|| {
            ParseError::StreamDecodeError(format!("Invalid hex digit: {}", low as char))
        })?;

        push_bounded(&mut result, (high_val << 4) | low_val, max_bytes)?;

        if low == b'>' {
            break;
        }
    }

    Ok(result)
}

/// Get value of hex digit
fn hex_digit_value(ch: u8) -> Option<u8> {
    match ch {
        b'0'..=b'9' => Some(ch - b'0'),
        b'A'..=b'F' => Some(ch - b'A' + 10),
        b'a'..=b'f' => Some(ch - b'a' + 10),
        _ => None,
    }
}

/// Decode ASCII85Decode data
fn decode_ascii85(data: &[u8]) -> ParseResult<Vec<u8>> {
    decode_ascii85_with_limit(data, MAX_DECOMPRESSED_SIZE)
}

fn decode_ascii85_with_limit(data: &[u8], max_bytes: usize) -> ParseResult<Vec<u8>> {
    let mut result = Vec::new();
    let mut chars = data.iter().filter(|&&b| !b.is_ascii_whitespace());
    let mut group = Vec::with_capacity(5);

    // Skip optional <~ prefix
    let mut ch = match chars.next() {
        Some(&b'<') => {
            if chars.next() == Some(&b'~') {
                // Skip the prefix and get next char
                chars.next()
            } else {
                // Not a valid prefix, treat '<' as data
                Some(&b'<')
            }
        }
        other => other,
    };

    while let Some(&c) = ch {
        match c {
            b'~' => {
                // Check for end marker ~>
                if chars.next() == Some(&b'>') {
                    break;
                } else {
                    return Err(ParseError::StreamDecodeError(
                        "Invalid ASCII85 end marker".to_string(),
                    ));
                }
            }
            b'z' if group.is_empty() => {
                // Special case: 'z' represents four zero bytes
                extend_bounded(&mut result, &[0, 0, 0, 0], max_bytes)?;
            }
            b'!'..=b'u' => {
                group.push(c);
                if group.len() == 5 {
                    // Decode complete group
                    let value = group
                        .iter()
                        .enumerate()
                        .map(|(i, &ch)| (ch - b'!') as u32 * 85u32.pow(4 - i as u32))
                        .sum::<u32>();

                    extend_bounded(
                        &mut result,
                        &[
                            (value >> 24) as u8,
                            (value >> 16) as u8,
                            (value >> 8) as u8,
                            value as u8,
                        ],
                        max_bytes,
                    )?;

                    group.clear();
                }
            }
            _ => {
                return Err(ParseError::StreamDecodeError(format!(
                    "Invalid ASCII85 character: {}",
                    c as char
                )));
            }
        }
        ch = chars.next();
    }

    // Handle incomplete final group
    if !group.is_empty() {
        // Save original length to know how many bytes to output
        let original_len = group.len();

        // Pad with 'u' (84)
        while group.len() < 5 {
            group.push(b'u');
        }

        let value = group
            .iter()
            .enumerate()
            .map(|(i, &ch)| (ch - b'!') as u32 * 85u32.pow(4 - i as u32))
            .sum::<u32>();

        // Only output the number of bytes that were actually encoded
        let output_bytes = original_len - 1;
        for i in 0..output_bytes {
            push_bounded(&mut result, (value >> (24 - 8 * i)) as u8, max_bytes)?;
        }
    }

    Ok(result)
}

fn push_bounded(result: &mut Vec<u8>, byte: u8, max_bytes: usize) -> ParseResult<()> {
    if result.len() >= max_bytes {
        return Err(ParseError::StreamDecodeError(format!(
            "decoded stream exceeds limit of {max_bytes} bytes"
        )));
    }
    result.push(byte);
    Ok(())
}

fn extend_bounded(result: &mut Vec<u8>, bytes: &[u8], max_bytes: usize) -> ParseResult<()> {
    if bytes.len() > max_bytes.saturating_sub(result.len()) {
        return Err(ParseError::StreamDecodeError(format!(
            "decoded stream exceeds limit of {max_bytes} bytes"
        )));
    }
    result.extend_from_slice(bytes);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::objects::{PdfArray, PdfDictionary, PdfName, PdfObject};

    #[test]
    fn shared_jbig2_globals_input_is_charged_once_per_pdf_image() {
        use crate::parser::filter_impls::decode_budget::DecodeBudget;
        use crate::parser::filter_impls::jbig2::{DecodeError, DecodeLimits, LimitKind};
        use crate::parser::objects::PdfStream;

        let globals =
            include_bytes!("../../tests/fixtures/issue882/two-page-shared-pdf-globals.jb2");
        let encoded = format!(
            "{}>",
            globals
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        )
        .into_bytes();
        let mut stream_dict = PdfDictionary::new();
        stream_dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("ASCIIHexDecode".into())),
        );
        let mut params = PdfDictionary::new();
        params.insert(
            "JBIG2Globals".into(),
            PdfObject::Stream(PdfStream {
                dict: stream_dict,
                data: encoded.clone(),
            }),
        );

        for (page, expected) in [
            (
                include_bytes!("../../tests/fixtures/issue882/two-page-shared-pdf-page1.jb2")
                    .as_slice(),
                &[0xbf][..],
            ),
            (
                include_bytes!("../../tests/fixtures/issue882/two-page-shared-pdf-page2.jb2")
                    .as_slice(),
                &[0x5f, 0xbf][..],
            ),
        ] {
            let exact = (page.len() + encoded.len()) as u64;
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_input_bytes: exact,
                    ..DecodeLimits::default()
                },
                page.len(),
            )
            .unwrap();
            let decoded_globals =
                decode_jbig2_globals(Some(&params), encoded.len() + globals.len(), &mut budget)
                    .unwrap();
            assert_eq!(decoded_globals.as_ref(), globals);
            assert_eq!(
                super::super::filter_impls::jbig2::bounded::decode_with_budget(
                    page,
                    &decoded_globals,
                    expected.len(),
                    &budget,
                )
                .unwrap(),
                expected
            );

            let mut below = DecodeBudget::configured(
                DecodeLimits {
                    max_input_bytes: exact - 1,
                    ..DecodeLimits::default()
                },
                page.len(),
            )
            .unwrap();
            assert!(matches!(
                decode_jbig2_globals(Some(&params), encoded.len() + globals.len(), &mut below),
                Err(DecodeError::ResourceLimit {
                    resource: LimitKind::Input,
                    ..
                })
            ));
        }
    }

    #[test]
    fn test_ascii_hex_decode() {
        let data = b"48656C6C6F>";
        let result = decode_ascii_hex(data).unwrap();
        assert_eq!(result, b"Hello");

        let data = b"48 65 6C 6C 6F>"; // With spaces
        let result = decode_ascii_hex(data).unwrap();
        assert_eq!(result, b"Hello");

        let data = b"48656C6C6>"; // Odd number of digits
        let result = decode_ascii_hex(data).unwrap();
        assert_eq!(result, b"Hell`");
    }

    #[test]
    fn test_ascii85_decode() {
        let data = b"87cURD]j7BEbo80~>";
        let result = decode_ascii85(data).unwrap();
        assert_eq!(result, b"Hello world!");

        let data = b"z~>"; // Special case for zeros
        let result = decode_ascii85(data).unwrap();
        assert_eq!(result, &[0, 0, 0, 0]);
    }

    #[test]
    fn test_filter_from_name() {
        assert_eq!(
            Filter::from_name("ASCIIHexDecode"),
            Some(Filter::ASCIIHexDecode)
        );
        assert_eq!(
            Filter::from_name("ASCII85Decode"),
            Some(Filter::ASCII85Decode)
        );
        assert_eq!(Filter::from_name("LZWDecode"), Some(Filter::LZWDecode));
        assert_eq!(Filter::from_name("FlateDecode"), Some(Filter::FlateDecode));
        assert_eq!(
            Filter::from_name("RunLengthDecode"),
            Some(Filter::RunLengthDecode)
        );
        assert_eq!(
            Filter::from_name("CCITTFaxDecode"),
            Some(Filter::CCITTFaxDecode)
        );
        assert_eq!(Filter::from_name("JBIG2Decode"), Some(Filter::JBIG2Decode));
        assert_eq!(Filter::from_name("DCTDecode"), Some(Filter::DCTDecode));
        assert_eq!(Filter::from_name("JPXDecode"), Some(Filter::JPXDecode));
        assert_eq!(Filter::from_name("Crypt"), Some(Filter::Crypt));
        assert_eq!(Filter::from_name("UnknownFilter"), None);
    }

    #[test]
    fn test_filter_equality() {
        assert_eq!(Filter::ASCIIHexDecode, Filter::ASCIIHexDecode);
        assert_ne!(Filter::ASCIIHexDecode, Filter::ASCII85Decode);
        assert_ne!(Filter::FlateDecode, Filter::LZWDecode);
    }

    #[test]
    fn test_filter_clone() {
        let filter = Filter::FlateDecode;
        let cloned = filter.clone();
        assert_eq!(filter, cloned);
    }

    #[test]
    fn test_decode_stream_no_filter() {
        let data = b"Hello, world!";
        let dict = PdfDictionary::new();

        let result = decode_stream(data, &dict, &ParseOptions::default()).unwrap();
        assert_eq!(result, data);
    }

    #[test]
    fn test_decode_stream_single_filter() {
        let data = b"48656C6C6F>";
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".to_string(),
            PdfObject::Name(PdfName("ASCIIHexDecode".to_string())),
        );

        let result = decode_stream(data, &dict, &ParseOptions::default()).unwrap();
        assert_eq!(result, b"Hello");
    }

    #[test]
    fn test_decode_stream_invalid_filter() {
        let data = b"test data";
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".to_string(),
            PdfObject::Name(PdfName("UnknownFilter".to_string())),
        );

        let result = decode_stream(data, &dict, &ParseOptions::default());
        assert!(result.is_err());
    }

    #[test]
    fn test_decode_stream_filter_array() {
        let data = b"48656C6C6F>";
        let mut dict = PdfDictionary::new();
        let filters = vec![PdfObject::Name(PdfName("ASCIIHexDecode".to_string()))];
        dict.insert("Filter".to_string(), PdfObject::Array(PdfArray(filters)));

        let result = decode_stream(data, &dict, &ParseOptions::default()).unwrap();
        assert_eq!(result, b"Hello");
    }

    #[test]
    fn test_decode_stream_invalid_filter_type() {
        let data = b"test data";
        let mut dict = PdfDictionary::new();
        dict.insert("Filter".to_string(), PdfObject::Integer(42)); // Invalid type

        let result = decode_stream(data, &dict, &ParseOptions::default());
        assert!(result.is_err());
    }

    #[test]
    fn test_ascii_hex_decode_empty() {
        let data = b">";
        let result = decode_ascii_hex(data).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_ascii_hex_decode_invalid() {
        let data = b"GG>"; // Invalid hex
        let result = decode_ascii_hex(data);
        assert!(result.is_err());
    }

    #[test]
    fn test_ascii_hex_decode_no_terminator() {
        let data = b"48656C6C6F"; // Missing '>'
        let result = decode_ascii_hex(data).unwrap();
        assert_eq!(result, b"Hello"); // Should work without terminator
    }

    #[test]
    fn test_ascii85_decode_empty() {
        let data = b"~>";
        let result = decode_ascii85(data).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_ascii85_decode_invalid() {
        let data = b"invalid~>";
        let result = decode_ascii85(data);
        assert!(result.is_err());
    }

    #[cfg(feature = "compression")]
    #[test]
    fn test_flate_decode() {
        use flate2::write::ZlibEncoder;
        use flate2::Compression;
        use std::io::Write;

        let original = b"Hello, compressed world!";
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(original).unwrap();
        let compressed = encoder.finish().unwrap();

        let result = decode_flate(&compressed).unwrap();
        assert_eq!(result, original);
    }

    #[cfg(not(feature = "compression"))]
    #[test]
    fn test_flate_decode_not_supported() {
        let data = b"compressed data";
        let result = decode_flate(data);
        assert!(result.is_err());
    }

    #[test]
    fn test_apply_filter() {
        let data = b"48656C6C6F>";
        let result = apply_filter(data, Filter::ASCIIHexDecode).unwrap();
        assert_eq!(result, b"Hello");
    }

    #[test]
    fn test_apply_filter_unsupported() {
        let data = b"test data";
        let unsupported_filters = vec![Filter::Crypt];

        for filter in unsupported_filters {
            let result = apply_filter(data, filter);
            assert!(result.is_err());
        }
    }

    #[test]
    fn test_apply_filter_jpx_rejects_non_codestream() {
        // JPXDecode is wired since #950 M5: garbage is a strict stream
        // error, not "not yet implemented".
        let result = apply_filter(b"test data", Filter::JPXDecode);
        assert!(matches!(&result,
            Err(ParseError::StreamDecodeError(msg)) if msg.starts_with("JPXDecode")));
    }

    fn jpx_gate(name: &str) -> Option<Vec<u8>> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("dev-tools/jpx/data/input")
            .join(format!("p0_{name}.j2k"));
        std::fs::read(&path).ok()
    }

    fn jpx_gate_raster(name: &str) -> Option<Vec<u8>> {
        // The reference PGX payload (8-bit gate streams): 1 byte per sample.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("dev-tools/jpx/data/baseline")
            .join(format!("c1p0_{name}_0.pgx"));
        let raw = std::fs::read(&path).ok()?;
        let nl = raw.iter().position(|&b| b == b'\n')?;
        let header = String::from_utf8_lossy(&raw[..nl]);
        let f: Vec<&str> = header.split_whitespace().collect();
        let w: usize = f[3].parse().unwrap();
        let h: usize = f[4].parse().unwrap();
        assert_eq!(w * h, raw.len() - nl - 1, "PGX payload size");
        Some(raw[nl + 1..].to_vec())
    }

    fn jpx_dict() -> PdfDictionary {
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("JPXDecode".into())),
        );
        dict
    }

    #[test]
    fn bounded_jpx_gate_stream_decodes_to_the_reference_raster() {
        let (Some(bytes), Some(raster)) = (jpx_gate("11"), jpx_gate_raster("11")) else {
            eprintln!("jpx M5: corpus absent, skipping");
            return;
        };
        let decoded =
            decode_stream_with_limit(&bytes, &jpx_dict(), &ParseOptions::default(), raster.len())
                .expect("bounded JPX decode");
        assert_eq!(decoded, raster);
    }

    #[test]
    fn bounded_jpx_fixture_round_trips_without_the_corpus() {
        // Always-run twin of the corpus gate test: a committed self-contained
        // RLCP 3-layer stream through the bounded dispatch.
        let stream = include_bytes!("../../tests/fixtures/issue950/f4-rlcp3.j2k");
        let gray: Vec<u8> = (0..32u32)
            .flat_map(|y| (0..32u32).map(move |x| ((x * 8 + y * 5) % 256) as u8))
            .collect();
        let decoded =
            decode_stream_with_limit(stream, &jpx_dict(), &ParseOptions::default(), 1 << 20)
                .expect("bounded fixture decode");
        assert_eq!(decoded, gray);
    }

    #[test]
    fn bounded_jpx_charges_the_budget_before_allocating() {
        // A SIZ claiming 8000x8000 with only the gate's real codestream
        // bytes must be refused by the budget (never allocated).
        let Some(mut bytes) = jpx_gate("11") else {
            eprintln!("jpx M5: corpus absent, skipping");
            return;
        };
        // SIZ layout: FF4F FF51 Lsiz(2) Rsiz(2) XOsiz(4) YOsiz(4) Xsiz(4)
        // Ysiz(4) XTsiz(4) YTsiz(4). Patch the image and tile extents.
        for offset in [16usize, 20, 24, 28] {
            bytes[offset..offset + 4].copy_from_slice(&8000u32.to_be_bytes());
        }
        let err = decode_stream_with_limit(&bytes, &jpx_dict(), &ParseOptions::default(), 1024)
            .expect_err("8000x8000 must exceed the budget");
        let msg = err.to_string();
        assert!(
            msg.contains("limit") || msg.contains("JPXDecode"),
            "unexpected error: {msg}"
        );
    }

    #[test]
    fn jpx_peels_a_jp2_container_to_the_codestream() {
        // PDF 32000-1 7.4.5: /JPXDecode data is JPEG 2000 wrapped or not;
        // a JP2 wrapper must decode exactly like the raw codestream.
        let Some(stream) = jpx_gate("11") else {
            eprintln!("jpx M5: corpus absent, skipping");
            return;
        };
        let mut wrapped: Vec<u8> = vec![
            0x00, 0x00, 0x00, 0x0C, b'j', b'P', b' ', b' ', 13, 10, 0x87, 10,
        ];
        wrapped.extend_from_slice(&[0, 0, 0, 20, b'f', b't', b'y', b'p', b'j', b'p', b'2', b' ']);
        wrapped.extend_from_slice(&[0, 0, 0, 4, b'j', b'p', b'2', b' ']);
        let jp2c_len = (8 + stream.len()) as u32;
        wrapped.extend_from_slice(&jp2c_len.to_be_bytes());
        wrapped.extend_from_slice(b"jp2c");
        wrapped.extend_from_slice(&stream);
        assert_eq!(
            crate::parser::filter_impls::jpx::decoder::decode_raster(&wrapped)
                .expect("JP2-wrapped decode"),
            crate::parser::filter_impls::jpx::decoder::decode_raster(&stream)
                .expect("raw codestream decode"),
        );

        // A signature without a jp2c box is an explicit error.
        let no_jp2c: Vec<u8> = vec![
            0x00, 0x00, 0x00, 0x0C, b'j', b'P', b' ', b' ', 13, 10, 0x87, 10, 0x00, 0x00, 0x00,
            0x08, b'x', b'x', b'y', b' ',
        ];
        assert!(matches!(
            crate::parser::filter_impls::jpx::decoder::decode_raster(&no_jp2c),
            Err(crate::parser::filter_impls::jpx::codestream::JpxError::Missing(_))
        ));
    }

    #[test]
    fn test_apply_filter_dct_decode() {
        // DCTDecode should now work but expect valid JPEG data
        let invalid_data = b"not jpeg data";
        let result = apply_filter(invalid_data, Filter::DCTDecode);
        assert!(result.is_err()); // Should fail on invalid JPEG

        // Minimal valid JPEG
        let valid_jpeg = vec![
            0xFF, 0xD8, // SOI
            0xFF, 0xD9, // EOI
        ];
        let result = apply_filter(&valid_jpeg, Filter::DCTDecode);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), valid_jpeg); // DCT returns data as-is
    }

    // PNG Predictor Tests for Compressed XRef Streams

    #[test]
    fn test_apply_filter_with_params_no_predictor() {
        let data = b"48656C6C6F>";
        let dict = PdfDictionary::new();

        let result = apply_filter_with_params(data, Filter::ASCIIHexDecode, Some(&dict)).unwrap();
        assert_eq!(result, b"Hello");
    }

    #[test]
    fn test_apply_predictor_none() {
        let data = vec![1, 2, 3, 4];
        let dict = PdfDictionary::new();

        let result = apply_predictor(&data, 1, &dict).unwrap();
        assert_eq!(result, data);
    }

    #[test]
    fn test_apply_predictor_unknown() {
        let data = vec![1, 2, 3, 4];
        let dict = PdfDictionary::new();

        let result = apply_predictor(&data, 99, &dict);
        assert!(matches!(result, Err(ParseError::StreamDecodeError(message))
            if message.contains("unsupported predictor 99")));
    }

    #[test]
    fn test_png_predictor_sub_filter() {
        // Test PNG Sub filter (predictor 1)
        let data = vec![1, 5, 10]; // bytes_per_pixel = 1
        let result = apply_png_sub_filter(&data, 1);
        assert_eq!(result, vec![1, 6, 16]); // 1, 1+5=6, 5+10=15->16 (wrapping)
    }

    #[test]
    fn test_png_predictor_up_filter() {
        // Test PNG Up filter (predictor 2)
        let data = vec![1, 2, 3];
        let prev_row = vec![5, 10, 15];
        let result = apply_png_up_filter(&data, Some(&prev_row));
        assert_eq!(result, vec![6, 12, 18]); // 1+5=6, 2+10=12, 3+15=18
    }

    #[test]
    fn test_png_predictor_up_filter_no_prev() {
        // Test PNG Up filter with no previous row
        let data = vec![1, 2, 3];
        let result = apply_png_up_filter(&data, None);
        assert_eq!(result, vec![1, 2, 3]); // No change when no previous row
    }

    #[test]
    fn test_png_predictor_average_filter() {
        // Test PNG Average filter (predictor 3)
        let data = vec![2, 4]; // bytes_per_pixel = 1
        let prev_row = vec![6, 8];
        let result = apply_png_average_filter(&data, Some(&prev_row), 1);
        // First byte: left=0, up=6, avg=3, result=2+3=5
        // Second byte: left=5, up=8, avg=6, result=4+6=10
        assert_eq!(result, vec![5, 10]);
    }

    #[test]
    fn test_png_predictor_paeth_filter() {
        // Test PNG Paeth filter (predictor 4)
        let data = vec![1, 2]; // bytes_per_pixel = 1
        let prev_row = vec![3, 4];
        let result = apply_png_paeth_filter(&data, Some(&prev_row), 1);
        // Complex Paeth predictor calculation
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn test_paeth_predictor_algorithm() {
        // Test the Paeth predictor algorithm directly
        // For (1, 2, 0): p = 1 + 2 - 0 = 3; pa = |3-1| = 2, pb = |3-2| = 1, pc = |3-0| = 3
        // pb <= pa and pb <= pc, so result is up = 2
        assert_eq!(paeth_predictor(1, 2, 0), 2);

        // For (5, 2, 3): p = 5 + 2 - 3 = 4; pa = |4-5| = 1, pb = |4-2| = 2, pc = |4-3| = 1
        // pa <= pb and pa <= pc (tie with pc), so result is left = 5
        assert_eq!(paeth_predictor(5, 2, 3), 5);

        // For (5, 8, 3): p = 5 + 8 - 3 = 10; pa = |10-5| = 5, pb = |10-8| = 2, pc = |10-3| = 7
        // pb <= pa and pb <= pc, so result is up = 8
        assert_eq!(paeth_predictor(5, 8, 3), 8);
    }

    #[test]
    fn test_get_filter_params_dict() {
        let mut dict = PdfDictionary::new();
        dict.insert("Predictor".to_string(), PdfObject::Integer(12));
        let obj = PdfObject::Dictionary(dict);

        let result = get_filter_params(Some(&obj), 0);
        assert!(result.is_some());
        assert_eq!(
            result.unwrap().get("Predictor"),
            Some(&PdfObject::Integer(12))
        );
    }

    #[test]
    fn test_get_filter_params_array() {
        let mut inner_dict = PdfDictionary::new();
        inner_dict.insert("Predictor".to_string(), PdfObject::Integer(15));

        let array = vec![PdfObject::Dictionary(inner_dict)];
        let obj = PdfObject::Array(crate::parser::objects::PdfArray(array));

        let result = get_filter_params(Some(&obj), 0);
        assert!(result.is_some());
        assert_eq!(
            result.unwrap().get("Predictor"),
            Some(&PdfObject::Integer(15))
        );
    }

    #[test]
    fn test_get_filter_params_none() {
        let result = get_filter_params(None, 0);
        assert!(result.is_none());
    }

    #[cfg(feature = "compression")]
    #[test]
    fn test_compressed_xref_integration() {
        // Integration test: FlateDecode + PNG Predictor
        use flate2::write::ZlibEncoder;
        use flate2::Compression;
        use std::io::Write;
        // Create test data with PNG predictor applied
        let original_data = vec![
            0, 1, 2, // Row 1: predictor=0 (None), data=[1,2]
            0, 3, 4, // Row 2: predictor=0 (None), data=[3,4]
        ];

        // Compress the data
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&original_data).unwrap();
        let compressed = encoder.finish().unwrap();

        // Create decode parameters
        let mut decode_params = PdfDictionary::new();
        decode_params.insert("Predictor".to_string(), PdfObject::Integer(12)); // PNG Optimum
        decode_params.insert("Columns".to_string(), PdfObject::Integer(2));
        decode_params.insert("BitsPerComponent".to_string(), PdfObject::Integer(8));
        decode_params.insert("Colors".to_string(), PdfObject::Integer(1));

        // Apply filter with parameters
        let result =
            apply_filter_with_params(&compressed, Filter::FlateDecode, Some(&decode_params))
                .unwrap();
        assert_eq!(result, vec![1, 2, 3, 4]);
    }

    // LZW Tests

    // Helper function to encode LZW data for testing
    fn encode_lzw_test_data(codes: &[u16]) -> Vec<u8> {
        let mut result = Vec::new();
        let mut bit_buffer = 0u32;
        let mut bits_in_buffer = 0;
        let mut code_size = 9;

        for &code in codes {
            // Add code to buffer
            bit_buffer = (bit_buffer << code_size) | (code as u32);
            bits_in_buffer += code_size;

            // Write complete bytes
            while bits_in_buffer >= 8 {
                let byte = ((bit_buffer >> (bits_in_buffer - 8)) & 0xFF) as u8;
                result.push(byte);
                bits_in_buffer -= 8;
            }

            // Adjust code size if needed (simplified for testing)
            if code == 511 && code_size == 9 {
                code_size = 10;
            } else if code == 1023 && code_size == 10 {
                code_size = 11;
            } else if code == 2047 && code_size == 11 {
                code_size = 12;
            }
        }

        // Write remaining bits
        if bits_in_buffer > 0 {
            let byte = ((bit_buffer << (8 - bits_in_buffer)) & 0xFF) as u8;
            result.push(byte);
        }

        result
    }

    #[test]
    fn test_lzw_decode_simple() {
        // Simple LZW encoded data: "ABC"
        // Codes: 65(A), 66(B), 67(C), 257(EOD)
        let codes = vec![65, 66, 67, 257];
        let data = encode_lzw_test_data(&codes);
        let result = decode_lzw(&data, None).unwrap();
        assert_eq!(result, b"ABC");
    }

    #[test]
    fn test_lzw_decode_with_repetition() {
        // LZW with repetition: "AAAA"
        // Codes: 65(A), 65(A), 258(AA), 257(EOD)
        let codes = vec![65, 65, 258, 257];
        let data = encode_lzw_test_data(&codes);
        let result = decode_lzw(&data, None).unwrap();
        assert_eq!(result, b"AAAA");
    }

    #[test]
    fn test_lzw_decode_clear_code() {
        // LZW with clear code: "AB" + CLEAR + "CD"
        // Codes: 65(A), 66(B), 256(CLEAR), 67(C), 68(D), 257(EOD)
        let codes = vec![65, 66, 256, 67, 68, 257];
        let data = encode_lzw_test_data(&codes);
        let result = decode_lzw(&data, None).unwrap();
        assert_eq!(result, b"ABCD");
    }

    #[test]
    fn test_lzw_decode_growing_codes() {
        // Test that exercises code size growth from 9 to 10 bits
        // This would need to encode enough unique strings to exceed 512 entries
        // For brevity, we'll test the mechanism with a smaller example
        let mut params = PdfDictionary::new();
        params.insert("EarlyChange".to_string(), PdfObject::Integer(1));

        // Note: Real test data would be longer to actually trigger code size change
        let data = vec![0x08, 0x21, 0x08, 0x61, 0x08, 0x20, 0x80];
        let result = decode_lzw(&data, Some(&params));
        assert!(result.is_ok());
    }

    #[test]
    fn test_lzw_decode_crosses_9_to_10_bit_boundary_early_change() {
        // Regression for issue #415 Bug 2: under EarlyChange=1 (the PDF
        // default) the decoder must widen the code from 9 to 10 bits when the
        // dictionary reaches 2^9 - 1 = 511 entries. A well-distributed payload
        // grows the dictionary well past that boundary; weezl (TIFF/PDF
        // early-change LZW) is the trusted encoder, so a byte-identical
        // round-trip proves the boundary is handled. The previous `2^width`
        // threshold widened one entry too late and desynced the bitstream,
        // surfacing as `LZW decode error: invalid code <N>`.
        let payload: Vec<u8> = (0..2000u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
            .collect();
        let encoded = weezl::encode::Encoder::with_tiff_size_switch(weezl::BitOrder::Msb, 8)
            .encode(&payload)
            .expect("weezl LZW encode");

        let mut params = PdfDictionary::new();
        params.insert("EarlyChange".to_string(), PdfObject::Integer(1));

        let decoded =
            decode_lzw(&encoded, Some(&params)).expect("decode LZW across 9->10 bit boundary");
        assert_eq!(
            decoded, payload,
            "round-trip must be byte-identical across the 9->10 bit code-width boundary"
        );
    }

    #[test]
    fn test_lzw_decode_crosses_boundary_no_early_change() {
        // Companion to the EarlyChange=1 case: with EarlyChange=0 the writer
        // widens the code at 2^width entries (the original/GIF timing). weezl's
        // non-TIFF encoder produces exactly this stream. The previous
        // `2^width + 1` threshold was one entry too late here too (issue #415
        // Bug 2 notes both branches were off by one).
        let payload: Vec<u8> = (0..2000u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
            .collect();
        let encoded = weezl::encode::Encoder::new(weezl::BitOrder::Msb, 8)
            .encode(&payload)
            .expect("weezl LZW encode (no early change)");

        let mut params = PdfDictionary::new();
        params.insert("EarlyChange".to_string(), PdfObject::Integer(0));

        let decoded = decode_lzw(&encoded, Some(&params))
            .expect("decode LZW (EarlyChange=0) across the code-width boundary");
        assert_eq!(
            decoded, payload,
            "round-trip must be byte-identical with EarlyChange=0 across the boundary"
        );
    }

    #[test]
    fn test_lzw_decode_early_change_false() {
        let mut params = PdfDictionary::new();
        params.insert("EarlyChange".to_string(), PdfObject::Integer(0));

        // Simple test with EarlyChange=0
        let codes = vec![65, 66, 67, 257];
        let data = encode_lzw_test_data(&codes);
        let result = decode_lzw(&data, Some(&params)).unwrap();
        assert_eq!(result, b"ABC");
    }

    #[test]
    fn test_lzw_decode_invalid_code() {
        // Invalid code that references non-existent dictionary entry
        let data = vec![0x08, 0x21, 0xFF, 0xFF, 0x00];
        let result = decode_lzw(&data, None);
        assert!(result.is_err());
    }

    #[test]
    fn test_lzw_decode_empty() {
        // Just EOD code
        let codes = vec![257];
        let data = encode_lzw_test_data(&codes);
        let result = decode_lzw(&data, None).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_lzw_bit_reader() {
        let data = vec![0b10101010, 0b11001100, 0b11110000];
        let mut reader = LzwBitReader::new(&data);

        // Read 4 bits: should be 1010
        assert_eq!(reader.read_bits(4), Some(0b1010));

        // Read 8 bits: should be 10101100
        assert_eq!(reader.read_bits(8), Some(0b10101100));

        // Read 6 bits: should be 110011
        assert_eq!(reader.read_bits(6), Some(0b110011));

        // Read 6 bits: should be 110000
        assert_eq!(reader.read_bits(6), Some(0b110000));

        // Try to read more bits than available
        assert_eq!(reader.read_bits(8), None);
    }

    #[test]
    fn test_lzw_bit_reader_edge_cases() {
        let data = vec![0xFF];
        let mut reader = LzwBitReader::new(&data);

        // Read 0 bits
        assert_eq!(reader.read_bits(0), None);

        // Read more than 16 bits
        assert_eq!(reader.read_bits(17), None);

        // Read all 8 bits
        assert_eq!(reader.read_bits(8), Some(0xFF));

        // No more data
        assert_eq!(reader.read_bits(1), None);
    }

    #[test]
    fn test_apply_filter_lzw() {
        // Test the legacy apply_filter function with LZW
        let codes = vec![65, 66, 67, 257];
        let data = encode_lzw_test_data(&codes);
        let result = apply_filter(&data, Filter::LZWDecode).unwrap();
        assert_eq!(result, b"ABC");
    }

    #[test]
    fn test_apply_filter_with_params_lzw() {
        // Test apply_filter_with_params with LZW and parameters
        let mut params = PdfDictionary::new();
        params.insert("EarlyChange".to_string(), PdfObject::Integer(0));

        let codes = vec![65, 66, 67, 257];
        let data = encode_lzw_test_data(&codes);
        let result = apply_filter_with_params(&data, Filter::LZWDecode, Some(&params)).unwrap();
        assert_eq!(result, b"ABC");
    }

    // RunLengthDecode Tests

    #[test]
    fn test_run_length_decode_literal() {
        // Literal copy: length=2 (copy 3 bytes), data="ABC"
        let data = vec![2, b'A', b'B', b'C'];
        let result = decode_run_length(&data).unwrap();
        assert_eq!(result, b"ABC");
    }

    #[test]
    fn test_run_length_decode_repeat() {
        // Repeat: length=-3 (repeat 4 times), byte='X'
        let data = vec![253u8, b'X']; // -3 as u8 = 253
        let result = decode_run_length(&data).unwrap();
        assert_eq!(result, b"XXXX");
    }

    #[test]
    fn test_run_length_decode_mixed() {
        // Mixed: literal "AB", repeat 'C' 3 times, literal "DE"
        let data = vec![
            1, b'A', b'B', // literal: copy 2 bytes
            254u8, b'C', // repeat: -2 as u8 = 254, repeat 3 times
            1, b'D', b'E', // literal: copy 2 bytes
        ];
        let result = decode_run_length(&data).unwrap();
        assert_eq!(result, b"ABCCCDE");
    }

    #[test]
    fn test_run_length_decode_eod() {
        // Test EOD marker (-128)
        let data = vec![0, b'A', 128u8, 1, b'B', b'C']; // 128u8 = -128 as i8
        let result = decode_run_length(&data).unwrap();
        assert_eq!(result, b"A"); // Only first byte before EOD
    }

    #[test]
    fn test_run_length_decode_empty() {
        // Empty input
        let data = vec![];
        let result = decode_run_length(&data).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn test_run_length_decode_single_literal() {
        // Single byte literal: length=0 (copy 1 byte)
        let data = vec![0, b'Z'];
        let result = decode_run_length(&data).unwrap();
        assert_eq!(result, b"Z");
    }

    #[test]
    fn test_run_length_decode_single_repeat() {
        // Single byte repeat: length=-1 (repeat 2 times)
        let data = vec![255u8, b'Y']; // -1 as u8 = 255
        let result = decode_run_length(&data).unwrap();
        assert_eq!(result, b"YY");
    }

    #[test]
    fn test_run_length_decode_max_repeat() {
        // Maximum repeat: length=-127 (repeat 128 times)
        let data = vec![129u8, b'M']; // -127 as u8 = 129
        let result = decode_run_length(&data).unwrap();
        assert_eq!(result.len(), 128);
        assert!(result.iter().all(|&b| b == b'M'));
    }

    #[test]
    fn test_run_length_decode_max_literal() {
        // Maximum literal: length=127 (copy 128 bytes)
        let mut data = vec![127];
        data.extend((0..128).map(|i| i as u8));
        let result = decode_run_length(&data).unwrap();
        assert_eq!(result.len(), 128);
        assert_eq!(result, (0..128).map(|i| i as u8).collect::<Vec<u8>>());
    }

    #[test]
    fn test_run_length_decode_error_literal_overflow() {
        // Literal copy with insufficient data
        let data = vec![5, b'A', b'B']; // Says copy 6 bytes but only 2 available
        let result = decode_run_length(&data);
        assert!(result.is_err());
    }

    #[test]
    fn test_run_length_decode_error_missing_repeat_byte() {
        // Repeat without byte to repeat
        let data = vec![254u8]; // -2 as u8, but no byte follows
        let result = decode_run_length(&data);
        assert!(result.is_err());
    }

    #[test]
    fn test_apply_filter_run_length() {
        // Test the legacy apply_filter function with RunLengthDecode
        let data = vec![2, b'X', b'Y', b'Z'];
        let result = apply_filter(&data, Filter::RunLengthDecode).unwrap();
        assert_eq!(result, b"XYZ");
    }

    #[test]
    fn test_apply_filter_with_params_run_length() {
        // Test apply_filter_with_params with RunLengthDecode
        let data = vec![254u8, b'A', 1, b'B', b'C']; // "AAA" + "BC"
        let result = apply_filter_with_params(&data, Filter::RunLengthDecode, None).unwrap();
        assert_eq!(result, b"AAABC");
    }

    fn minimal_jbig2_page_stream(width: u32, height: u32) -> Vec<u8> {
        fn segment_header(number: u32, kind: u8, page: u8, length: u32) -> Vec<u8> {
            let mut header = Vec::with_capacity(11);
            header.extend_from_slice(&number.to_be_bytes());
            header.push(kind);
            header.push(0); // no referred-to segments
            header.push(page);
            header.extend_from_slice(&length.to_be_bytes());
            header
        }

        let mut stream = segment_header(0, 48, 1, 19);
        stream.extend_from_slice(&width.to_be_bytes());
        stream.extend_from_slice(&height.to_be_bytes());
        stream.extend_from_slice(&7200u32.to_be_bytes());
        stream.extend_from_slice(&7200u32.to_be_bytes());
        stream.push(0); // page flags
        stream.extend_from_slice(&0u16.to_be_bytes());
        stream
    }

    #[test]
    fn test_bounded_jbig2_decodes_page_with_exact_output_budget() {
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("JBIG2Decode".into())),
        );
        let stream = minimal_jbig2_page_stream(8, 8);

        let decoded = decode_stream_with_limit(&stream, &dict, &ParseOptions::default(), 8)
            .expect("bounded JBIG2 must decode a valid 8x8 page");
        assert_eq!(decoded, [0xff; 8]);
    }

    #[test]
    fn test_bounded_pdf_jbig2_closes_unknown_height_at_final_stripe() {
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("JBIG2Decode".into())),
        );
        let mut stream = minimal_jbig2_page_stream(8, u32::MAX);
        stream[28..30].copy_from_slice(&0x8002u16.to_be_bytes());
        assert!(decode_stream_with_limit(&stream, &dict, &ParseOptions::default(), 2).is_err());
        stream.extend_from_slice(&[0, 0, 0, 1, 50, 0, 1, 0, 0, 0, 4, 0, 0, 0, 1]);
        assert_eq!(
            decode_stream_with_limit(&stream, &dict, &ParseOptions::default(), 2).unwrap(),
            [0xff; 2]
        );
    }

    #[test]
    fn test_bounded_pdf_jbig2_rejects_embedded_end_markers() {
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("JBIG2Decode".into())),
        );
        for marker in [
            [0, 0, 0, 1, 49, 0, 1, 0, 0, 0, 0],
            [0, 0, 0, 1, 51, 0, 0, 0, 0, 0, 0],
        ] {
            let mut stream = minimal_jbig2_page_stream(8, 8);
            stream.extend_from_slice(&marker);
            assert!(decode_stream_with_limit(&stream, &dict, &ParseOptions::default(), 8).is_err());
        }
    }

    #[test]
    fn test_bounded_pdf_jbig2_requires_global_segments_in_globals_stream() {
        use crate::parser::objects::PdfStream;

        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("JBIG2Decode".into())),
        );
        let mut stream = minimal_jbig2_page_stream(8, 8);
        stream[3] = 1;
        let global = [0, 0, 0, 0, 62, 0, 0, 0, 0, 0, 4, 0, 0, 0, 0];
        stream.extend_from_slice(&global);
        assert!(decode_stream_with_limit(&stream, &dict, &ParseOptions::default(), 8).is_err());
        stream.truncate(30);
        let mut params = PdfDictionary::new();
        params.insert(
            "JBIG2Globals".into(),
            PdfObject::Stream(PdfStream {
                dict: PdfDictionary::new(),
                data: global.to_vec(),
            }),
        );
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params));
        assert_eq!(
            decode_stream_with_limit(&stream, &dict, &ParseOptions::default(), 8).unwrap(),
            [0xff; 8]
        );
    }

    #[test]
    fn test_bounded_jbig2_rejects_page_over_output_budget() {
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("JBIG2Decode".into())),
        );
        let stream = minimal_jbig2_page_stream(8, 8);

        let error = decode_stream_with_limit(&stream, &dict, &ParseOptions::default(), 7)
            .expect_err("bounded JBIG2 must reject output larger than the budget");
        assert!(error.to_string().contains("limit"), "{error}");
    }

    #[test]
    fn test_bounded_ccitt_decodes_one_dimensional_white_row() {
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("CCITTFaxDecode".into())),
        );
        let mut params = PdfDictionary::new();
        params.insert("K".into(), PdfObject::Integer(0));
        params.insert("Columns".into(), PdfObject::Integer(8));
        params.insert("Rows".into(), PdfObject::Integer(1));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params));

        // T.4 white run length 8 is 10011. Remaining bits are row padding.
        let decoded = decode_stream_with_limit(&[0b1001_1000], &dict, &ParseOptions::default(), 1)
            .expect("bounded CCITT must decode a valid one-row image");
        assert_eq!(decoded, [0xFF]);
    }

    #[test]
    fn bounded_ccitt_group3_mixed_rows_match_independent_encoder_in_public_filter() {
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("CCITTFaxDecode".into())),
        );
        let mut params = PdfDictionary::new();
        params.insert("K".into(), PdfObject::Integer(4));
        params.insert("Columns".into(), PdfObject::Integer(16));
        params.insert("Rows".into(), PdfObject::Integer(4));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params.clone()));

        // OxiArc oxiarc-tiff 0.4.2, T.4 Group 3 mixed rows with the
        // uncompressed extension enabled. The source pixels are independent.
        let encoded = [
            0x00, 0x18, 0x07, 0xd5, 0x2a, 0x81, 0x00, 0x0a, 0xed, 0xdc, 0x00, 0x50, 0xc3, 0x80,
            0x08, 0x0f, 0x99, 0x66, 0x02,
        ];
        let expected = [0xaa, 0x55, 0xcc, 0x33, 0xf0, 0x0f, 0x99, 0x66];
        assert_eq!(
            decode_stream_with_limit(&encoded, &dict, &ParseOptions::default(), 8).unwrap(),
            expected
        );
        assert!(decode_stream_with_limit(&encoded, &dict, &ParseOptions::default(), 7).is_err());

        params.insert("K".into(), PdfObject::Integer(i64::MAX));
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params));
        assert_eq!(
            decode_stream_with_limit(&encoded, &dict, &ParseOptions::default(), 8).unwrap(),
            expected
        );
    }

    #[test]
    fn bounded_ccitt_group4_uncompressed_exit_crosses_rows_in_public_filter() {
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("CCITTFaxDecode".into())),
        );
        let mut params = PdfDictionary::new();
        params.insert("K".into(), PdfObject::Integer(-1));
        params.insert("Columns".into(), PdfObject::Integer(4));
        params.insert("Rows".into(), PdfObject::Integer(2));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params.clone()));

        // T.6 table 4: enter uncompressed mode, one black pixel, then an
        // exit word whose four white pixels straddle the row boundary.
        let encoded = [0x03, 0xc8, 0x01, 0xc0];
        assert_eq!(
            decode_stream_with_limit(&encoded, &dict, &ParseOptions::default(), 2).unwrap(),
            [0x20, 0x10]
        );
        assert!(decode_stream_with_limit(&encoded, &dict, &ParseOptions::default(), 1).is_err());

        params.insert("BlackIs1".into(), PdfObject::Boolean(false));
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params));
        assert_eq!(
            decode_stream_with_limit(&encoded, &dict, &ParseOptions::default(), 2).unwrap(),
            [0xd0, 0xe0]
        );
    }

    #[test]
    fn bounded_ccitt_group4_normative_modes_match_independent_fax_vectors() {
        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/issue882/ccitt-t6-group4.json"
        ))
        .unwrap();
        let width = manifest["width"].as_u64().unwrap() as usize;
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("CCITTFaxDecode".into())),
        );
        for vector in manifest["vectors"].as_array().unwrap() {
            let name = vector["name"].as_str().unwrap();
            let hex = vector["encoded_hex"].as_str().unwrap();
            let encoded: Vec<u8> = hex
                .as_bytes()
                .chunks_exact(2)
                .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                .collect();
            let rows = vector["black_runs"].as_array().unwrap();
            for k in [-1, i64::MIN] {
                for black_is_one in [true, false] {
                    let mut params = PdfDictionary::new();
                    params.insert("K".into(), PdfObject::Integer(k));
                    params.insert("Columns".into(), PdfObject::Integer(width as i64));
                    params.insert("Rows".into(), PdfObject::Integer(0));
                    params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
                    params.insert("BlackIs1".into(), PdfObject::Boolean(black_is_one));
                    dict.insert("DecodeParms".into(), PdfObject::Dictionary(params));
                    let mut expected = Vec::with_capacity(rows.len() * width.div_ceil(8));
                    for runs in rows {
                        let mut pixels = vec![false; width];
                        for run in runs.as_array().unwrap() {
                            let start = run[0].as_u64().unwrap() as usize;
                            let end = run[1].as_u64().unwrap() as usize;
                            pixels[start..end].fill(true);
                        }
                        for chunk in pixels.chunks(8) {
                            let mut byte = 0u8;
                            for (bit, pixel) in chunk.iter().enumerate() {
                                byte |= u8::from(*pixel == black_is_one) << (7 - bit);
                            }
                            expected.push(byte);
                        }
                    }
                    let decoded = decode_stream_with_limit(
                        &encoded,
                        &dict,
                        &ParseOptions::default(),
                        expected.len(),
                    )
                    .unwrap_or_else(|error| {
                        panic!("{name}, K={k}, BlackIs1={black_is_one}: {error}")
                    });
                    assert_eq!(decoded, expected, "{name}, K={k}, BlackIs1={black_is_one}");
                    assert!(
                        decode_stream_with_limit(
                            &encoded,
                            &dict,
                            &ParseOptions::default(),
                            expected.len() - 1,
                        )
                        .is_err(),
                        "{name}, K={k}, BlackIs1={black_is_one}: undersized output"
                    );
                }
            }
        }
    }

    #[test]
    fn bounded_ccitt_group4_cross_rows_match_separate_t6_table_decoder() {
        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/issue882/ccitt-t6-uncompressed-oracle.json"
        ))
        .unwrap();
        let hex_bytes = |hex: &str| -> Vec<u8> {
            hex.as_bytes()
                .chunks_exact(2)
                .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                .collect()
        };
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("CCITTFaxDecode".into())),
        );
        for vector in manifest["vectors"].as_array().unwrap() {
            let name = vector["name"].as_str().unwrap();
            let encoded = hex_bytes(vector["encoded_hex"].as_str().unwrap());
            let expected = hex_bytes(vector["raster_hex"].as_str().unwrap());
            let mut params = PdfDictionary::new();
            params.insert("K".into(), PdfObject::Integer(-1));
            params.insert(
                "Columns".into(),
                PdfObject::Integer(vector["width"].as_i64().unwrap()),
            );
            params.insert("Rows".into(), PdfObject::Integer(0));
            params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
            params.insert("BlackIs1".into(), PdfObject::Boolean(true));
            dict.insert("DecodeParms".into(), PdfObject::Dictionary(params));
            assert_eq!(
                decode_stream_with_limit(&encoded, &dict, &ParseOptions::default(), expected.len())
                    .unwrap_or_else(|error| panic!("{name}: {error}")),
                expected,
                "{name}"
            );
            assert!(
                decode_stream_with_limit(
                    &encoded,
                    &dict,
                    &ParseOptions::default(),
                    expected.len() - 1,
                )
                .is_err(),
                "{name}: undersized output"
            );
        }
    }

    #[test]
    fn bounded_ccitt_group4_row_termination_does_not_copy_or_pad_input() {
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("CCITTFaxDecode".into())),
        );
        let mut params = PdfDictionary::new();
        params.insert("K".into(), PdfObject::Integer(-1));
        params.insert("Columns".into(), PdfObject::Integer(8));
        params.insert("Rows".into(), PdfObject::Integer(1));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params.clone()));

        // V(0) codes a white line in one bit. The output must be decoded
        // pixels, never the compressed byte 0x80 or an invented second row.
        let one_row = [0x80];
        assert_eq!(
            decode_stream_with_limit(&one_row, &dict, &ParseOptions::default(), 1).unwrap(),
            [0x00]
        );
        assert!(decode_stream_with_limit(&one_row, &dict, &ParseOptions::default(), 0).is_err());
        params.insert("Rows".into(), PdfObject::Integer(2));
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params.clone()));
        assert_eq!(
            decode_stream_with_limit(&one_row, &dict, &ParseOptions::default(), 2).unwrap(),
            [0x00]
        );

        params.insert("Rows".into(), PdfObject::Integer(0));
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params.clone()));
        assert_eq!(
            decode_stream_with_limit(&one_row, &dict, &ParseOptions::default(), 1).unwrap(),
            [0x00]
        );

        // With EndOfBlock=true, the same finite input lacks its exact EOFB.
        params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params));
        assert!(decode_stream_with_limit(&one_row, &dict, &ParseOptions::default(), 1).is_err());
        assert!(decode_stream_with_limit(&[0x00], &dict, &ParseOptions::default(), 1).is_err());
    }

    #[test]
    fn test_bounded_ccitt_unknown_rows_honors_exact_output_limit() {
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("CCITTFaxDecode".into())),
        );
        let mut params = PdfDictionary::new();
        params.insert("K".into(), PdfObject::Integer(0));
        params.insert("Columns".into(), PdfObject::Integer(8));
        params.insert("Rows".into(), PdfObject::Integer(0));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params));

        // Two five-bit white rows, followed by EOD fill to the byte boundary.
        let encoded = [0x9c, 0xc0];
        assert_eq!(
            decode_stream_with_limit(&encoded, &dict, &ParseOptions::default(), 2).unwrap(),
            [0xff; 2]
        );
        assert!(decode_stream_with_limit(&encoded, &dict, &ParseOptions::default(), 1).is_err());
    }

    #[test]
    fn test_bounded_ccitt_stops_at_eod_before_declared_rows() {
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("CCITTFaxDecode".into())),
        );
        let mut params = PdfDictionary::new();
        params.insert("K".into(), PdfObject::Integer(0));
        params.insert("Columns".into(), PdfObject::Integer(8));
        params.insert("Rows".into(), PdfObject::Integer(2));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params));

        // One complete white row in five bits; the stream ends before Rows=2.
        assert_eq!(
            decode_stream_with_limit(&[0x98], &dict, &ParseOptions::default(), 1).unwrap(),
            [0xff]
        );
        assert!(
            decode_stream_with_limit(&[0x98, 0x00], &dict, &ParseOptions::default(), 2).is_err()
        );
    }

    #[test]
    fn bounded_ccitt_rejects_unaligned_codes_after_explicit_eol() {
        let mut params = PdfDictionary::new();
        params.insert("K".into(), PdfObject::Integer(0));
        params.insert("Columns".into(), PdfObject::Integer(8));
        params.insert("Rows".into(), PdfObject::Integer(2));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        params.insert("EncodedByteAlign".into(), PdfObject::Boolean(true));
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("CCITTFaxDecode".into())),
        );
        for required in [true, false] {
            params.insert("EndOfLine".into(), PdfObject::Boolean(required));
            dict.insert("DecodeParms".into(), PdfObject::Dictionary(params.clone()));
            assert_eq!(
                decode_stream_with_limit(
                    &[0, 1, 0x98, 0, 1, 0x98],
                    &dict,
                    &ParseOptions::default(),
                    2,
                )
                .unwrap(),
                [0xff; 2]
            );
            let error = decode_stream_with_limit(
                &[0, 1, 0x98, 0, 3, 0x30],
                &dict,
                &ParseOptions::default(),
                2,
            )
            .unwrap_err();
            assert!(
                matches!(&error, ParseError::StreamDecodeError(message) if message.contains("byte aligned")),
                "{error}"
            );
        }
    }

    #[test]
    fn bounded_ccitt_public_filter_recovers_damaged_row_with_exact_limit() {
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("CCITTFaxDecode".into())),
        );
        let mut params = PdfDictionary::new();
        params.insert("K".into(), PdfObject::Integer(0));
        params.insert("Columns".into(), PdfObject::Integer(8));
        params.insert("Rows".into(), PdfObject::Integer(3));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        params.insert("DamagedRowsBeforeError".into(), PdfObject::Integer(1));
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params.clone()));

        // Same strip as generate_ccitt_recovery_oracle.py: black, damaged, white.
        let valid = [0x00, 0x13, 0x51, 0x40, 0x06, 0x60, 0x03, 0x30];
        assert_eq!(
            decode_stream_with_limit(&valid, &dict, &ParseOptions::default(), 3).unwrap(),
            [0xff, 0x00, 0x00]
        );
        let encoded = [0x00, 0x13, 0x51, 0x40, 0x07, 0xfc, 0x00, 0x66];
        assert_eq!(
            decode_stream_with_limit(&encoded, &dict, &ParseOptions::default(), 3).unwrap(),
            [0xff, 0xff, 0x00]
        );
        assert!(matches!(
            decode_stream_with_limit(&encoded, &dict, &ParseOptions::default(), 2),
            Err(ParseError::StreamDecodeError(_))
        ));

        params.insert("DamagedRowsBeforeError".into(), PdfObject::Integer(0));
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params));
        assert!(matches!(
            decode_stream_with_limit(&encoded, &dict, &ParseOptions::default(), 3),
            Err(ParseError::StreamDecodeError(_))
        ));
    }

    #[test]
    fn test_bounded_filter_chain_uses_decode_params_for_matching_filter() {
        let mut image_params = PdfDictionary::new();
        image_params.insert("K".into(), PdfObject::Integer(0));
        image_params.insert("Columns".into(), PdfObject::Integer(8));
        image_params.insert("Rows".into(), PdfObject::Integer(1));
        image_params.insert("EndOfBlock".into(), PdfObject::Boolean(false));

        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Array(PdfArray(vec![
                PdfObject::Name(PdfName("ASCIIHexDecode".into())),
                PdfObject::Name(PdfName("CCITTFaxDecode".into())),
            ])),
        );
        dict.insert(
            "DecodeParms".into(),
            PdfObject::Array(PdfArray(vec![
                PdfObject::Null,
                PdfObject::Dictionary(image_params),
            ])),
        );

        assert_eq!(
            decode_stream_with_limit(b"98>", &dict, &ParseOptions::default(), 1).unwrap(),
            [0xFF]
        );
    }

    #[test]
    fn bounded_ccitt_run_length_chain_uses_third_filter_parameters() {
        let mut image_params = PdfDictionary::new();
        image_params.insert("K".into(), PdfObject::Integer(0));
        image_params.insert("Columns".into(), PdfObject::Integer(8));
        image_params.insert("Rows".into(), PdfObject::Integer(1));
        image_params.insert("EndOfBlock".into(), PdfObject::Boolean(false));

        // ASCIIHex -> RunLength (literal 0x98, EOD) -> CCITT white-8.
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Array(PdfArray(vec![
                PdfObject::Name(PdfName("ASCIIHexDecode".into())),
                PdfObject::Name(PdfName("RunLengthDecode".into())),
                PdfObject::Name(PdfName("CCITTFaxDecode".into())),
            ])),
        );
        let decode_params = PdfArray(vec![
            PdfObject::Null,
            PdfObject::Null,
            PdfObject::Dictionary(image_params),
        ]);
        dict.insert(
            "DecodeParms".into(),
            PdfObject::Array(decode_params.clone()),
        );
        let encoded = b"009880>";
        // The largest intermediate is the three-byte RunLength stream.
        assert_eq!(
            decode_stream_with_limit(encoded, &dict, &ParseOptions::default(), 3).unwrap(),
            [0xff]
        );
        let error = decode_stream_with_limit(encoded, &dict, &ParseOptions::default(), 2)
            .expect_err("the three-byte intermediate must exceed the limit");
        assert!(error.to_string().contains("Output limit"), "{error}");

        let mut wrong_params = decode_params.0.clone();
        wrong_params.swap(1, 2);
        dict.insert(
            "DecodeParms".into(),
            PdfObject::Array(PdfArray(wrong_params)),
        );
        let error = decode_stream_with_limit(encoded, &dict, &ParseOptions::default(), 3)
            .expect_err("CCITT must not inherit the preceding filter's parameters");
        assert!(error.to_string().contains("CCITT"), "{error}");

        // RunLength -> ASCIIHex -> CCITT: the byte filters must run in the
        // declared order, since swapping them changes the encoded bytes.
        dict.insert(
            "Filter".into(),
            PdfObject::Array(PdfArray(vec![
                PdfObject::Name(PdfName("RunLengthDecode".into())),
                PdfObject::Name(PdfName("ASCIIHexDecode".into())),
                PdfObject::Name(PdfName("CCITTFaxDecode".into())),
            ])),
        );
        dict.insert(
            "DecodeParms".into(),
            PdfObject::Array(decode_params.clone()),
        );
        let reversed = [2, b'9', b'8', b'>', 128];
        assert_eq!(
            decode_stream_with_limit(&reversed, &dict, &ParseOptions::default(), 3).unwrap(),
            [0xff]
        );
        let error = decode_stream_with_limit(&reversed, &dict, &ParseOptions::default(), 2)
            .expect_err("the three-byte ASCIIHex intermediate must exceed the limit");
        assert!(error.to_string().contains("Output limit"), "{error}");
        let mut wrong_params = decode_params.0.clone();
        wrong_params.swap(1, 2);
        dict.insert(
            "DecodeParms".into(),
            PdfObject::Array(PdfArray(wrong_params)),
        );
        let error = decode_stream_with_limit(&reversed, &dict, &ParseOptions::default(), 3)
            .expect_err("CCITT must use its own DecodeParms entry");
        assert!(error.to_string().contains("CCITT"), "{error}");
    }

    #[cfg(feature = "compression")]
    #[test]
    fn bounded_ccitt_flate_and_asciihex_chains_keep_filter_order_and_parameters() {
        use flate2::{write::ZlibEncoder, Compression};
        use std::io::Write;

        let mut image_params = PdfDictionary::new();
        image_params.insert("K".into(), PdfObject::Integer(0));
        image_params.insert("Columns".into(), PdfObject::Integer(8));
        image_params.insert("Rows".into(), PdfObject::Integer(1));
        image_params.insert("EndOfBlock".into(), PdfObject::Boolean(false));

        let mut dict = PdfDictionary::new();
        dict.insert(
            "DecodeParms".into(),
            PdfObject::Array(PdfArray(vec![
                PdfObject::Null,
                PdfObject::Null,
                PdfObject::Dictionary(image_params),
            ])),
        );
        let filters = |first: &str, second: &str| {
            PdfObject::Array(PdfArray(vec![
                PdfObject::Name(PdfName(first.into())),
                PdfObject::Name(PdfName(second.into())),
                PdfObject::Name(PdfName("CCITTFaxDecode".into())),
            ]))
        };

        // Flate -> ASCIIHex -> CCITT: the Flate stream expands to "98>".
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(b"98>").unwrap();
        let flate_asciihex = encoder.finish().unwrap();
        dict.insert("Filter".into(), filters("FlateDecode", "ASCIIHexDecode"));
        assert_eq!(
            decode_stream_with_limit(&flate_asciihex, &dict, &ParseOptions::default(), 3).unwrap(),
            [0xff]
        );
        assert!(
            decode_stream_with_limit(&flate_asciihex, &dict, &ParseOptions::default(), 2).is_err()
        );

        // ASCIIHex -> Flate -> CCITT: the hex stream expands to zlib bytes.
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&[0x98]).unwrap();
        let compressed_fax = encoder.finish().unwrap();
        let asciihex_flate = format!(
            "{}>",
            compressed_fax
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        );
        dict.insert("Filter".into(), filters("ASCIIHexDecode", "FlateDecode"));
        assert_eq!(
            decode_stream_with_limit(
                asciihex_flate.as_bytes(),
                &dict,
                &ParseOptions::default(),
                compressed_fax.len()
            )
            .unwrap(),
            [0xff]
        );
        assert!(decode_stream_with_limit(
            asciihex_flate.as_bytes(),
            &dict,
            &ParseOptions::default(),
            compressed_fax.len() - 1
        )
        .is_err());
    }

    #[test]
    fn bounded_ccitt_ascii85_and_lzw_chains_keep_filter_order_and_output_limit() {
        let mut image_params = PdfDictionary::new();
        image_params.insert("K".into(), PdfObject::Integer(0));
        image_params.insert("Columns".into(), PdfObject::Integer(8));
        image_params.insert("Rows".into(), PdfObject::Integer(1));
        image_params.insert("EndOfBlock".into(), PdfObject::Boolean(false));

        let mut dict = PdfDictionary::new();
        dict.insert(
            "DecodeParms".into(),
            PdfObject::Array(PdfArray(vec![
                PdfObject::Null,
                PdfObject::Null,
                PdfObject::Dictionary(image_params),
            ])),
        );
        for (first, second, encoded) in [
            // ASCII85 -> LZW -> CCITT: ASCII85 yields 80262020, whose LZW
            // codes are clear, literal 0x98, EOD.
            ("ASCII85Decode", "LZWDecode", b"J0lB]~>".as_slice()),
            // LZW -> ASCII85 -> CCITT: LZW yields "Qi~>".
            (
                "LZWDecode",
                "ASCII85Decode",
                b"\x80\x14M'\xe1\xf4\x04".as_slice(),
            ),
        ] {
            dict.insert(
                "Filter".into(),
                PdfObject::Array(PdfArray(vec![
                    PdfObject::Name(PdfName(first.into())),
                    PdfObject::Name(PdfName(second.into())),
                    PdfObject::Name(PdfName("CCITTFaxDecode".into())),
                ])),
            );
            assert_eq!(
                decode_stream_with_limit(encoded, &dict, &ParseOptions::default(), 4).unwrap(),
                [0xff],
                "{first} then {second}"
            );
            assert!(
                decode_stream_with_limit(encoded, &dict, &ParseOptions::default(), 3).is_err(),
                "{first} then {second} must not exceed the intermediate limit"
            );
        }
    }

    #[test]
    fn bounded_lzw_predictor_before_ccitt_uses_its_own_decode_parameters() {
        let mut predictor_params = PdfDictionary::new();
        for (key, value) in [
            ("Predictor", 15),
            ("Columns", 1),
            ("Colors", 1),
            ("BitsPerComponent", 8),
        ] {
            predictor_params.insert(key.into(), PdfObject::Integer(value));
        }
        let mut ccitt_params = PdfDictionary::new();
        for (key, value) in [("K", 0), ("Columns", 8), ("Rows", 1)] {
            ccitt_params.insert(key.into(), PdfObject::Integer(value));
        }
        ccitt_params.insert("EndOfBlock".into(), PdfObject::Boolean(false));

        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Array(PdfArray(vec![
                PdfObject::Name(PdfName("LZWDecode".into())),
                PdfObject::Name(PdfName("CCITTFaxDecode".into())),
            ])),
        );
        dict.insert(
            "DecodeParms".into(),
            PdfObject::Array(PdfArray(vec![
                PdfObject::Dictionary(predictor_params),
                PdfObject::Dictionary(ccitt_params),
            ])),
        );
        // LZW clear, literal 0x00, literal 0x98, EOD. The PNG predictor
        // removes the first byte before CCITT decodes white-8 from 0x98.
        let encoded = [0x80, 0x00, 0x13, 0x10, 0x10];
        assert_eq!(
            decode_stream_with_limit(&encoded, &dict, &ParseOptions::default(), 2).unwrap(),
            [0xff]
        );
        let error = decode_stream_with_limit(&encoded, &dict, &ParseOptions::default(), 1)
            .expect_err("the two-byte predictor input exceeds the limit");
        assert!(error.to_string().contains("Output limit"), "{error}");
    }

    #[test]
    fn bounded_ccitt_filter_chain_preserves_non_aligned_pixels_and_polarity() {
        use fax::{encoder::Encoder, Color, VecWriter};

        let pixels = [
            Color::Black,
            Color::White,
            Color::Black,
            Color::White,
            Color::Black,
        ];
        let mut encoder = Encoder::new(VecWriter::new());
        encoder.encode_line(pixels.into_iter(), 5).unwrap();
        let encoded = encoder.finish().unwrap().finish();
        let ascii_hex = format!(
            "{}>",
            encoded
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        );

        for (black_is_one, expected) in [(true, 0xa8), (false, 0x50)] {
            let mut image_params = PdfDictionary::new();
            image_params.insert("K".into(), PdfObject::Integer(-1));
            image_params.insert("Columns".into(), PdfObject::Integer(5));
            image_params.insert("Rows".into(), PdfObject::Integer(0));
            image_params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
            image_params.insert("BlackIs1".into(), PdfObject::Boolean(black_is_one));

            let mut single = PdfDictionary::new();
            single.insert(
                "Filter".into(),
                PdfObject::Name(PdfName("CCITTFaxDecode".into())),
            );
            single.insert(
                "DecodeParms".into(),
                PdfObject::Dictionary(image_params.clone()),
            );
            assert_eq!(
                decode_stream_with_limit(&encoded, &single, &ParseOptions::default(), 1).unwrap(),
                [expected],
                "single CCITT, BlackIs1={black_is_one}"
            );
            let error = decode_stream_with_limit(&encoded, &single, &ParseOptions::default(), 0)
                .unwrap_err();
            assert!(
                matches!(&error, ParseError::StreamDecodeError(message) if message.contains("decoded output exceeds byte limit")),
                "single CCITT, BlackIs1={black_is_one}: {error}"
            );

            let mut dict = PdfDictionary::new();
            dict.insert(
                "Filter".into(),
                PdfObject::Array(PdfArray(vec![
                    PdfObject::Name(PdfName("ASCIIHexDecode".into())),
                    PdfObject::Name(PdfName("CCITTFaxDecode".into())),
                ])),
            );
            dict.insert(
                "DecodeParms".into(),
                PdfObject::Array(PdfArray(vec![
                    PdfObject::Null,
                    PdfObject::Dictionary(image_params),
                ])),
            );
            assert_eq!(
                decode_stream_with_limit(
                    ascii_hex.as_bytes(),
                    &dict,
                    &ParseOptions::default(),
                    encoded.len(),
                )
                .unwrap(),
                [expected],
                "BlackIs1={black_is_one}"
            );
        }
    }

    #[test]
    fn bounded_ccitt_accepts_libtiff_fill_bits_before_group3_eol() {
        let fixture = include_str!("../../tests/fixtures/issue882/ccitt-group3-libtiff.txt");
        let line = fixture
            .lines()
            .find(|line| line.starts_with("mode=0 align=1 width=1 "))
            .unwrap();
        let mut fields = line.split_whitespace().skip(3);
        let decode_hex = |value: &str| {
            value
                .as_bytes()
                .chunks_exact(2)
                .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                .collect::<Vec<_>>()
        };
        let encoded = decode_hex(fields.next().unwrap().strip_prefix("encoded=").unwrap());
        let expected = decode_hex(fields.next().unwrap().strip_prefix("expected=").unwrap());
        let mut params = PdfDictionary::new();
        params.insert("K".into(), PdfObject::Integer(0));
        params.insert("Columns".into(), PdfObject::Integer(1));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("EncodedByteAlign".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        for rows in [0, 12] {
            let mut image_params = params.clone();
            image_params.insert("Rows".into(), PdfObject::Integer(rows));
            let mut dict = PdfDictionary::new();
            dict.insert(
                "Filter".into(),
                PdfObject::Name(PdfName("CCITTFaxDecode".into())),
            );
            dict.insert("DecodeParms".into(), PdfObject::Dictionary(image_params));
            assert_eq!(
                decode_stream_with_limit(&encoded, &dict, &ParseOptions::default(), expected.len())
                    .unwrap(),
                expected,
                "Rows={rows}"
            );
            assert!(decode_stream_with_limit(
                &encoded,
                &dict,
                &ParseOptions::default(),
                expected.len() - 1
            )
            .is_err());
        }
    }

    #[test]
    fn bounded_ccitt_mixed_group3_accepts_rows_without_optional_eol() {
        // One 1D white row followed by one 2D V(0) white row, without EOLs.
        let mut params = PdfDictionary::new();
        params.insert("K".into(), PdfObject::Integer(2));
        params.insert("Columns".into(), PdfObject::Integer(8));
        params.insert("Rows".into(), PdfObject::Integer(2));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("CCITTFaxDecode".into())),
        );
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params.clone()));
        assert_eq!(
            decode_stream_with_limit(&[0b1100_1101], &dict, &ParseOptions::default(), 2).unwrap(),
            [0xff, 0xff]
        );
        // Poppler's image extraction of the same 1D/2D strip yields these
        // contrasting white/black rows without an EOL marker.
        assert_eq!(
            decode_stream_with_limit(&[0xcc, 0x4d, 0x45], &dict, &ParseOptions::default(), 2,)
                .unwrap(),
            [0xff, 0x00]
        );
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params.clone()));
        assert!(
            decode_stream_with_limit(&[0b1100_1101], &dict, &ParseOptions::default(), 2).is_err()
        );
        assert!(
            decode_stream_with_limit(&[0xcc, 0x4d, 0x45], &dict, &ParseOptions::default(), 2)
                .is_err()
        );
        params.insert("EndOfLine".into(), PdfObject::Boolean(false));
        params.insert("EncodedByteAlign".into(), PdfObject::Boolean(true));
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params));
        assert_eq!(
            decode_stream_with_limit(
                &[0xcc, 0x13, 0x51, 0x40],
                &dict,
                &ParseOptions::default(),
                2,
            )
            .unwrap(),
            [0xff, 0x00]
        );
        assert!(decode_stream_with_limit(
            &[0xce, 0x13, 0x51, 0x40],
            &dict,
            &ParseOptions::default(),
            2,
        )
        .unwrap_err()
        .to_string()
        .contains("nonzero encoded byte alignment bit"));
    }

    #[test]
    fn bounded_ccitt_group4_optional_eol_matches_extracted_pixels() {
        let mut params = PdfDictionary::new();
        params.insert("K".into(), PdfObject::Integer(-1));
        params.insert("Columns".into(), PdfObject::Integer(8));
        params.insert("Rows".into(), PdfObject::Integer(2));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("CCITTFaxDecode".into())),
        );
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params.clone()));
        // Both strips extract as white then black with Poppler 24.02.0.
        let without_eol = [0x93, 0x51, 0x40];
        let with_eol = [0x00, 0x18, 0x00, 0x93, 0x51, 0x40];
        for encoded in [without_eol.as_slice(), with_eol.as_slice()] {
            assert_eq!(
                decode_stream_with_limit(encoded, &dict, &ParseOptions::default(), 2).unwrap(),
                [0xff, 0x00]
            );
        }
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params));
        assert!(
            decode_stream_with_limit(&without_eol, &dict, &ParseOptions::default(), 2).is_err()
        );
        assert_eq!(
            decode_stream_with_limit(&with_eol, &dict, &ParseOptions::default(), 2).unwrap(),
            [0xff, 0x00]
        );
    }

    #[test]
    fn bounded_filter_chain_applies_output_bound_to_each_stage() {
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Array(PdfArray(vec![
                PdfObject::Name(PdfName("ASCIIHexDecode".into())),
                PdfObject::Name(PdfName("RunLengthDecode".into())),
            ])),
        );
        dict.insert(
            "DecodeParms".into(),
            PdfObject::Array(PdfArray(vec![PdfObject::Null, PdfObject::Null])),
        );

        // ASCIIHex emits three bytes; RunLength then emits two. Each stage is
        // independently bounded, while shared allocation accounting covers
        // the intermediate and final buffers.
        assert_eq!(
            decode_stream_with_limit(b"ff4180>", &dict, &ParseOptions::default(), 3).unwrap(),
            b"AA"
        );
    }

    #[test]
    fn test_bounded_ccitt_rejects_invalid_decode_params_types() {
        let mut params = PdfDictionary::new();
        params.insert("K".into(), PdfObject::Name(PdfName("two".into())));
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("CCITTFaxDecode".into())),
        );
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(params));
        assert!(decode_stream_with_limit(&[0x98], &dict, &ParseOptions::default(), 1).is_err());
    }

    // ─── Decompression Bomb Protection Tests ──────────────────────────────

    #[cfg(feature = "compression")]
    fn compress_for_limit_test(data: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut encoder =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    #[cfg(feature = "compression")]
    #[test]
    fn test_flate_bound_within_limit() {
        let data = vec![42u8; 1000];
        let result = decode_flate_with_limit(&compress_for_limit_test(&data), 2000).unwrap();
        assert_eq!(result.len(), 1000);
    }

    #[cfg(feature = "compression")]
    #[test]
    fn test_flate_bound_at_exact_limit() {
        let data = vec![42u8; 1000];
        let result = decode_flate_with_limit(&compress_for_limit_test(&data), 1000).unwrap();
        assert_eq!(result.len(), 1000);
    }

    #[cfg(feature = "compression")]
    #[test]
    fn test_flate_bound_exceeds_limit() {
        let data = vec![42u8; 2000];
        let result = decode_flate_with_limit(&compress_for_limit_test(&data), 1000);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(
            err.to_string().contains("exceeds limit"),
            "Expected decompression limit error, got: {}",
            err
        );
    }

    #[test]
    fn test_check_compression_ratio_normal() {
        // 10x ratio is fine
        assert!(check_compression_ratio(100, 1000).is_ok());
    }

    #[test]
    fn test_check_compression_ratio_small_output_high_ratio_allowed() {
        // A high ratio at a SMALL absolute output is allowed: such an output
        // cannot be a decompression bomb (bounded by MAX_DECOMPRESSED_SIZE) and
        // legitimate flat images reach DEFLATE's ~1032:1 max (issue #286).
        assert!(check_compression_ratio(1, 1001).is_ok());
        assert!(check_compression_ratio(1074, 1_085_400).is_ok());
    }

    #[test]
    fn test_check_compression_ratio_large_output_high_ratio_rejected() {
        // Above the output floor, a high ratio is still rejected as a bomb.
        let big = RATIO_GUARD_MIN_OUTPUT + 1;
        assert!(check_compression_ratio(big / 2000, big).is_err());
    }

    #[test]
    fn test_check_compression_ratio_large_output_low_ratio_allowed() {
        // A large output with a sane ratio is fine.
        let big = RATIO_GUARD_MIN_OUTPUT + 1;
        assert!(check_compression_ratio(big / 10, big).is_ok());
    }

    #[test]
    fn test_check_compression_ratio_at_exact_floor_allowed() {
        // The gate is `output > floor`, so an output exactly at the floor is not
        // policed even with an absurd ratio.
        assert!(check_compression_ratio(1, RATIO_GUARD_MIN_OUTPUT).is_ok());
    }

    #[test]
    fn test_check_compression_ratio_zero_input() {
        // Zero input size should not cause division by zero
        assert!(check_compression_ratio(0, 1000).is_ok());
    }

    #[cfg(feature = "compression")]
    #[test]
    fn test_flate_normal_data_succeeds() {
        use flate2::write::ZlibEncoder;
        use flate2::Compression;
        use std::io::Write;

        // Normal data: 100KB of realistic content (not highly repetitive)
        // This should succeed — well within both size and ratio limits
        let mut original = Vec::with_capacity(100_000);
        for i in 0..100_000u32 {
            original.push((i % 256) as u8);
        }
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&original).unwrap();
        let compressed = encoder.finish().unwrap();

        let result = decode_flate(&compressed);
        assert!(result.is_ok());
        assert_eq!(result.unwrap().len(), 100_000);
    }

    #[cfg(feature = "compression")]
    #[test]
    fn test_flate_high_ratio_small_output_now_decodes() {
        use flate2::write::ZlibEncoder;
        use flate2::Compression;
        use std::io::Write;

        // 2 MB of zeros → ~2 KB compressed (ratio ~1000:1). This is a small
        // output and must now decode fully rather than be rejected (issue #286).
        let original = vec![0u8; 2 * 1024 * 1024];
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
        encoder.write_all(&original).unwrap();
        let compressed = encoder.finish().unwrap();

        let result = decode_flate(&compressed).expect("small output must decode");
        assert_eq!(result.len(), original.len());
    }

    #[cfg(feature = "compression")]
    #[test]
    fn test_flate_large_high_ratio_still_rejected() {
        // A genuinely large expansion above the output floor is still rejected as
        // a bomb. check_compression_ratio is the gate; exercise it directly with
        // a >floor output to avoid allocating tens of MB in the test.
        let big = RATIO_GUARD_MIN_OUTPUT + 1;
        let result = check_compression_ratio(big / 2000, big);
        assert!(result.is_err(), "large high-ratio output must be rejected");
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("Suspicious compression ratio"));
    }

    #[cfg(feature = "compression")]
    #[test]
    fn test_flate_bound_empty_input() {
        let data: Vec<u8> = Vec::new();
        let result = decode_flate_with_limit(&compress_for_limit_test(&data), 1000).unwrap();
        assert!(result.is_empty());
    }

    #[cfg(feature = "compression")]
    #[test]
    fn test_flate_high_ratio_small_output_decodes_issue_286() {
        use flate2::write::ZlibEncoder;
        use flate2::Compression;
        use std::io::Write;

        // Issue #286: mitosis.pdf has a 600x603 DeviceRGB image whose 1074 bytes
        // of FlateDecode expand to exactly 1_085_400 bytes (ratio ~1010:1).
        // DEFLATE's theoretical maximum is ~1032:1, so a legitimate near-uniform
        // image routinely exceeds the old 1000:1 guard. Such a SMALL output (a
        // few MB) cannot be a decompression bomb (the hard guard is the 256 MB
        // absolute cap), so it must decode fully rather than be rejected and
        // silently returned as empty.
        let original = vec![0u8; 1_085_400];
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
        encoder.write_all(&original).unwrap();
        let compressed = encoder.finish().unwrap();
        assert!(
            original.len() / compressed.len() > MAX_COMPRESSION_RATIO,
            "test premise: ratio {} must exceed the guard {}",
            original.len() / compressed.len(),
            MAX_COMPRESSION_RATIO
        );

        let decoded = decode_flate(&compressed).expect("decode must succeed");
        assert_eq!(
            decoded.len(),
            original.len(),
            "must decode the full image, not return empty"
        );
    }
}

/// Apply a single filter to data with parameters (enhanced version)
pub(crate) fn apply_filter_with_params(
    data: &[u8],
    filter: Filter,
    params: Option<&PdfDictionary>,
) -> ParseResult<Vec<u8>> {
    let applies_predictor = matches!(filter, Filter::FlateDecode | Filter::LZWDecode);
    let result = match filter {
        // DecodeParms cannot turn failed decompression into already-decoded data.
        // Predictor postprocessing remains separate from Flate integrity checks.
        Filter::FlateDecode => decode_flate(data)?,
        Filter::ASCIIHexDecode => decode_ascii_hex(data)?,
        Filter::ASCII85Decode => decode_ascii85(data)?,
        Filter::LZWDecode => decode_lzw(data, params)?,
        Filter::RunLengthDecode => decode_run_length(data)?,
        Filter::CCITTFaxDecode => decode_ccitt(data, params)?,
        Filter::JBIG2Decode => decode_jbig2(data, params)?,
        Filter::DCTDecode => decode_dct(data)?,
        Filter::JPXDecode => decode_jpx(data)?,
        _ => {
            return Err(ParseError::SyntaxError {
                position: 0,
                message: format!("Filter {filter:?} not yet implemented"),
            });
        }
    };

    if applies_predictor {
        apply_declared_predictor(result, params)
    } else {
        Ok(result)
    }
}

/// Get filter parameters for a specific filter index
pub(crate) fn get_filter_params(
    decode_params: Option<&PdfObject>,
    index: usize,
) -> Option<&PdfDictionary> {
    match decode_params {
        Some(PdfObject::Dictionary(dict)) => Some(dict),
        Some(PdfObject::Array(array)) => array.0.get(index).and_then(PdfObject::as_dict),
        _ => None,
    }
}

fn predictor_integer(params: &PdfDictionary, name: &str, default: i64) -> ParseResult<i64> {
    match params.get(name) {
        None | Some(PdfObject::Null) => Ok(default),
        Some(PdfObject::Integer(value)) => Ok(*value),
        _ => Err(ParseError::StreamDecodeError(format!(
            "predictor {name} must be an integer"
        ))),
    }
}

fn predictor_dimension(params: &PdfDictionary, name: &str) -> ParseResult<usize> {
    let value = predictor_integer(params, name, 1)?;
    usize::try_from(value)
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(|| {
            ParseError::StreamDecodeError(format!(
                "predictor {name} must be a positive representable integer"
            ))
        })
}

/// Byte-only APIs cannot report recovery, so predictor failures always propagate.
fn apply_declared_predictor(data: Vec<u8>, params: Option<&PdfDictionary>) -> ParseResult<Vec<u8>> {
    let Some(params) = params else {
        return Ok(data);
    };
    let predictor = predictor_integer(params, "Predictor", 1)?;
    if predictor == 1 {
        return Ok(data);
    }
    apply_predictor(&data, predictor, params)
}

/// Apply a supported predictor; TIFF (2) and unknown values are explicit errors.
fn apply_predictor(data: &[u8], predictor: i64, params: &PdfDictionary) -> ParseResult<Vec<u8>> {
    match predictor {
        1 => Ok(data.to_vec()),
        10..=15 => apply_png_predictor_advanced(data, predictor as u32, params),
        _ => Err(ParseError::StreamDecodeError(format!(
            "unsupported predictor {predictor}"
        ))),
    }
}

/// Apply PNG predictor functions (values 10-15)
fn apply_png_predictor_advanced(
    data: &[u8],
    _predictor: u32,
    params: &PdfDictionary,
) -> ParseResult<Vec<u8>> {
    // Validate signed values and types before converting or allocating rows.
    let columns = predictor_dimension(params, "Columns")?;
    let colors = predictor_dimension(params, "Colors")?;
    let bpc = predictor_integer(params, "BitsPerComponent", 8)?;
    if !matches!(bpc, 1 | 2 | 4 | 8 | 16) {
        return Err(ParseError::StreamDecodeError(format!(
            "PNG predictor: unsupported BitsPerComponent {bpc}"
        )));
    }
    let bpc = bpc as usize;
    let bytes_per_pixel = colors
        .checked_mul(bpc)
        .and_then(|bits| bits.checked_add(7))
        .map(|bits| bits / 8)
        .ok_or_else(|| ParseError::StreamDecodeError("PNG predictor pixel size overflow".into()))?;

    // Each PNG row contains the full sample payload plus one filter byte.
    // `/Columns` counts pixels, not bytes, for multi-component images.
    let row_bytes = columns
        .checked_mul(colors)
        .and_then(|samples| samples.checked_mul(bpc))
        .and_then(|bits| bits.checked_add(7))
        .map(|bits| bits / 8)
        .ok_or_else(|| ParseError::StreamDecodeError("PNG predictor row size overflow".into()))?;
    let row_size = row_bytes
        .checked_add(1)
        .ok_or_else(|| ParseError::StreamDecodeError("PNG predictor row size overflow".into()))?;

    if data.len() % row_size != 0 {
        return Err(ParseError::StreamDecodeError(
            "PNG predictor: data length not multiple of row size".to_string(),
        ));
    }

    let num_rows = data.len() / row_size;
    let mut result = Vec::with_capacity(row_bytes * num_rows);

    for row in 0..num_rows {
        let row_start = row * row_size;
        let predictor_byte = data[row_start];
        let row_data = &data[row_start + 1..row_start + row_size];

        // Apply PNG filter based on predictor byte
        let filtered_row = match predictor_byte {
            0 => {
                // None filter - no prediction
                row_data.to_vec()
            }
            1 => {
                // Sub filter - each byte is prediction from byte to the left
                apply_png_sub_filter(row_data, bytes_per_pixel)
            }
            2 => {
                // Up filter - each byte is prediction from byte above
                let prev_row = if row > 0 {
                    Some(&result[(row - 1) * row_bytes..row * row_bytes])
                } else {
                    None
                };
                apply_png_up_filter(row_data, prev_row)
            }
            3 => {
                // Average filter
                let prev_row = if row > 0 {
                    Some(&result[(row - 1) * row_bytes..row * row_bytes])
                } else {
                    None
                };
                apply_png_average_filter(row_data, prev_row, bytes_per_pixel)
            }
            4 => {
                // Paeth filter
                let prev_row = if row > 0 {
                    Some(&result[(row - 1) * row_bytes..row * row_bytes])
                } else {
                    None
                };
                apply_png_paeth_filter(row_data, prev_row, bytes_per_pixel)
            }
            _ => {
                return Err(ParseError::StreamDecodeError(format!(
                    "PNG predictor: unknown filter type {predictor_byte}"
                )));
            }
        };

        result.extend_from_slice(&filtered_row);
    }

    Ok(result)
}

/// Apply PNG Sub filter (predictor 1)
fn apply_png_sub_filter(data: &[u8], bytes_per_pixel: usize) -> Vec<u8> {
    let mut result = Vec::with_capacity(data.len());

    for (i, &byte) in data.iter().enumerate() {
        if i < bytes_per_pixel {
            result.push(byte);
        } else {
            result.push(byte.wrapping_add(result[i - bytes_per_pixel]));
        }
    }

    result
}

/// Apply PNG Up filter (predictor 2)
fn apply_png_up_filter(data: &[u8], prev_row: Option<&[u8]>) -> Vec<u8> {
    let mut result = Vec::with_capacity(data.len());

    for (i, &byte) in data.iter().enumerate() {
        let up_byte = prev_row.and_then(|row| row.get(i)).unwrap_or(&0);
        result.push(byte.wrapping_add(*up_byte));
    }

    result
}

/// Apply PNG Average filter (predictor 3)
fn apply_png_average_filter(
    data: &[u8],
    prev_row: Option<&[u8]>,
    bytes_per_pixel: usize,
) -> Vec<u8> {
    let mut result = Vec::with_capacity(data.len());

    for (i, &byte) in data.iter().enumerate() {
        let left_byte = if i < bytes_per_pixel {
            0
        } else {
            result[i - bytes_per_pixel]
        };
        let up_byte = prev_row.and_then(|row| row.get(i)).unwrap_or(&0);
        let average = ((left_byte as u16 + *up_byte as u16) / 2) as u8;
        result.push(byte.wrapping_add(average));
    }

    result
}

/// Apply PNG Paeth filter (predictor 4)
fn apply_png_paeth_filter(data: &[u8], prev_row: Option<&[u8]>, bytes_per_pixel: usize) -> Vec<u8> {
    let mut result = Vec::with_capacity(data.len());

    for (i, &byte) in data.iter().enumerate() {
        let left_byte = if i < bytes_per_pixel {
            0
        } else {
            result[i - bytes_per_pixel]
        };
        let up_byte = prev_row.and_then(|row| row.get(i)).unwrap_or(&0);
        let up_left_byte = if i < bytes_per_pixel {
            0
        } else {
            *prev_row
                .and_then(|row| row.get(i - bytes_per_pixel))
                .unwrap_or(&0)
        };

        let paeth = paeth_predictor(left_byte, *up_byte, up_left_byte);
        result.push(byte.wrapping_add(paeth));
    }

    result
}

/// Paeth predictor algorithm
fn paeth_predictor(left: u8, up: u8, up_left: u8) -> u8 {
    let p = left as i16 + up as i16 - up_left as i16;
    let pa = (p - left as i16).abs();
    let pb = (p - up as i16).abs();
    let pc = (p - up_left as i16).abs();

    if pa <= pb && pa <= pc {
        left
    } else if pb <= pc {
        up
    } else {
        up_left
    }
}

/// Decode LZWDecode compressed data
///
/// Implements the LZW decompression algorithm as specified in PDF Reference 1.7
/// Section 3.3.3. The PDF variant of LZW uses variable-length codes starting at
/// 9 bits and growing up to 12 bits.
fn decode_lzw(data: &[u8], params: Option<&PdfDictionary>) -> ParseResult<Vec<u8>> {
    decode_lzw_with_limit(data, params, MAX_DECOMPRESSED_SIZE)
}

fn decode_lzw_with_limit(
    data: &[u8],
    params: Option<&PdfDictionary>,
    max_bytes: usize,
) -> ParseResult<Vec<u8>> {
    // Get parameters
    let early_change = params
        .and_then(|p| p.get("EarlyChange"))
        .and_then(|v| v.as_integer())
        .map(|v| v != 0)
        .unwrap_or(true); // Default is 1 (true) for PDF

    // LZW constants
    const MIN_BITS: u32 = 9;
    const MAX_BITS: u32 = 12;
    const CLEAR_CODE: u16 = 256;
    const EOD_CODE: u16 = 257;
    #[allow(dead_code)]
    const FIRST_CODE: u16 = 258;

    // Initialize the dictionary with single-byte strings
    let mut dictionary: Vec<Vec<u8>> = Vec::with_capacity(4096);
    for i in 0..=255 {
        dictionary.push(vec![i]);
    }
    // Add clear and EOD codes
    dictionary.push(vec![]); // 256 - Clear
    dictionary.push(vec![]); // 257 - EOD

    let mut result = Vec::new();
    let mut bit_reader = LzwBitReader::new(data);
    let mut code_size = MIN_BITS;
    let mut prev_code: Option<u16> = None;

    while let Some(c) = bit_reader.read_bits(code_size) {
        let code = c as u16;

        if code == EOD_CODE {
            break;
        }

        if code == CLEAR_CODE {
            // Reset dictionary and code size
            dictionary.truncate(258);
            code_size = MIN_BITS;
            prev_code = None;
            continue;
        }

        // Handle the code
        if let Some(prev) = prev_code {
            let string = if (code as usize) < dictionary.len() {
                // Code is in dictionary
                dictionary[code as usize].clone()
            } else if code as usize == dictionary.len() {
                // Special case: code == next entry to be added
                let mut s = dictionary[prev as usize].clone();
                s.push(dictionary[prev as usize][0]);
                s
            } else {
                return Err(ParseError::StreamDecodeError(format!(
                    "LZW decode error: invalid code {code}"
                )));
            };

            // Output the string
            result.extend_from_slice(&string);

            // Decompression bomb check
            if result.len() > max_bytes {
                return Err(ParseError::StreamDecodeError(format!(
                    "LZW decompressed size exceeds {max_bytes} byte limit"
                )));
            }

            // Add new entry to dictionary
            if dictionary.len() < 4096 {
                let mut new_entry = dictionary[prev as usize].clone();
                new_entry.push(string[0]);
                dictionary.push(new_entry);

                // Increase code size if necessary
                let dict_size = dictionary.len();
                // ISO 32000-1 §7.4.4.2: with EarlyChange=1 (the default) the
                // writer widens the code once the table holds 2^width - 1
                // entries; without early change, at 2^width. Using 2^width /
                // 2^width + 1 here widened one entry too late and desynced the
                // bitstream past 511/1023/2047 entries (issue #415 Bug 2).
                let threshold = if early_change {
                    (1 << code_size) - 1
                } else {
                    1 << code_size
                };

                if dict_size >= threshold as usize && code_size < MAX_BITS {
                    code_size += 1;
                }
            }
        } else {
            // First code after clear
            if (code as usize) < dictionary.len() {
                result.extend_from_slice(&dictionary[code as usize]);
            } else {
                return Err(ParseError::StreamDecodeError(format!(
                    "LZW decode error: invalid first code {code}"
                )));
            }
        }

        prev_code = Some(code);
    }

    Ok(result)
}

/// Bit reader for LZW decompression
struct LzwBitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    bit_pos: u8,
}

impl<'a> LzwBitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            byte_pos: 0,
            bit_pos: 0,
        }
    }

    /// Read n bits from the stream (MSB first)
    fn read_bits(&mut self, n: u32) -> Option<u32> {
        if n == 0 || n > 16 {
            return None;
        }

        let mut result = 0u32;
        let mut bits_read = 0;

        while bits_read < n {
            if self.byte_pos >= self.data.len() {
                return None;
            }

            let bits_available = 8 - self.bit_pos;
            let bits_to_read = (n - bits_read).min(bits_available as u32);

            // Extract bits from current byte
            let mask = ((1u32 << bits_to_read) - 1) as u8;
            let shift = bits_available - bits_to_read as u8;
            let bits = (self.data[self.byte_pos] >> shift) & mask;

            result = (result << bits_to_read) | (bits as u32);
            bits_read += bits_to_read;
            self.bit_pos += bits_to_read as u8;

            if self.bit_pos >= 8 {
                self.bit_pos = 0;
                self.byte_pos += 1;
            }
        }

        Some(result)
    }
}

/// Decode RunLengthDecode compressed data
///
/// Implements the Run Length Encoding decompression as specified in PDF Reference 1.7
/// Section 3.3.4. Run-length encoding compresses sequences of identical bytes.
fn decode_run_length(data: &[u8]) -> ParseResult<Vec<u8>> {
    decode_run_length_with_limit(data, MAX_DECOMPRESSED_SIZE)
}

fn decode_run_length_with_limit(data: &[u8], max_bytes: usize) -> ParseResult<Vec<u8>> {
    let mut result = Vec::new();
    let mut i = 0;

    while i < data.len() {
        let length = data[i] as i8;
        i += 1;

        if length == -128 {
            // EOD marker
            break;
        } else if length >= 0 {
            // Copy next length+1 bytes literally
            let count = (length as usize) + 1;
            if i + count > data.len() {
                return Err(ParseError::StreamDecodeError(
                    "RunLength decode error: insufficient data for literal copy".to_string(),
                ));
            }
            result.extend_from_slice(&data[i..i + count]);
            i += count;
        } else {
            // Repeat next byte (-length)+1 times
            if i >= data.len() {
                return Err(ParseError::StreamDecodeError(
                    "RunLength decode error: missing byte to repeat".to_string(),
                ));
            }
            let repeat_byte = data[i];
            let count = ((-length) as usize) + 1;
            for _ in 0..count {
                result.push(repeat_byte);
            }
            i += 1;
        }

        // Decompression bomb check
        if result.len() > max_bytes {
            return Err(ParseError::StreamDecodeError(format!(
                "RunLength decompressed size exceeds {max_bytes} byte limit"
            )));
        }
    }

    Ok(result)
}
