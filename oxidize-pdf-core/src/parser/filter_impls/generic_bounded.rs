//! Strict generic-region primitives shared by bounded JBIG2 regions and symbols.
use super::decode_budget::{invalid, DecodeBudget};
use super::generic_region::{AtPixel, Bitmap, GenericRegionParams, Template};
use super::mq_coder::{MQContext, MQDecoder};
use crate::parser::filter_impls::jbig2::{contracts::DecodeResult, LimitKind};
use crate::parser::objects::{PdfDictionary, PdfObject};

pub(super) fn context_bits(template: Template) -> usize {
    match template {
        Template::Template0 => 16,
        Template::Template1 => 13,
        Template::Template2 | Template::Template3 => 10,
    }
}

pub(super) fn validate_at(
    template: Template,
    at: &[AtPixel],
    is_extended: bool,
) -> DecodeResult<()> {
    if is_extended && template != Template::Template0 {
        return Err(invalid("extended template requires generic template 0"));
    }
    let count = if is_extended {
        12
    } else if template == Template::Template0 {
        4
    } else {
        1
    };
    if at.len() != count || at.iter().any(|p| p.dy > 0 || (p.dy == 0 && p.dx >= 0)) {
        return Err(invalid("invalid or missing adaptive template pixels"));
    }
    Ok(())
}

fn context(
    bitmap: &Bitmap,
    x: u32,
    y: u32,
    template: Template,
    at: &[(i32, i32)],
    is_extended: bool,
) -> usize {
    // T.88 Figures 3–6. Preserve the bit positions because SLTP shares this
    // probability table (Figures 8–11).
    let sample = |dx: i32, dy: i32| {
        let source_x = i64::from(x) + i64::from(dx);
        let source_y = i64::from(y) + i64::from(dy);
        if source_x < 0
            || source_y < 0
            || source_x >= i64::from(bitmap.width())
            || source_y >= i64::from(bitmap.height())
        {
            0
        } else {
            bitmap.get_pixel(source_x as u32, source_y as u32)
        }
    };
    if is_extended {
        debug_assert_eq!(template, Template::Template0);
        debug_assert_eq!(at.len(), 12);
        let fixed = [(-1, 0), (1, -1), (0, -1), (-1, -1)];
        let mut value = 0;
        for (bit, (dx, dy)) in fixed.into_iter().chain(at.iter().copied()).enumerate() {
            value |= usize::from(sample(dx, dy)) << bit;
        }
        return value;
    }
    let offsets: &[(i32, i32)] = match template {
        Template::Template0 => &[
            (-1, -2),
            (0, -2),
            (1, -2),
            (-2, -1),
            (-1, -1),
            (0, -1),
            (1, -1),
            (2, -1),
            (-4, 0),
            (-3, 0),
            (-2, 0),
            (-1, 0),
        ],
        Template::Template1 => &[
            (-1, -2),
            (0, -2),
            (1, -2),
            (2, -2),
            (-2, -1),
            (-1, -1),
            (0, -1),
            (1, -1),
            (2, -1),
            (-3, 0),
            (-2, 0),
            (-1, 0),
        ],
        Template::Template2 => &[
            (-1, -2),
            (0, -2),
            (1, -2),
            (-2, -1),
            (-1, -1),
            (0, -1),
            (1, -1),
            (-2, 0),
            (-1, 0),
        ],
        Template::Template3 => &[
            (-3, -1),
            (-2, -1),
            (-1, -1),
            (0, -1),
            (1, -1),
            (-4, 0),
            (-3, 0),
            (-2, 0),
            (-1, 0),
        ],
    };
    let positions: &[u8] = match template {
        Template::Template0 => &[14, 13, 12, 9, 8, 7, 6, 5, 3, 2, 1, 0, 4, 10, 11, 15],
        Template::Template1 => &[12, 11, 10, 9, 8, 7, 6, 5, 4, 2, 1, 0, 3],
        Template::Template2 => &[9, 8, 7, 6, 5, 4, 3, 1, 0, 2],
        Template::Template3 => &[9, 8, 7, 6, 5, 3, 2, 1, 0, 4],
    };
    let mut value = 0;
    for ((dx, dy), bit) in offsets
        .iter()
        .copied()
        .chain(at.iter().copied())
        .zip(positions)
    {
        value |= usize::from(sample(dx, dy)) << bit;
    }
    value
}

pub(super) fn arithmetic_bitmap(
    decoder: &mut MQDecoder<'_>,
    contexts: &mut [MQContext],
    width: u32,
    height: u32,
    template: Template,
    at: &[AtPixel],
    tpgd: bool,
    budget: &mut DecodeBudget,
) -> DecodeResult<Bitmap> {
    validate_at(template, at, false)?;
    let mut adaptive = [(0, 0); 4];
    for (target, source) in adaptive.iter_mut().zip(at) {
        *target = (i32::from(source.dx), i32::from(source.dy));
    }
    arithmetic_pixels(
        decoder,
        contexts,
        width,
        height,
        template,
        &adaptive[..at.len()],
        tpgd,
        false,
        None,
        budget,
    )
}

pub(super) fn arithmetic_pixels(
    decoder: &mut MQDecoder<'_>,
    contexts: &mut [MQContext],
    width: u32,
    height: u32,
    template: Template,
    at: &[(i32, i32)],
    tpgd: bool,
    is_extended: bool,
    skip: Option<&[bool]>,
    budget: &mut DecodeBudget,
) -> DecodeResult<Bitmap> {
    let mut bitmap = budget.allocate_bitmap(width, height, 0)?;
    let typical_context = if is_extended {
        0xc395
    } else {
        match template {
            Template::Template0 => 0x9b25,
            Template::Template1 => 0x795,
            Template::Template2 => 0xe5,
            Template::Template3 => 0x195,
        }
    };
    let mut typical = false;
    for y in 0..height {
        if tpgd {
            typical ^= decoder.decode(&mut contexts[typical_context]) != 0;
        }
        if typical {
            if y > 0 {
                bitmap.copy_row(y, y - 1);
            }
            continue;
        }
        for x in 0..width {
            if skip.is_some_and(|skip| skip[y as usize * width as usize + x as usize]) {
                continue;
            }
            let index = context(&bitmap, x, y, template, at, is_extended);
            let pixel = decoder.decode(&mut contexts[index]);
            bitmap.set_pixel(x, y, pixel);
        }
    }
    Ok(bitmap)
}

pub(super) fn decode(
    data: &[u8],
    params: &GenericRegionParams,
    budget: &mut DecodeBudget,
) -> DecodeResult<Bitmap> {
    decode_mode(data, params, false, budget)
}

pub(super) fn decode_extended(
    data: &[u8],
    params: &GenericRegionParams,
    budget: &mut DecodeBudget,
) -> DecodeResult<Bitmap> {
    decode_mode(data, params, true, budget)
}

fn decode_mode(
    data: &[u8],
    params: &GenericRegionParams,
    is_extended: bool,
    budget: &mut DecodeBudget,
) -> DecodeResult<Bitmap> {
    if params.is_mmr {
        if is_extended {
            return Err(invalid("extended template is not valid with MMR"));
        }
        let size = budget.bitmap(params.width, params.height)?;
        let scratch = super::ccitt_bounded::scratch_bytes(params.width as usize)?;
        budget.charge(scratch)?;
        budget.reserve(&[(LimitKind::Work, (data.len() as u64).saturating_mul(8))])?;
        let mut dict = PdfDictionary::new();
        dict.insert("K".into(), PdfObject::Integer(-1));
        dict.insert(
            "Columns".into(),
            PdfObject::Integer(i64::from(params.width)),
        );
        dict.insert("Rows".into(), PdfObject::Integer(i64::from(params.height)));
        dict.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        dict.insert("BlackIs1".into(), PdfObject::Boolean(true));
        let packed = super::ccitt_bounded::decode_jbig2_generic_mmr(data, Some(&dict), size)?;
        if packed.len() != size {
            return Err(invalid("generic MMR size mismatch"));
        }
        Ok(Bitmap::from_budgeted_data(
            params.width,
            params.height,
            packed,
        ))
    } else {
        let count = 1 << context_bits(params.template);
        let mut contexts = budget.repeat(count, MQContext::new())?;
        let mut decoder = MQDecoder::new_strict(data)?;
        validate_at(params.template, &params.at_pixels, is_extended)?;
        let mut adaptive = [(0, 0); 12];
        for (target, source) in adaptive.iter_mut().zip(&params.at_pixels) {
            *target = (i32::from(source.dx), i32::from(source.dy));
        }
        let bitmap = arithmetic_pixels(
            &mut decoder,
            &mut contexts,
            params.width,
            params.height,
            params.template,
            &adaptive[..params.at_pixels.len()],
            params.is_tpgd,
            is_extended,
            None,
            budget,
        )?;
        decoder.ensure_terminated()?;
        Ok(bitmap)
    }
}

#[cfg(test)]
mod allocation_tests {
    use super::*;
    use crate::parser::filter_impls::jbig2::{DecodeError, DecodeLimits, LimitKind};

    fn params(width: u32) -> GenericRegionParams {
        GenericRegionParams {
            width,
            height: 1,
            template: Template::Template2,
            at_pixels: vec![AtPixel { dx: 2, dy: -1 }],
            ..Default::default()
        }
    }

    #[test]
    fn extended_template_assigns_fixed_and_adaptive_pixels_to_all_sixteen_bits() {
        let x = 20;
        let y = 20;
        let adaptive: Vec<(i32, i32)> = (2..=13).map(|row| (0, -row)).collect();
        let offsets: Vec<(i32, i32)> = [(-1, 0), (1, -1), (0, -1), (-1, -1)]
            .into_iter()
            .chain(adaptive.iter().copied())
            .collect();
        for (bit, (dx, dy)) in offsets.into_iter().enumerate() {
            let mut bitmap = Bitmap::new(32, 32).unwrap();
            bitmap.set_pixel((x as i32 + dx) as u32, (y as i32 + dy) as u32, 1);
            assert_eq!(
                context(&bitmap, x, y, Template::Template0, &adaptive, true),
                1 << bit
            );
        }
    }

    #[test]
    fn template_context_does_not_wrap_large_unsigned_coordinates() {
        let mut bitmap = Bitmap::new(2, 2).unwrap();
        bitmap.set_pixel(0, 0, 1);
        let at = [(0, -1), (-1, -1), (-1, -2), (-2, -2)];
        assert_eq!(
            context(&bitmap, u32::MAX, 1, Template::Template0, &at, false),
            0
        );
        assert_eq!(
            context(
                &bitmap,
                u32::MAX,
                1,
                Template::Template0,
                &[(0, -1); 12],
                true
            ),
            0
        );
    }

    #[test]
    fn arithmetic_primitive_charges_its_own_pixels() {
        for (limit, succeeds) in [(7, false), (8, true)] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_work: limit,
                    ..DecodeLimits::default()
                },
                2,
            )
            .unwrap();
            let result = decode(&[0xff, 0xac], &params(8), &mut budget);
            if succeeds {
                assert_eq!(result.unwrap().data().len(), 1);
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
    fn arithmetic_primitive_reserves_contexts_and_bitmap_at_exact_boundary() {
        let context_bytes =
            (1 << context_bits(Template::Template2)) * std::mem::size_of::<MQContext>() + 128;
        let allocation = context_bytes + 128 + 1;
        for (limit, succeeds) in [(allocation - 1, false), (allocation, true)] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_allocation_bytes: limit as u64,
                    ..DecodeLimits::default()
                },
                2,
            )
            .unwrap();
            let result = decode(&[0xff, 0xac], &params(8), &mut budget);
            if succeeds {
                assert_eq!(result.unwrap().data().len(), 1);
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
    fn arithmetic_primitive_has_no_fixed_65535_axis_limit() {
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
        let bitmap = decode(&[0xff, 0xac], &params(70_000), &mut budget).unwrap();
        assert_eq!(
            (bitmap.width(), bitmap.height(), bitmap.data().len()),
            (70_000, 1, 8_750)
        );
        let mut tall = params(1);
        tall.height = 70_000;
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 2).unwrap();
        let bitmap = decode(&[0xff, 0xac], &tall, &mut budget).unwrap();
        assert_eq!(
            (bitmap.width(), bitmap.height(), bitmap.data().len()),
            (1, 70_000, 70_000)
        );
    }

    #[test]
    fn generic_primitive_rejects_zero_axes_and_unbounded_pixel_count() {
        for is_mmr in [false, true] {
            for (width, height) in [(0, 1), (1, 0)] {
                let mut region = params(width);
                region.height = height;
                region.is_mmr = is_mmr;
                let mut budget = DecodeBudget::configured(DecodeLimits::default(), 2).unwrap();
                assert!(matches!(
                    decode(&[0xff, 0xac], &region, &mut budget),
                    Err(DecodeError::InvalidData(_))
                ));
            }
            let mut region = params(u32::MAX);
            region.height = u32::MAX;
            region.is_mmr = is_mmr;
            let mut budget = DecodeBudget::configured(DecodeLimits::default(), 2).unwrap();
            assert!(matches!(
                decode(&[0xff, 0xac], &region, &mut budget),
                Err(DecodeError::ResourceLimit {
                    resource: LimitKind::Work,
                    ..
                })
            ));
        }
    }

    #[test]
    fn mmr_primitive_accounts_for_wide_transition_tables() {
        let params = GenericRegionParams {
            width: 8,
            height: 1,
            is_mmr: true,
            ..Default::default()
        };
        // One bitmap byte plus its 128-byte reservation; the row and two
        // ten-entry u32 transition tables require another 88 bytes.
        for (limit, success) in [(216, false), (217, true)] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_allocation_bytes: limit,
                    ..DecodeLimits::default()
                },
                1,
            )
            .unwrap();
            let result = decode(&[0x80], &params, &mut budget);
            if success {
                assert_eq!(result.unwrap().data(), &[0]);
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
    fn jbig2_mmr_rejects_t6_uncompressed_extension() {
        // T.6 extension 111, followed by raw pixels and a valid exit. The
        // PDF CCITT decoder accepts this row; T.88 §6.2.6 forbids extensions.
        let data = [0x03, 0xd0, 0x03, 0x39, 0xa8];
        let params = GenericRegionParams {
            width: 8,
            height: 1,
            is_mmr: true,
            ..Default::default()
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), data.len()).unwrap();
        assert!(matches!(
            decode(&data, &params, &mut budget),
            Err(DecodeError::InvalidData(_))
        ));
    }

    #[test]
    fn jbig2_mmr_charges_encoded_input_work() {
        let data = [0x80]; // T.6 V(0), one white row.
        let params = GenericRegionParams {
            width: 8,
            height: 1,
            is_mmr: true,
            ..Default::default()
        };
        for (work, success) in [(15, false), (16, true)] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_work: work,
                    ..DecodeLimits::default()
                },
                data.len(),
            )
            .unwrap();
            let result = decode(&data, &params, &mut budget);
            if success {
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
    }
}
