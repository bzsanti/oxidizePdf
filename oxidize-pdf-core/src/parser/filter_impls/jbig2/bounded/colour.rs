use super::*;

pub(super) struct ColourLayer {
    pub info: RegionSegmentInfo,
    pub bitmap: Bitmap,
    pub pixels: ColourLayerPixels,
}

pub(super) enum ColourLayerPixels {
    Uniform(PaletteColor),
    Indexed(crate::parser::filter_impls::text_region::bounded::TextColourBitmap),
}

const DEFAULT_COLOURS: [[u8; 3]; 32] = [
    [0, 0, 0],
    [128, 128, 128],
    [192, 192, 192],
    [255, 255, 255],
    [255, 0, 0],
    [0, 255, 0],
    [0, 0, 255],
    [255, 255, 0],
    [0, 255, 255],
    [255, 0, 255],
    [128, 0, 0],
    [0, 128, 0],
    [0, 0, 128],
    [128, 128, 0],
    [0, 128, 128],
    [128, 0, 128],
    [255, 165, 0],
    [204, 204, 0],
    [153, 0, 0],
    [0, 204, 0],
    [0, 153, 0],
    [204, 204, 0],
    [153, 153, 0],
    [102, 0, 0],
    [0, 0, 204],
    [0, 0, 153],
    [204, 0, 204],
    [153, 0, 153],
    [0, 204, 204],
    [0, 153, 153],
    [102, 102, 102],
    [153, 153, 153],
];

pub(super) fn black() -> PaletteColor {
    PaletteColor {
        color_space: ColorSpace::Rgb,
        samples: ComponentSamples::U8(DEFAULT_COLOURS[0]),
    }
}

/// Split a coloured text region's entropy stream from its T.45 colour section.
/// T.88 Amd. 3 fixes NCOMP and COMPLEN to one byte and NVALS to the instance count.
pub(super) fn text_colour_ids<'a>(
    data: &'a [u8],
    instances: u32,
    budget: &mut DecodeBudget,
) -> DecodeResult<(&'a [u8], Vec<u8>)> {
    let length_bytes = data
        .get(data.len().saturating_sub(4)..)
        .filter(|bytes| bytes.len() == 4)
        .ok_or_else(|| invalid("truncated text colour section length"))?;
    let section_len = u32::from_be_bytes(length_bytes.try_into().unwrap()) as usize;
    if section_len < 10 || section_len > data.len() {
        return Err(invalid("invalid text colour section length"));
    }
    let section_start = data.len() - section_len;
    let section = &data[section_start..data.len() - 4];
    if section[0] != 1 || section[1] != 1 {
        return Err(invalid(
            "text colour section requires one one-byte component",
        ));
    }
    if u32::from_be_bytes(section[2..6].try_into().unwrap()) != instances {
        return Err(invalid(
            "text colour value count differs from symbol instances",
        ));
    }
    budget.reserve(&[
        (
            LimitKind::Work,
            u64::try_from(section_len).map_err(|_| DecodeError::AllocationFailed)?,
        ),
        (LimitKind::Work, u64::from(instances)),
    ])?;
    let count = usize::try_from(instances).map_err(|_| DecodeError::AllocationFailed)?;
    let mut ids = budget.vector(count)?;
    let mut cursor = 6;
    while ids.len() < count {
        let first = *section
            .get(cursor)
            .ok_or_else(|| invalid("truncated text colour run length"))?;
        cursor += 1;
        let run = if first == 0 {
            let bytes = section
                .get(cursor..cursor + 2)
                .ok_or_else(|| invalid("truncated extended text colour run length"))?;
            cursor += 2;
            usize::from(u16::from_be_bytes(bytes.try_into().unwrap()))
        } else {
            usize::from(first)
        };
        let colour = *section
            .get(cursor)
            .ok_or_else(|| invalid("truncated text colour ID"))?;
        cursor += 1;
        let end = ids
            .len()
            .checked_add(run)
            .filter(|end| *end <= count)
            .ok_or_else(|| invalid("text colour runs exceed symbol instances"))?;
        ids.resize(end, colour);
    }
    if cursor != section.len() {
        return Err(invalid("trailing text colour section bytes"));
    }
    Ok((&data[..section_start], ids))
}

impl BoundedDecoder {
    pub(super) fn generic_colour(
        &mut self,
        header: &Jbig2SegmentHeader,
        id: u32,
    ) -> DecodeResult<PaletteColor> {
        if let Some(samples) = DEFAULT_COLOURS.get(id as usize) {
            return Ok(PaletteColor {
                color_space: ColorSpace::Rgb,
                samples: ComponentSamples::U8(*samples),
            });
        }
        self.budget.reserve(&[(
            LimitKind::Work,
            header.referred_to_segments.len() as u64 + 1,
        )])?;
        let mut remaining = usize::try_from(id - 32).map_err(|_| DecodeError::AllocationFailed)?;
        for reference in &header.referred_to_segments {
            let Some(DecodedSegment::ColourPalette(palette)) = self.segments.get(reference) else {
                continue;
            };
            if let Some(colour) = palette.get(remaining) {
                return Ok(colour.clone());
            }
            remaining -= palette.len();
        }
        Err(invalid(
            "generic foreground colour ID exceeds referred palettes",
        ))
    }
}

pub(super) fn render(
    layers: Vec<ColourLayer>,
    width: u32,
    height: u32,
    budget: &mut DecodeBudget,
) -> DecodeResult<PagePixels> {
    let pixels = usize::try_from(u64::from(width) * u64::from(height))
        .map_err(|_| DecodeError::AllocationFailed)?;
    let initialization_work = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(2))
        .ok_or(DecodeError::AllocationFailed)?;
    budget.reserve(&[(LimitKind::Work, initialization_work)])?;
    let mut indices = budget.repeat(pixels, 0u32)?;
    let mut coverage = budget.repeat(pixels, false)?;
    let palette_capacity = layers
        .iter()
        .try_fold(0usize, |count, layer| {
            count.checked_add(match &layer.pixels {
                ColourLayerPixels::Uniform(_) => 1,
                ColourLayerPixels::Indexed(pixels) => pixels.palette.len(),
            })
        })
        .ok_or(DecodeError::AllocationFailed)?;
    let mut palette = if layers.is_empty() {
        Vec::new()
    } else {
        budget.vector(palette_capacity)?
    };
    for layer in layers {
        let mut mapping = Vec::new();
        let colours: &[PaletteColor] = match &layer.pixels {
            ColourLayerPixels::Uniform(colour) => std::slice::from_ref(colour),
            ColourLayerPixels::Indexed(pixels) => &pixels.palette,
        };
        if !colours.is_empty() {
            mapping = budget.vector(colours.len())?;
        }
        for colour in colours {
            budget.reserve(&[(LimitKind::Work, palette.len() as u64 + 1)])?;
            let index = if let Some(index) = palette.iter().position(|entry| entry == colour) {
                u32::try_from(index).map_err(|_| DecodeError::AllocationFailed)?
            } else {
                let index =
                    u32::try_from(palette.len()).map_err(|_| DecodeError::AllocationFailed)?;
                palette.push(colour.clone());
                index
            };
            mapping.push(index);
        }
        let right = layer.info.x.saturating_add(layer.bitmap.width()).min(width);
        let bottom = layer
            .info
            .y
            .saturating_add(layer.bitmap.height())
            .min(height);
        let rendered_pixels = u64::from(right.saturating_sub(layer.info.x))
            * u64::from(bottom.saturating_sub(layer.info.y));
        budget.reserve(&[(LimitKind::Work, rendered_pixels)])?;
        for y in layer.info.y..bottom {
            for x in layer.info.x..right {
                let output = (y as usize) * (width as usize) + x as usize;
                let local_x = x - layer.info.x;
                let local_y = y - layer.info.y;
                let (foreground, index) = match &layer.pixels {
                    ColourLayerPixels::Uniform(_) => {
                        (layer.bitmap.get_pixel(local_x, local_y) != 0, mapping[0])
                    }
                    ColourLayerPixels::Indexed(pixels) => {
                        let local =
                            local_y as usize * layer.bitmap.width() as usize + local_x as usize;
                        let foreground = pixels.coverage[local];
                        let colour = if foreground {
                            mapping[pixels.indices[local] as usize]
                        } else {
                            0
                        };
                        (foreground, colour)
                    }
                };
                coverage[output] = foreground;
                indices[output] = if foreground { index } else { 0 };
            }
        }
    }
    Ok(PagePixels::Color {
        palette,
        indices,
        coverage,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_colour_page_charges_both_pixel_initializations() {
        let limits = DecodeLimits {
            max_work: 3,
            ..DecodeLimits::default()
        };
        let mut budget = DecodeBudget::configured(limits, 0).unwrap();
        assert!(matches!(
            render(vec![], 2, 1, &mut budget),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Work,
                ..
            })
        ));
        let limits = DecodeLimits {
            max_work: 4,
            ..DecodeLimits::default()
        };
        let mut budget = DecodeBudget::configured(limits, 0).unwrap();
        assert_eq!(
            render(vec![], 2, 1, &mut budget).unwrap(),
            PagePixels::Color {
                palette: vec![],
                indices: vec![0, 0],
                coverage: vec![false, false],
            }
        );
    }

    #[test]
    fn default_palette_matches_t88_amendment_3_table_amd3_3() {
        // The published numeric row for orange contains a typo; its hex value
        // (#ffa500) agrees with CSS orange and the table's other entries.
        let expected = [
            0x000000, 0x808080, 0xc0c0c0, 0xffffff, 0xff0000, 0x00ff00, 0x0000ff, 0xffff00,
            0x00ffff, 0xff00ff, 0x800000, 0x008000, 0x000080, 0x808000, 0x008080, 0x800080,
            0xffa500, 0xcccc00, 0x990000, 0x00cc00, 0x009900, 0xcccc00, 0x999900, 0x660000,
            0x0000cc, 0x000099, 0xcc00cc, 0x990099, 0x00cccc, 0x009999, 0x666666, 0x999999,
        ];
        for (id, hex) in expected.into_iter().enumerate() {
            let expected_rgb = [
                ((hex >> 16) & 0xff) as u8,
                ((hex >> 8) & 0xff) as u8,
                hex as u8,
            ];
            assert_eq!(DEFAULT_COLOURS[id], expected_rgb, "palette ID {id}");
        }
    }

    #[test]
    fn text_colour_section_decodes_t45_runs_and_exact_boundaries() {
        // T.45: one component, one byte, three values: 4, 4, 5.
        let data = [0xff, 0xac, 1, 1, 0, 0, 0, 3, 2, 4, 1, 5, 0, 0, 0, 14];
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), data.len()).unwrap();
        let (entropy, ids) = text_colour_ids(&data, 3, &mut budget).unwrap();
        assert_eq!(entropy, &[0xff, 0xac]);
        assert_eq!(ids, [4, 4, 5]);

        let extended = [1, 1, 0, 0, 1, 4, 0, 1, 4, 6, 0, 0, 0, 14];
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), extended.len()).unwrap();
        let (_, ids) = text_colour_ids(&extended, 260, &mut budget).unwrap();
        assert_eq!(ids, vec![6; 260]);

        let with_zero_run = [1, 1, 0, 0, 0, 1, 0, 0, 0, 99, 1, 4, 0, 0, 0, 16];
        let mut budget =
            DecodeBudget::configured(DecodeLimits::default(), with_zero_run.len()).unwrap();
        let (_, ids) = text_colour_ids(&with_zero_run, 1, &mut budget).unwrap();
        assert_eq!(ids, [4]);
    }

    #[test]
    fn text_colour_section_accepts_maximum_t45_run_and_rejects_excess() {
        let max_run = [1, 1, 0, 0, 0xff, 0xff, 0, 0xff, 0xff, 31, 0, 0, 0, 14];
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), max_run.len()).unwrap();
        let (_, ids) = text_colour_ids(&max_run, 65_535, &mut budget).unwrap();
        assert_eq!(ids.len(), 65_535);
        assert!(ids.iter().all(|id| *id == 31));

        let mut excess = max_run;
        excess[2..6].copy_from_slice(&1u32.to_be_bytes());
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), excess.len()).unwrap();
        assert!(text_colour_ids(&excess, 1, &mut budget)
            .unwrap_err()
            .to_string()
            .contains("runs exceed symbol instances"));

        // A second one-instance run reaches 65_536 exactly, without wrapping.
        let mut two_runs = max_run[..10].to_vec();
        two_runs[2..6].copy_from_slice(&65_536u32.to_be_bytes());
        two_runs.extend_from_slice(&[1, 32]);
        two_runs.extend_from_slice(&16u32.to_be_bytes());
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), two_runs.len()).unwrap();
        let (_, ids) = text_colour_ids(&two_runs, 65_536, &mut budget).unwrap();
        assert_eq!(ids.len(), 65_536);
        assert_eq!((ids[65_534], ids[65_535]), (31, 32));

        let mut enormous = max_run;
        enormous[2..6].copy_from_slice(&u32::MAX.to_be_bytes());
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), enormous.len()).unwrap();
        assert!(matches!(
            text_colour_ids(&enormous, u32::MAX, &mut budget),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Work,
                ..
            })
        ));
    }

    #[test]
    fn text_colour_section_rejects_invalid_counts_and_honours_budgets() {
        let data = [1, 1, 0, 0, 0, 3, 2, 4, 1, 5, 0, 0, 0, 14];
        for (offset, replacement) in [(0, 2), (1, 2), (5, 4), (6, 4), (13, 15)] {
            let mut invalid = data;
            invalid[offset] = replacement;
            let mut budget =
                DecodeBudget::configured(DecodeLimits::default(), invalid.len()).unwrap();
            assert!(text_colour_ids(&invalid, 3, &mut budget).is_err());
        }
        let limits = DecodeLimits {
            max_allocation_bytes: 130,
            ..DecodeLimits::default()
        };
        let mut budget = DecodeBudget::configured(limits, data.len()).unwrap();
        assert!(matches!(
            text_colour_ids(&data, 3, &mut budget),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Allocation,
                ..
            })
        ));
        let limits = DecodeLimits {
            max_work: 4,
            ..DecodeLimits::default()
        };
        let mut budget = DecodeBudget::configured(limits, data.len()).unwrap();
        assert!(matches!(
            text_colour_ids(&data, 3, &mut budget),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Work,
                ..
            })
        ));
    }

    #[test]
    fn text_colour_section_charges_encoded_bytes_and_expanded_ids() {
        // An extended zero run still reads four bytes before the final ID.
        let data = [1, 1, 0, 0, 0, 1, 0, 0, 0, 99, 1, 4, 0, 0, 0, 16];
        let limits = DecodeLimits {
            max_work: 16,
            ..DecodeLimits::default()
        };
        let mut budget = DecodeBudget::configured(limits, data.len()).unwrap();
        assert!(matches!(
            text_colour_ids(&data, 1, &mut budget),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Work,
                ..
            })
        ));
        let limits = DecodeLimits {
            max_work: 17,
            ..DecodeLimits::default()
        };
        let mut budget = DecodeBudget::configured(limits, data.len()).unwrap();
        assert_eq!(text_colour_ids(&data, 1, &mut budget).unwrap().1, [4]);
    }
}
