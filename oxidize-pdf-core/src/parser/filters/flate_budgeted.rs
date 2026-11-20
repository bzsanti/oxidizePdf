//! Explicitly owned Rust inflate state for cumulative-budget globals decoding.
use crate::parser::filter_impls::decode_budget::{invalid, DecodeBudget};
use crate::parser::filter_impls::jbig2::contracts::DecodeResult;
#[cfg(feature = "compression")]
use crate::parser::filter_impls::jbig2::{DecodeError, LimitKind};
#[cfg(feature = "compression")]
use miniz_oxide::{
    inflate::stream::{inflate, InflateState},
    DataFormat, MZError, MZFlush, MZStatus,
};

#[cfg(feature = "compression")]
pub(crate) fn decode(
    data: &[u8],
    max_bytes: usize,
    budget: &mut DecodeBudget,
) -> DecodeResult<Vec<u8>> {
    let max_bytes = max_bytes.min(budget.remaining(LimitKind::Output) as usize);
    let state_bytes = std::mem::size_of::<InflateState>();
    budget.reserve(&[(LimitKind::Work, state_bytes as u64)])?;
    let mut state = budget.vector::<InflateState>(1)?;
    state.push(InflateState::new(DataFormat::Zlib));
    let size = pass(&mut state[0], data, max_bytes, budget, None)?;
    let mut output = budget.vector(size)?;
    budget.reserve(&[(LimitKind::Work, state_bytes as u64)])?;
    state[0].reset(DataFormat::Zlib);
    pass(&mut state[0], data, size, budget, Some(&mut output))?;
    Ok(output)
}

#[cfg(not(feature = "compression"))]
pub(crate) fn decode(
    _data: &[u8],
    _max_bytes: usize,
    _budget: &mut DecodeBudget,
) -> DecodeResult<Vec<u8>> {
    Err(invalid("FlateDecode requires the compression feature"))
}

#[cfg(feature = "compression")]
fn pass(
    state: &mut InflateState,
    data: &[u8],
    limit: usize,
    budget: &mut DecodeBudget,
    mut output: Option<&mut Vec<u8>>,
) -> DecodeResult<usize> {
    budget.reserve(&[(LimitKind::Work, data.len() as u64)])?;
    let mut buffer = [0u8; 16384];
    let mut input_position = 0;
    let mut size = 0;
    loop {
        let available = limit
            .saturating_sub(size)
            .saturating_add(1)
            .min(buffer.len());
        // The backend may fill its 32KiB history even when our output slice is smaller.
        budget.reserve(&[(LimitKind::Work, 32768 + available as u64)])?;
        let result = inflate(
            state,
            &data[input_position..],
            &mut buffer[..available],
            MZFlush::None,
        );
        input_position += result.bytes_consumed;
        if result.bytes_written > limit.saturating_sub(size) {
            return Err(DecodeError::ResourceLimit {
                resource: LimitKind::Output,
                limit: limit as u64,
            });
        }
        size += result.bytes_written;
        if let Some(output) = output.as_mut() {
            output.extend_from_slice(&buffer[..result.bytes_written]);
        }
        match result.status {
            Ok(MZStatus::StreamEnd) => return Ok(size),
            Ok(MZStatus::Ok) | Err(MZError::Buf) => {}
            _ => return Err(invalid("invalid Flate stream or checksum")),
        }
        if result.bytes_consumed == 0 && result.bytes_written == 0 {
            return Err(invalid("incomplete or truncated Flate stream"));
        }
    }
}

#[cfg(all(test, feature = "compression"))]
mod tests {
    use super::*;
    use crate::parser::filter_impls::jbig2::DecodeLimits;

    #[test]
    fn independent_zlib_stream_obeys_exact_storage_and_output_limits() {
        let encoded = include_bytes!("../../../tests/fixtures/issue882/flate-budget-rows.zlib");
        let expected: Vec<u8> = (0..50_000)
            .map(|i| ((i * 37 + i / 17) % 256) as u8)
            .collect();
        let exact = (std::mem::size_of::<InflateState>() + 128 + expected.len() + 128) as u64;
        for delta in [0, 1] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_allocation_bytes: exact - delta,
                    ..DecodeLimits::default()
                },
                0,
            )
            .unwrap();
            let result = decode(encoded, expected.len(), &mut budget);
            if delta == 0 {
                assert_eq!(result.unwrap(), expected);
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
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
        assert!(matches!(
            decode(encoded, expected.len() - 1, &mut budget),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Output,
                limit: 49_999
            })
        ));
    }

    #[test]
    fn zlib_checksum_and_every_truncated_prefix_are_rejected() {
        // Python zlib.compress(b"ABC").
        let encoded = [120, 156, 115, 116, 114, 6, 0, 1, 141, 0, 199];
        for end in 0..encoded.len() {
            let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
            assert!(
                matches!(
                    decode(&encoded[..end], 3, &mut budget),
                    Err(DecodeError::InvalidData(_))
                ),
                "prefix {end}"
            );
        }
        let mut corrupt = encoded;
        corrupt[10] ^= 1;
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
        assert!(matches!(
            decode(&corrupt, 3, &mut budget),
            Err(DecodeError::InvalidData(_))
        ));
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
        assert_eq!(decode(&encoded, 3, &mut budget).unwrap(), b"ABC");
    }
}
