use super::*;
use crate::parser::filter_impls::mq_coder::MQDecoder;
use crate::parser::filter_impls::refinement_bounded::{Geometry, Refinement};
use crate::parser::filter_impls::{generic_bounded, halftone_region, symbol_dict, text_region};

struct Fields<'a>(&'a [u8]);
impl<'a> Fields<'a> {
    fn take<const N: usize>(&mut self) -> DecodeResult<[u8; N]> {
        if self.0.len() < N {
            return Err(invalid("truncated region header"));
        }
        let (value, remaining) = self.0.split_at(N);
        self.0 = remaining;
        Ok(value.try_into().unwrap())
    }
    fn byte(&mut self) -> DecodeResult<u8> {
        Ok(self.take::<1>()?[0])
    }
    fn word(&mut self) -> DecodeResult<u16> {
        Ok(u16::from_be_bytes(self.take()?))
    }
    fn integer(&mut self) -> DecodeResult<u32> {
        Ok(u32::from_be_bytes(self.take()?))
    }
    fn adaptive(
        &mut self,
        template: Template,
        budget: &mut DecodeBudget,
    ) -> DecodeResult<Vec<AtPixel>> {
        let count = if template == Template::Template0 {
            4
        } else {
            1
        };
        self.coordinates(count, budget)
    }

    fn coordinates(
        &mut self,
        count: usize,
        budget: &mut DecodeBudget,
    ) -> DecodeResult<Vec<AtPixel>> {
        let mut pixels = budget.vector(count)?;
        for _ in 0..count {
            pixels.push(AtPixel {
                dx: self.byte()? as i8,
                dy: self.byte()? as i8,
            });
        }
        Ok(pixels)
    }
}

fn referred_tables<'a>(
    segments: &'a HashMap<u32, DecodedSegment>,
    references: &[u32],
    budget: &mut DecodeBudget,
) -> DecodeResult<Vec<&'a [crate::parser::filter_impls::huffman_bounded::Line]>> {
    let mut tables = budget.vector(references.len())?;
    for reference in references {
        if let DecodedSegment::HuffmanTable(lines) = &segments[reference] {
            tables.push(lines.as_slice());
        }
    }
    Ok(tables)
}

impl BoundedDecoder {
    fn referred_symbols(&mut self, references: &[u32]) -> DecodeResult<Vec<Arc<Bitmap>>> {
        let mut count = 0usize;
        for reference in references {
            let dict = match self.segments.get(reference) {
                Some(DecodedSegment::SymbolDictionary(dict)) => dict,
                Some(DecodedSegment::HuffmanTable(_)) => continue,
                _ => return Err(invalid("expected dictionary or Huffman table reference")),
            };
            count = count
                .checked_add(dict.symbol_count())
                .ok_or(DecodeError::AllocationFailed)?;
        }
        let mut symbols = self.budget.vector(count)?;
        for reference in references {
            if let DecodedSegment::SymbolDictionary(dict) = &self.segments[reference] {
                symbols.extend(dict.exported_symbols().iter().cloned());
            }
        }
        Ok(symbols)
    }

    fn store_region(
        &mut self,
        header: &Jbig2SegmentHeader,
        info: RegionSegmentInfo,
        bitmap: Bitmap,
    ) -> DecodeResult<()> {
        match header.segment_type {
            4 | 20 | 36 | 40 => {
                // All intermediate regions share the same bitmap representation.
                self.segments.insert(
                    header.segment_number,
                    DecodedSegment::RegionBitmap { info, bitmap },
                );
            }
            _ => {
                let page = self
                    .pages
                    .get_mut(&header.page_association)
                    .ok_or_else(|| invalid("region has no associated page"))?;
                let operator = if page.info.default_operator_override {
                    info.combination_operator
                } else {
                    page.info.combination_operator
                };
                page.compose_region(&bitmap, info.x, info.y, operator);
                page.mark_region_after_stripe();
            }
        }
        Ok(())
    }

    pub(super) fn process_symbol_dict(
        &mut self,
        header: &Jbig2SegmentHeader,
        data: &[u8],
    ) -> DecodeResult<()> {
        let mut fields = Fields(data);
        let raw = fields.word()?;
        if raw & 0xe000 != 0 {
            return Err(invalid("reserved symbol dictionary flags"));
        }
        let flags = SymbolDictFlags::from_u16(raw);
        if (flags.uses_huffman && flags.template != Template::Template0)
            || (!flags.uses_refinement && flags.refinement_template != 0)
        {
            return Err(invalid("invalid symbol dictionary template flags"));
        }
        let at_pixels = if flags.uses_huffman {
            Vec::new()
        } else {
            fields.adaptive(flags.template, &mut self.budget)?
        };
        let refinement_at_pixels = if flags.uses_refinement && flags.refinement_template == 0 {
            fields.coordinates(2, &mut self.budget)?
        } else {
            Vec::new()
        };
        let num_exported = fields.integer()?;
        let num_new_symbols = fields.integer()?;
        let params = SymbolDictParams {
            flags,
            at_pixels,
            refinement_at_pixels,
            num_exported,
            num_new_symbols,
            referred_symbols: self.referred_symbols(&header.referred_to_segments)?,
        };
        let retained = if params.flags.context_used {
            let source = header
                .referred_to_segments
                .iter()
                .rev()
                .find_map(|reference| match self.segments.get(reference) {
                    Some(DecodedSegment::SymbolDictionary(dictionary)) => Some(dictionary),
                    _ => None,
                })
                .ok_or_else(|| invalid("context reuse requires a referred symbol dictionary"))?;
            let contexts = source
                .retained_contexts()
                .filter(|contexts| contexts.matches(params.bitmap_context_key()))
                .ok_or_else(|| invalid("missing or incompatible retained bitmap contexts"))?;
            Some(contexts.budgeted_clone(&mut self.budget)?)
        } else {
            None
        };
        let custom = referred_tables(
            &self.segments,
            &header.referred_to_segments,
            &mut self.budget,
        )?;
        let dictionary = symbol_dict::decode_symbol_dict_bounded(
            fields.0,
            &params,
            &custom,
            retained,
            &mut self.budget,
        )?;
        self.segments.insert(
            header.segment_number,
            DecodedSegment::SymbolDictionary(dictionary),
        );
        Ok(())
    }

    pub(super) fn process_text_region(
        &mut self,
        header: &Jbig2SegmentHeader,
        data: &[u8],
    ) -> DecodeResult<()> {
        let info = RegionSegmentInfo::from_bytes(data)?;
        let mut fields = Fields(&data[17..]);
        let raw = fields.word()?;
        let mut flags = TextRegionFlags::from_u16(raw);
        flags.s_offset = ((raw << 1) as i16 >> 11) as i32;
        flags.refinement_template = (raw >> 15) as u8;
        let huffman_tables = if flags.uses_huffman {
            let selectors = fields.word()?;
            if selectors & 0x8000 != 0 {
                return Err(invalid("reserved text Huffman selector bit"));
            }
            Some(TextRegionHuffmanTables::from_u16(selectors))
        } else {
            None
        };
        let at_pixels = if flags.uses_refinement && flags.refinement_template == 0 {
            fields.coordinates(2, &mut self.budget)?
        } else {
            Vec::new()
        };
        let num_instances = fields.integer()?;
        let available_symbols = self.referred_symbols(&header.referred_to_segments)?;
        let custom = referred_tables(
            &self.segments,
            &header.referred_to_segments,
            &mut self.budget,
        )?;
        let params = TextRegionParams {
            symbol_id_codewidth: TextRegionParams::compute_symbol_id_codewidth(
                available_symbols.len(),
            ),
            flags,
            width: info.width,
            height: info.height,
            num_instances,
            available_symbols,
            at_pixels,
            huffman_tables,
        };
        let bitmap = text_region::decode_with_tables(fields.0, &params, &custom, &mut self.budget)?;
        self.store_region(header, info, bitmap)
    }

    pub(super) fn process_pattern_dict(
        &mut self,
        header: &Jbig2SegmentHeader,
        data: &[u8],
    ) -> DecodeResult<()> {
        let flags = PatternDictFlags::from_bytes(data)?;
        if data[0] & !7 != 0 || (flags.uses_mmr && flags.template != Template::Template0) {
            return Err(invalid("invalid pattern dictionary flags"));
        }
        let dictionary = halftone_region::decode_patterns(&data[7..], &flags, &mut self.budget)?;
        self.segments.insert(
            header.segment_number,
            DecodedSegment::PatternDictionary(dictionary),
        );
        Ok(())
    }

    pub(super) fn process_halftone_region(
        &mut self,
        header: &Jbig2SegmentHeader,
        data: &[u8],
    ) -> DecodeResult<()> {
        let info = RegionSegmentInfo::from_bytes(data)?;
        if data.len() < 38 || ((data[17] >> 4) & 7) > 4 || header.referred_to_segments.len() != 1 {
            return Err(invalid("invalid halftone header"));
        }
        let flags = HalftoneRegionFlags::from_bytes(&data[17..])?;
        let Some(DecodedSegment::PatternDictionary(dict)) =
            self.segments.get(&header.referred_to_segments[0])
        else {
            return Err(invalid("missing halftone pattern dictionary"));
        };
        let bitmap = halftone_region::decode_halftone(
            &data[38..],
            info.width,
            info.height,
            &flags,
            dict,
            &mut self.budget,
        )?;
        self.store_region(header, info, bitmap)
    }

    pub(super) fn process_generic_region(
        &mut self,
        header: &Jbig2SegmentHeader,
        data: &[u8],
        actual_rows: Option<u32>,
    ) -> DecodeResult<()> {
        let mut info = RegionSegmentInfo::from_bytes(data)?;
        if let Some(rows) = actual_rows {
            info.height = rows;
        }
        let mut fields = Fields(&data[17..]);
        let raw = fields.byte()?;
        let is_mmr = raw & 1 != 0;
        let template = match (raw >> 1) & 3 {
            0 => Template::Template0,
            1 => Template::Template1,
            2 => Template::Template2,
            _ => Template::Template3,
        };
        let is_extended = raw & 16 != 0;
        if raw & !31 != 0
            || (is_mmr && raw != 1)
            || (is_extended && (is_mmr || template != Template::Template0))
        {
            return Err(invalid("unsupported generic region flags"));
        }
        let at_pixels = if is_mmr {
            Vec::new()
        } else if is_extended {
            fields.coordinates(12, &mut self.budget)?
        } else {
            fields.adaptive(template, &mut self.budget)?
        };
        let params = GenericRegionParams {
            width: info.width,
            height: info.height,
            template,
            is_mmr,
            is_tpgd: raw & 8 != 0,
            at_pixels,
            default_pixel: 0,
        };
        let bitmap = if info.height == 0 {
            self.budget.charge(128)?;
            Bitmap::new(info.width, 0)?
        } else {
            if is_extended {
                generic_bounded::decode_extended(fields.0, &params, &mut self.budget)?
            } else {
                generic_bounded::decode(fields.0, &params, &mut self.budget)?
            }
        };
        self.store_region(header, info, bitmap)
    }

    pub(super) fn process_refinement_region(
        &mut self,
        header: &Jbig2SegmentHeader,
        data: &[u8],
    ) -> DecodeResult<()> {
        let info = RegionSegmentInfo::from_bytes(data)?;
        let mut fields = Fields(&data[17..]);
        let flags = fields.byte()?;
        if flags & !0x03 != 0 {
            return Err(invalid("reserved generic refinement flags"));
        }
        let template = flags & 1;
        let typical_prediction = flags & 2 != 0;
        let at = if template == 0 {
            fields.coordinates(4, &mut self.budget)?
        } else {
            Vec::new()
        };

        let reference = if let Some(&reference_number) = header.referred_to_segments.first() {
            let Some(DecodedSegment::RegionBitmap {
                info: reference_info,
                bitmap,
            }) = self.segments.get(&reference_number)
            else {
                return Err(invalid(
                    "refinement reference is not an intermediate region",
                ));
            };
            if (
                info.width,
                info.height,
                info.x,
                info.y,
                info.combination_operator,
            ) != (
                reference_info.width,
                reference_info.height,
                reference_info.x,
                reference_info.y,
                reference_info.combination_operator,
            ) {
                return Err(invalid(
                    "refinement region differs from its reference region",
                ));
            }
            let mut reference_copy = self.budget.allocate_bitmap(info.width, info.height, 0)?;
            for y in 0..info.height {
                for x in 0..info.width {
                    reference_copy.set_pixel(x, y, bitmap.get_pixel(x, y));
                }
            }
            reference_copy
        } else {
            if info.combination_operator != CombinationOperator::Replace {
                return Err(invalid(
                    "page-referenced refinement requires the REPLACE operator",
                ));
            }
            let page = self
                .pages
                .get(&header.page_association)
                .ok_or_else(|| invalid("refinement region has no associated page"))?;
            let mut reference = self.budget.allocate_bitmap(info.width, info.height, 0)?;
            for y in 0..info.height {
                for x in 0..info.width {
                    let source_x = u64::from(info.x) + u64::from(x);
                    let source_y = u64::from(info.y) + u64::from(y);
                    if source_x < u64::from(page.bitmap.width())
                        && source_y < u64::from(page.bitmap.height())
                    {
                        reference.set_pixel(
                            x,
                            y,
                            page.bitmap.get_pixel(source_x as u32, source_y as u32),
                        );
                    }
                }
            }
            reference
        };

        let mut decoder = MQDecoder::new_strict(fields.0)?;
        let mut refinement = Refinement::new(template, &at, &mut self.budget)?;
        let bitmap = refinement.decode_with_prediction(
            &mut decoder,
            &reference,
            Geometry {
                width: info.width,
                height: info.height,
                reference_dx: 0,
                reference_dy: 0,
            },
            typical_prediction,
            &mut self.budget,
        )?;
        decoder.ensure_terminated()?;
        self.store_region(header, info, bitmap)
    }
}

#[cfg(test)]
mod metadata_tests {
    use super::*;

    #[test]
    fn adaptive_coordinates_require_budget_before_consuming_the_header() {
        let bytes = [3, 255, 253, 255, 2, 254, 254, 254];
        let mut fields = Fields(&bytes);
        let mut budget = DecodeBudget::configured(
            DecodeLimits {
                max_allocation_bytes: 0,
                ..DecodeLimits::default()
            },
            0,
        )
        .unwrap();
        assert!(matches!(
            fields.adaptive(Template::Template0, &mut budget),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Allocation,
                ..
            })
        ));
        assert_eq!(fields.0, bytes);
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
        let pixels = fields.adaptive(Template::Template0, &mut budget).unwrap();
        assert_eq!(
            pixels.iter().map(|p| (p.dx, p.dy)).collect::<Vec<_>>(),
            [(3, -1), (-3, -1), (2, -2), (-2, -2)]
        );
        assert!(fields.0.is_empty());
    }
}
