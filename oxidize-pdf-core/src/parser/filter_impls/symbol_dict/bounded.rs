use super::*;
use crate::parser::filter_impls::decode_budget::{invalid, DecodeBudget};
use crate::parser::filter_impls::generic_bounded::{arithmetic_bitmap, context_bits, validate_at};
use crate::parser::filter_impls::huffman_bounded::{self, Line, Selected};
use crate::parser::filter_impls::jbig2::contracts::{DecodeError, DecodeResult};
use crate::parser::filter_impls::jbig2::LimitKind;
use crate::parser::filter_impls::{
    refinement_bounded::{Geometry, Refinement},
    text_region::{
        entropy::{Entropy, Integer},
        TextRegionFlags, TextRegionParams,
    },
};

pub(in crate::parser::filter_impls) fn decode(
    data: &[u8],
    params: &SymbolDictParams,
    custom: &[&[Line]],
    retained: Option<RetainedBitmapContexts>,
    requires_single_refinement_instance: bool,
    budget: &mut DecodeBudget,
) -> DecodeResult<(SymbolDictionary, bool)> {
    if params.flags.uses_huffman
        && !params.flags.uses_refinement
        && (params.flags.context_used || params.flags.context_retained)
    {
        return Err(invalid(
            "Huffman dictionaries without refinement cannot retain bitmap contexts",
        ));
    }
    if params.flags.context_used != retained.is_some() {
        return Err(invalid("missing or unexpected retained bitmap contexts"));
    }
    let tables = huffman_bounded::dictionary_tables(&params.flags, custom, budget)?;
    if params.flags.uses_huffman && !params.flags.uses_refinement {
        return decode_huffman(data, params, tables, budget).map(|dictionary| (dictionary, false));
    }
    if !params.flags.uses_huffman {
        validate_at(params.flags.template, &params.at_pixels, false)?;
    }
    let count = params.num_new_symbols as usize;
    let total = params
        .referred_symbols
        .len()
        .checked_add(count)
        .ok_or_else(|| invalid("symbol count overflow"))?;
    if params.num_exported as usize > total {
        return Err(invalid("invalid symbol count"));
    }
    // Includes Arc payload/handles and all/export/temporary vector capacity.
    budget.reserve(&[(
        LimitKind::Allocation,
        u64::try_from(total)
            .map_err(|_| DecodeError::AllocationFailed)?
            .checked_mul(128)
            .ok_or(DecodeError::AllocationFailed)?,
    )])?;
    let context_count = if params.flags.uses_refinement {
        0
    } else {
        1 << context_bits(params.flags.template)
    };
    let (mut generic, refinement) = match retained {
        Some(retained) => {
            if retained.generic.len() != context_count {
                return Err(invalid("retained generic context count mismatch"));
            }
            let refinement = if params.flags.uses_refinement {
                Some(Refinement::with_contexts(
                    params.flags.refinement_template,
                    &params.refinement_at_pixels,
                    retained.refinement,
                    budget,
                )?)
            } else if retained.refinement.is_empty() {
                None
            } else {
                return Err(invalid("unexpected retained refinement contexts"));
            };
            (retained.generic, refinement)
        }
        None => {
            let generic = budget.repeat(context_count, MQContext::new())?;
            let refinement = if params.flags.uses_refinement {
                Some(Refinement::new(
                    params.flags.refinement_template,
                    &params.refinement_at_pixels,
                    budget,
                )?)
            } else {
                None
            };
            (generic, refinement)
        }
    };
    let mut decoder = if params.flags.uses_huffman {
        Entropy::huffman_symbols(
            data,
            total,
            [tables[0], tables[1], tables[3]],
            refinement.ok_or_else(|| invalid("missing refinement contexts"))?,
            budget,
        )?
    } else {
        Entropy::arithmetic(
            data,
            TextRegionParams::compute_symbol_id_codewidth(total),
            refinement,
            budget,
        )?
    };
    let mut symbols = budget.vector(total)?;
    symbols.extend(params.referred_symbols.iter().cloned());
    let mut height = 0i64;
    let mut new_count = 0usize;
    let mut classes = 0usize;
    let mut multiple_refinement_instances = false;
    while new_count < count {
        classes += 1;
        if classes > 65_535 {
            return Err(invalid("symbol height-class limit exceeded"));
        }
        height += decoder.integer(Integer::SymbolHeight, budget)?;
        if !(1..=65_535).contains(&height) {
            return Err(invalid("invalid symbol height"));
        }
        let mut width = 0i64;
        while let Some(delta) = decoder.optional(Integer::SymbolWidth, budget)? {
            width += delta;
            if !(1..=65_535).contains(&width) || new_count >= count {
                return Err(invalid("invalid symbol width or excess symbol"));
            }
            let bitmap = if params.flags.uses_refinement {
                decode_refined_symbol(
                    &mut decoder,
                    &symbols,
                    width as u32,
                    height as u32,
                    params,
                    requires_single_refinement_instance,
                    &mut multiple_refinement_instances,
                    budget,
                )?
            } else {
                arithmetic_bitmap(
                    decoder.arithmetic_decoder()?,
                    &mut generic,
                    width as u32,
                    height as u32,
                    params.flags.template,
                    &params.at_pixels,
                    false,
                    budget,
                )?
            };
            symbols.push(Arc::new(bitmap));
            new_count += 1;
        }
    }
    let mut dictionary = export_symbols(symbols, params.num_exported as usize, budget, |budget| {
        decoder.integer(Integer::ExportRun, budget)
    })?;
    decoder.ensure_terminated()?;
    if params.flags.context_retained {
        dictionary.retained_contexts = Some(RetainedBitmapContexts {
            key: params.bitmap_context_key(),
            generic,
            refinement: decoder.take_refinement_contexts().unwrap_or_default(),
        });
    }
    Ok((dictionary, multiple_refinement_instances))
}

fn decode_refined_symbol(
    decoder: &mut Entropy<'_>,
    symbols: &[Arc<Bitmap>],
    width: u32,
    height: u32,
    params: &SymbolDictParams,
    requires_single_refinement_instance: bool,
    multiple_refinement_instances: &mut bool,
    budget: &mut DecodeBudget,
) -> DecodeResult<Bitmap> {
    let instances = u32::try_from(decoder.integer(Integer::AggregateCount, budget)?)
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(|| invalid("invalid aggregation count"))?;
    if instances != 1 {
        *multiple_refinement_instances = true;
        if requires_single_refinement_instance {
            return Err(invalid("profile requires one refinement instance"));
        }
    }
    if instances == 1 {
        let id = decoder.symbol()?;
        let reference = symbols
            .get(id)
            .ok_or_else(|| invalid("refinement refers to an unavailable symbol"))?;
        let reference_dx = decoder.integer(Integer::RefineX, budget)?;
        let reference_dy = decoder.integer(Integer::RefineY, budget)?;
        decoder.refine(
            reference,
            Geometry {
                width,
                height,
                reference_dx,
                reference_dy,
            },
            budget,
        )
    } else {
        budget.charge(symbols.len() * std::mem::size_of::<Arc<Bitmap>>())?;
        let text = TextRegionParams {
            flags: TextRegionFlags {
                uses_refinement: true,
                ref_corner: 1,
                refinement_template: params.flags.refinement_template,
                ..Default::default()
            },
            width,
            height,
            num_instances: instances,
            available_symbols: budget.copy(symbols)?,
            ..Default::default()
        };
        super::super::text_region::bounded::decode_with_entropy(&text, decoder, budget)
    }
}

fn decode_huffman(
    data: &[u8],
    params: &SymbolDictParams,
    tables: [Selected<'_>; 4],
    budget: &mut DecodeBudget,
) -> DecodeResult<SymbolDictionary> {
    use crate::parser::filter_impls::bitstream::BitstreamReader;
    let [dh, dw, bmsize, _] = tables;
    let count = params.num_new_symbols as usize;
    let total = params
        .referred_symbols
        .len()
        .checked_add(count)
        .ok_or_else(|| invalid("symbol count overflow"))?;
    if params.num_exported as usize > total {
        return Err(invalid("invalid symbol counts"));
    }
    budget.reserve(&[(
        LimitKind::Allocation,
        u64::try_from(total)
            .map_err(|_| DecodeError::AllocationFailed)?
            .checked_mul(128)
            .and_then(|value| value.checked_add(65_536))
            .ok_or(DecodeError::AllocationFailed)?,
    )])?;
    let mut reader = BitstreamReader::new(data);
    let read =
        |reader: &mut BitstreamReader<'_>, table: Selected<'_>, budget: &mut DecodeBudget| {
            table
                .decode(reader, budget)?
                .ok_or_else(|| invalid("unexpected Huffman OOB"))
        };
    let mut symbols = budget.vector(total)?;
    symbols.extend(params.referred_symbols.iter().cloned());
    let mut widths = budget.vector(count)?;
    let mut new_count = 0;
    let mut height = 0i64;
    let mut classes = 0;
    while new_count < count {
        classes += 1;
        if classes > 65_535 {
            return Err(invalid("symbol height-class limit exceeded"));
        }
        height += read(&mut reader, dh, budget)?;
        if !(1..=65_535).contains(&height) {
            return Err(invalid("invalid symbol height"));
        }
        widths.clear();
        let mut width = 0i64;
        let mut collective_width = 0u32;
        loop {
            let delta = match dw.decode(&mut reader, budget)? {
                Some(delta) => delta,
                None => break,
            };
            if i32::try_from(delta).is_err() {
                return Err(invalid("Huffman width delta exceeds signed32 range"));
            }
            width += delta;
            if !(1..=65_535).contains(&width) || new_count >= count {
                return Err(invalid("invalid symbol width or excess symbol"));
            }
            collective_width = collective_width
                .checked_add(width as u32)
                .ok_or_else(|| invalid("collective width overflow"))?;
            widths.push(width as u32);
            new_count += 1;
        }
        let size = read(&mut reader, bmsize, budget)?;
        if size < 0 {
            return Err(invalid("negative bitmap size"));
        }
        reader.align_to_byte();
        let packed_size = (collective_width as usize)
            .div_ceil(8)
            .checked_mul(height as usize)
            .ok_or_else(|| invalid("collective bitmap size overflow"))?;
        let mut collective;
        if size == 0 {
            collective = budget.allocate_bitmap(collective_width, height as u32, 0)?;
            let stride = collective_width.div_ceil(8) as usize;
            let pad_mask = if collective_width % 8 == 0 {
                0
            } else {
                u8::MAX >> (collective_width % 8)
            };
            for row in collective.data_mut().chunks_exact_mut(stride) {
                for byte in row.iter_mut() {
                    *byte = reader.read_byte()?;
                }
                if row[stride - 1] & pad_mask != 0 {
                    return Err(invalid("nonzero collective bitmap row padding"));
                }
            }
        } else {
            let start = reader.byte_position();
            let end = start
                .checked_add(size as usize)
                .filter(|end| *end <= data.len())
                .ok_or_else(|| invalid("truncated collective bitmap"))?;
            let generic = super::super::generic_region::GenericRegionParams {
                width: collective_width,
                height: height as u32,
                is_mmr: true,
                ..Default::default()
            };
            collective =
                super::super::generic_bounded::decode(&data[start..end], &generic, budget)?;
            reader.skip_bits(size as usize * 8)?;
        }
        debug_assert_eq!(collective.data().len(), packed_size);
        let mut offset = 0;
        for &width in &widths {
            let mut symbol = budget.allocate_bitmap(width, height as u32, 0)?;
            for y in 0..height as u32 {
                for x in 0..width {
                    symbol.set_pixel(x, y, collective.get_pixel(offset + x, y));
                }
            }
            symbols.push(Arc::new(symbol));
            offset += width;
        }
    }
    let dictionary = export_symbols(symbols, params.num_exported as usize, budget, |budget| {
        read(&mut reader, Selected::Standard(1), budget)
    })?;
    reader.align_to_byte();
    if !reader.is_exhausted() {
        return Err(invalid("trailing Huffman symbol dictionary data"));
    }
    Ok(dictionary)
}

fn export_symbols(
    symbols: Vec<Arc<Bitmap>>,
    expected: usize,
    budget: &mut DecodeBudget,
    mut read_run: impl FnMut(&mut DecodeBudget) -> DecodeResult<i64>,
) -> DecodeResult<SymbolDictionary> {
    let total = symbols.len();
    let mut exported = budget.vector(expected)?;
    let mut index = 0usize;
    let mut export = false;
    while index < total {
        budget.reserve(&[(LimitKind::Work, 1)])?;
        let run = read_run(budget)?;
        if run < 0 || run as usize > total - index {
            return Err(invalid("invalid export run"));
        }
        let end = index + run as usize;
        if export {
            if exported.len() + run as usize > expected {
                return Err(invalid("excess exported symbols"));
            }
            exported.extend(symbols[index..end].iter().cloned());
        }
        index = end;
        export = !export;
    }
    if exported.len() != expected {
        return Err(invalid("export count mismatch"));
    }
    Ok(SymbolDictionary {
        exported_symbols: exported,
        all_symbols: symbols,
        retained_contexts: None,
    })
}

#[cfg(test)]
mod export_tests {
    use super::*;
    use crate::parser::filter_impls::jbig2::{DecodeError, DecodeLimits, LimitKind};
    use std::collections::VecDeque;

    fn symbols(count: usize) -> Vec<Arc<Bitmap>> {
        (0..count)
            .map(|_| Arc::new(Bitmap::new(1, 1).unwrap()))
            .collect()
    }

    #[test]
    fn redundant_zero_runs_are_legal_when_a_later_run_finishes_the_table() {
        let mut runs = VecDeque::from([0, 0, 0, 0, 0, 0, 0, 0, 0, 3]);
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
        let dictionary = export_symbols(symbols(3), 3, &mut budget, |_| {
            Ok(runs.pop_front().unwrap())
        })
        .unwrap();
        assert_eq!(dictionary.exported_symbols.len(), 3);
        assert!(runs.is_empty());
    }

    #[test]
    fn negative_and_overlong_export_runs_are_rejected() {
        for run in [-1, 4] {
            let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
            let error = export_symbols(symbols(3), 1, &mut budget, |_| Ok(run)).unwrap_err();
            assert!(
                matches!(error, DecodeError::InvalidData(_)),
                "{run}: {error}"
            );
            assert!(
                error.to_string().contains("invalid export run"),
                "{run}: {error}"
            );
        }
    }

    #[test]
    fn export_run_work_budget_has_an_exact_boundary() {
        for (limit, succeeds) in [(1, false), (2, true)] {
            let mut runs = VecDeque::from([0, 3]);
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_work: limit,
                    ..DecodeLimits::default()
                },
                0,
            )
            .unwrap();
            let result = export_symbols(symbols(3), 3, &mut budget, |_| {
                Ok(runs.pop_front().unwrap())
            });
            if succeeds {
                assert_eq!(result.unwrap().exported_symbols().len(), 3);
                assert!(runs.is_empty());
            } else {
                assert!(matches!(
                    result,
                    Err(DecodeError::ResourceLimit {
                        resource: LimitKind::Work,
                        ..
                    })
                ));
                assert_eq!(runs.len(), 1);
            }
        }
    }

    #[test]
    fn export_runs_preserve_selected_symbol_bitmaps_and_order() {
        let symbols: Vec<_> = (0..4)
            .map(|index| {
                let mut bitmap = Bitmap::new(4, 1).unwrap();
                bitmap.set_pixel(index, 0, 1);
                Arc::new(bitmap)
            })
            .collect();
        let mut runs = VecDeque::from([1, 1, 1, 1]);
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
        let dictionary =
            export_symbols(symbols, 2, &mut budget, |_| Ok(runs.pop_front().unwrap())).unwrap();
        assert!(runs.is_empty());
        let selected: Vec<_> = dictionary
            .exported_symbols()
            .iter()
            .map(|bitmap| (0..4).map(|x| bitmap.get_pixel(x, 0)).collect::<Vec<_>>())
            .collect();
        assert_eq!(selected, [vec![0, 1, 0, 0], vec![0, 0, 0, 1]]);
    }

    #[test]
    fn independent_arithmetic_symbols_keep_each_bitmap_and_export_order() {
        let cases: [(&[u8], &[&[u8]]); 2] = [
            (
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/tests/fixtures/issue882/arithmetic-new-symbol-pair-0-page.jb2"
                )),
                &[&[0x80], &[0]],
            ),
            (
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/tests/fixtures/issue882/arithmetic-height-classes-0-page.jb2"
                )),
                &[&[0x80], &[0, 0x80]],
            ),
        ];
        for (source, expected) in cases {
            // The local type-0 segment follows the 30-byte page-info segment.
            assert_eq!(&source[30..41], &[0, 0, 0, 17, 0, 1, 3, 0, 0, 0, 24]);
            let body = &source[41..65];
            assert_eq!(&body[..2], &[0, 0]); // Arithmetic, no refinement.
            assert_eq!(&body[10..18], &[0, 0, 0, 2, 0, 0, 0, 2]);
            let params = SymbolDictParams {
                flags: SymbolDictFlags::from_u16(0),
                at_pixels: body[2..10]
                    .chunks_exact(2)
                    .map(|pair| AtPixel {
                        dx: pair[0] as i8,
                        dy: pair[1] as i8,
                    })
                    .collect(),
                num_exported: 2,
                num_new_symbols: 2,
                ..Default::default()
            };
            let mut budget = DecodeBudget::configured(DecodeLimits::default(), body.len()).unwrap();
            let (dictionary, aggregated) =
                decode(&body[18..], &params, &[], None, false, &mut budget).unwrap();
            assert!(!aggregated);
            assert_eq!(dictionary.all_symbols().len(), expected.len());
            assert_eq!(dictionary.exported_symbols().len(), expected.len());
            for (index, &pixels) in expected.iter().enumerate() {
                let bitmap = dictionary.get_symbol(index).unwrap();
                assert_eq!((bitmap.width(), bitmap.height()), (1, pixels.len() as u32));
                assert_eq!(bitmap.data(), pixels);
                assert!(Arc::ptr_eq(
                    &dictionary.all_symbols()[index],
                    &dictionary.exported_symbols()[index]
                ));
            }
        }
    }

    #[test]
    fn annex_h_arithmetic_template_two_symbols_match_poppler() {
        let globals = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/arithmetic-annex-h-symbol-0-globals.jb2"
        ));
        assert_eq!(&globals[..11], &[0, 0, 0, 9, 0, 1, 0, 0, 0, 0, 27]);
        let body = &globals[11..38];
        assert_eq!(&body[..12], &[8, 0, 2, 255, 0, 0, 0, 2, 0, 0, 0, 2]);
        let params = SymbolDictParams {
            flags: SymbolDictFlags::from_u16(0x0800),
            at_pixels: vec![AtPixel { dx: 2, dy: -1 }],
            num_exported: 2,
            num_new_symbols: 2,
            ..Default::default()
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), body.len()).unwrap();
        let (dictionary, aggregated) =
            decode(&body[12..], &params, &[], None, false, &mut budget).unwrap();
        assert!(!aggregated);
        assert_eq!(dictionary.all_symbols().len(), 2);
        assert_eq!(dictionary.exported_symbols().len(), 2);
        let samples: [&[u8]; 2] = [
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/issue882/arithmetic-annex-h-symbol-0-samples.bin"
            )),
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/issue882/arithmetic-annex-h-symbol-1-samples.bin"
            )),
        ];
        for (index, sample) in samples.into_iter().enumerate() {
            let bitmap = dictionary.get_symbol(index).unwrap();
            assert_eq!((bitmap.width(), bitmap.height()), (6, 6));
            assert_eq!(
                bitmap.data(),
                sample.iter().map(|byte| !byte).collect::<Vec<_>>()
            );
            assert!(Arc::ptr_eq(
                &dictionary.all_symbols()[index],
                &dictionary.exported_symbols()[index]
            ));
        }
    }

    #[test]
    fn itu_arithmetic_template_one_symbols_match_source_and_poppler() {
        let page = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/arithmetic-template1-refined-text-page.jb2"
        ));
        let poppler = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/arithmetic-template1-refined-text-samples.bin"
        ));
        assert_eq!(&page[30..41], &[0, 0, 0, 17, 0, 1, 3, 0, 0, 0, 34]);
        let body = &page[41..75];
        assert_eq!(&body[..12], &[4, 0, 3, 255, 0, 0, 0, 3, 0, 0, 0, 3]);
        let params = SymbolDictParams {
            flags: SymbolDictFlags::from_u16(0x0400),
            at_pixels: vec![AtPixel { dx: 3, dy: -1 }],
            num_exported: 3,
            num_new_symbols: 3,
            ..Default::default()
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), body.len()).unwrap();
        let (dictionary, aggregated) =
            decode(&body[12..], &params, &[], None, false, &mut budget).unwrap();
        assert!(!aggregated);
        assert_eq!(dictionary.all_symbols().len(), 3);
        assert_eq!(dictionary.exported_symbols().len(), 3);
        let expected: [(&[u8], u32, u32); 3] = [
            (&[0x78, 0x04, 0x7c, 0x84, 0x84, 0x7c], 6, 8),
            (&[0x78, 0x84, 0x80, 0x80, 0x84, 0x78], 6, 0),
            (
                &[
                    0x78, 0x78, 0x04, 0x84, 0x7c, 0x80, 0x84, 0x80, 0x84, 0x84, 0x7c, 0x78,
                ],
                14,
                23,
            ),
        ];
        let native: Vec<u8> = poppler.iter().map(|byte| !byte).collect();
        assert_eq!(native.len(), 5 * 8);
        for (index, (source_pixels, width, page_x)) in expected.into_iter().enumerate() {
            let bitmap = dictionary.get_symbol(index).unwrap();
            assert_eq!((bitmap.width(), bitmap.height()), (width, 6));
            assert_eq!(bitmap.data(), source_pixels);
            assert!(Arc::ptr_eq(
                &dictionary.all_symbols()[index],
                &dictionary.exported_symbols()[index]
            ));
            for y in 0..6 {
                for x in 0..width {
                    let px = page_x + x;
                    let sample = (native[y as usize * 5 + (px / 8) as usize] >> (7 - px % 8)) & 1;
                    assert_eq!(bitmap.get_pixel(x, y), sample, "symbol {index} ({x},{y})");
                }
            }
        }
    }

    #[test]
    fn arithmetic_template_three_exports_two_independent_bitmaps() {
        let page = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/arithmetic-template3-symbol-pair-0-page.jb2"
        ));
        assert_eq!(&page[30..41], &[0, 0, 0, 17, 0, 1, 3, 0, 0, 0, 18]);
        let body = &page[41..59];
        assert_eq!(&body[..12], &[12, 0, 2, 255, 0, 0, 0, 2, 0, 0, 0, 2]);
        let params = SymbolDictParams {
            flags: SymbolDictFlags::from_u16(0x0c00),
            at_pixels: vec![AtPixel { dx: 2, dy: -1 }],
            num_exported: 2,
            num_new_symbols: 2,
            ..Default::default()
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), body.len()).unwrap();
        let (dictionary, aggregated) =
            decode(&body[12..], &params, &[], None, false, &mut budget).unwrap();
        assert!(!aggregated);
        assert_eq!(dictionary.all_symbols().len(), 2);
        assert_eq!(dictionary.exported_symbols().len(), 2);
        let samples: [&[u8]; 2] = [
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/issue882/arithmetic-template3-symbol-pair-0-samples.bin"
            )),
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/issue882/arithmetic-template3-symbol-pair-1-samples.bin"
            )),
        ];
        for (index, expected) in [0x80, 0].into_iter().enumerate() {
            let bitmap = dictionary.get_symbol(index).unwrap();
            assert_eq!((bitmap.width(), bitmap.height()), (1, 1));
            assert_eq!(bitmap.data(), &[expected]);
            assert_eq!(bitmap.data(), &[!samples[index][0]]);
            assert!(Arc::ptr_eq(
                &dictionary.all_symbols()[index],
                &dictionary.exported_symbols()[index]
            ));
        }
    }

    #[test]
    fn annex_h_huffman_symbols_keep_each_bitmap_and_import_order() {
        let globals = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/huffman-export-pair-0-globals.jb2"
        ));
        let page = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/huffman-export-pair-0-page.jb2"
        ));
        let poppler_samples: [&[u8]; 3] = [
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/issue882/huffman-export-first-samples.bin"
            )),
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/issue882/huffman-export-second-samples.bin"
            )),
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/issue882/huffman-export-third-samples.bin"
            )),
        ];
        let mut sources = Vec::new();
        for body in [&globals[11..35], &globals[46..74]] {
            assert_eq!(&body[..2], &[0, 1]);
            let count = u32::from_be_bytes(body[6..10].try_into().unwrap());
            let params = SymbolDictParams {
                flags: SymbolDictFlags::from_u16(1),
                num_exported: count,
                num_new_symbols: count,
                ..Default::default()
            };
            let mut budget = DecodeBudget::configured(DecodeLimits::default(), body.len()).unwrap();
            let (dictionary, aggregated) =
                decode(&body[10..], &params, &[], None, false, &mut budget).unwrap();
            assert!(!aggregated);
            sources.extend(dictionary.exported_symbols().iter().cloned());
        }
        assert_eq!(sources.len(), 3);
        let expected: [&[u8]; 3] = [
            &[0xf0, 0x88, 0x88, 0x88, 0xf0, 0x80, 0x80, 0x80],
            &[0x78, 0x84, 0x80, 0x80, 0x84, 0x78],
            &[0x78, 0x04, 0x7c, 0x84, 0x84, 0x7c],
        ];
        for (index, bitmap) in sources.iter().enumerate() {
            assert_eq!(bitmap.width(), if index == 0 { 5 } else { 6 });
            assert_eq!(bitmap.height(), if index == 0 { 8 } else { 6 });
            assert_eq!(bitmap.data(), expected[index]);
            assert_eq!(
                &bitmap.data()[..6],
                poppler_samples[index]
                    .iter()
                    .map(|sample| !sample)
                    .collect::<Vec<_>>()
            );
        }
        assert_eq!(&page[30..43], &[0, 0, 0, 17, 0, 0x41, 0, 2, 3, 0, 0, 0, 12]);
        let body = &page[43..55];
        assert_eq!(&body[..10], &[0, 1, 0, 0, 0, 2, 0, 0, 0, 0]);
        let params = SymbolDictParams {
            flags: SymbolDictFlags::from_u16(1),
            num_exported: 2,
            num_new_symbols: 0,
            referred_symbols: sources.clone(),
            ..Default::default()
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), body.len()).unwrap();
        let (dictionary, aggregated) =
            decode(&body[10..], &params, &[], None, false, &mut budget).unwrap();
        assert!(!aggregated);
        assert_eq!(dictionary.all_symbols().len(), 3);
        assert_eq!(dictionary.exported_symbols().len(), 2);
        for index in 0..2 {
            assert!(Arc::ptr_eq(
                &dictionary.exported_symbols()[index],
                &sources[index]
            ));
        }
    }

    #[test]
    fn custom_huffman_collective_bitmap_matches_raw_and_mmr_oracles() {
        use crate::parser::filter_impls::huffman_bounded::parse_custom;

        let mmr = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/custom-dictionary-mmr-globals.jb2"
        ));
        let reference = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/custom-dictionary-mmr-samples.bin"
        ));
        assert_eq!(reference, &[0x7f]); // Poppler white-is-one byte.
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), mmr.len()).unwrap();
        let dh = parse_custom(&mmr[11..21], &mut budget).unwrap();
        let dw = parse_custom(&mmr[53..63], &mut budget).unwrap();
        let bmsize = parse_custom(&mmr[32..42], &mut budget).unwrap();
        assert_eq!(
            &mmr[63..77],
            &[0, 0, 0, 4, 0, 0x6f, 1, 3, 2, 0, 0, 0, 0, 22]
        );
        let body = &mmr[77..99];
        assert_eq!(&body[..10], &[0, 0x7d, 0, 0, 0, 1, 0, 0, 0, 1]);
        let params = SymbolDictParams {
            flags: SymbolDictFlags::from_u16(0x7d),
            num_exported: 1,
            num_new_symbols: 1,
            ..Default::default()
        };
        let (decoded, aggregated) = decode(
            &body[10..],
            &params,
            &[&dh, &dw, &bmsize],
            None,
            false,
            &mut budget,
        )
        .unwrap();
        assert!(!aggregated);
        assert_eq!(decoded.all_symbols().len(), 1);
        assert_eq!(decoded.exported_symbols().len(), 1);
        assert_eq!(
            (
                decoded.get_symbol(0).unwrap().width(),
                decoded.get_symbol(0).unwrap().height()
            ),
            (2, 1)
        );
        assert_eq!(decoded.get_symbol(0).unwrap().data(), &[!reference[0]]);

        // The same 2x1 collective bitmap with BMSIZE=0 is stored directly.
        // This mutation changes only its selector/framing, not its pixels.
        let mut raw = mmr.to_vec();
        raw[68] = 0x47;
        raw.remove(71);
        raw[77] = 0x3d;
        raw[72..76].copy_from_slice(&18u32.to_be_bytes());
        raw[91] = 0x80;
        raw.drain(92..96);
        assert_eq!(&raw[63..76], &[0, 0, 0, 4, 0, 0x47, 1, 3, 0, 0, 0, 0, 18]);
        let raw_body = &raw[76..94];
        assert_eq!(&raw_body[..10], &[0, 0x3d, 0, 0, 0, 1, 0, 0, 0, 1]);
        let raw_params = SymbolDictParams {
            flags: SymbolDictFlags::from_u16(0x3d),
            ..params
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), raw.len()).unwrap();
        let (decoded_raw, aggregated) = decode(
            &raw_body[10..],
            &raw_params,
            &[&dh, &dw],
            None,
            false,
            &mut budget,
        )
        .unwrap();
        assert!(!aggregated);
        assert_eq!(decoded_raw.all_symbols().len(), 1);
        assert_eq!(decoded_raw.exported_symbols().len(), 1);
        assert_eq!(decoded_raw.get_symbol(0).unwrap().data(), &[!reference[0]]);
        assert_eq!(
            decoded_raw.get_symbol(0).unwrap().data(),
            decoded.get_symbol(0).unwrap().data()
        );
        let mut pair = raw;
        pair[78..82].copy_from_slice(&2u32.to_be_bytes());
        pair[82..86].copy_from_slice(&2u32.to_be_bytes());
        pair[90] = 0x10; // DH=1, DW=2, DW=2, OOB.
        pair.insert(91, 0); // BMSIZE=0 crosses a byte boundary; align raw bitmap.
        pair[72..76].copy_from_slice(&19u32.to_be_bytes());
        pair[92] = 0x90; // Collective bitmap: 10 | 0100, with zero row padding.
        pair[94] = 0x80; // B.1 export runs 0,2.
        let pair_params = SymbolDictParams {
            num_exported: 2,
            num_new_symbols: 2,
            ..raw_params
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), pair.len()).unwrap();
        let (pair_dictionary, aggregated) = decode(
            &pair[86..95],
            &pair_params,
            &[&dh, &dw],
            None,
            false,
            &mut budget,
        )
        .unwrap();
        assert!(!aggregated);
        assert_eq!(pair_dictionary.all_symbols().len(), 2);
        assert_eq!(pair_dictionary.exported_symbols().len(), 2);
        let pair_samples: [&[u8]; 2] = [
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/issue882/huffman-raw-collective-pair-0-samples.bin"
            )),
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/issue882/huffman-raw-collective-pair-1-samples.bin"
            )),
        ];
        for (index, (width, expected)) in [(2, 0x80), (4, 0x40)].into_iter().enumerate() {
            let bitmap = pair_dictionary.get_symbol(index).unwrap();
            assert_eq!((bitmap.width(), bitmap.height()), (width, 1));
            assert_eq!(bitmap.data(), &[expected]);
            assert_eq!(bitmap.data(), &[!pair_samples[index][0]]);
            assert!(Arc::ptr_eq(
                &pair_dictionary.all_symbols()[index],
                &pair_dictionary.exported_symbols()[index]
            ));
        }

        let mmr_pair = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/huffman-mmr-collective-pair-0-globals.jb2"
        ));
        let libtiff_strip = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/huffman-collective-pair.mmr"
        ));
        assert_eq!(&mmr_pair[92..99], libtiff_strip);
        assert_eq!(&mmr_pair[77..87], &[0, 0x7d, 0, 0, 0, 2, 0, 0, 0, 2]);
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), mmr_pair.len()).unwrap();
        let mmr_bmsize = parse_custom(&mmr_pair[32..42], &mut budget).unwrap();
        let mmr_pair_params = SymbolDictParams {
            flags: SymbolDictFlags::from_u16(0x7d),
            ..pair_params
        };
        let (mmr_pair_dictionary, aggregated) = decode(
            &mmr_pair[87..101],
            &mmr_pair_params,
            &[&dh, &dw, &mmr_bmsize],
            None,
            false,
            &mut budget,
        )
        .unwrap();
        assert!(!aggregated);
        assert_eq!(mmr_pair_dictionary.all_symbols().len(), 2);
        assert_eq!(mmr_pair_dictionary.exported_symbols().len(), 2);
        for index in 0..2 {
            let raw_symbol = pair_dictionary.get_symbol(index).unwrap();
            let mmr_symbol = mmr_pair_dictionary.get_symbol(index).unwrap();
            assert_eq!(
                (mmr_symbol.width(), mmr_symbol.height()),
                (raw_symbol.width(), 1)
            );
            assert_eq!(mmr_symbol.data(), raw_symbol.data());
            assert!(Arc::ptr_eq(
                &mmr_pair_dictionary.all_symbols()[index],
                &mmr_pair_dictionary.exported_symbols()[index]
            ));
        }
    }

    #[test]
    fn custom_huffman_height_classes_keep_individual_bitmaps() {
        use crate::parser::filter_impls::huffman_bounded::parse_custom;

        let globals = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/huffman-raw-height-classes-0-globals.jb2"
        ));
        let samples: [&[u8]; 2] = [
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/issue882/huffman-raw-height-classes-0-samples.bin"
            )),
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/issue882/huffman-raw-height-classes-1-samples.bin"
            )),
        ];
        assert_eq!(
            &globals[63..76],
            &[0, 0, 0, 4, 0, 0x47, 1, 3, 0, 0, 0, 0, 25]
        );
        assert_eq!(&globals[76..86], &[0, 0x3d, 0, 0, 0, 2, 0, 0, 0, 2]);
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), globals.len()).unwrap();
        let dh = parse_custom(&globals[11..21], &mut budget).unwrap();
        let dw = parse_custom(&globals[53..63], &mut budget).unwrap();
        let params = SymbolDictParams {
            flags: SymbolDictFlags::from_u16(0x3d),
            num_exported: 2,
            num_new_symbols: 2,
            ..Default::default()
        };
        let (dictionary, aggregated) = decode(
            &globals[86..101],
            &params,
            &[&dh, &dw],
            None,
            false,
            &mut budget,
        )
        .unwrap();
        assert!(!aggregated);
        assert_eq!(dictionary.all_symbols().len(), 2);
        assert_eq!(dictionary.exported_symbols().len(), 2);
        for (index, expected) in [&[0x80][..], &[0x80, 0x40][..]].into_iter().enumerate() {
            let bitmap = dictionary.get_symbol(index).unwrap();
            assert_eq!(
                (bitmap.width(), bitmap.height()),
                (2, expected.len() as u32)
            );
            assert_eq!(bitmap.data(), expected);
            assert_eq!(
                bitmap.data(),
                samples[index][..expected.len()]
                    .iter()
                    .map(|sample| !sample)
                    .collect::<Vec<_>>()
            );
            assert!(Arc::ptr_eq(
                &dictionary.all_symbols()[index],
                &dictionary.exported_symbols()[index]
            ));
        }
    }

    #[test]
    fn refined_and_aggregated_huffman_symbols_match_poppler_bitmaps() {
        let globals = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/huffman-refined-symbol-globals.jb2"
        ));
        let source = &globals[11..33];
        assert_eq!(&source[..4], &[8, 0, 2, 255]);
        let source_params = SymbolDictParams {
            flags: SymbolDictFlags::from_u16(0x0800),
            at_pixels: vec![AtPixel { dx: 2, dy: -1 }],
            num_exported: 1,
            num_new_symbols: 1,
            ..Default::default()
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), source.len()).unwrap();
        let (source_dict, _) =
            decode(&source[12..], &source_params, &[], None, false, &mut budget).unwrap();
        assert_eq!(source_dict.exported_symbols().len(), 1);
        assert_eq!(
            (
                source_dict.get_symbol(0).unwrap().width(),
                source_dict.get_symbol(0).unwrap().height()
            ),
            (6, 6)
        );
        assert_eq!(
            source_dict.get_symbol(0).unwrap().data(),
            &[0x78, 0x04, 0x7c, 0x84, 0x84, 0x7c]
        );
        let source_symbols = source_dict.exported_symbols().to_vec();

        let cases: [(&[u8], &[u8], u32, u32, bool); 3] = [
            (
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/tests/fixtures/issue882/huffman-refined-symbol-page.jb2"
                )),
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/tests/fixtures/issue882/huffman-refined-symbol-samples.bin"
                )),
                6,
                6,
                false,
            ),
            (
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/tests/fixtures/issue882/huffman-aggregate-symbol-page.jb2"
                )),
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/tests/fixtures/issue882/huffman-aggregate-symbol-samples.bin"
                )),
                11,
                6,
                true,
            ),
            (
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/tests/fixtures/issue882/huffman-refined-symbol-offset-page.jb2"
                )),
                include_bytes!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/tests/fixtures/issue882/huffman-refined-symbol-offset-samples.bin"
                )),
                6,
                6,
                false,
            ),
        ];
        assert_eq!(&cases[2].0[52..56], &[0xe5, 0xcc, 0x29, 0x50]);
        for (page, poppler, width, height, expected_aggregation) in cases {
            assert_eq!(&page[30..41], &[0, 0, 0, 17, 0, 0x21, 16, 3, 0, 0, 0]);
            let body = &page[42..42 + page[41] as usize];
            assert_eq!(&body[..10], &[0x10, 3, 0, 0, 0, 1, 0, 0, 0, 1]);
            let params = SymbolDictParams {
                flags: SymbolDictFlags::from_u16(0x1003),
                num_exported: 1,
                num_new_symbols: 1,
                referred_symbols: source_symbols.clone(),
                ..Default::default()
            };
            let mut budget = DecodeBudget::configured(DecodeLimits::default(), body.len()).unwrap();
            let (dictionary, aggregated) =
                decode(&body[10..], &params, &[], None, false, &mut budget).unwrap();
            assert_eq!(aggregated, expected_aggregation);
            assert_eq!(dictionary.all_symbols().len(), 2);
            assert_eq!(dictionary.exported_symbols().len(), 1);
            assert!(Arc::ptr_eq(
                &dictionary.all_symbols()[0],
                &source_symbols[0]
            ));
            assert!(Arc::ptr_eq(
                &dictionary.all_symbols()[1],
                &dictionary.exported_symbols()[0]
            ));
            assert_eq!(
                (
                    dictionary.get_symbol(0).unwrap().width(),
                    dictionary.get_symbol(0).unwrap().height()
                ),
                (width, height)
            );
            assert_eq!(
                dictionary.get_symbol(0).unwrap().data(),
                poppler.iter().map(|x| !x).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn huffman_refinement_uses_symbol_from_second_referred_dictionary() {
        let globals = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/huffman-refined-second-dictionary-globals.jb2"
        ));
        let page = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/huffman-refined-second-dictionary-page.jb2"
        ));
        let poppler = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/huffman-refined-second-dictionary-samples.bin"
        ));
        let mut referred = Vec::new();
        for body in [&globals[11..35], &globals[46..74]] {
            let count = u32::from_be_bytes(body[6..10].try_into().unwrap());
            let params = SymbolDictParams {
                flags: SymbolDictFlags::from_u16(1),
                num_exported: count,
                num_new_symbols: count,
                ..Default::default()
            };
            let mut budget = DecodeBudget::configured(DecodeLimits::default(), body.len()).unwrap();
            let (dictionary, aggregated) =
                decode(&body[10..], &params, &[], None, false, &mut budget).unwrap();
            assert!(!aggregated);
            referred.extend(dictionary.exported_symbols().iter().cloned());
        }
        assert_eq!(referred.len(), 3);
        assert_eq!(referred[2].data(), &[0x78, 0x04, 0x7c, 0x84, 0x84, 0x7c]);
        assert_eq!(&page[30..43], &[0, 0, 0, 17, 0, 0x41, 0, 2, 3, 0, 0, 0, 24]);
        let body = &page[43..67];
        assert_eq!(&body[..10], &[0x10, 3, 0, 0, 0, 1, 0, 0, 0, 1]);
        let params = SymbolDictParams {
            flags: SymbolDictFlags::from_u16(0x1003),
            num_exported: 1,
            num_new_symbols: 1,
            referred_symbols: referred.clone(),
            ..Default::default()
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), body.len()).unwrap();
        let (dictionary, aggregated) =
            decode(&body[10..], &params, &[], None, false, &mut budget).unwrap();
        assert!(!aggregated);
        assert_eq!(dictionary.all_symbols().len(), 4);
        assert_eq!(dictionary.exported_symbols().len(), 1);
        for (index, source) in referred.iter().enumerate() {
            assert!(Arc::ptr_eq(&dictionary.all_symbols()[index], source));
        }
        assert!(Arc::ptr_eq(
            &dictionary.all_symbols()[3],
            &dictionary.exported_symbols()[0]
        ));
        let symbol = dictionary.get_symbol(0).unwrap();
        assert_eq!((symbol.width(), symbol.height()), (6, 6));
        assert_eq!(
            symbol.data(),
            poppler.iter().map(|sample| !sample).collect::<Vec<_>>()
        );
        let mixed_page = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/huffman-mixed-export-pair-0-page.jb2"
        ));
        assert_eq!(
            &mixed_page[30..43],
            &[0, 0, 0, 17, 0, 0x41, 0, 2, 3, 0, 0, 0, 24]
        );
        let mixed_body = &mixed_page[43..67];
        assert_eq!(&mixed_body[..10], &[0x10, 3, 0, 0, 0, 2, 0, 0, 0, 1]);
        assert_eq!(&mixed_body[22..24], &[0xfc, 0x42]); // B.1 runs 2,2.
        let mixed_params = SymbolDictParams {
            num_exported: 2,
            ..params
        };
        let mut budget =
            DecodeBudget::configured(DecodeLimits::default(), mixed_body.len()).unwrap();
        let (mixed, aggregated) = decode(
            &mixed_body[10..],
            &mixed_params,
            &[],
            None,
            false,
            &mut budget,
        )
        .unwrap();
        assert!(!aggregated);
        assert_eq!(mixed.all_symbols().len(), 4);
        assert_eq!(mixed.exported_symbols().len(), 2);
        assert!(Arc::ptr_eq(
            &mixed.exported_symbols()[0],
            &mixed.all_symbols()[2]
        ));
        assert!(Arc::ptr_eq(
            &mixed.exported_symbols()[1],
            &mixed.all_symbols()[3]
        ));
        let samples: [&[u8]; 2] = [
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/issue882/huffman-mixed-export-pair-0-samples.bin"
            )),
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/issue882/huffman-mixed-export-pair-1-samples.bin"
            )),
        ];
        for (index, sample) in samples.into_iter().enumerate() {
            let bitmap = mixed.get_symbol(index).unwrap();
            assert_eq!((bitmap.width(), bitmap.height()), (6, 6));
            assert_eq!(
                bitmap.data(),
                sample.iter().map(|byte| !byte).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn annex_h_arithmetic_refinement_symbols_match_page_crops() {
        let globals = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/annex-h-refinement-globals.jb2"
        ));
        let page = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/annex-h-refinement-page.jb2"
        ));
        let poppler = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/issue882/annex-h-refinement-samples.bin"
        ));
        let source = &globals[11..33];
        let source_params = SymbolDictParams {
            flags: SymbolDictFlags::from_u16(0x0800),
            at_pixels: vec![AtPixel { dx: 2, dy: -1 }],
            num_exported: 1,
            num_new_symbols: 1,
            ..Default::default()
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), source.len()).unwrap();
        let (source_dict, _) =
            decode(&source[12..], &source_params, &[], None, false, &mut budget).unwrap();
        assert_eq!(&page[30..42], &[0, 0, 0, 17, 0, 0x21, 16, 3, 0, 0, 0, 32]);
        let body = &page[42..74];
        assert_eq!(
            &body[..16],
            &[8, 2, 2, 255, 255, 255, 255, 255, 0, 0, 0, 3, 0, 0, 0, 2]
        );
        let params = SymbolDictParams {
            flags: SymbolDictFlags::from_u16(0x0802),
            at_pixels: vec![AtPixel { dx: 2, dy: -1 }],
            refinement_at_pixels: vec![AtPixel { dx: -1, dy: -1 }, AtPixel { dx: -1, dy: -1 }],
            num_exported: 3,
            num_new_symbols: 2,
            referred_symbols: source_dict.exported_symbols().to_vec(),
        };
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), body.len()).unwrap();
        let (dictionary, aggregated) =
            decode(&body[16..], &params, &[], None, false, &mut budget).unwrap();
        assert!(aggregated);
        assert_eq!(dictionary.all_symbols().len(), 3);
        assert_eq!(dictionary.exported_symbols().len(), 3);
        assert!(Arc::ptr_eq(
            &dictionary.all_symbols()[0],
            &source_dict.exported_symbols()[0]
        ));
        let native: Vec<u8> = poppler.iter().map(|byte| !byte).collect();
        assert_eq!(native.len(), 5 * 8);
        // The Annex H text region places these symbols at separate visible
        // positions; compare every pixel of each dictionary bitmap to Poppler.
        for (index, (x_offset, width)) in [(8, 6), (0, 6), (23, 14)].into_iter().enumerate() {
            let bitmap = dictionary.get_symbol(index).unwrap();
            assert_eq!((bitmap.width(), bitmap.height()), (width, 6));
            assert!(Arc::ptr_eq(
                &dictionary.all_symbols()[index],
                &dictionary.exported_symbols()[index]
            ));
            for y in 0..6 {
                for x in 0..width {
                    let page_x = x_offset + x;
                    let page_bit =
                        (native[y as usize * 5 + (page_x / 8) as usize] >> (7 - page_x % 8)) & 1;
                    assert_eq!(bitmap.get_pixel(x, y), page_bit, "symbol {index} ({x},{y})");
                }
            }
        }
    }

    #[test]
    fn zero_runs_are_stopped_by_the_work_budget() {
        let mut budget = DecodeBudget::configured(
            DecodeLimits {
                max_work: 8,
                ..DecodeLimits::default()
            },
            0,
        )
        .unwrap();
        assert!(matches!(
            export_symbols(symbols(3), 3, &mut budget, |_| Ok(0)),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Work,
                ..
            })
        ));
    }

    #[test]
    fn normative_u32_symbol_counts_are_limited_by_allocation_budget() {
        let params = SymbolDictParams {
            num_new_symbols: u32::MAX,
            at_pixels: vec![
                AtPixel { dx: 3, dy: -1 },
                AtPixel { dx: -3, dy: -1 },
                AtPixel { dx: 2, dy: -2 },
                AtPixel { dx: -2, dy: -2 },
            ],
            ..Default::default()
        };
        let mut budget = DecodeBudget::configured(
            DecodeLimits {
                max_allocation_bytes: 0,
                ..DecodeLimits::default()
            },
            0,
        )
        .unwrap();
        assert!(matches!(
            decode(&[], &params, &[], None, false, &mut budget),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Allocation,
                ..
            })
        ));
    }

    #[test]
    fn huffman_u32_symbol_counts_are_limited_before_entropy_reads() {
        let params = SymbolDictParams {
            flags: SymbolDictFlags::from_u16(1),
            num_new_symbols: u32::MAX,
            ..Default::default()
        };
        let mut budget = DecodeBudget::configured(
            DecodeLimits {
                max_allocation_bytes: 65_536,
                ..DecodeLimits::default()
            },
            0,
        )
        .unwrap();
        assert!(matches!(
            decode(&[], &params, &[], None, false, &mut budget),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Allocation,
                ..
            })
        ));
    }
}
