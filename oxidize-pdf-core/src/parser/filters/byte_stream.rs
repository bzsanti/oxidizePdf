//! Byte filters with stack-only scratch and reusable output sinks.
#[cfg(test)]
use super::extend_bounded;
use super::{Filter, ParseError, ParseResult};
use crate::parser::filter_impls::decode_budget::{invalid, DecodeBudget};
use crate::parser::filter_impls::jbig2::{contracts::DecodeResult, LimitKind};

type Sink<'a> = dyn FnMut(&[u8]) -> ParseResult<()> + 'a;

fn error(message: &str) -> ParseError {
    ParseError::StreamDecodeError(message.into())
}

fn ascii85(data: &[u8], emit: &mut Sink<'_>) -> ParseResult<()> {
    let mut chars = data.iter().copied().filter(|b| !b.is_ascii_whitespace());
    if chars.clone().take(2).eq([b'<', b'~']) {
        chars.next();
        chars.next();
    }
    let mut group = [0u8; 5];
    let mut count = 0;
    let mut saw_eod = false;
    while let Some(c) = chars.next() {
        match c {
            b'~' => {
                if chars.next() != Some(b'>') {
                    return Err(error("Invalid ASCII85 end marker"));
                }
                saw_eod = true;
                break;
            }
            b'z' if count == 0 => emit(&[0; 4])?,
            b'!'..=b'u' => {
                group[count] = c;
                count += 1;
                if count == 5 {
                    emit(&ascii85_group(&group)?)?;
                    count = 0;
                }
            }
            _ => return Err(error("Invalid ASCII85 character")),
        }
    }
    if !saw_eod {
        return Err(error("Missing ASCII85 end marker"));
    }
    if count == 1 {
        return Err(error("Incomplete ASCII85 group has only one digit"));
    }
    if count > 1 {
        group[count..].fill(b'u');
        emit(&ascii85_group(&group)?[..count - 1])?;
    }
    Ok(())
}

fn ascii85_group(group: &[u8; 5]) -> ParseResult<[u8; 4]> {
    let value = group
        .iter()
        .fold(0u64, |value, &digit| value * 85 + u64::from(digit - b'!'));
    let value = u32::try_from(value).map_err(|_| error("ASCII85 group exceeds 32 bits"))?;
    Ok(value.to_be_bytes())
}

fn run_length(data: &[u8], emit: &mut Sink<'_>) -> ParseResult<()> {
    let mut pos = 0;
    let mut saw_eod = false;
    while let Some(&length) = data.get(pos) {
        pos += 1;
        match length {
            128 => {
                saw_eod = true;
                break;
            }
            0..=127 => {
                let count = usize::from(length) + 1;
                let bytes = data.get(pos..pos + count).ok_or_else(|| {
                    error("RunLength decode error: insufficient data for literal copy")
                })?;
                emit(bytes)?;
                pos += count;
            }
            _ => {
                let byte = *data
                    .get(pos)
                    .ok_or_else(|| error("RunLength decode error: missing byte to repeat"))?;
                let count = 257 - usize::from(length);
                emit(&[byte; 128][..count])?;
                pos += 1;
            }
        }
    }
    if saw_eod {
        Ok(())
    } else {
        Err(error("Missing RunLength end-of-data marker"))
    }
}

#[cfg(test)]
fn decode_ascii85_with_limit(data: &[u8], max_bytes: usize) -> ParseResult<Vec<u8>> {
    let mut output = Vec::new();
    ascii85(data, &mut |bytes| {
        extend_bounded(&mut output, bytes, max_bytes)
    })?;
    Ok(output)
}

#[cfg(test)]
fn decode_run_length_with_limit(data: &[u8], max_bytes: usize) -> ParseResult<Vec<u8>> {
    let mut output = Vec::new();
    run_length(data, &mut |bytes| {
        extend_bounded(&mut output, bytes, max_bytes)
    })?;
    Ok(output)
}

pub(crate) fn decode_simple_budgeted(
    data: &[u8],
    filter: &Filter,
    max_bytes: usize,
    budget: &mut DecodeBudget,
) -> DecodeResult<Vec<u8>> {
    if *filter == Filter::ASCIIHexDecode {
        return super::decode_ascii_hex_budgeted(data, max_bytes, budget);
    }
    let decode = match filter {
        Filter::ASCII85Decode => ascii85,
        Filter::RunLengthDecode => run_length,
        _ => return Err(invalid("filter has no stack-scratch decoder")),
    };
    let max_bytes = max_bytes.min(budget.remaining(LimitKind::Output) as usize);
    budget.reserve(&[(LimitKind::Work, data.len() as u64 * 2 + 1)])?;
    let mut output_size = super::output_limit::OutputSize::new(max_bytes);
    let result = decode(data, &mut |bytes| output_size.accept(bytes.len()));
    let size = output_size.finish(result)?;
    budget.reserve(&[(LimitKind::Work, size as u64 * 2)])?;
    let mut output = budget.vector(size)?;
    decode(data, &mut |bytes| {
        // The same decoder sized this vector; this pass cannot grow it.
        output.extend_from_slice(bytes);
        Ok(())
    })?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::filter_impls::jbig2::{DecodeError, DecodeLimits};

    #[test]
    fn byte_filters_use_exact_budgeted_storage_and_preserve_samples() {
        let cases: &[(Filter, &[u8], &[u8])] = &[
            (Filter::ASCII85Decode, b"87cURD]j7BEbo80~>", b"Hello world!"),
            (Filter::ASCII85Decode, b"z~>", &[0; 4]),
            (Filter::RunLengthDecode, &[129, b'X', 128], &[b'X'; 128]),
            (Filter::RunLengthDecode, &[2, b'A', b'B', b'C', 128], b"ABC"),
        ];
        for (filter, encoded, expected) in cases {
            for delta in [0, 1] {
                let mut budget = DecodeBudget::configured(
                    DecodeLimits {
                        max_allocation_bytes: expected.len() as u64 + 128 - delta,
                        ..DecodeLimits::default()
                    },
                    0,
                )
                .unwrap();
                let result = decode_simple_budgeted(encoded, filter, expected.len(), &mut budget);
                if delta == 0 {
                    assert_eq!(result.unwrap(), *expected);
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
    fn malformed_groups_and_runs_fail_and_end_markers_stop_decoding() {
        for data in [b"uuuuu~>".as_slice(), b"!~>", b"!z~>", b"z~!"] {
            assert!(decode_ascii85_with_limit(data, 128).is_err());
        }
        for data in [b"\x02AB".as_slice(), b"\xff"] {
            assert!(decode_run_length_with_limit(data, 128).is_err());
        }
        assert_eq!(
            decode_run_length_with_limit(b"\x00A\x80\xff", 1).unwrap(),
            b"A"
        );
        assert_eq!(decode_ascii85_with_limit(b"z~>garbage", 4).unwrap(), [0; 4]);
        assert!(decode_run_length_with_limit(&[129, b'X', 128], 127).is_err());
    }
}
