use super::entropy::{Entropy, Integer};
use super::*;
use crate::parser::filter_impls::decode_budget::{invalid, DecodeBudget};
use crate::parser::filter_impls::jbig2::contracts::DecodeResult;
use crate::parser::filter_impls::refinement_bounded::Geometry;

pub(in crate::parser::filter_impls) fn decode_with_tables(
    data: &[u8],
    params: &TextRegionParams,
    custom: &[&[crate::parser::filter_impls::huffman_bounded::Line]],
    budget: &mut DecodeBudget,
) -> DecodeResult<Bitmap> {
    validate_and_reserve(params, budget)?;
    let mut decoder = Entropy::new(data, params, custom, budget)?;
    let bitmap = decode_body(params, &mut decoder, budget)?;
    decoder.ensure_arithmetic_terminated()?;
    Ok(bitmap)
}

pub(crate) fn decode_with_entropy(
    params: &TextRegionParams,
    decoder: &mut Entropy<'_>,
    budget: &mut DecodeBudget,
) -> DecodeResult<Bitmap> {
    validate_and_reserve(params, budget)?;
    decode_body(params, decoder, budget)
}

fn validate_and_reserve(params: &TextRegionParams, budget: &mut DecodeBudget) -> DecodeResult<()> {
    if params.num_instances != 0 && params.available_symbols.is_empty() {
        return Err(invalid("text instances require available symbols"));
    }
    budget.reserve(&[(
        crate::parser::filter_impls::jbig2::LimitKind::Work,
        u64::from(params.num_instances),
    )])
}

fn decode_body(
    params: &TextRegionParams,
    decoder: &mut Entropy<'_>,
    budget: &mut DecodeBudget,
) -> DecodeResult<Bitmap> {
    let mut output =
        budget.allocate_bitmap(params.width, params.height, params.flags.default_pixel)?;
    let strip_size = 1i64 << params.flags.log_strip_size;
    let mut strip_t = -decoder.integer(Integer::StripT, budget)? * strip_size;
    let mut first_s = 0i64;
    let mut instances = 0;
    while instances < params.num_instances {
        strip_t += decoder.integer(Integer::StripT, budget)? * strip_size;
        first_s += decoder.integer(Integer::FirstS, budget)?;
        let mut s = first_s;
        loop {
            let t_offset = if strip_size == 1 {
                0
            } else {
                decoder.integer(Integer::WithinStrip, budget)?
            };
            if t_offset < 0 || t_offset >= strip_size {
                return Err(invalid("invalid strip offset"));
            }
            let t = strip_t + t_offset;
            let id = decoder.symbol()?;
            let symbol = params
                .available_symbols
                .get(id)
                .ok_or_else(|| invalid("symbol ID is out of range"))?;
            let refined = if params.flags.uses_refinement {
                match decoder.integer(Integer::RefineFlag, budget)? {
                    0 => None,
                    1 => {
                        let dw = decoder.integer(Integer::RefineWidth, budget)?;
                        let dh = decoder.integer(Integer::RefineHeight, budget)?;
                        let dx = decoder.integer(Integer::RefineX, budget)?;
                        let dy = decoder.integer(Integer::RefineY, budget)?;
                        let width = u32::try_from(i64::from(symbol.width()) + dw)
                            .map_err(|_| invalid("invalid refined width"))?;
                        let height = u32::try_from(i64::from(symbol.height()) + dh)
                            .map_err(|_| invalid("invalid refined height"))?;
                        Some(decoder.refine(
                            symbol,
                            Geometry {
                                width,
                                height,
                                reference_dx: dw.div_euclid(2) + dx,
                                reference_dy: dh.div_euclid(2) + dy,
                            },
                            budget,
                        )?)
                    }
                    _ => return Err(invalid("invalid refinement indicator")),
                }
            } else {
                None
            };
            let symbol = refined.as_ref().unwrap_or(symbol);
            budget.pixels(symbol.width(), symbol.height())?;
            let width = i64::from(symbol.width());
            let height = i64::from(symbol.height());
            let right = params.flags.ref_corner & 2 != 0;
            let bottom = params.flags.ref_corner & 1 == 0;
            if (!params.flags.is_transposed && right) || (params.flags.is_transposed && bottom) {
                s += if params.flags.is_transposed {
                    height - 1
                } else {
                    width - 1
                };
            }
            let (mut x, mut y) = if params.flags.is_transposed {
                (t, s)
            } else {
                (s, t)
            };
            if right {
                x -= width - 1;
            }
            if bottom {
                y -= height - 1;
            }
            let x = i32::try_from(x).map_err(|_| invalid("text coordinate overflow"))?;
            let y = i32::try_from(y).map_err(|_| invalid("text coordinate overflow"))?;
            output.combine(symbol, params.flags.combination_operator, x, y);
            if (!params.flags.is_transposed && !right) || (params.flags.is_transposed && !bottom) {
                s += if params.flags.is_transposed {
                    height - 1
                } else {
                    width - 1
                };
            }
            instances += 1;
            let delta = decoder.optional(Integer::DeltaS, budget)?;
            if instances == params.num_instances {
                if delta.is_some() {
                    return Err(invalid("text instance count mismatch"));
                }
                break;
            }
            match delta {
                None => break,
                Some(delta) => s += delta + i64::from(params.flags.s_offset),
            }
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::filter_impls::jbig2::{DecodeError, DecodeLimits, LimitKind};

    #[test]
    fn rejects_arithmetic_coordinates_outside_signed_field_range() {
        let data = include_bytes!("../../../../tests/fixtures/issue882/annex-a-wide-text.bin");
        let mut symbol = Bitmap::new(1, 1).unwrap();
        symbol.set_pixel(0, 0, 1);
        let params = TextRegionParams {
            width: 1,
            height: 1,
            num_instances: 2,
            flags: TextRegionFlags {
                ref_corner: 1,
                ..Default::default()
            },
            symbol_id_codewidth: 0,
            available_symbols: vec![std::sync::Arc::new(symbol)],
            ..Default::default()
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), data.len()).unwrap();
        assert!(matches!(
            decode_with_tables(data, &params, &[], &mut budget),
            Err(crate::parser::filter_impls::jbig2::DecodeError::InvalidData(_))
        ));
    }

    #[test]
    fn normative_u32_instance_counts_are_limited_by_work_not_format_caps() {
        let params = TextRegionParams {
            width: 1,
            height: 1,
            num_instances: u32::MAX,
            available_symbols: vec![std::sync::Arc::new(Bitmap::new(1, 1).unwrap())],
            ..Default::default()
        };
        let mut budget = DecodeBudget::configured(
            DecodeLimits {
                max_work: 1,
                ..DecodeLimits::default()
            },
            2,
        )
        .unwrap();
        assert!(matches!(
            decode_with_tables(&[0xff, 0xac], &params, &[], &mut budget),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Work,
                ..
            })
        ));
    }

    #[test]
    fn wide_symbol_contexts_are_limited_by_allocation_budget() {
        let params = TextRegionParams {
            width: 1,
            height: 1,
            num_instances: 1,
            symbol_id_codewidth: 21,
            available_symbols: vec![std::sync::Arc::new(Bitmap::new(1, 1).unwrap())],
            ..Default::default()
        };
        let mut budget = DecodeBudget::configured(
            DecodeLimits {
                max_allocation_bytes: 0,
                ..DecodeLimits::default()
            },
            2,
        )
        .unwrap();
        assert!(matches!(
            decode_with_tables(&[0xff, 0xac], &params, &[], &mut budget),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Allocation,
                ..
            })
        ));
    }
}
