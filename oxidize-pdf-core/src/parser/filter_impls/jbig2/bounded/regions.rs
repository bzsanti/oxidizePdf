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
    budget.reserve(&[(LimitKind::Work, references.len() as u64)])?;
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
        let scan_work = (references.len() as u64)
            .checked_mul(2)
            .ok_or(DecodeError::AllocationFailed)?;
        self.budget.reserve(&[(LimitKind::Work, scan_work)])?;
        let mut count = 0usize;
        for reference in references {
            let dict = match self.segments.get(reference) {
                Some(DecodedSegment::SymbolDictionary(dict)) => dict,
                Some(DecodedSegment::HuffmanTable(_) | DecodedSegment::ColourPalette(_)) => {
                    continue
                }
                _ => return Err(invalid("expected dictionary or Huffman table reference")),
            };
            count = count
                .checked_add(dict.symbol_count())
                .ok_or(DecodeError::AllocationFailed)?;
        }
        self.budget.reserve(&[(LimitKind::Work, count as u64)])?;
        let mut symbols = self.budget.vector(count)?;
        for reference in references {
            if let DecodedSegment::SymbolDictionary(dict) = &self.segments[reference] {
                symbols.extend(dict.exported_symbols().iter().cloned());
            }
        }
        Ok(symbols)
    }

    pub(super) fn store_region(
        &mut self,
        header: &Jbig2SegmentHeader,
        info: RegionSegmentInfo,
        bitmap: Bitmap,
        colour: Option<colour::ColourLayerPixels>,
    ) -> DecodeResult<()> {
        match header.segment_type {
            4 | 20 | 36 | 40 => {
                // All intermediate regions share the same bitmap representation.
                let colour = match colour {
                    Some(colour::ColourLayerPixels::Uniform(colour))
                        if matches!(header.segment_type, 36 | 40) =>
                    {
                        Some(colour)
                    }
                    Some(_) => {
                        return Err(invalid(
                            "intermediate colour region composition is not implemented",
                        ));
                    }
                    None => None,
                };
                self.segments.insert(
                    header.segment_number,
                    DecodedSegment::RegionBitmap {
                        info,
                        bitmap,
                        colour,
                    },
                );
            }
            _ => {
                let page = self
                    .pages
                    .get_mut(&header.page_association)
                    .ok_or_else(|| invalid("region has no associated page"))?;
                let operator = if matches!(header.segment_type, 42 | 43)
                    || page.info.default_operator_override
                {
                    info.combination_operator
                } else {
                    page.info.combination_operator
                };
                if page.info.may_contain_color && operator != CombinationOperator::Replace {
                    return Err(invalid("colour page region composition requires REPLACE"));
                }
                let colour = if page.info.may_contain_color && colour.is_none() {
                    // A bilevel immediate region has black foreground and
                    // transparent background on a colour-capable page.
                    Some(colour::ColourLayerPixels::Uniform(colour::black()))
                } else {
                    colour
                };
                let region_bottom = if page.info.is_striped
                    && info.x < page.info.width
                    && info.y < page.info.height
                {
                    Some(
                        info.y
                            .checked_add(bitmap.height())
                            .ok_or_else(|| invalid("region height overflows striped page"))?,
                    )
                } else {
                    None
                };
                if let Some(bottom) = region_bottom {
                    if page.last_stripe_end().is_some_and(|last| info.y <= last) {
                        return Err(invalid("region modifies a closed stripe"));
                    }
                    let clipped_bottom = bottom.min(page.info.height);
                    page.record_region_bottom(clipped_bottom);
                    if page.info.height == u32::MAX {
                        page.reserve_output_height(bottom, &mut self.budget)?;
                        page.grow_checked(bottom, &mut self.budget)?;
                    }
                }
                let composed_pixels = if info.x > i32::MAX as u32 || info.y > i32::MAX as u32 {
                    0
                } else {
                    let visible_width = bitmap.width().min(page.info.width.saturating_sub(info.x));
                    let visible_height = bitmap
                        .height()
                        .min(page.current_height().saturating_sub(info.y));
                    u64::from(visible_width) * u64::from(visible_height)
                };
                self.budget.reserve(&[(LimitKind::Work, composed_pixels)])?;
                page.compose_region(&bitmap, info.x, info.y, operator);
                page.record_profile_region_kind(header.segment_type);
                page.mark_region_after_stripe();
                if let Some(colour) = colour {
                    if !self.coloured_regions.contains_key(&header.page_association) {
                        self.budget
                            .charge(std::mem::size_of::<(u32, Vec<colour::ColourLayer>)>() + 128)?;
                        self.coloured_regions
                            .try_reserve(1)
                            .map_err(|_| DecodeError::AllocationFailed)?;
                        self.coloured_regions
                            .insert(header.page_association, Vec::new());
                    }
                    let layers = self
                        .coloured_regions
                        .get_mut(&header.page_association)
                        .unwrap();
                    self.budget
                        .charge(std::mem::size_of::<colour::ColourLayer>() + 128)?;
                    layers
                        .try_reserve(1)
                        .map_err(|_| DecodeError::AllocationFailed)?;
                    layers.push(colour::ColourLayer {
                        info,
                        bitmap,
                        pixels: colour,
                    });
                }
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
        if flags.uses_huffman
            && !flags.uses_refinement
            && (flags.context_used || flags.context_retained)
        {
            return Err(invalid(
                "Huffman dictionaries without refinement cannot retain bitmap contexts",
            ));
        }
        if flags.uses_refinement {
            self.validate_refinement_template(header, flags.refinement_template)?;
        }
        self.validate_numerical_coding(header, flags.uses_huffman)?;
        if !flags.uses_huffman && !flags.uses_refinement {
            self.validate_generic_procedure(
                header,
                GenericCoding {
                    mmr: false,
                    template: flags.template,
                    extended: false,
                    outside_profile_eight_at: false,
                },
            )?;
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
        let global = self.global_profiles.as_deref().unwrap_or(&[]);
        let local = self
            .page_profiles
            .get(&header.page_association)
            .map_or(&[][..], Vec::as_slice);
        let work = global
            .len()
            .checked_add(local.len())
            .ok_or_else(|| invalid("profile validation work overflow"))?;
        self.budget.reserve(&[(LimitKind::Work, work as u64)])?;
        let requires_single_refinement_instance =
            profile_requires_single_refinement_instance(global)
                || profile_requires_single_refinement_instance(local);
        let (dictionary, multiple_refinement_instances) = symbol_dict::decode_symbol_dict_bounded(
            fields.0,
            &params,
            &custom,
            retained,
            requires_single_refinement_instance,
            &mut self.budget,
        )?;
        self.segment_metadata
            .get_mut(&header.segment_number)
            .ok_or_else(|| invalid("missing symbol dictionary metadata"))?
            .multiple_refinement_instances = multiple_refinement_instances;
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
        if !flags.uses_refinement && flags.refinement_template != 0 {
            return Err(invalid("text refinement template requires SBREFINE"));
        }
        if flags.uses_refinement {
            self.validate_refinement_template(header, flags.refinement_template)?;
        }
        self.validate_numerical_coding(header, flags.uses_huffman)?;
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
        let (entropy_data, colours) = if data[16] & 8 != 0 {
            let (entropy_data, ids) =
                colour::text_colour_ids(fields.0, num_instances, &mut self.budget)?;
            let mut colours = self.budget.vector(ids.len())?;
            for id in ids {
                colours.push(self.generic_colour(header, u32::from(id))?);
            }
            (entropy_data, Some(colours))
        } else {
            (fields.0, None)
        };
        if colours.is_none()
            && header.referred_to_segments.iter().any(|reference| {
                matches!(
                    self.segments.get(reference),
                    Some(DecodedSegment::ColourPalette(_))
                )
            })
        {
            return Err(invalid(
                "bilevel text region cannot refer to colour palettes",
            ));
        }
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
        if let Some(colours) = colours {
            let (bitmap, pixels) = text_region::bounded::decode_with_colours(
                entropy_data,
                &params,
                &custom,
                &colours,
                &mut self.budget,
            )?;
            self.store_region(
                header,
                info,
                bitmap,
                Some(colour::ColourLayerPixels::Indexed(pixels)),
            )
        } else {
            let bitmap =
                text_region::decode_with_tables(entropy_data, &params, &custom, &mut self.budget)?;
            self.store_region(header, info, bitmap, None)
        }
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
        self.validate_generic_procedure(
            header,
            GenericCoding {
                mmr: flags.uses_mmr,
                template: flags.template,
                extended: false,
                outside_profile_eight_at: false,
            },
        )?;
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
        self.validate_generic_procedure(
            header,
            GenericCoding {
                mmr: flags.uses_mmr,
                template: flags.template,
                extended: false,
                outside_profile_eight_at: false,
            },
        )?;
        let global = self.global_profiles.as_deref().unwrap_or(&[]);
        let local = self
            .page_profiles
            .get(&header.page_association)
            .map_or(&[][..], Vec::as_slice);
        let work = global
            .len()
            .checked_add(local.len())
            .ok_or_else(|| invalid("profile validation work overflow"))?;
        self.budget.reserve(&[(LimitKind::Work, work as u64)])?;
        if flags.enable_skip
            && (profile_forbids_halftone_skip(global) || profile_forbids_halftone_skip(local))
        {
            return Err(invalid("profile forbids halftone skip"));
        }
        self.segment_metadata
            .get_mut(&header.segment_number)
            .ok_or_else(|| invalid("missing halftone segment metadata"))?
            .halftone_skip = flags.enable_skip;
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
        self.store_region(header, info, bitmap, None)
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
        if is_extended && !self.allow_extended_generic {
            return Err(invalid(
                "extended generic template is not declared in the JBIG2 file header",
            ));
        }
        let mut coding = GenericCoding {
            mmr: is_mmr,
            template,
            extended: is_extended,
            outside_profile_eight_at: false,
        };
        let global = self.global_profiles.as_deref().unwrap_or(&[]);
        let local = self
            .page_profiles
            .get(&header.page_association)
            .map_or(&[][..], Vec::as_slice);
        let work = global
            .len()
            .checked_add(local.len())
            .ok_or_else(|| invalid("profile validation work overflow"))?;
        self.budget.reserve(&[(LimitKind::Work, work as u64)])?;
        if !profile_allows_generic(global, coding) || !profile_allows_generic(local, coding) {
            return Err(invalid("profile forbids generic coding"));
        }
        let at_pixels = if is_mmr {
            Vec::new()
        } else if is_extended {
            fields.coordinates(12, &mut self.budget)?
        } else {
            fields.adaptive(template, &mut self.budget)?
        };
        self.budget
            .reserve(&[(LimitKind::Work, at_pixels.len() as u64)])?;
        coding.outside_profile_eight_at = at_pixels.iter().any(|pixel| pixel.dy < -31);
        if coding.outside_profile_eight_at {
            self.budget.reserve(&[(LimitKind::Work, work as u64)])?;
            if global.contains(&8) || local.contains(&8) {
                return Err(invalid("profile forbids generic AT location"));
            }
        }
        self.segment_metadata
            .get_mut(&header.segment_number)
            .ok_or_else(|| invalid("missing generic segment metadata"))?
            .generic_coding = Some(coding);
        let params = GenericRegionParams {
            width: info.width,
            height: info.height,
            template,
            is_mmr,
            is_tpgd: raw & 8 != 0,
            at_pixels,
            default_pixel: 0,
        };
        let colour = if data[16] & 8 != 0 {
            let bytes = fields
                .0
                .get(fields.0.len().saturating_sub(4)..)
                .filter(|bytes| bytes.len() == 4)
                .ok_or_else(|| invalid("truncated generic foreground colour ID"))?;
            let id = u32::from_be_bytes(bytes.try_into().unwrap());
            fields.0 = &fields.0[..fields.0.len() - 4];
            Some(colour::ColourLayerPixels::Uniform(
                self.generic_colour(header, id)?,
            ))
        } else {
            if !header.referred_to_segments.is_empty() {
                return Err(invalid(
                    "bilevel generic region cannot refer to colour palettes",
                ));
            }
            None
        };
        let bitmap = if info.height == 0 {
            if !fields.0.is_empty() {
                return Err(invalid("zero-height generic region has entropy data"));
            }
            self.budget.charge(128)?;
            Bitmap::new(info.width, 0)?
        } else {
            if is_extended {
                generic_bounded::decode_extended(fields.0, &params, &mut self.budget)?
            } else {
                generic_bounded::decode(fields.0, &params, &mut self.budget)?
            }
        };
        self.store_region(header, info, bitmap, colour)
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
        self.validate_refinement_template(header, template)?;
        let at = if template == 0 {
            fields.coordinates(2, &mut self.budget)?
        } else {
            Vec::new()
        };

        let (reference, reference_colour) = if let Some(&reference_number) =
            header.referred_to_segments.first()
        {
            let Some(DecodedSegment::RegionBitmap {
                info: reference_info,
                bitmap,
                colour,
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
            self.budget.pixels(info.width, info.height)?;
            let mut reference_copy = self.budget.allocate_bitmap(info.width, info.height, 0)?;
            for y in 0..info.height {
                for x in 0..info.width {
                    reference_copy.set_pixel(x, y, bitmap.get_pixel(x, y));
                }
            }
            (reference_copy, colour.clone())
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
            self.budget.pixels(info.width, info.height)?;
            let mut reference =
                self.budget
                    .allocate_bitmap(info.width, info.height, page.info.default_pixel)?;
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
            (reference, None)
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
        self.store_region(
            header,
            info,
            bitmap,
            reference_colour.map(colour::ColourLayerPixels::Uniform),
        )
    }
}

#[cfg(test)]
mod metadata_tests {
    use super::*;

    #[test]
    fn repeated_reference_scans_charge_shared_work() {
        let references = [1, 2];
        let make_segments = || {
            let mut segments = HashMap::new();
            for reference in references {
                segments.insert(
                    reference,
                    DecodedSegment::SymbolDictionary(
                        crate::parser::filter_impls::symbol_dict::SymbolDictionary::new(),
                    ),
                );
            }
            segments
        };
        let segments = make_segments();
        for (work, expected) in [(1, false), (2, true)] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_work: work,
                    ..DecodeLimits::default()
                },
                0,
            )
            .unwrap();
            let result = referred_tables(&segments, &references, &mut budget);
            assert_eq!(result.is_ok(), expected);
        }
        for (work, expected) in [(3, false), (4, true)] {
            let mut decoder = BoundedDecoder {
                budget: DecodeBudget::configured(
                    DecodeLimits {
                        max_work: work,
                        ..DecodeLimits::default()
                    },
                    0,
                )
                .unwrap(),
                allow_extended_generic: true,
                allow_colour: true,
                segments: make_segments(),
                segment_metadata: HashMap::new(),
                deferred_target: None,
                segment_header_count: 0,
                first_segment_is_profiles: false,
                global_profiles: None,
                page_profiles: HashMap::new(),
                pages: HashMap::new(),
                coloured_regions: HashMap::new(),
            };
            let result = decoder.referred_symbols(&references);
            assert_eq!(result.is_ok(), expected);
        }
    }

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
