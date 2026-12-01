//! Annex B.2 encoded tables; sizing and parsing share the cumulative budget.
use super::{
    from_lengths, invalid, BitstreamReader, DecodeBudget, DecodeResult, LimitKind, Line, Prefix,
};

pub(crate) fn parse(data: &[u8], budget: &mut DecodeBudget) -> DecodeResult<Vec<Line>> {
    let count = rows(data, budget, |_| {})?;
    let mut definitions = budget.vector(count)?;
    rows(data, budget, |line| definitions.push(line))?;
    let mut lengths = budget.vector(count)?;
    lengths.extend(definitions.iter().map(|line| line.bits));
    let mut compiled = from_lengths(&lengths, budget)?;
    for line in &mut compiled {
        let definition = definitions[line.low as usize];
        line.low = definition.low;
        line.extra = definition.extra;
        line.lower = definition.lower;
        line.oob = definition.oob;
    }
    Ok(compiled)
}

fn rows(data: &[u8], budget: &mut DecodeBudget, mut emit: impl FnMut(Line)) -> DecodeResult<usize> {
    let header = data
        .get(..9)
        .ok_or_else(|| invalid("truncated Huffman table header"))?;
    if header[0] & 128 != 0 {
        return Err(invalid("reserved Huffman table flags"));
    }
    let prefix_bits = ((header[0] >> 1) & 7) + 1;
    let range_bits = ((header[0] >> 4) & 7) + 1;
    let oob = header[0] & 1 != 0;
    let low = i64::from(i32::from_be_bytes(header[1..5].try_into().unwrap()));
    let high = i64::from(i32::from_be_bytes(header[5..9].try_into().unwrap()));
    if low >= high {
        return Err(invalid("Huffman table bounds are not increasing"));
    }
    budget.reserve(&[(LimitKind::Work, 72)])?;
    let mut reader = BitstreamReader::new(&data[9..]);
    let mut current = low;
    let mut count = 0usize;
    loop {
        budget.reserve(&[(LimitKind::Work, u64::from(prefix_bits + range_bits) + 1)])?;
        let bits = reader.read_bits(prefix_bits)? as u8;
        let extra = reader.read_bits(range_bits)? as u8;
        emit(Line {
            code: Prefix::small(0),
            bits,
            low: current,
            extra,
            lower: false,
            oob: false,
        });
        count = count
            .checked_add(1)
            .ok_or_else(|| invalid("Huffman row count overflow"))?;
        // Signed32 endpoints differ by less than2^32. Larger ranges finish
        // this loop; no giant integer shift or allocation is necessary.
        if extra >= 32 {
            break;
        }
        current += 1i64 << extra;
        if current >= high {
            break;
        }
    }
    for (base, lower, is_oob) in [
        (low - 1, true, false),
        (high, false, false),
        (0, false, true),
    ] {
        if is_oob && !oob {
            break;
        }
        budget.reserve(&[(LimitKind::Work, u64::from(prefix_bits))])?;
        emit(Line {
            code: Prefix::small(0),
            bits: reader.read_bits(prefix_bits)? as u8,
            low: base,
            extra: if is_oob { 0 } else { 32 },
            lower,
            oob: is_oob,
        });
        count = count
            .checked_add(1)
            .ok_or_else(|| invalid("Huffman row count overflow"))?;
    }
    if reader.bits_remaining() > 7 {
        return Err(invalid("trailing bytes after Huffman table"));
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::filter_impls::jbig2::{DecodeError, DecodeLimits};

    fn budget() -> DecodeBudget {
        DecodeBudget::configured(DecodeLimits::default(), 0).unwrap()
    }

    fn pack(bits: &str) -> Vec<u8> {
        let mut bytes = vec![0; bits.len().div_ceil(8)];
        for (i, bit) in bits.bytes().enumerate() {
            bytes[i / 8] |= (bit - b'0') << (7 - i % 8);
        }
        bytes
    }

    #[test]
    fn annex_b4_encoded_example_matches_standard_b1_vectors() {
        let table = parse(
            &[0x42, 0, 0, 0, 0, 0, 1, 1, 0x10, 0x49, 0x23, 0x81, 0x80],
            &mut budget(),
        )
        .unwrap();
        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/issue882/annex-b-huffman.json"
        ))
        .unwrap();
        for case in manifest["tables"][0]["cases"].as_array().unwrap() {
            let bytes = pack(case["bits"].as_str().unwrap());
            let decoded = super::super::numerical(&mut BitstreamReader::new(&bytes), &table);
            if case["valid_table_value"].as_bool().unwrap() {
                assert_eq!(decoded.unwrap(), case["expected"].as_i64());
            } else {
                assert!(decoded.is_err());
            }
        }
    }

    #[test]
    fn custom_lower_upper_and_oob_use_canonical_row_order() {
        // Four length2 rows: normal00, lower01, upper10, OOB11.
        let table = parse(&[3, 0, 0, 0, 0, 0, 0, 0, 1, 0x95, 0], &mut budget()).unwrap();
        let bytes = pack(&format!("0001{:032b}10{:032b}11", 1, 4));
        let mut reader = BitstreamReader::new(&bytes);
        for expected in [Some(0), Some(-2), Some(5), None] {
            assert_eq!(
                super::super::numerical(&mut reader, &table).unwrap(),
                expected
            );
        }
    }

    #[test]
    fn incomplete_custom_prefix_tree_rejects_unused_code() {
        // Three two-bit rows are assigned 00, 01 and 10; 11 has no value.
        let table = parse(&[2, 0, 0, 0, 0, 0, 0, 0, 1, 0x94], &mut budget()).unwrap();
        for (code, expected) in [
            ("00".to_owned(), Some(0)),
            (format!("01{}", "0".repeat(32)), Some(-1)),
            (format!("10{}", "0".repeat(32)), Some(1)),
        ] {
            assert_eq!(
                super::super::numerical(&mut BitstreamReader::new(&pack(&code)), &table).unwrap(),
                expected
            );
        }
        assert!(
            super::super::numerical(&mut BitstreamReader::new(&pack("11")), &table)
                .unwrap_err()
                .to_string()
                .contains("invalid Huffman code")
        );
    }

    #[test]
    fn custom_255_bit_prefix_and_range_preserve_small_offsets() {
        // HTPS=HTRS=8, one normal row with prefix/range lengths255; unused escape rows.
        let table = parse(
            &[0x7e, 0, 0, 0, 0, 0, 0, 0, 1, 255, 255, 0, 0],
            &mut budget(),
        )
        .unwrap();
        let bytes = pack(&format!("{}{:0255b}", "0".repeat(255), 42));
        let mut reader = BitstreamReader::new(&bytes);
        assert_eq!(
            super::super::numerical(&mut reader, &table).unwrap(),
            Some(42)
        );
        assert_eq!(reader.bits_remaining(), 2);
        for value in [2_147_483_647u64, 2_147_483_648, 4_294_967_296] {
            let bytes = pack(&format!("{}{:0255b}", "0".repeat(255), value));
            let decoded = super::super::numerical(&mut BitstreamReader::new(&bytes), &table);
            if value == 2_147_483_647 {
                assert_eq!(decoded.unwrap(), Some(value as i64));
            } else {
                assert!(decoded.is_err());
            }
        }
        for cut in 0..510 {
            let padding = (8 - cut % 8) % 8;
            let bytes = vec![0; (padding + cut) / 8];
            let mut reader = BitstreamReader::new(&bytes);
            reader.skip_bits(padding).unwrap();
            assert!(super::super::numerical(&mut reader, &table).is_err());
        }
    }

    #[test]
    fn custom_flag_widths_and_signed_bounds_follow_annex_b2() {
        for ps in 1..=8usize {
            for rs in 1..=8usize {
                let mut data = vec![
                    (((ps - 1) << 1) | ((rs - 1) << 4)) as u8,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    1,
                ];
                data.extend(pack(&format!(
                    "{:0ps$b}{:0rs$b}{:0ps$b}{:0ps$b}",
                    1, 0, 0, 0
                )));
                let table = parse(&data, &mut budget()).unwrap();
                assert_eq!(
                    super::super::numerical(&mut BitstreamReader::new(&[0]), &table).unwrap(),
                    Some(0)
                );
            }
        }
        // Entire signed32 span in one normal range; addition must not wrap.
        let table = parse(
            &[0x50, 0x80, 0, 0, 0, 0x7f, 255, 255, 255, 0xc0, 0],
            &mut budget(),
        )
        .unwrap();
        for (offset, expected) in [(0u32, i32::MIN), (u32::MAX, i32::MAX)] {
            let bytes = pack(&format!("0{offset:032b}"));
            assert_eq!(
                super::super::numerical(&mut BitstreamReader::new(&bytes), &table).unwrap(),
                Some(i64::from(expected))
            );
        }
        assert!(parse(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0], &mut budget()).is_err());
    }

    #[test]
    fn custom_table_work_limit_is_exact_and_cumulative() {
        // Each parse pass:72header +3*(2prefix+5range+1advance)+2+2=100.
        // Canonical4rows:12sort +96+96+96+64=364. Total564.
        for limit in [563, 564] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_work: limit,
                    ..DecodeLimits::default()
                },
                0,
            )
            .unwrap();
            let result = parse(
                &[0x42, 0, 0, 0, 0, 0, 1, 1, 0x10, 0x49, 0x23, 0x81, 0x80],
                &mut budget,
            );
            if limit == 563 {
                assert!(matches!(
                    result,
                    Err(DecodeError::ResourceLimit {
                        resource: LimitKind::Work,
                        ..
                    })
                ));
            } else {
                assert_eq!(result.unwrap().len(), 4);
            }
        }
    }

    #[test]
    fn custom_headers_lengths_and_budgets_are_checked() {
        let mut data = vec![0x42, 0, 0, 0, 0, 0, 1, 1, 0x10, 0x49, 0x23, 0x81, 0x80];
        data.push(0);
        assert!(parse(&data, &mut budget()).is_err());
        // Two normal rows plus both escape rows cannot all have one-bit prefixes.
        assert!(parse(&[0, 0, 0, 0, 0, 0, 0, 0, 2, 0xac], &mut budget()).is_err());
        for limits in [
            DecodeLimits {
                max_work: 0,
                ..DecodeLimits::default()
            },
            DecodeLimits {
                max_allocation_bytes: 0,
                ..DecodeLimits::default()
            },
        ] {
            let mut budget = DecodeBudget::configured(limits, 0).unwrap();
            assert!(matches!(
                parse(&data[..13], &mut budget),
                Err(DecodeError::ResourceLimit { .. })
            ));
        }
    }
}
