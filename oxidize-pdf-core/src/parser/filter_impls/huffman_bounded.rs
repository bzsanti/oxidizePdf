//! Checked Huffman integers for the strict JBIG2 path.
use super::bitstream::BitstreamReader;
use super::decode_budget::{invalid, DecodeBudget};
use crate::parser::filter_impls::jbig2::contracts::DecodeResult;
use crate::parser::filter_impls::jbig2::LimitKind;
mod custom;
mod prefix;
mod selection;
pub(super) use custom::parse as parse_custom;
use prefix::Prefix;
pub(super) use selection::{dictionary as dictionary_tables, text as text_tables, Selected};

#[derive(Clone, Copy)]
pub(super) struct Line {
    code: Prefix,
    bits: u8,
    low: i64,
    extra: u8,
    lower: bool,
    oob: bool,
}
include!("huffman_bounded_tables.rs");

pub(super) fn standard(reader: &mut BitstreamReader<'_>, number: u8) -> DecodeResult<Option<i64>> {
    let table = match number {
        1 => B1,
        2 => B2,
        3 => B3,
        4 => B4,
        5 => B5,
        6 => B6,
        7 => B7,
        8 => B8,
        9 => B9,
        10 => B10,
        11 => B11,
        12 => B12,
        13 => B13,
        14 => B14,
        15 => B15,
        _ => return Err(invalid("unknown standard Huffman table")),
    };
    numerical(reader, table)
}

pub(super) fn numerical(
    reader: &mut BitstreamReader<'_>,
    table: &[Line],
) -> DecodeResult<Option<i64>> {
    let value = decode(reader, table)?;
    // Annex B.2 bounds numerical table values, independently of destination fields.
    if value.is_some_and(|number| i32::try_from(number).is_err()) {
        return Err(invalid("Huffman value exceeds Annex B.2 signed32 domain"));
    }
    Ok(value)
}

pub(super) fn decode(
    reader: &mut BitstreamReader<'_>,
    table: &[Line],
) -> DecodeResult<Option<i64>> {
    let mut code = Prefix::small(0);
    let maximum = table.last().map_or(0, |line| line.bits);
    for bits in 1..=maximum {
        code.append(reader.read_bit()?);
        if let Ok(index) = table.binary_search_by_key(&(bits, code), |line| (line.bits, line.code))
        {
            let line = &table[index];
            if line.oob {
                return Ok(None);
            }
            let mut offset = 0u32;
            for _ in 0..line.extra {
                let bit = u32::from(reader.read_bit()?);
                offset = offset
                    .checked_mul(2)
                    .and_then(|n| n.checked_add(bit))
                    .ok_or_else(|| invalid("Huffman offset exceeds numerical domain"))?;
            }
            let extra = i64::from(offset);
            let value = line.low + if line.lower { -extra } else { extra };
            return Ok(Some(value));
        }
    }
    Err(invalid("invalid Huffman code"))
}

pub(super) fn from_lengths(lengths: &[u8], budget: &mut DecodeBudget) -> DecodeResult<Vec<Line>> {
    let mut entries = budget.vector(lengths.len())?;
    entries.extend(
        lengths
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, bits)| *bits > 0),
    );
    let sort_work = (entries.len() as u64)
        .saturating_mul(u64::from(usize::BITS - entries.len().leading_zeros()));
    budget.reserve(&[(LimitKind::Work, sort_work)])?;
    // Sort by original index as well to preserve canonical order without allocating scratch.
    entries.sort_unstable_by_key(|(index, bits)| (*bits, *index));
    let mut code = Prefix::small(0);
    let mut previous = 0;
    let mut lines = budget.vector(entries.len())?;
    for (value, bits) in entries {
        budget.reserve(&[(LimitKind::Work, (u64::from(bits - previous) + 2) * 32)])?;
        for _ in previous..bits {
            code.append(0);
        }
        if !code.fits(bits) {
            return Err(invalid("oversubscribed Huffman table"));
        }
        lines.push(Line {
            code,
            bits,
            low: i64::try_from(value).map_err(|_| invalid("symbol ID exceeds i64 domain"))?,
            extra: 0,
            lower: false,
            oob: false,
        });
        code.increment();
        previous = bits;
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annex_b3_canonical_prefixes_reach_255_bits() {
        use crate::parser::filter_impls::jbig2::DecodeLimits;
        for width in 2..=255u8 {
            let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
            // Unused row0, then codes0, 1 followed by(width-1)zeros, and its successor.
            let table = from_lengths(&[0, 1, width, width], &mut budget).unwrap();
            let bits = format!(
                "01{}1{}1",
                "0".repeat(width as usize - 1),
                "0".repeat(width as usize - 2)
            );
            let data = packed(&bits);
            let mut reader = BitstreamReader::new(&data);
            for expected in [1, 2, 3] {
                assert_eq!(decode(&mut reader, &table).unwrap(), Some(expected));
            }
            assert_eq!(
                reader.bits_remaining(),
                data.len() * 8 - (1 + 2 * width as usize)
            );
            let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
            assert!(from_lengths(&[1, 1, width], &mut budget).is_err());
        }
    }

    fn packed(bits: &str) -> Vec<u8> {
        let mut data = vec![0u8; bits.len().div_ceil(8)];
        for (index, bit) in bits.bytes().enumerate() {
            data[index / 8] |= (bit - b'0') << (7 - index % 8);
        }
        data
    }

    #[test]
    fn annex_b3_complete_tree_carries_across_every_prefix_byte() {
        use crate::parser::filter_impls::jbig2::DecodeLimits;
        let lengths: Vec<u8> = (1..=254).chain([255, 255]).collect();
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
        let table = from_lengths(&lengths, &mut budget).unwrap();
        // Closed-form complete tree:0,10,110,...,254ones+0,255ones.
        let mut bits = String::new();
        for ones in 0..255 {
            bits.push_str(&"1".repeat(ones));
            bits.push('0');
        }
        bits.push_str(&"1".repeat(255));
        let data = packed(&bits);
        let mut reader = BitstreamReader::new(&data);
        for expected in 0..256 {
            assert_eq!(decode(&mut reader, &table).unwrap(), Some(expected));
        }
        assert_eq!(reader.bits_remaining(), data.len() * 8 - bits.len());
    }

    #[test]
    fn canonical_construction_charges_work_before_code_operations() {
        use crate::parser::filter_impls::jbig2::{DecodeError, DecodeLimits};
        // One row:1 sorting work unit plus three32-byte operations (shift,fit,increment).
        for limit in [96, 97] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_work: limit,
                    ..DecodeLimits::default()
                },
                0,
            )
            .unwrap();
            let result = from_lengths(&[1], &mut budget);
            if limit == 96 {
                assert!(matches!(
                    result,
                    Err(DecodeError::ResourceLimit {
                        resource: LimitKind::Work,
                        ..
                    })
                ));
            } else {
                assert_eq!(result.unwrap().len(), 1);
            }
        }
    }

    #[test]
    fn annex_b2_rejects_values_outside_signed32_domain() {
        // B.1 prefix111 +32-bit offset. B.2 limits HTVAL itself to signed32.
        for value in [2_147_483_647u64, 2_147_483_648, 4_294_967_295] {
            let bytes = (((7u64 << 32) | (value - 65_808)) << 5).to_be_bytes();
            let mut reader = BitstreamReader::new(&bytes[3..]);
            let decoded = standard(&mut reader, 1);
            if value == 2_147_483_647 {
                assert_eq!(decoded.unwrap(), Some(value as i64));
            } else {
                assert!(decoded.is_err(), "B.2 rejects {value}");
            }
        }
    }

    #[test]
    fn annex_b_truncated_prefixes_and_extras_are_errors() {
        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/issue882/annex-b-huffman.json"
        ))
        .unwrap();
        for table in manifest["tables"].as_array().unwrap() {
            let number = table["table"].as_u64().unwrap() as u8;
            for case in table["cases"].as_array().unwrap() {
                let bits = case["bits"].as_str().unwrap().as_bytes();
                for cut in 0..bits.len() {
                    // Put the incomplete word at the actual end of the input,
                    // so zero padding cannot supply missing payload bits.
                    let padding = (8 - cut % 8) % 8;
                    let mut data = vec![0u8; (padding + cut) / 8];
                    for (index, bit) in bits[..cut].iter().enumerate() {
                        let position = padding + index;
                        data[position / 8] |= (bit - b'0') << (7 - position % 8);
                    }
                    let mut reader = BitstreamReader::new(&data);
                    reader.skip_bits(padding).unwrap();
                    assert!(
                        standard(&mut reader, number).is_err(),
                        "table B.{number}, cut {cut}, word {}",
                        case["bits"]
                    );
                }
            }
        }
    }

    #[test]
    fn annex_b_all_standard_rows_match_normative_vectors() {
        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/issue882/annex-b-huffman.json"
        ))
        .unwrap();
        for table in manifest["tables"].as_array().unwrap() {
            let number = table["table"].as_u64().unwrap() as u8;
            let mut bits = String::new();
            for case in table["cases"].as_array().unwrap() {
                bits.push_str(case["bits"].as_str().unwrap());
            }
            let mut data = vec![0u8; bits.len().div_ceil(8)];
            for (index, bit) in bits.bytes().enumerate() {
                data[index / 8] |= (bit - b'0') << (7 - index % 8);
            }
            let mut reader = BitstreamReader::new(&data);
            for case in table["cases"].as_array().unwrap() {
                let expected = case["expected"].as_i64();
                let before = reader.bits_remaining();
                let actual = standard(&mut reader, number);
                assert_eq!(
                    before - reader.bits_remaining(),
                    case["bits"].as_str().unwrap().len()
                );
                if case["valid_table_value"].as_bool().unwrap() {
                    assert_eq!(
                        actual.unwrap(),
                        expected,
                        "table B.{number}, codeword {}",
                        case["bits"]
                    );
                } else {
                    assert!(
                        actual.is_err(),
                        "table B.{number}, out-of-domain {expected:?}"
                    );
                }
            }
        }
    }
}
