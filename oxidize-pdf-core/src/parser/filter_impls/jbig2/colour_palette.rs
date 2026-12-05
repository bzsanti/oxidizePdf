//! Bounded decoder for T.88 Amendment 3 colour palette segments.
use super::contracts::DecodeResult;
use super::contracts::{ColorSpace, ComponentSamples, DecodeError, PaletteColor};
use crate::parser::filter_impls::decode_budget::{invalid, DecodeBudget};

pub(super) fn decode(data: &[u8], budget: &mut DecodeBudget) -> DecodeResult<Vec<PaletteColor>> {
    let mut cursor = 0usize;
    let first_flags = *data
        .get(cursor)
        .ok_or_else(|| invalid("truncated colour palette flags"))?;
    cursor += 1;
    budget.reserve(&[(super::LimitKind::Work, 1)])?;
    if first_flags & 0xe0 != 0 {
        return Err(invalid("reserved colour palette flags"));
    }
    let space = match (first_flags >> 1) & 0x0f {
        0 => ColorSpace::Rgb,
        1 => ColorSpace::Srgb,
        2 => ColorSpace::AdobeRgb,
        _ => return Err(invalid("reserved colour palette colour space")),
    };
    // Later flag octets are reserved by Amendment 3. Accept the extensible
    // field only when those currently undefined bits are zero.
    let mut flags = first_flags;
    while flags & 1 != 0 {
        flags = *data
            .get(cursor)
            .ok_or_else(|| invalid("truncated extended colour palette flags"))?;
        cursor += 1;
        budget.reserve(&[(super::LimitKind::Work, 1)])?;
        if flags & !1 != 0 {
            return Err(invalid("reserved extended colour palette flags"));
        }
    }

    let header = data
        .get(cursor..cursor + 6)
        .ok_or_else(|| invalid("truncated colour palette header"))?;
    budget.reserve(&[(super::LimitKind::Work, 6)])?;
    let components = usize::from(header[0]);
    let component_bytes = usize::from(header[1]);
    let values = u32::from_be_bytes(header[2..6].try_into().unwrap()) as usize;
    cursor += 6;
    if components == 0 || !matches!(component_bytes, 1 | 2 | 4) {
        return Err(invalid("invalid colour palette component dimensions"));
    }
    if components != 3 {
        return Err(invalid("RGB colour palette must have three components"));
    }
    let value_count = values
        .checked_mul(components)
        .ok_or(DecodeError::AllocationFailed)?;
    let payload_bytes = value_count
        .checked_mul(component_bytes)
        .ok_or(DecodeError::AllocationFailed)?;
    if data.len().checked_sub(cursor) != Some(payload_bytes) {
        return Err(invalid("colour palette payload length mismatch"));
    }
    budget.reserve(&[(
        super::LimitKind::Work,
        u64::try_from(payload_bytes).map_err(|_| DecodeError::AllocationFailed)?,
    )])?;

    let mut palette = budget.vector(values)?;
    for value in 0..values {
        let start = cursor + value * components * component_bytes;
        let samples = match component_bytes {
            1 => ComponentSamples::U8(data[start..start + 3].try_into().unwrap()),
            2 => ComponentSamples::U16(std::array::from_fn(|component| {
                let start = start + component * 2;
                u16::from_be_bytes([data[start], data[start + 1]])
            })),
            4 => ComponentSamples::U32(std::array::from_fn(|component| {
                let start = start + component * 4;
                u32::from_be_bytes(data[start..start + 4].try_into().unwrap())
            })),
            _ => unreachable!(),
        };
        palette.push(PaletteColor {
            color_space: space,
            samples,
        });
    }
    Ok(palette)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::filter_impls::jbig2::DecodeLimits;

    fn decode_with_limits(data: &[u8], limits: DecodeLimits) -> DecodeResult<Vec<PaletteColor>> {
        let mut budget = DecodeBudget::configured(limits, data.len())?;
        decode(data, &mut budget)
    }

    #[test]
    fn decodes_rgb_palette_at_each_component_precision() {
        let cases: &[(&[u8], ComponentSamples)] = &[
            (
                &[0x00, 3, 1, 0, 0, 0, 1, 1, 2, 3],
                ComponentSamples::U8([1, 2, 3]),
            ),
            (
                &[0x00, 3, 2, 0, 0, 0, 1, 0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc],
                ComponentSamples::U16([0x1234, 0x5678, 0x9abc]),
            ),
            (
                &[0x00, 3, 4, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3],
                ComponentSamples::U32([1, 2, 3]),
            ),
        ];
        for (data, expected) in cases {
            let palette = decode_with_limits(data, DecodeLimits::default()).unwrap();
            assert_eq!(palette.len(), 1);
            assert_eq!(palette[0].color_space, ColorSpace::Rgb);
            assert_eq!(&palette[0].samples, expected);
        }
    }

    #[test]
    fn zero_values_is_a_valid_empty_palette_at_all_precisions() {
        for component_bytes in [1, 2, 4] {
            let data = [0, 3, component_bytes, 0, 0, 0, 0];
            assert!(decode_with_limits(&data, DecodeLimits::default())
                .unwrap()
                .is_empty());
            let mut trailing = data.to_vec();
            trailing.push(0);
            assert!(decode_with_limits(&trailing, DecodeLimits::default()).is_err());
        }
    }

    #[test]
    fn colour_space_codes_and_component_dimensions_follow_amendment_three() {
        for (flags, expected_space) in [
            (0, ColorSpace::Rgb),
            (2, ColorSpace::Srgb),
            (4, ColorSpace::AdobeRgb),
        ] {
            let data = [flags, 3, 2, 0, 0, 0, 1, 0, 1, 0, 2, 0, 3];
            let palette = decode_with_limits(&data, DecodeLimits::default()).unwrap();
            assert_eq!(palette[0].color_space, expected_space);
            assert_eq!(palette[0].samples, ComponentSamples::U16([1, 2, 3]));
        }
        let valid = [0, 3, 1, 0, 0, 0, 1, 1, 2, 3];
        for (offset, value) in [
            (0, 6),    // Reserved colour space code 3.
            (0, 0x20), // Reserved flag bit.
            (1, 0),    // CPNCOMP minimum is 1.
            (1, 2),    // RGB colour spaces have three components.
            (1, 4),
            (2, 0),
            (2, 3),
        ] {
            let mut invalid = valid;
            invalid[offset] = value;
            assert!(decode_with_limits(&invalid, DecodeLimits::default()).is_err());
        }
    }

    #[test]
    fn wide_palette_components_charge_every_payload_byte() {
        let cases: &[(&[u8], u64)] = &[
            (
                &[0, 3, 2, 0, 0, 0, 1, 0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc],
                13,
            ),
            (
                &[0, 3, 4, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3],
                19,
            ),
        ];
        for &(data, exact_work) in cases {
            let limits = DecodeLimits {
                max_work: exact_work - 1,
                ..DecodeLimits::default()
            };
            assert!(matches!(
                decode_with_limits(data, limits),
                Err(DecodeError::ResourceLimit {
                    resource: super::super::LimitKind::Work,
                    ..
                })
            ));
            let limits = DecodeLimits {
                max_work: exact_work,
                ..DecodeLimits::default()
            };
            assert_eq!(decode_with_limits(data, limits).unwrap().len(), 1);
        }
    }

    #[test]
    fn colour_palette_header_charges_all_six_bytes_of_work() {
        let data = [0, 3, 1, 0, 0, 0, 1, 1, 2, 3];
        let limits = DecodeLimits {
            max_work: 9,
            ..DecodeLimits::default()
        };
        assert!(matches!(
            decode_with_limits(&data, limits),
            Err(DecodeError::ResourceLimit {
                resource: super::super::LimitKind::Work,
                ..
            })
        ));
        let limits = DecodeLimits {
            max_work: 10,
            ..DecodeLimits::default()
        };
        assert_eq!(decode_with_limits(&data, limits).unwrap().len(), 1);
    }

    #[test]
    fn rejects_truncation_bad_lengths_reserved_flags_and_work_overflow() {
        let valid = [0x00, 3, 1, 0, 0, 0, 1, 1, 2, 3];
        let extended_flags = [0x01, 0x00, 3, 1, 0, 0, 0, 1, 1, 2, 3];
        assert_eq!(
            decode_with_limits(&extended_flags, DecodeLimits::default()).unwrap()[0].samples,
            ComponentSamples::U8([1, 2, 3])
        );
        assert!(decode_with_limits(&valid[..9], DecodeLimits::default()).is_err());
        let mut trailing = valid.to_vec();
        trailing.push(0);
        assert!(decode_with_limits(&trailing, DecodeLimits::default()).is_err());
        let reserved = [0x06, 3, 1, 0, 0, 0, 0];
        assert!(decode_with_limits(&reserved, DecodeLimits::default()).is_err());
        let mut no_work = DecodeLimits::default();
        no_work.max_work = 2;
        assert!(decode_with_limits(&valid, no_work).is_err());
    }

    #[test]
    fn accepts_long_extended_flags_with_bounded_work() {
        let mut data = vec![1; 9];
        data.push(0);
        data.extend_from_slice(&[3, 1, 0, 0, 0, 1, 1, 2, 3]);
        let palette = decode_with_limits(&data, DecodeLimits::default()).unwrap();
        assert_eq!(palette[0].samples, ComponentSamples::U8([1, 2, 3]));

        let mut limits = DecodeLimits::default();
        limits.max_work = 18;
        assert!(matches!(
            decode_with_limits(&data, limits),
            Err(DecodeError::ResourceLimit {
                resource: super::super::LimitKind::Work,
                limit: 18
            })
        ));
        limits.max_work = 19;
        assert!(decode_with_limits(&data, limits).is_ok());
    }
}
