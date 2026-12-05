use super::*;
use crate::parser::filter_impls::jbig2::contracts::DecodeResult;
use crate::parser::filter_impls::jbig2::{DecodeError, LimitKind};
use crate::parser::filter_impls::{
    decode_budget::{invalid, DecodeBudget},
    generic_bounded::{arithmetic_pixels, context_bits},
    mq_coder::{MQContext, MQDecoder},
};

pub(crate) fn decode_patterns(
    data: &[u8],
    flags: &PatternDictFlags,
    budget: &mut DecodeBudget,
) -> DecodeResult<PatternDictionary> {
    let count64 = u64::from(flags.gray_max) + 1;
    let pw = u32::from(flags.pattern_width);
    let ph = u32::from(flags.pattern_height);
    if pw == 0 || ph == 0 {
        return Err(invalid("zero pattern dimension"));
    }
    let width64 = u64::from(pw) * count64;
    budget.ensure_available(LimitKind::Work, width64 * u64::from(ph))?;
    let width = u32::try_from(width64).map_err(|_| DecodeError::ResourceLimit {
        resource: LimitKind::Work,
        limit: u64::from(u32::MAX),
    })?;
    let count = u32::try_from(count64).map_err(|_| DecodeError::ResourceLimit {
        resource: LimitKind::Work,
        limit: u64::from(u32::MAX),
    })?;
    let collective = if flags.uses_mmr {
        let params = GenericRegionParams {
            width,
            height: ph,
            is_mmr: true,
            ..Default::default()
        };
        super::super::generic_bounded::decode(data, &params, budget)?
    } else {
        let count = 1 << context_bits(flags.template);
        let mut contexts = budget.repeat(count, MQContext::new())?;
        let mut decoder = MQDecoder::new_strict(data)?;
        let at = [(-(pw as i32), 0), (-3, -1), (2, -2), (-2, -2)];
        let n = if flags.template == Template::Template0 {
            4
        } else {
            1
        };
        let collective = arithmetic_pixels(
            &mut decoder,
            &mut contexts,
            width,
            ph,
            flags.template,
            &at[..n],
            false,
            false,
            None,
            budget,
        )?;
        decoder.ensure_terminated()?;
        collective
    };
    budget.reserve(&[(LimitKind::Work, u64::from(width) * u64::from(ph))])?;
    let mut dict = PatternDictionary::new(flags.pattern_width, flags.pattern_height);
    dict.patterns = budget.vector(count as usize)?;
    for i in 0..count {
        let mut bitmap = budget.allocate_bitmap(pw, ph, 0)?;
        for y in 0..ph {
            for x in 0..pw {
                bitmap.set_pixel(x, y, collective.get_pixel(i * pw + x, y));
            }
        }
        dict.patterns.push(bitmap);
    }
    Ok(dict)
}

pub(crate) fn decode_halftone(
    data: &[u8],
    width: u32,
    height: u32,
    f: &HalftoneRegionFlags,
    patterns: &PatternDictionary,
    budget: &mut DecodeBudget,
) -> DecodeResult<Bitmap> {
    let gw = f.grid_width;
    let gh = f.grid_height;
    let count = patterns.pattern_count();
    if count == 0 {
        return Err(invalid("missing pattern dictionary"));
    }
    if f.uses_mmr && (f.enable_skip || f.template != Template::Template0) {
        return Err(invalid("invalid MMR halftone flags"));
    }
    let cells = u64::from(gw) * u64::from(gh);
    let planes = usize::BITS - (count - 1).leading_zeros();
    if cells == 0 {
        if planes == 0 {
            if !data.is_empty() {
                return Err(invalid("trailing halftone data"));
            }
        } else if f.uses_mmr {
            // Annex C invokes generic MMR for each bitplane; T.88 6.2.6
            // requires EOFB because the bitplane byte count is unknown.
            budget.reserve(&[(LimitKind::Work, (data.len() as u64).saturating_mul(8))])?;
            if data.len() != planes as usize * 3
                || !data.chunks_exact(3).all(|marker| marker == [0, 0x10, 1])
            {
                return Err(invalid("invalid empty halftone MMR bitplanes"));
            }
        } else {
            let decoder = MQDecoder::new_strict(data)?;
            decoder.ensure_terminated()?;
        }
        return budget.allocate_bitmap(width, height, f.default_pixel);
    }
    let position = |x: u32, y: u32| {
        let rx = i64::from(f.grid_vector_x);
        let ry = i64::from(f.grid_vector_y);
        (
            (i64::from(f.grid_offset_x) + i64::from(y) * ry + i64::from(x) * rx) >> 8,
            (i64::from(f.grid_offset_y) + i64::from(y) * rx - i64::from(x) * ry) >> 8,
        )
    };
    let first = patterns.get_pattern(0).unwrap();
    if planes == 0 {
        if !data.is_empty() {
            return Err(invalid("trailing halftone data"));
        }
        budget.reserve(&[(LimitKind::Work, cells)])?;
        if f.enable_skip {
            budget.reserve(&[(LimitKind::Work, cells)])?;
        }
        let mut bitmap = budget.allocate_bitmap(width, height, f.default_pixel)?;
        for y in 0..gh {
            for x in 0..gw {
                let (px, py) = position(x, y);
                if f.enable_skip
                    && (px + i64::from(first.width()) <= 0
                        || py + i64::from(first.height()) <= 0
                        || px >= i64::from(width)
                        || py >= i64::from(height))
                {
                    continue;
                }
                budget.pixels(first.width(), first.height())?;
                bitmap.combine_i64(first, f.combination_operator, px, py);
            }
        }
        return Ok(bitmap);
    }
    let size = usize::try_from(cells).map_err(|_| DecodeError::ResourceLimit {
        resource: LimitKind::Allocation,
        limit: usize::MAX as u64,
    })?;
    let (skip, all_skipped) = if f.enable_skip {
        let mut skip = budget.repeat(size, false)?;
        let mut all_skipped = true;
        budget.reserve(&[(LimitKind::Work, cells)])?;
        for y in 0..gh {
            for x in 0..gw {
                let (px, py) = position(x, y);
                let outside = px + i64::from(first.width()) <= 0
                    || py + i64::from(first.height()) <= 0
                    || px >= i64::from(width)
                    || py >= i64::from(height);
                skip[y as usize * gw as usize + x as usize] = outside;
                all_skipped &= outside;
            }
        }
        (Some(skip), all_skipped)
    } else {
        (None, false)
    };
    if all_skipped {
        // HENABLESKIP suppresses every arithmetic bitplane decision here.
        // The block still needs a valid MQ terminator.
        MQDecoder::new_strict(data)?.ensure_terminated()?;
        return budget.allocate_bitmap(width, height, f.default_pixel);
    }
    let mut previous = budget.allocate_bitmap(gw, gh, 0)?;
    if f.uses_mmr && planes > 0 {
        budget.reserve(&[(LimitKind::Work, (data.len() as u64).saturating_mul(8))])?;
    }
    let mut values = budget.repeat(size, 0u32)?;
    let mut offset = 0;
    let context_count = 1 << context_bits(f.template);
    let mut contexts = if f.uses_mmr || planes == 0 {
        Vec::new()
    } else {
        budget.repeat(context_count, MQContext::new())?
    };
    let mut arithmetic = if !f.uses_mmr && planes > 0 {
        Some(MQDecoder::new_strict(data)?)
    } else {
        None
    };
    let at = [
        (
            if matches!(f.template, Template::Template0 | Template::Template1) {
                3
            } else {
                2
            },
            -1,
        ),
        (-3, -1),
        (2, -2),
        (-2, -2),
    ];
    for bit in (0..planes).rev() {
        let mut plane = if let Some(decoder) = arithmetic.as_mut() {
            let n = if f.template == Template::Template0 {
                4
            } else {
                1
            };
            arithmetic_pixels(
                decoder,
                &mut contexts,
                gw,
                gh,
                f.template,
                &at[..n],
                false,
                false,
                skip.as_deref(),
                budget,
            )?
        } else {
            use crate::parser::objects::{PdfDictionary, PdfObject};
            let mut dict = PdfDictionary::new();
            for (key, value) in [("K", -1), ("Columns", i64::from(gw)), ("Rows", 0)] {
                dict.insert(key.into(), PdfObject::Integer(value));
            }
            dict.insert("BlackIs1".into(), PdfObject::Boolean(true));
            let packed_size = budget.bitmap(gw, gh)?;
            budget.charge(super::super::ccitt_bounded::scratch_bytes(gw as usize)?)?;
            let (bytes, consumed) = super::super::ccitt_bounded::decode_jbig2_mmr_with_consumed(
                &data[offset..],
                Some(&dict),
                packed_size,
            )?;
            if bytes.len() != packed_size {
                return Err(invalid("halftone plane height mismatch"));
            }
            offset += consumed;
            Bitmap::from_budgeted_data(gw, gh, bytes)
        };
        budget.reserve(&[
            (LimitKind::Work, plane.data().len() as u64),
            (LimitKind::Work, cells),
        ])?;
        for (byte, previous) in plane.data_mut().iter_mut().zip(previous.data()) {
            *byte ^= *previous;
        }
        for y in 0..gh {
            for x in 0..gw {
                values[y as usize * gw as usize + x as usize] |=
                    u32::from(plane.get_pixel(x, y)) << bit;
            }
        }
        previous = plane;
    }
    if let Some(decoder) = arithmetic.as_ref() {
        decoder.ensure_terminated()?;
    }
    if (f.uses_mmr || planes == 0) && offset != data.len() {
        return Err(invalid("trailing halftone data"));
    }
    let mut bitmap = budget.allocate_bitmap(width, height, f.default_pixel)?;
    budget.reserve(&[(LimitKind::Work, cells)])?;
    for y in 0..gh {
        for x in 0..gw {
            let index = y as usize * gw as usize + x as usize;
            if skip.as_ref().is_some_and(|mask| mask[index]) {
                continue;
            }
            let pattern = patterns
                .get_pattern(values[index] as usize)
                .ok_or_else(|| invalid("halftone pattern index out of range"))?;
            budget.pixels(pattern.width(), pattern.height())?;
            let (px, py) = position(x, y);
            bitmap.combine_i64(pattern, f.combination_operator, px, py);
        }
    }
    Ok(bitmap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::filter_impls::jbig2::{DecodeError, DecodeLimits, LimitKind};

    #[test]
    fn off_page_halftone_grid_may_exceed_signed_32_bit_coordinates() {
        let mut patterns = PatternDictionary::new(1, 1);
        let mut black = Bitmap::new(1, 1).unwrap();
        black.set_pixel(0, 0, 1);
        patterns.patterns.push(black);
        let flags = HalftoneRegionFlags {
            grid_width: 8_355_969,
            grid_height: 1,
            grid_offset_x: i32::MAX,
            grid_vector_x: u16::MAX,
            ..HalftoneRegionFlags::default()
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
        let bitmap = decode_halftone(&[], 1, 1, &flags, &patterns, &mut budget).unwrap();
        assert_eq!(bitmap.to_packed_bytes(), [0]);
    }

    #[test]
    fn pattern_count_above_16_bits_is_limited_by_resources() {
        let flags = PatternDictFlags {
            uses_mmr: true,
            pattern_width: 1,
            pattern_height: 1,
            gray_max: 65_535,
            ..PatternDictFlags::default()
        };
        let mut budget = DecodeBudget::configured(
            DecodeLimits {
                max_work: 65_535,
                ..DecodeLimits::default()
            },
            0,
        )
        .unwrap();
        assert!(matches!(
            decode_patterns(&[], &flags, &mut budget),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Work,
                ..
            })
        ));
    }

    #[test]
    fn maximum_graymax_is_a_resource_case() {
        let flags = PatternDictFlags {
            uses_mmr: true,
            pattern_width: 1,
            pattern_height: 1,
            gray_max: u32::MAX,
            ..PatternDictFlags::default()
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
        assert!(matches!(
            decode_patterns(&[], &flags, &mut budget),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Work,
                limit: 268_435_456
            })
        ));

        let mut unlimited_work = DecodeBudget::configured(
            DecodeLimits {
                max_work: u64::MAX,
                ..DecodeLimits::default()
            },
            0,
        )
        .unwrap();
        assert!(matches!(
            decode_patterns(&[], &flags, &mut unlimited_work),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Work,
                limit: 4_294_967_295
            })
        ));
    }

    #[test]
    fn arithmetic_pattern_dictionary_accepts_65536_patterns() {
        // ITU T.88 sample MQ encoder (2018), H.2 calibrated: 65,536
        // context-zero decisions of zero, followed by Figure E.11 termination.
        let data = [0xab, 0xff, 0x7f, 0xff, 0xac];
        let flags = PatternDictFlags {
            uses_mmr: false,
            template: Template::Template3,
            pattern_width: 1,
            pattern_height: 1,
            gray_max: 65_535,
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), data.len()).unwrap();
        let patterns = decode_patterns(&data, &flags, &mut budget).unwrap();
        assert_eq!(patterns.pattern_count(), 65_536);
        assert!(patterns
            .patterns
            .iter()
            .all(|pattern| pattern.get_pixel(0, 0) == 0));
    }

    #[test]
    fn mmr_pattern_dictionary_accepts_65536_patterns() {
        // T.6 vertical-0 mode for an all-white row, padded to one byte.
        let data = [0x80];
        let flags = PatternDictFlags {
            uses_mmr: true,
            pattern_width: 1,
            pattern_height: 1,
            gray_max: 65_535,
            ..PatternDictFlags::default()
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), data.len()).unwrap();
        let patterns = decode_patterns(&data, &flags, &mut budget).unwrap();
        assert_eq!(patterns.pattern_count(), 65_536);
        assert!(patterns
            .patterns
            .iter()
            .all(|pattern| pattern.get_pixel(0, 0) == 0));
    }

    #[test]
    fn pattern_dictionary_charges_collective_bitmap_split_work() {
        let flags = PatternDictFlags {
            uses_mmr: true,
            pattern_width: 1,
            pattern_height: 1,
            gray_max: 0,
            ..PatternDictFlags::default()
        };
        // One white T.6 row. Decoding and allocating consume ten work units;
        // extracting the pattern consumes one more.
        for (limit, succeeds) in [(10, false), (11, true)] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_work: limit,
                    ..DecodeLimits::default()
                },
                1,
            )
            .unwrap();
            let result = decode_patterns(&[0x80], &flags, &mut budget);
            if succeeds {
                assert_eq!(result.unwrap().get_pattern(0).unwrap().get_pixel(0, 0), 0);
            } else {
                assert!(matches!(
                    result,
                    Err(DecodeError::ResourceLimit {
                        resource: LimitKind::Work,
                        ..
                    })
                ));
            }
        }
    }

    #[test]
    fn libtiff_mmr_collective_bitmap_splits_into_sixteen_patterns() {
        let data = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/pattern-mmr-4x4x16.mmr"
        ));
        let flags = PatternDictFlags {
            uses_mmr: true,
            pattern_width: 4,
            pattern_height: 4,
            gray_max: 15,
            ..PatternDictFlags::default()
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), data.len()).unwrap();
        let dictionary = decode_patterns(data, &flags, &mut budget).unwrap();
        assert_eq!(dictionary.pattern_count(), 16);
        for pattern_index in 0..16 {
            let pattern = dictionary.get_pattern(pattern_index).unwrap();
            for y in 0..4 {
                for x in 0..4 {
                    let expected = ((pattern_index >> ((x + y) % 4)) & 1) as u8;
                    assert_eq!(
                        pattern.get_pixel(x, y),
                        expected,
                        "pattern {pattern_index}, ({x},{y})"
                    );
                }
            }
        }
    }

    #[test]
    fn libtiff_mmr_collective_bitmap_splits_three_rectangular_patterns() {
        let data = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/mmr-three-patterns-2x3-collective.mmr"
        ));
        let flags = PatternDictFlags {
            uses_mmr: true,
            pattern_width: 2,
            pattern_height: 3,
            gray_max: 2,
            ..PatternDictFlags::default()
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), data.len()).unwrap();
        let dictionary = decode_patterns(data, &flags, &mut budget).unwrap();
        assert_eq!(dictionary.pattern_count(), 3);
        let expected = [
            [[0, 0], [0, 0], [0, 0]],
            [[1, 1], [1, 1], [1, 1]],
            [[1, 0], [0, 1], [1, 0]],
        ];
        for (index, rows) in expected.iter().enumerate() {
            let pattern = dictionary.get_pattern(index).unwrap();
            assert_eq!((pattern.width(), pattern.height()), (2, 3));
            for (y, row) in rows.iter().enumerate() {
                for (x, &pixel) in row.iter().enumerate() {
                    assert_eq!(pattern.get_pixel(x as u32, y as u32), pixel);
                }
            }
        }
    }

    #[test]
    fn annex_h_arithmetic_templates_match_each_pattern_from_two_decoders() {
        let annex = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/annex-h-halftone-page.jb2"
        ));
        let oracles: [&[u8]; 4] = [
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/issue882/pattern-matrix-template-0.pbm"
            )),
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/issue882/pattern-matrix-template-1.pbm"
            )),
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/issue882/pattern-matrix-template-2.pbm"
            )),
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/issue882/pattern-matrix-template-3.pbm"
            )),
        ];
        for (template, oracle) in oracles.into_iter().enumerate() {
            assert_eq!(&oracle[..8], b"P4\n64 4\n");
            assert_eq!(oracle.len(), 40);
            let mut encoded = annex[131..159].to_vec();
            encoded[0] = (template as u8) << 1;
            let flags = PatternDictFlags::from_bytes(&encoded).unwrap();
            let mut budget =
                DecodeBudget::configured(DecodeLimits::default(), encoded.len()).unwrap();
            let dictionary = decode_patterns(&encoded[7..], &flags, &mut budget).unwrap();
            assert_eq!(dictionary.pattern_count(), 16);
            for index in 0..16 {
                let pattern = dictionary.get_pattern(index).unwrap();
                assert_eq!((pattern.width(), pattern.height()), (4, 4));
                for y in 0..4 {
                    for x in 0..4 {
                        let page_x = index * 4 + x;
                        let byte = oracle[8 + y * 8 + page_x / 8];
                        let expected = (byte >> (7 - page_x % 8)) & 1;
                        assert_eq!(
                            pattern.get_pixel(x as u32, y as u32),
                            expected,
                            "template {template}, pattern {index}, ({x},{y})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn arithmetic_pattern_dictionary_charges_collective_decode_and_split_work() {
        let data = [0xff, 0xac];
        let flags = PatternDictFlags {
            uses_mmr: false,
            template: Template::Template3,
            pattern_width: 1,
            pattern_height: 1,
            gray_max: 0,
        };
        for (limit, succeeds) in [(2, false), (3, true)] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_work: limit,
                    ..DecodeLimits::default()
                },
                data.len(),
            )
            .unwrap();
            let result = decode_patterns(&data, &flags, &mut budget);
            if succeeds {
                assert_eq!(result.unwrap().get_pattern(0).unwrap().data(), &[0x80]);
            } else {
                assert!(matches!(
                    result,
                    Err(DecodeError::ResourceLimit {
                        resource: LimitKind::Work,
                        ..
                    })
                ));
            }
        }
    }

    #[test]
    fn annex_h_pattern_dictionary_requires_exact_mq_termination() {
        let annex = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/annex-h-halftone-page.jb2"
        ));
        let payload = &annex[131..159];
        let flags = PatternDictFlags::from_bytes(payload).unwrap();
        let valid = &payload[7..];
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), valid.len()).unwrap();
        let expected = decode_patterns(valid, &flags, &mut budget).unwrap();
        let finite = &valid[..valid.len() - 1]; // Final FF without explicit AC.
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), finite.len()).unwrap();
        let decoded = decode_patterns(finite, &flags, &mut budget).unwrap();
        for index in 0..16 {
            assert_eq!(
                decoded.get_pattern(index).unwrap().data(),
                expected.get_pattern(index).unwrap().data()
            );
        }
        let trailing = [valid, &[0x5a]].concat();
        for malformed in [&valid[..valid.len() - 2], trailing.as_slice()] {
            let mut budget =
                DecodeBudget::configured(DecodeLimits::default(), malformed.len()).unwrap();
            assert!(decode_patterns(malformed, &flags, &mut budget).is_err());
        }
    }

    #[test]
    fn pattern_dictionary_accepts_maximum_width_and_height() {
        // Every T.6 V(0) code is one bit and copies an all-white reference row.
        // The last of 255 codes shares its byte with the unused fill bit.
        let data = [0xff; 32];
        let flags = PatternDictFlags {
            uses_mmr: true,
            pattern_width: u8::MAX,
            pattern_height: u8::MAX,
            gray_max: 0,
            ..PatternDictFlags::default()
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), data.len()).unwrap();
        let dictionary = decode_patterns(&data, &flags, &mut budget).unwrap();
        let pattern = dictionary.get_pattern(0).unwrap();
        assert_eq!((pattern.width(), pattern.height()), (255, 255));
        assert!(pattern.data().iter().all(|&byte| byte == 0));
    }

    #[test]
    fn pattern_dictionary_reserves_each_bitmap_at_exact_allocation_boundary() {
        for (uses_mmr, template, data) in [
            (true, Template::Template0, &[0x80][..]),
            (false, Template::Template3, &[0xff, 0xac][..]),
        ] {
            let flags = PatternDictFlags {
                uses_mmr,
                template,
                pattern_width: 1,
                pattern_height: 1,
                gray_max: 0,
            };
            let entropy_bytes = if uses_mmr {
                crate::parser::filter_impls::ccitt_bounded::scratch_bytes(1).unwrap()
            } else {
                (1 << context_bits(template)) * std::mem::size_of::<MQContext>() + 128
            };
            let allocation = entropy_bytes
                + 2 * (128 + 1) // Collective and extracted bitmaps.
                + 128
                + std::mem::size_of::<Bitmap>(); // Pattern vector.
            for (limit, succeeds) in [(allocation - 1, false), (allocation, true)] {
                let mut budget = DecodeBudget::configured(
                    DecodeLimits {
                        max_allocation_bytes: limit as u64,
                        ..DecodeLimits::default()
                    },
                    data.len(),
                )
                .unwrap();
                let result = decode_patterns(data, &flags, &mut budget);
                if succeeds {
                    let expected = if uses_mmr { 0 } else { 0x80 };
                    assert_eq!(result.unwrap().get_pattern(0).unwrap().data(), &[expected]);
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
    fn mmr_halftone_charges_transition_tables_without_mq_contexts() {
        let mut patterns = PatternDictionary::new(1, 1);
        patterns.patterns.push(Bitmap::new(1, 1).unwrap());
        patterns.patterns.push(Bitmap::new(1, 1).unwrap());
        let flags = HalftoneRegionFlags {
            uses_mmr: true,
            grid_width: 1,
            grid_height: 1,
            ..HalftoneRegionFlags::default()
        };
        // One T.6 white row and EOFB; no arithmetic contexts are needed.
        let data = [0x80, 0x08, 0x00, 0x80];
        for (limit, success) in [(543, false), (544, true)] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_allocation_bytes: limit,
                    ..DecodeLimits::default()
                },
                data.len(),
            )
            .unwrap();
            let result = decode_halftone(&data, 1, 1, &flags, &patterns, &mut budget);
            if success {
                assert_eq!(result.unwrap().get_pixel(0, 0), 0);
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

    #[test]
    fn overlapping_halftone_patterns_obey_all_combination_truth_tables() {
        let mut patterns = PatternDictionary::new(1, 1);
        patterns.patterns.push(Bitmap::new(1, 1).unwrap());
        let mut black = Bitmap::new(1, 1).unwrap();
        black.set_pixel(0, 0, 1);
        patterns.patterns.push(black);
        let plane = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/mmr-halftone-plane-2x1.mmr"
        )); // libtiff: pattern indices [0, 1].
        for (operator, from_zero, from_one) in [
            (CombinationOperator::Or, 1, 1),
            (CombinationOperator::And, 0, 0),
            (CombinationOperator::Xor, 1, 0),
            (CombinationOperator::Xnor, 1, 0),
            (CombinationOperator::Replace, 1, 1),
        ] {
            for (initial, expected) in [(0, from_zero), (1, from_one)] {
                let flags = HalftoneRegionFlags {
                    uses_mmr: true,
                    combination_operator: operator,
                    default_pixel: initial,
                    grid_width: 2,
                    grid_height: 1,
                    grid_vector_x: 0, // Both 1x1 patterns overlap at (0,0).
                    ..HalftoneRegionFlags::default()
                };
                let mut budget =
                    DecodeBudget::configured(DecodeLimits::default(), plane.len()).unwrap();
                let bitmap = decode_halftone(plane, 1, 1, &flags, &patterns, &mut budget).unwrap();
                assert_eq!(
                    bitmap.get_pixel(0, 0),
                    expected,
                    "operator={operator:?}, initial={initial}"
                );
            }
        }
    }

    #[test]
    fn mmr_halftone_charges_encoded_input_and_plane_merge_work() {
        let mut patterns = PatternDictionary::new(1, 1);
        patterns.patterns.push(Bitmap::new(1, 1).unwrap());
        patterns.patterns.push(Bitmap::new(1, 1).unwrap());
        let flags = HalftoneRegionFlags {
            uses_mmr: true,
            grid_width: 1,
            grid_height: 1,
            ..HalftoneRegionFlags::default()
        };
        let data = [0x80, 0x08, 0x00, 0x80];
        // The packed XOR, plane merge, and final grid traversal consume one unit each.
        for (work, success) in [(38, false), (39, true)] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_work: work,
                    ..DecodeLimits::default()
                },
                data.len(),
            )
            .unwrap();
            let result = decode_halftone(&data, 1, 1, &flags, &patterns, &mut budget);
            if success {
                assert_eq!(result.unwrap().get_pixel(0, 0), 0);
            } else {
                assert!(matches!(
                    result,
                    Err(DecodeError::ResourceLimit {
                        resource: LimitKind::Work,
                        ..
                    })
                ));
            }
        }
    }

    #[test]
    fn single_pattern_halftone_only_allocates_output_bitmap() {
        let mut patterns = PatternDictionary::new(1, 1);
        patterns.patterns.push(Bitmap::new(1, 1).unwrap());
        let flags = HalftoneRegionFlags {
            grid_width: 1,
            grid_height: 1,
            ..HalftoneRegionFlags::default()
        };
        for (limit, succeeds) in [(128, false), (129, true)] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_allocation_bytes: limit,
                    ..DecodeLimits::default()
                },
                0,
            )
            .unwrap();
            let result = decode_halftone(&[], 1, 1, &flags, &patterns, &mut budget);
            if succeeds {
                assert_eq!(result.unwrap().get_pixel(0, 0), 0);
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

    #[test]
    fn single_pattern_grid_charges_each_overlapping_placement_and_rejects_huge_grid() {
        let mut patterns = PatternDictionary::new(1, 1);
        let mut black = Bitmap::new(1, 1).unwrap();
        black.set_pixel(0, 0, 1);
        patterns.patterns.push(black);
        let flags = HalftoneRegionFlags {
            grid_width: 2,
            grid_height: 1,
            grid_vector_x: 0,
            ..HalftoneRegionFlags::default()
        };
        // Two grid scans, one output pixel, two overlapping placements.
        for (limit, succeeds) in [(4, false), (5, true)] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_work: limit,
                    ..DecodeLimits::default()
                },
                0,
            )
            .unwrap();
            let result = decode_halftone(&[], 1, 1, &flags, &patterns, &mut budget);
            if succeeds {
                assert_eq!(result.unwrap().data(), &[0x80]);
            } else {
                assert!(matches!(
                    result,
                    Err(DecodeError::ResourceLimit {
                        resource: LimitKind::Work,
                        ..
                    })
                ));
            }
        }
        let huge = HalftoneRegionFlags {
            grid_width: u32::MAX,
            grid_height: u32::MAX,
            ..flags
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
        assert!(matches!(
            decode_halftone(&[], 1, 1, &huge, &patterns, &mut budget),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Work,
                ..
            })
        ));
    }

    #[test]
    fn skipped_halftone_grid_charges_mask_and_render_scans() {
        let mut patterns = PatternDictionary::new(1, 1);
        patterns.patterns.push(Bitmap::new(1, 1).unwrap());
        let flags = HalftoneRegionFlags {
            enable_skip: true,
            grid_width: 1,
            grid_height: 1,
            grid_offset_x: 512,
            ..HalftoneRegionFlags::default()
        };
        for (limit, succeeds) in [(2, false), (3, true)] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_work: limit,
                    ..DecodeLimits::default()
                },
                0,
            )
            .unwrap();
            let result = decode_halftone(&[], 1, 1, &flags, &patterns, &mut budget);
            if succeeds {
                assert_eq!(result.unwrap().get_pixel(0, 0), 0);
            } else {
                assert!(matches!(
                    result,
                    Err(DecodeError::ResourceLimit {
                        resource: LimitKind::Work,
                        ..
                    })
                ));
            }
        }
    }

    #[test]
    fn fully_skipped_arithmetic_halftone_needs_no_plane_buffers() {
        let mut patterns = PatternDictionary::new(1, 1);
        patterns.patterns.push(Bitmap::new(1, 1).unwrap());
        patterns.patterns.push(Bitmap::new(1, 1).unwrap());
        let flags = HalftoneRegionFlags {
            enable_skip: true,
            grid_width: 2,
            grid_height: 1,
            grid_offset_x: 512,
            ..HalftoneRegionFlags::default()
        };
        for (limit, succeeds) in [(258, false), (259, true)] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_allocation_bytes: limit,
                    ..DecodeLimits::default()
                },
                2,
            )
            .unwrap();
            let result = decode_halftone(&[0xff, 0xac], 1, 1, &flags, &patterns, &mut budget);
            if succeeds {
                assert_eq!(result.unwrap().get_pixel(0, 0), 0);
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
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 1).unwrap();
        assert!(decode_halftone(&[0x00], 1, 1, &flags, &patterns, &mut budget).is_err());
    }

    #[test]
    fn arithmetic_halftone_skip_consumes_only_visible_grid_decisions() {
        let mut patterns = PatternDictionary::new(1, 1);
        patterns.patterns.push(Bitmap::new(1, 1).unwrap());
        let mut black = Bitmap::new(1, 1).unwrap();
        black.set_pixel(0, 0, 1);
        patterns.patterns.push(black);
        let flags = HalftoneRegionFlags {
            enable_skip: true,
            grid_width: 2,
            grid_height: 1,
            grid_offset_x: -256,
            grid_vector_x: 256,
            ..HalftoneRegionFlags::default()
        };
        // The minimal MQ block decodes one context-zero bit 1 and terminates.
        // The off-page cell is omitted from the bitplane.
        let encoded = [0xff, 0xac];
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), encoded.len()).unwrap();
        let bitmap = decode_halftone(&encoded, 1, 1, &flags, &patterns, &mut budget).unwrap();
        assert_eq!(bitmap.get_pixel(0, 0), 1);
    }

    #[test]
    fn fractional_rotated_skip_decodes_only_the_visible_cell() {
        let mut patterns = PatternDictionary::new(1, 1);
        patterns.patterns.push(Bitmap::new(1, 1).unwrap());
        let mut black = Bitmap::new(1, 1).unwrap();
        black.set_pixel(0, 0, 1);
        patterns.patterns.push(black);
        let flags = HalftoneRegionFlags {
            enable_skip: true,
            grid_width: 2,
            grid_height: 2,
            grid_offset_x: -128,
            grid_offset_y: -128,
            grid_vector_x: 256,
            grid_vector_y: 128,
            ..HalftoneRegionFlags::default()
        };
        // T.88 6.6.5 places (0,0), (1,0), (0,1), (1,1) at
        // (-1,-1), (0,-1), (0,0), (1,0). Only the third cell is visible.
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 2).unwrap();
        let bitmap = decode_halftone(&[0xff, 0xac], 1, 1, &flags, &patterns, &mut budget).unwrap();
        assert_eq!(bitmap.data(), &[0x80]);
    }

    #[test]
    fn zero_plane_halftone_rejects_unused_payload() {
        let mut patterns = PatternDictionary::new(1, 1);
        patterns.patterns.push(Bitmap::new(1, 1).unwrap());
        let flags = HalftoneRegionFlags {
            grid_width: 1,
            grid_height: 1,
            ..HalftoneRegionFlags::default()
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 1).unwrap();
        assert!(matches!(
            decode_halftone(&[0x42], 1, 1, &flags, &patterns, &mut budget),
            Err(DecodeError::InvalidData(message)) if message.contains("trailing halftone data")
        ));
    }

    #[test]
    fn empty_halftone_grid_requires_exact_plane_termination_and_work() {
        let mut patterns = PatternDictionary::new(1, 1);
        patterns.patterns.push(Bitmap::new(1, 1).unwrap());
        patterns.patterns.push(Bitmap::new(1, 1).unwrap());
        let flags = HalftoneRegionFlags {
            uses_mmr: true,
            grid_width: 0,
            grid_height: 2,
            ..HalftoneRegionFlags::default()
        };
        // One empty MMR bitplane still needs its 24-bit EOFB. The 2x1
        // default bitmap adds two work units after scanning those 24 bits.
        for (limit, succeeds) in [(25, false), (26, true)] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_work: limit,
                    ..DecodeLimits::default()
                },
                3,
            )
            .unwrap();
            let result = decode_halftone(&[0, 0x10, 1], 2, 1, &flags, &patterns, &mut budget);
            if succeeds {
                assert_eq!(result.unwrap().data(), &[0]);
            } else {
                assert!(matches!(
                    result,
                    Err(DecodeError::ResourceLimit {
                        resource: LimitKind::Work,
                        ..
                    })
                ));
            }
        }
        for malformed in [&[0, 0x10][..], &[0, 0x10, 2], &[0, 0x10, 1, 0]] {
            let mut budget =
                DecodeBudget::configured(DecodeLimits::default(), malformed.len()).unwrap();
            assert!(decode_halftone(malformed, 2, 1, &flags, &patterns, &mut budget).is_err());
        }
        let arithmetic = HalftoneRegionFlags {
            uses_mmr: false,
            ..flags
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 2).unwrap();
        assert_eq!(
            decode_halftone(&[0xff, 0xac], 2, 1, &arithmetic, &patterns, &mut budget)
                .unwrap()
                .data(),
            &[0]
        );
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 3).unwrap();
        assert!(
            decode_halftone(&[0xff, 0xac, 0], 2, 1, &arithmetic, &patterns, &mut budget).is_err()
        );
    }

    #[test]
    fn mmr_halftone_rejects_data_after_last_plane() {
        let mut patterns = PatternDictionary::new(1, 1);
        patterns.patterns.push(Bitmap::new(1, 1).unwrap());
        patterns.patterns.push(Bitmap::new(1, 1).unwrap());
        let flags = HalftoneRegionFlags {
            uses_mmr: true,
            grid_width: 1,
            grid_height: 1,
            ..HalftoneRegionFlags::default()
        };
        let data = [0x80, 0x08, 0x00, 0x80, 0x42];
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), data.len()).unwrap();
        assert!(matches!(
            decode_halftone(&data, 1, 1, &flags, &patterns, &mut budget),
            Err(DecodeError::InvalidData(message)) if message.contains("trailing halftone data")
        ));
    }

    #[test]
    fn mmr_halftone_rejects_t6_extension() {
        let mut patterns = PatternDictionary::new(1, 1);
        patterns.patterns.push(Bitmap::new(1, 1).unwrap());
        patterns.patterns.push(Bitmap::new(1, 1).unwrap());
        let flags = HalftoneRegionFlags {
            uses_mmr: true,
            grid_width: 8,
            grid_height: 1,
            ..HalftoneRegionFlags::default()
        };
        let data = [0x03, 0xd0, 0x03, 0x39, 0xa8];
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), data.len()).unwrap();
        let error = decode_halftone(&data, 8, 1, &flags, &patterns, &mut budget).unwrap_err();
        assert!(error.to_string().contains("extensions are forbidden"));

        let dict_flags = PatternDictFlags {
            uses_mmr: true,
            pattern_width: 8,
            pattern_height: 1,
            gray_max: 0,
            ..PatternDictFlags::default()
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), data.len()).unwrap();
        let error = decode_patterns(&data, &dict_flags, &mut budget).unwrap_err();
        assert!(error.to_string().contains("extensions are forbidden"));
    }
}
