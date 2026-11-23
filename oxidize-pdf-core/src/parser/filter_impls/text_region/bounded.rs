use super::entropy::{Entropy, Integer};
use super::*;
use crate::parser::filter_impls::decode_budget::{invalid, DecodeBudget};
use crate::parser::filter_impls::jbig2::contracts::DecodeResult;
use crate::parser::filter_impls::jbig2::contracts::{DecodeError, LimitKind, PaletteColor};
use crate::parser::filter_impls::refinement_bounded::Geometry;

pub(in crate::parser::filter_impls) struct TextColourBitmap {
    pub palette: Vec<PaletteColor>,
    pub indices: Vec<u32>,
    pub coverage: Vec<bool>,
}

impl TextColourBitmap {
    fn new(
        width: u32,
        height: u32,
        max_colours: usize,
        budget: &mut DecodeBudget,
    ) -> DecodeResult<Self> {
        let pixels = usize::try_from(u64::from(width) * u64::from(height))
            .map_err(|_| DecodeError::AllocationFailed)?;
        Ok(Self {
            palette: budget.vector(max_colours)?,
            indices: budget.repeat(pixels, 0u32)?,
            coverage: budget.repeat(pixels, false)?,
        })
    }

    fn replace_symbol(
        &mut self,
        symbol: &Bitmap,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
        colour: &PaletteColor,
        budget: &mut DecodeBudget,
    ) -> DecodeResult<()> {
        let left = i64::from(x).max(0);
        let top = i64::from(y).max(0);
        let right = (i64::from(x) + i64::from(symbol.width())).min(i64::from(width));
        let bottom = (i64::from(y) + i64::from(symbol.height())).min(i64::from(height));
        let visible_pixels = (right - left).max(0) as u64 * (bottom - top).max(0) as u64;
        budget.reserve(&[
            (LimitKind::Work, self.palette.len() as u64 + 1),
            (LimitKind::Work, visible_pixels),
        ])?;
        let index = if let Some(index) = self.palette.iter().position(|entry| entry == colour) {
            u32::try_from(index).map_err(|_| DecodeError::AllocationFailed)?
        } else {
            let index =
                u32::try_from(self.palette.len()).map_err(|_| DecodeError::AllocationFailed)?;
            self.palette.push(colour.clone());
            index
        };
        for row in top..bottom {
            for column in left..right {
                let output = row as usize * width as usize + column as usize;
                let foreground = symbol
                    .get_pixel((column - i64::from(x)) as u32, (row - i64::from(y)) as u32)
                    != 0;
                self.coverage[output] = foreground;
                self.indices[output] = if foreground { index } else { 0 };
            }
        }
        Ok(())
    }
}

pub(in crate::parser::filter_impls) fn decode_with_tables(
    data: &[u8],
    params: &TextRegionParams,
    custom: &[&[crate::parser::filter_impls::huffman_bounded::Line]],
    budget: &mut DecodeBudget,
) -> DecodeResult<Bitmap> {
    validate_and_reserve(params, budget)?;
    let mut decoder = Entropy::new(data, params, custom, budget)?;
    let (bitmap, _) = decode_body(params, &mut decoder, None, budget)?;
    decoder.ensure_arithmetic_terminated()?;
    Ok(bitmap)
}

pub(crate) fn decode_with_entropy(
    params: &TextRegionParams,
    decoder: &mut Entropy<'_>,
    budget: &mut DecodeBudget,
) -> DecodeResult<Bitmap> {
    validate_and_reserve(params, budget)?;
    Ok(decode_body(params, decoder, None, budget)?.0)
}

pub(in crate::parser::filter_impls) fn decode_with_colours(
    data: &[u8],
    params: &TextRegionParams,
    custom: &[&[crate::parser::filter_impls::huffman_bounded::Line]],
    colours: &[PaletteColor],
    budget: &mut DecodeBudget,
) -> DecodeResult<(Bitmap, TextColourBitmap)> {
    if colours.len() != params.num_instances as usize {
        return Err(invalid("text colour count differs from symbol instances"));
    }
    validate_and_reserve(params, budget)?;
    let mut decoder = Entropy::new(data, params, custom, budget)?;
    let (bitmap, colour) = decode_body(params, &mut decoder, Some(colours), budget)?;
    decoder.ensure_arithmetic_terminated()?;
    Ok((bitmap, colour.unwrap()))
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
    colours: Option<&[PaletteColor]>,
    budget: &mut DecodeBudget,
) -> DecodeResult<(Bitmap, Option<TextColourBitmap>)> {
    let mut output = budget.allocate_bitmap(
        params.width,
        params.height,
        if colours.is_some() {
            0
        } else {
            params.flags.default_pixel
        },
    )?;
    let mut colour_output = colours
        .map(|colours| TextColourBitmap::new(params.width, params.height, colours.len(), budget))
        .transpose()?;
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
            let operator = if colours.is_some() {
                CombinationOperator::Replace
            } else {
                params.flags.combination_operator
            };
            if let (Some(colour_output), Some(colours)) = (&mut colour_output, colours) {
                colour_output.replace_symbol(
                    symbol,
                    x,
                    y,
                    params.width,
                    params.height,
                    &colours[instances as usize],
                    budget,
                )?;
            }
            output.combine(symbol, operator, x, y);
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
    Ok((output, colour_output))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::filter_impls::jbig2::{
        ColorSpace, ComponentSamples, DecodeError, DecodeLimits, LimitKind,
    };

    #[test]
    fn coloured_symbol_instances_keep_individual_colours_and_replace_coverage() {
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 1).unwrap();
        let mut output = TextColourBitmap::new(2, 1, 2, &mut budget).unwrap();
        let mut black = Bitmap::new(1, 1).unwrap();
        black.set_pixel(0, 0, 1);
        let white = Bitmap::new(1, 1).unwrap();
        let red = PaletteColor {
            color_space: ColorSpace::Rgb,
            samples: ComponentSamples::U8([255, 0, 0]),
        };
        let blue = PaletteColor {
            color_space: ColorSpace::Rgb,
            samples: ComponentSamples::U8([0, 0, 255]),
        };
        output
            .replace_symbol(&black, 0, 0, 2, 1, &red, &mut budget)
            .unwrap();
        output
            .replace_symbol(&black, 1, 0, 2, 1, &blue, &mut budget)
            .unwrap();
        assert_eq!(output.palette, [red.clone(), blue]);
        assert_eq!(output.indices, [0, 1]);
        assert_eq!(output.coverage, [true, true]);
        output
            .replace_symbol(&white, 0, 0, 2, 1, &red, &mut budget)
            .unwrap();
        assert_eq!(output.coverage, [false, true]);
    }

    #[test]
    fn coloured_symbol_work_budget_covers_every_visible_pixel() {
        let mut symbol = Bitmap::new(10, 10).unwrap();
        symbol.set_pixel(0, 0, 1);
        let red = PaletteColor {
            color_space: ColorSpace::Rgb,
            samples: ComponentSamples::U8([255, 0, 0]),
        };
        for (x, y, work_limit, should_succeed, first_pixel) in [
            (0, 0, 100, false, 0),
            (0, 0, 101, true, 0),
            (5, 5, 25, false, 55),
            (5, 5, 26, true, 55),
        ] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_work: work_limit,
                    ..DecodeLimits::default()
                },
                0,
            )
            .unwrap();
            let mut output = TextColourBitmap::new(10, 10, 1, &mut budget).unwrap();
            let result = output.replace_symbol(&symbol, x, y, 10, 10, &red, &mut budget);
            if should_succeed {
                result.unwrap();
                assert!(output.coverage[first_pixel]);
            } else {
                assert!(matches!(
                    result,
                    Err(DecodeError::ResourceLimit {
                        resource: LimitKind::Work,
                        ..
                    })
                ));
                assert!(output.palette.is_empty());
                assert!(!output.coverage.iter().any(|covered| *covered));
            }
        }
    }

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
