//! PDF LZW with fixed-size prefix tables and a non-materializing sizing pass.
#[cfg(test)]
use super::extend_bounded;
use super::{LzwBitReader, ParseError, ParseResult, PdfDictionary, PdfObject};
use crate::parser::filter_impls::decode_budget::DecodeBudget;
use crate::parser::filter_impls::jbig2::{contracts::DecodeResult, LimitKind};

type Sink<'a> = dyn FnMut(usize, Option<&[u8]>) -> ParseResult<()> + 'a;

fn invalid() -> ParseError {
    ParseError::StreamDecodeError("LZW decode error: invalid code or prefix".into())
}

fn decode(
    data: &[u8],
    params: Option<&PdfDictionary>,
    materialize: bool,
    emit: &mut Sink<'_>,
) -> ParseResult<()> {
    let early = match params.and_then(|p| p.get("EarlyChange")) {
        None | Some(PdfObject::Integer(1)) => true,
        Some(PdfObject::Integer(0)) => false,
        Some(_) => {
            return Err(ParseError::StreamDecodeError(
                "LZW DecodeParms EarlyChange must be integer 0 or 1".into(),
            ))
        }
    };
    let mut prefix = [0u16; 4096];
    let mut suffix = [0u8; 4096];
    let mut first = [0u8; 4096];
    let mut lengths = [0u16; 4096];
    for code in 0..256 {
        suffix[code] = code as u8;
        first[code] = code as u8;
        lengths[code] = 1;
    }
    let mut stack = [0u8; 4096];
    let mut next = 258usize;
    let mut width = 9;
    let mut previous: Option<usize> = None;
    let mut reader = LzwBitReader::new(data);
    let mut saw_eod = false;
    while let Some(code) = reader.read_bits(width) {
        let code = code as usize;
        match code {
            257 => {
                saw_eod = true;
                break;
            }
            256 => {
                next = 258;
                width = 9;
                previous = None;
                continue;
            }
            _ => {}
        }
        let head = if code < next {
            first[code]
        } else if code == next && next < 4096 {
            first[previous.ok_or_else(invalid)?]
        } else {
            return Err(invalid());
        };
        if let Some(prev) = previous {
            if next < 4096 {
                prefix[next] = prev as u16;
                suffix[next] = head;
                first[next] = first[prev];
                lengths[next] = lengths[prev].checked_add(1).ok_or_else(invalid)?;
                next += 1;
                let threshold = (1usize << width) - usize::from(early);
                if next >= threshold && width < 12 {
                    width += 1;
                }
            }
        } else if code >= 256 {
            return Err(invalid());
        }
        let length = usize::from(lengths[code]);
        if length == 0 || length > stack.len() {
            return Err(invalid());
        }
        if materialize {
            let mut current = code;
            for byte in stack[..length].iter_mut().rev() {
                *byte = suffix[current];
                current = usize::from(prefix[current]);
            }
            emit(length, Some(&stack[..length]))?;
        } else {
            // Dictionary lengths avoid expanding strings during sizing.
            emit(length, None)?;
        }
        previous = Some(code);
    }
    if saw_eod {
        Ok(())
    } else {
        Err(ParseError::StreamDecodeError(
            "LZW decode error: missing end-of-data code".into(),
        ))
    }
}

#[cfg(test)]
fn decode_lzw_with_limit(
    data: &[u8],
    params: Option<&PdfDictionary>,
    max_bytes: usize,
) -> ParseResult<Vec<u8>> {
    let mut output = Vec::new();
    decode(data, params, true, &mut |_, bytes| {
        extend_bounded(&mut output, bytes.unwrap(), max_bytes)
    })?;
    Ok(output)
}

pub(crate) fn decode_lzw_budgeted(
    data: &[u8],
    params: Option<&PdfDictionary>,
    max_bytes: usize,
    budget: &mut DecodeBudget,
) -> DecodeResult<Vec<u8>> {
    let max_bytes = max_bytes.min(budget.remaining(LimitKind::Output) as usize);
    // Five fixed tables/buffers are initialized on each of the two passes.
    // Charge that fixed work too, so chains of tiny LZW streams cannot bypass it.
    const INITIALIZATION_WORK: u64 = 2 * 4096 * 5;
    budget.reserve(&[(
        LimitKind::Work,
        INITIALIZATION_WORK + data.len() as u64 * 2 + 1,
    )])?;
    let mut output_size = super::output_limit::OutputSize::new(max_bytes);
    let result = decode(data, params, false, &mut |length, _| {
        output_size.accept(length)
    });
    let size = output_size.finish(result)?;
    budget.reserve(&[(LimitKind::Work, size as u64 * 2)])?;
    let mut output = budget.vector(size)?;
    decode(data, params, true, &mut |_, bytes| {
        output.extend_from_slice(bytes.unwrap());
        Ok(())
    })?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::filter_impls::jbig2::{DecodeError, DecodeLimits};
    use crate::parser::objects::PdfObject;

    #[test]
    fn long_independently_encoded_streams_match_for_both_width_schedules() {
        let mut state = 0x1234_5678u32;
        let payload: Vec<u8> = (0..100_000)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as u8
            })
            .collect();
        for early in [0, 1] {
            let mut encoder = if early == 1 {
                weezl::encode::Encoder::with_tiff_size_switch(weezl::BitOrder::Msb, 8)
            } else {
                weezl::encode::Encoder::new(weezl::BitOrder::Msb, 8)
            };
            let encoded = encoder.encode(&payload).unwrap();
            assert!(encoded.len() > 10_000);
            let mut params = PdfDictionary::new();
            params.insert("EarlyChange".into(), PdfObject::Integer(early));
            assert_eq!(
                decode_lzw_with_limit(&encoded, Some(&params), payload.len()).unwrap(),
                payload
            );
            for delta in [0, 1] {
                let mut budget = DecodeBudget::configured(
                    DecodeLimits {
                        max_allocation_bytes: payload.len() as u64 + 128 - delta,
                        ..DecodeLimits::default()
                    },
                    0,
                )
                .unwrap();
                let result =
                    decode_lzw_budgeted(&encoded, Some(&params), payload.len(), &mut budget);
                if delta == 0 {
                    assert_eq!(result.unwrap(), payload);
                } else {
                    assert!(matches!(
                        result,
                        Err(DecodeError::ResourceLimit {
                            resource: LimitKind::Allocation,
                            ..
                        })
                    ));
                }
            }
        }
    }

    #[test]
    fn next_code_special_case_and_repeated_clear_preserve_bytes() {
        // Explicit nine-bit codewords, independent of either decoder.
        for (codes, expected) in [
            (vec![65u16, 258, 257], b"AAA".as_slice()),
            (vec![256, 256, 65, 258, 256, 66, 257], b"AAAB".as_slice()),
        ] {
            let bits: String = codes.iter().map(|c| format!("{c:09b}")).collect();
            let encoded: Vec<u8> = bits
                .as_bytes()
                .chunks(8)
                .map(|chunk| {
                    chunk
                        .iter()
                        .enumerate()
                        .fold(0, |byte, (index, bit)| byte | ((bit - b'0') << (7 - index)))
                })
                .collect();
            let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
            assert_eq!(
                decode_lzw_budgeted(&encoded, None, 100, &mut budget).unwrap(),
                expected
            );
        }
    }
}
