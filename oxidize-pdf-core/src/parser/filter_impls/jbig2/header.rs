use super::*;

pub(super) struct ParsedSegmentHeader {
    pub(super) header: Jbig2SegmentHeader,
    pub(super) retention_flags: Vec<bool>,
}

#[cfg(test)]
pub(super) fn parse(data: &[u8]) -> ParseResult<Jbig2SegmentHeader> {
    parse_inner(data, MAX_REFERRED_SEGMENTS)
        .map(|parsed| parsed.header)
        .map_err(Into::into)
}

pub(super) fn parse_bounded(
    data: &[u8],
    budget: &mut crate::parser::filter_impls::decode_budget::DecodeBudget,
) -> contracts::DecodeResult<ParsedSegmentHeader> {
    let first = *data
        .get(5)
        .ok_or_else(|| DecodeError::InvalidData("truncated header".into()))?;
    let short = first >> 5;
    let count = match short {
        0..=4 => u64::from(short),
        7 => {
            let bytes: [u8; 4] = data
                .get(5..9)
                .ok_or_else(|| DecodeError::InvalidData("truncated reference count".into()))?
                .try_into()
                .unwrap();
            u64::from(u32::from_be_bytes(bytes) & 0x1fff_ffff)
        }
        _ => return Err(DecodeError::InvalidData("reserved reference count".into())),
    };
    // The parser retains one bool per flag, not a packed bitset, alongside
    // the u32 reference vector. Match the two vector envelopes in the budget.
    let allocation = count
        .checked_mul(4)
        .and_then(|bytes| bytes.checked_add(count + 1))
        .and_then(|bytes| bytes.checked_add(2 * 128))
        .ok_or(DecodeError::AllocationFailed)?;
    let work = count
        .checked_mul(2)
        .and_then(|work| work.checked_add(1))
        .ok_or(DecodeError::AllocationFailed)?;
    budget.reserve(&[
        (LimitKind::References, count),
        (LimitKind::Allocation, allocation),
        (LimitKind::Work, work),
    ])?;
    // Every reference occupies at least one input byte; check before allocating.
    if count > data.len() as u64 {
        return Err(DecodeError::InvalidData("truncated references".into()));
    }
    parse_inner(data, usize::MAX)
}

fn parse_inner(data: &[u8], max_references: usize) -> contracts::DecodeResult<ParsedSegmentHeader> {
    if data.len() < 6 {
        return Err(DecodeError::InvalidData(
            "JBIG2 segment header too short".to_string(),
        ));
    }

    let segment_number = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
    let flags = data[4];
    let segment_type = flags & 0x3F;
    let page_assoc_size = if (flags & 0x40) != 0 { 4 } else { 1 };

    // Parse referred-to segment count (Section 7.2.4)
    let mut pos = 5;
    let referred_to_count_byte = if pos < data.len() { data[pos] } else { 0 };
    pos += 1;

    let referred_count: usize;
    let segment_number_size: usize; // 1, 2, or 4 bytes per segment number

    // Short form: bits 5-7 of count byte contain count (0-4)
    let short_count = (referred_to_count_byte >> 5) & 0x07;

    if short_count <= 4 {
        // Short form
        referred_count = short_count as usize;
    } else if short_count == 7 {
        // Long form: 29-bit count follows
        if pos + 3 > data.len() {
            return Err(DecodeError::InvalidData(
                "JBIG2 segment header: long form referred-to count truncated".to_string(),
            ));
        }
        let long_count = ((referred_to_count_byte as u32 & 0x1F) << 24)
            | ((data[pos] as u32) << 16)
            | ((data[pos + 1] as u32) << 8)
            | (data[pos + 2] as u32);
        pos += 3;
        referred_count = long_count as usize;
    } else {
        return Err(super::super::decode_budget::invalid(
            "reserved referred-to count encoding",
        ));
    }

    // Validate referred count
    if referred_count > max_references {
        return Err(DecodeError::InvalidData(format!(
            "Referred-to segment count {} exceeds maximum {}",
            referred_count, MAX_REFERRED_SEGMENTS
        )));
    }

    let retention_byte_count = if short_count == 7 {
        (referred_count + 1).div_ceil(8)
    } else {
        1
    };
    let retention_bytes = if short_count == 7 {
        let end = pos
            .checked_add(retention_byte_count)
            .ok_or_else(|| super::super::decode_budget::invalid("retention flags overflow"))?;
        if end > data.len() {
            return Err(super::super::decode_budget::invalid(
                "truncated segment retention flags",
            ));
        }
        let bytes = &data[pos..end];
        pos = end;
        bytes
    } else {
        std::slice::from_ref(&referred_to_count_byte)
    };
    let retention_count = referred_count + 1;
    let mut retention_flags = Vec::new();
    retention_flags
        .try_reserve_exact(retention_count)
        .map_err(|_| DecodeError::AllocationFailed)?;
    for index in 0..retention_count {
        retention_flags.push(retention_bytes[index / 8] & (1 << (index % 8)) != 0);
    }
    let retention_bit_capacity = if short_count == 7 {
        retention_byte_count * 8
    } else {
        5
    };
    for index in retention_count..retention_bit_capacity {
        if retention_bytes[index / 8] & (1 << (index % 8)) != 0 {
            return Err(super::super::decode_budget::invalid(
                "unused segment retention flag is nonzero",
            ));
        }
    }

    // Determine segment number size based on segment_number value
    segment_number_size = if segment_number <= 256 {
        1
    } else if segment_number <= 65536 {
        2
    } else {
        4
    };

    // Parse referred-to segment numbers
    let mut referred_to_segments = Vec::new();
    referred_to_segments
        .try_reserve_exact(referred_count)
        .map_err(|_| DecodeError::AllocationFailed)?;
    for _ in 0..referred_count {
        if pos + segment_number_size > data.len() {
            return Err(DecodeError::InvalidData(
                "JBIG2 segment header: referred-to segment numbers truncated".to_string(),
            ));
        }
        let ref_num = match segment_number_size {
            1 => data[pos] as u32,
            2 => u16::from_be_bytes([data[pos], data[pos + 1]]) as u32,
            4 => u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]),
            _ => 0,
        };
        referred_to_segments.push(ref_num);
        pos += segment_number_size;
    }

    // Parse page association
    if pos + page_assoc_size > data.len() {
        return Err(DecodeError::InvalidData(
            "JBIG2 segment header: page association truncated".to_string(),
        ));
    }
    let page_association = if page_assoc_size == 4 {
        u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]])
    } else {
        data[pos] as u32
    };
    pos += page_assoc_size;

    // Parse data length (4 bytes)
    if pos + 4 > data.len() {
        return Err(DecodeError::InvalidData(
            "JBIG2 segment header: data length truncated".to_string(),
        ));
    }
    let data_length = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
    pos += 4;

    Ok(ParsedSegmentHeader {
        header: Jbig2SegmentHeader {
            segment_number,
            flags,
            segment_type,
            page_association,
            data_length,
            referred_to_segments,
            header_length: pos,
        },
        retention_flags,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finish_header(mut bytes: Vec<u8>) -> Vec<u8> {
        bytes.push(1); // Short page association.
        bytes.extend_from_slice(&0u32.to_be_bytes());
        bytes
    }

    #[test]
    fn unused_short_and_long_retention_bits_must_be_zero() {
        // One reference permits only retention bits0..1; bit4 is reserved here.
        let mut short = 10u32.to_be_bytes().to_vec();
        short.extend_from_slice(&[0, 0x20 | 0x10, 9]);
        assert!(parse(&finish_header(short)).is_err());

        // Long-form count5 needs six retention bits. Bit7 must therefore be zero.
        let mut long = 10u32.to_be_bytes().to_vec();
        long.push(0);
        long.extend_from_slice(&0xe000_0005u32.to_be_bytes());
        long.push(0x80);
        long.extend_from_slice(&[0, 1, 2, 3, 4]);
        assert!(parse(&finish_header(long)).is_err());
    }

    #[test]
    fn short_and_long_forms_preserve_each_retention_flag() {
        let mut short = 10u32.to_be_bytes().to_vec();
        short.extend_from_slice(&[0, 0x40 | 0x05, 8, 9]);
        let parsed = parse_inner(&finish_header(short), usize::MAX).unwrap();
        assert_eq!(parsed.header.referred_to_segments, [8, 9]);
        assert_eq!(parsed.retention_flags, [true, false, true]);

        let mut long = 10u32.to_be_bytes().to_vec();
        long.push(0);
        long.extend_from_slice(&0xe000_0005u32.to_be_bytes());
        long.push(0x3f);
        long.extend_from_slice(&[0, 1, 2, 3, 4]);
        let parsed = parse_inner(&finish_header(long), usize::MAX).unwrap();
        assert_eq!(parsed.header.referred_to_segments, [0, 1, 2, 3, 4]);
        assert_eq!(parsed.retention_flags, [true; 6]);
    }

    #[test]
    fn all_short_reference_counts_and_cross_byte_long_retention_are_exact() {
        for count in 0..=4u8 {
            let mut bytes = 10u32.to_be_bytes().to_vec();
            bytes.push(0);
            let flags = (0..=count).fold(0u8, |bits, index| {
                bits | (u8::from(index % 2 == 0) << index)
            });
            bytes.push((count << 5) | flags);
            bytes.extend(0..count);
            let parsed = parse_inner(&finish_header(bytes), usize::MAX).unwrap();
            assert_eq!(parsed.header.referred_to_segments.len(), count as usize);
            assert_eq!(
                parsed.header.referred_to_segments,
                (0..count).map(u32::from).collect::<Vec<_>>()
            );
            assert_eq!(
                parsed.retention_flags,
                (0..=count).map(|index| index % 2 == 0).collect::<Vec<_>>()
            );
        }

        let mut long = 10u32.to_be_bytes().to_vec();
        long.push(0);
        long.extend_from_slice(&0xe000_0008u32.to_be_bytes());
        long.extend_from_slice(&[0xaa, 0x01]); // Nine flags cross the byte boundary.
        long.extend(0..8);
        let parsed = parse_inner(&finish_header(long), usize::MAX).unwrap();
        assert_eq!(
            parsed.header.referred_to_segments,
            (0..8).collect::<Vec<_>>()
        );
        assert_eq!(
            parsed.retention_flags,
            [false, true, false, true, false, true, false, true, true]
        );
    }

    #[test]
    fn t88_segment_header_example_one_preserves_fields() {
        // T.88 7.2.8, Example 1 supplies the header through page association.
        // Append a zero data length to form a complete parseable header.
        let mut bytes = vec![0, 0, 0, 0x20, 0x86, 0x6b, 0x02, 0x1e, 0x05, 0x04];
        bytes.extend_from_slice(&0u32.to_be_bytes());
        let parsed = parse_inner(&bytes, usize::MAX).unwrap();
        assert_eq!(parsed.header.segment_number, 32);
        assert_eq!(parsed.header.segment_type, 6);
        assert_eq!(parsed.header.page_association, 4);
        assert_eq!(parsed.header.referred_to_segments, [2, 30, 5]);
        assert_eq!(parsed.retention_flags, [true, true, false, true]);
        assert_eq!(parsed.header.header_length, bytes.len());
    }

    #[test]
    fn long_form_retention_byte_boundaries_are_exact() {
        // T.88 7.2.4 explicitly puts 5–7 references in one flag byte and
        // 8–15 in two; 16 starts the third byte.
        for (count, flag_bytes) in [(5usize, 1usize), (7, 1), (8, 2), (15, 2), (16, 3), (17, 3)] {
            let mut bytes = 100u32.to_be_bytes().to_vec();
            bytes.push(0);
            bytes.extend_from_slice(&(0xe000_0000u32 | count as u32).to_be_bytes());
            let flag_count = count + 1;
            for byte_index in 0..flag_bytes {
                let used = (flag_count - byte_index * 8).min(8);
                bytes.push(((1u16 << used) - 1) as u8);
            }
            bytes.extend((0..count).map(|reference| reference as u8));
            let full = finish_header(bytes.clone());
            let parsed = parse_inner(&full, usize::MAX).unwrap();
            assert_eq!(parsed.header.referred_to_segments.len(), count);
            assert_eq!(parsed.retention_flags, vec![true; flag_count]);
            assert_eq!(parsed.header.header_length, full.len());

            // A missing final flag byte must not be interpreted as the first
            // referred-to number or page association.
            let flag_end = 9 + flag_bytes;
            assert!(parse_inner(&full[..flag_end - 1], usize::MAX).is_err());
            if flag_count % 8 != 0 {
                let mut invalid = full;
                invalid[flag_end - 1] |= 1 << (flag_count % 8);
                assert!(parse_inner(&invalid, usize::MAX).is_err());
            }
        }
    }

    #[test]
    fn bounded_header_charges_retention_flags_and_reference_vectors() {
        use crate::parser::filter_impls::decode_budget::{DecodeBudget, DecodeLimits};
        let mut header = 10u32.to_be_bytes().to_vec();
        header.extend_from_slice(&[0, 0x23, 9]); // One reference, two retention flags.
        let header = finish_header(header);
        for (allocation, work, should_succeed) in [(261, 3, false), (262, 2, false), (262, 3, true)]
        {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_allocation_bytes: allocation,
                    max_work: work,
                    ..DecodeLimits::default()
                },
                header.len(),
            )
            .unwrap();
            let result = parse_bounded(&header, &mut budget);
            if should_succeed {
                let parsed = result.unwrap();
                assert_eq!(parsed.retention_flags, [true, true]);
                assert_eq!(parsed.header.referred_to_segments, [9]);
            } else {
                assert!(matches!(result, Err(DecodeError::ResourceLimit { .. })));
            }
        }
        let mut long = 10u32.to_be_bytes().to_vec();
        long.push(0);
        long.extend_from_slice(&0xe000_0005u32.to_be_bytes());
        long.extend_from_slice(&[0x3f, 0, 1, 2, 3, 4]);
        let long = finish_header(long);
        for (allocation, work, should_succeed) in
            [(281, 11, false), (282, 10, false), (282, 11, true)]
        {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_allocation_bytes: allocation,
                    max_work: work,
                    ..DecodeLimits::default()
                },
                long.len(),
            )
            .unwrap();
            let result = parse_bounded(&long, &mut budget);
            if should_succeed {
                let parsed = result.unwrap();
                assert_eq!(parsed.retention_flags, [true; 6]);
                assert_eq!(parsed.header.referred_to_segments, [0, 1, 2, 3, 4]);
            } else {
                assert!(matches!(result, Err(DecodeError::ResourceLimit { .. })));
            }
        }
    }

    #[test]
    fn reference_width_changes_only_after_256_and_65536() {
        for (segment, reference, encoded) in [
            (256u32, 255u32, vec![0xff]),
            (257, 256, vec![0x01, 0x00]),
            (65_536, 65_535, vec![0xff, 0xff]),
            (65_537, 65_536, vec![0x00, 0x01, 0x00, 0x00]),
        ] {
            let mut bytes = segment.to_be_bytes().to_vec();
            bytes.extend_from_slice(&[0, 0x23]); // One reference; retain both segments.
            bytes.extend_from_slice(&encoded);
            let parsed = parse_inner(&finish_header(bytes), usize::MAX).unwrap();
            assert_eq!(parsed.header.referred_to_segments, [reference]);
        }
    }

    #[test]
    fn page_association_width_and_every_header_prefix_are_exact() {
        let mut short = 1u32.to_be_bytes().to_vec();
        short.extend_from_slice(&[0, 1, 255]);
        short.extend_from_slice(&0u32.to_be_bytes());
        assert_eq!(
            parse_inner(&short, usize::MAX)
                .unwrap()
                .header
                .page_association,
            255
        );

        let mut long = 1u32.to_be_bytes().to_vec();
        long.extend_from_slice(&[0x40, 1]);
        long.extend_from_slice(&256u32.to_be_bytes());
        long.extend_from_slice(&0u32.to_be_bytes());
        let parsed = parse_inner(&long, usize::MAX).unwrap();
        assert_eq!(parsed.header.page_association, 256);
        assert_eq!(parsed.header.header_length, long.len());
        for end in 0..long.len() {
            assert!(
                parse_inner(&long[..end], usize::MAX).is_err(),
                "prefix {end}"
            );
        }

        for reserved_count in [5u8, 6] {
            let mut reserved = 1u32.to_be_bytes().to_vec();
            reserved.extend_from_slice(&[0, reserved_count << 5]);
            assert!(parse_inner(&finish_header(reserved), usize::MAX).is_err());
        }
    }
}
