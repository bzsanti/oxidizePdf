//! Checked embedded and standalone driver. Legacy recovery is never used here.
use super::*;
use crate::parser::filter_impls::decode_budget::DecodeBudget;
use crate::parser::filter_impls::jbig2::contracts::DecodeResult;
mod regions;

struct BoundedDecoder {
    budget: DecodeBudget,
    segments: HashMap<u32, DecodedSegment>,
    segment_metadata: HashMap<u32, SegmentMetadata>,
    deferred_target: Option<u32>,
    segment_header_count: u64,
    first_segment_is_profiles: bool,
    global_profiles: Option<Vec<u32>>,
    page_profiles: HashMap<u32, Vec<u32>>,
    pages: HashMap<u32, PageBuffer>,
}

#[derive(Clone, Copy)]
struct SegmentMetadata {
    kind: u8,
    page: u32,
    used_by_non_extension: bool,
}

use crate::parser::filter_impls::decode_budget::invalid;
use std::collections::HashSet;

fn decode_pdf_internal(
    data: &[u8],
    globals: &[u8],
    max_bytes: usize,
    budget: DecodeBudget,
) -> DecodeResult<Vec<u8>> {
    let document = decode_embedded_with_budget(data, &globals, budget)?;
    let PagePixels::Bilevel { mut data } = document.pages.into_iter().next().unwrap().pixels else {
        return Err(invalid("PDF adapter requires bilevel output"));
    };
    for byte in &mut data {
        *byte = !*byte;
    }
    if data.len() > max_bytes {
        return Err(DecodeError::ResourceLimit {
            resource: LimitKind::Output,
            limit: max_bytes as u64,
        });
    }
    Ok(data)
}

pub(crate) fn decode_with_budget(
    data: &[u8],
    globals: &[u8],
    max_bytes: usize,
    budget: &DecodeBudget,
) -> crate::parser::ParseResult<Vec<u8>> {
    decode_pdf_internal(data, globals, max_bytes, budget.clone()).map_err(Into::into)
}

/// Decode an embedded page and already-decoded global segments with explicit limits.
///
/// Returns owned native JBIG2 samples (1 = black). The implementation currently
/// accepts the checked subset; full-format capabilities are tracked in #882.
pub fn decode_embedded(
    data: &[u8],
    globals: &[u8],
    limits: DecodeLimits,
) -> Result<DecodedDocument, DecodeError> {
    let input = data
        .len()
        .checked_add(globals.len())
        .ok_or(DecodeError::ResourceLimit {
            resource: LimitKind::Input,
            limit: limits.max_input_bytes,
        })?;
    let budget = DecodeBudget::configured(limits, input)?;
    decode_embedded_with_budget(data, globals, budget)
}

/// Decode a standalone JBIG2 file with explicit resource limits.
///
/// Native samples are returned without PDF polarity conversion. Sequential,
/// single-page files use the checked engine; other format capabilities are
/// tracked in #882 and are never delegated to the legacy engine.
pub fn decode_file(data: &[u8], limits: DecodeLimits) -> DecodeResult<DecodedDocument> {
    let budget = DecodeBudget::configured(limits, data.len())?;
    if !data.starts_with(&JBIG2_FILE_ID) || data.len() < 9 {
        return Err(invalid("invalid or truncated JBIG2 file header"));
    }
    let flags = data[8];
    if flags & 0xf0 != 0 {
        return Err(invalid("reserved JBIG2 file flags"));
    }
    let sequential = flags & 1 != 0;
    let (offset, count) = if flags & 2 == 0 {
        let bytes = data
            .get(9..13)
            .ok_or_else(|| invalid("truncated page count"))?;
        (13, Some(u32::from_be_bytes(bytes.try_into().unwrap())))
    } else {
        (9, None)
    };
    let mut decoder = BoundedDecoder {
        budget,
        segments: HashMap::new(),
        segment_metadata: HashMap::new(),
        deferred_target: None,
        segment_header_count: 0,
        first_segment_is_profiles: false,
        global_profiles: None,
        page_profiles: HashMap::new(),
        pages: HashMap::new(),
    };
    let last = if sequential {
        decoder.strict_segments(&data[offset..], false, &mut HashSet::new())?
    } else {
        decoder.random_access_segments(&data[offset..])?
    };
    if last != Some(segment_types::END_OF_FILE) {
        return Err(invalid("standalone file is missing end-of-file segment"));
    }
    if count.is_some_and(|count| count as usize != decoder.pages.len()) {
        return Err(invalid("file page count does not match decoded pages"));
    }
    finish_document(decoder)
}

fn decode_embedded_with_budget(
    data: &[u8],
    globals: &[u8],
    budget: DecodeBudget,
) -> DecodeResult<DecodedDocument> {
    let mut decoder = BoundedDecoder {
        budget,
        segments: HashMap::new(),
        segment_metadata: HashMap::new(),
        deferred_target: None,
        segment_header_count: 0,
        first_segment_is_profiles: false,
        global_profiles: None,
        page_profiles: HashMap::new(),
        pages: HashMap::new(),
    };
    let mut seen = HashSet::new();
    decoder.strict_segments(globals, true, &mut seen)?;
    decoder.strict_segments(data, false, &mut seen)?;
    if decoder.pages.len() != 1 {
        return Err(invalid("an embedded image must contain exactly one page"));
    }
    finish_document(decoder)
}

fn finish_document(mut decoder: BoundedDecoder) -> DecodeResult<DecodedDocument> {
    if decoder.pages.is_empty() {
        return Err(invalid("no decoded page"));
    }
    if decoder.pages.values().any(|page| !page.is_ended()) {
        return Err(invalid("page has no end-of-page segment"));
    }
    let mut page_entries = decoder.budget.vector(decoder.pages.len())?;
    page_entries.extend(decoder.pages);
    page_entries.sort_unstable_by_key(|(number, _)| *number);
    let mut pages = decoder.budget.vector(page_entries.len())?;
    for (number, page) in page_entries {
        let mut info = page.info.clone();
        info.height = page.current_height();
        let mut data = page.into_finalize();
        if info.width % 8 != 0 {
            let stride = (info.width as usize).div_ceil(8);
            for row in data.chunks_exact_mut(stride) {
                row[stride - 1] &= 0xff << (8 - info.width % 8);
            }
        }
        pages.push(DecodedPage {
            number,
            width: info.width,
            height: info.height,
            x_resolution: info.x_resolution,
            y_resolution: info.y_resolution,
            pixels: PagePixels::Bilevel { data },
        });
    }
    Ok(DecodedDocument { pages })
}

#[derive(Debug)]
struct SegmentBody<'a> {
    payload: &'a [u8],
    consumed: usize,
    actual_rows: Option<u32>,
}

fn segment_body<'a>(
    header: &Jbig2SegmentHeader,
    remaining: &'a [u8],
    budget: &mut DecodeBudget,
) -> DecodeResult<SegmentBody<'a>> {
    if header.data_length != u32::MAX {
        let length = header.data_length as usize;
        let payload = remaining
            .get(..length)
            .ok_or_else(|| invalid("truncated segment data"))?;
        return Ok(SegmentBody {
            payload,
            consumed: length,
            actual_rows: None,
        });
    }
    if header.segment_type != segment_types::IMMEDIATE_GENERIC_REGION {
        return Err(invalid(
            "indeterminate length is only valid for an immediate generic region",
        ));
    }
    let flags = *remaining
        .get(17)
        .ok_or_else(|| invalid("truncated indeterminate generic region header"))?;
    let is_mmr = flags & 1 != 0;
    let template = (flags >> 1) & 3;
    let is_extended = flags & 16 != 0;
    if flags & !31 != 0 || (is_mmr && flags != 1) || (is_extended && (is_mmr || template != 0)) {
        return Err(invalid("unsupported generic region flags"));
    }
    let adaptive_bytes = if is_mmr {
        0
    } else if is_extended {
        24
    } else if template == 0 {
        8
    } else {
        2
    };
    let coded_start = 18 + adaptive_bytes;
    if remaining.len() < coded_start {
        return Err(invalid("truncated indeterminate generic region header"));
    }
    let marker = if is_mmr { [0, 0] } else { [0xff, 0xac] };
    let Some(relative) = remaining[coded_start..]
        .windows(2)
        .position(|pair| pair == marker)
    else {
        budget.reserve(&[(LimitKind::Work, (remaining.len() - coded_start) as u64)])?;
        return Err(invalid("missing indeterminate generic region terminator"));
    };
    budget.reserve(&[(LimitKind::Work, relative as u64 + 1)])?;
    let marker_start = coded_start + relative;
    let consumed = marker_start
        .checked_add(6)
        .filter(|end| *end <= remaining.len())
        .ok_or_else(|| invalid("truncated indeterminate generic row count"))?;
    let actual_rows = u32::from_be_bytes(remaining[marker_start + 2..consumed].try_into().unwrap());
    let declared_rows = u32::from_be_bytes(remaining[4..8].try_into().unwrap());
    if actual_rows > declared_rows {
        return Err(invalid(
            "indeterminate generic row count exceeds declared height",
        ));
    }
    let payload_end = if is_mmr {
        marker_start
    } else {
        marker_start + 2
    };
    Ok(SegmentBody {
        payload: &remaining[..payload_end],
        consumed,
        actual_rows: Some(actual_rows),
    })
}

impl BoundedDecoder {
    fn random_access_segments(&mut self, data: &[u8]) -> DecodeResult<Option<u8>> {
        let mut header_pos = 0usize;
        let mut headers = Vec::new();
        let mut seen = HashSet::new();
        loop {
            if header_pos == data.len() {
                return Err(invalid("random-access file is missing end-of-file header"));
            }
            self.budget
                .reserve(&[(LimitKind::Segments, 1), (LimitKind::Work, 1)])?;
            self.budget.charge(4096)?;
            let parsed = header::parse_bounded(&data[header_pos..], &mut self.budget)?;
            let header = &parsed.header;
            header_pos = header_pos
                .checked_add(header.header_length)
                .filter(|end| *end <= data.len())
                .ok_or_else(|| invalid("truncated random-access segment header"))?;
            seen.try_reserve(1)
                .map_err(|_| DecodeError::AllocationFailed)?;
            if !seen.insert(header.segment_number) {
                return Err(invalid("duplicate segment number"));
            }
            for reference in &header.referred_to_segments {
                if *reference >= header.segment_number || !seen.contains(reference) {
                    return Err(invalid("missing or forward segment reference"));
                }
            }
            self.validate_segment_header(header, false)?;
            if header.data_length == u32::MAX {
                return Err(invalid(
                    "indeterminate segment length is invalid in random-access organization",
                ));
            }
            let is_end = header.segment_type == segment_types::END_OF_FILE;
            headers
                .try_reserve(1)
                .map_err(|_| DecodeError::AllocationFailed)?;
            headers.push(parsed);
            if is_end {
                break;
            }
        }

        let mut body_pos = header_pos;
        for parsed in &headers {
            let header = &parsed.header;
            let attached = self.prepare_deferred_segment(header);
            self.segments
                .try_reserve(1)
                .map_err(|_| DecodeError::AllocationFailed)?;
            for reference in &header.referred_to_segments {
                if !self.segments.contains_key(reference) {
                    return Err(invalid("missing or forward segment reference"));
                }
            }
            let length = header.data_length as usize;
            let end = body_pos
                .checked_add(length)
                .filter(|end| *end <= data.len())
                .ok_or_else(|| invalid("truncated random-access segment data"))?;
            self.strict_segment(header, &data[body_pos..end], None)?;
            self.apply_retention(header, &parsed.retention_flags, attached)?;
            body_pos = end;
        }
        if body_pos != data.len() {
            return Err(invalid("data follows random-access segment data parts"));
        }
        Ok(headers.last().map(|parsed| parsed.header.segment_type))
    }

    fn strict_segments(
        &mut self,
        data: &[u8],
        globals: bool,
        seen: &mut HashSet<u32>,
    ) -> DecodeResult<Option<u8>> {
        let mut pos = 0;
        let mut last = None;
        while pos < data.len() {
            self.budget
                .reserve(&[(LimitKind::Segments, 1), (LimitKind::Work, 1)])?;
            self.budget.charge(4096)?;
            let parsed = header::parse_bounded(&data[pos..], &mut self.budget)?;
            let header = parsed.header;
            // The per-header metadata charge above precedes all map growth.
            // Reserve fallibly so allocation failure does not abort the process.
            seen.try_reserve(1)
                .map_err(|_| DecodeError::AllocationFailed)?;
            self.segments
                .try_reserve(1)
                .map_err(|_| DecodeError::AllocationFailed)?;
            if !seen.insert(header.segment_number) {
                return Err(invalid("duplicate segment number"));
            }
            let attached = self.prepare_deferred_segment(&header);
            for reference in &header.referred_to_segments {
                if *reference >= header.segment_number || !self.segments.contains_key(reference) {
                    return Err(invalid("missing or forward segment reference"));
                }
            }
            self.validate_segment_header(&header, globals)?;
            let start = pos + header.header_length;
            let body = segment_body(&header, &data[start..], &mut self.budget)?;
            let end = start + body.consumed;
            if header.segment_type == segment_types::END_OF_FILE && end != data.len() {
                return Err(invalid("data follows the end-of-file segment"));
            }
            self.strict_segment(&header, body.payload, body.actual_rows)?;
            self.apply_retention(&header, &parsed.retention_flags, attached)?;
            pos = end;
            last = Some(header.segment_type);
        }
        Ok(last)
    }

    fn apply_retention(
        &mut self,
        header: &Jbig2SegmentHeader,
        retention_flags: &[bool],
        attached: bool,
    ) -> DecodeResult<()> {
        if retention_flags.len() != header.referred_to_segments.len() + 1 {
            return Err(invalid("inconsistent segment retention flags"));
        }
        for (reference, retained) in header
            .referred_to_segments
            .iter()
            .zip(&retention_flags[1..])
        {
            if !retained {
                self.segments.remove(reference);
                if attached && self.deferred_target == Some(*reference) {
                    self.deferred_target = None;
                }
            }
        }
        if header.flags & 0x80 != 0 {
            self.deferred_target = Some(header.segment_number);
        } else if !retention_flags[0] {
            self.segments.remove(&header.segment_number);
        }
        Ok(())
    }

    fn prepare_deferred_segment(&mut self, header: &Jbig2SegmentHeader) -> bool {
        let attached = self.deferred_target.is_some_and(|target| {
            header.segment_type == segment_types::EXTENSION
                && header.referred_to_segments.as_slice() == [target]
        });
        if !attached {
            if let Some(target) = self.deferred_target.take() {
                self.segments.remove(&target);
            }
        }
        attached
    }

    fn validate_segment_header(
        &mut self,
        header: &Jbig2SegmentHeader,
        globals: bool,
    ) -> DecodeResult<()> {
        let kind = header.segment_type;
        if !matches!(
            kind,
            0 | 4 | 6 | 7 | 16 | 20 | 22 | 23 | 36 | 38 | 39 | 40 | 42 | 43 | 48..=54 | 62
        ) {
            return Err(invalid("reserved segment type"));
        }
        let page = header.page_association;
        if kind == segment_types::PROFILES {
            if self.segment_header_count == 0 {
                if page != 0 {
                    return Err(invalid(
                        "global profiles segment must have page association 0",
                    ));
                }
                self.first_segment_is_profiles = true;
            } else if !self.first_segment_is_profiles || page == 0 {
                return Err(invalid(
                    "page profiles segment requires a preceding global profiles segment",
                ));
            }
            if page != 0 && self.page_profiles.contains_key(&page) {
                return Err(invalid("duplicate page profiles segment"));
            }
        } else if self.segment_header_count == 0 {
            self.first_segment_is_profiles = false;
        }
        self.segment_header_count = self
            .segment_header_count
            .checked_add(1)
            .ok_or_else(|| invalid("segment header count overflow"))?;
        if globals && page != 0 {
            return Err(invalid("global segment has nonzero page association"));
        }
        if (matches!(
            kind,
            4 | 6 | 7 | 20 | 22 | 23 | 36 | 38 | 39 | 40 | 42 | 43 | 48..=50
        ) && page == 0)
            || (kind == segment_types::END_OF_FILE && page != 0)
        {
            return Err(invalid("invalid segment page association"));
        }

        let mut table_count = 0usize;
        for reference in &header.referred_to_segments {
            let metadata = self
                .segment_metadata
                .get(reference)
                .ok_or_else(|| invalid("missing segment reference metadata"))?;
            if (page == 0 && metadata.page != 0)
                || (page != 0 && metadata.page != 0 && metadata.page != page)
            {
                return Err(invalid("segment reference belongs to a different page"));
            }
            if metadata.kind == segment_types::TABLES {
                table_count += 1;
            }
        }

        let reference_kinds_valid =
            match kind {
                0 => {
                    table_count <= 4
                        && header.referred_to_segments.iter().all(|reference| {
                            matches!(self.segment_metadata[reference].kind, 0 | 53)
                        })
                }
                4 | 6 | 7 => {
                    table_count <= 8
                        && header.referred_to_segments.iter().all(|reference| {
                            matches!(self.segment_metadata[reference].kind, 0 | 53)
                        })
                }
                20 | 22 | 23 => {
                    header.referred_to_segments.len() == 1
                        && self.segment_metadata[&header.referred_to_segments[0]].kind == 16
                }
                40 | 42 | 43 => {
                    header.referred_to_segments.is_empty()
                        || (header.referred_to_segments.len() == 1
                            && is_intermediate_region(
                                self.segment_metadata[&header.referred_to_segments[0]].kind,
                            ))
                }
                36 | 38 | 39 => header.referred_to_segments.is_empty(),
                62 => true,
                _ => header.referred_to_segments.is_empty(),
            };
        if !reference_kinds_valid {
            return Err(invalid("invalid segment reference type or count"));
        }

        if kind != segment_types::EXTENSION {
            for reference in &header.referred_to_segments {
                let metadata = self.segment_metadata.get_mut(reference).unwrap();
                if is_intermediate_region(metadata.kind) {
                    if metadata.used_by_non_extension {
                        return Err(invalid(
                            "intermediate region has multiple non-extension users",
                        ));
                    }
                    metadata.used_by_non_extension = true;
                }
            }
        }
        self.segment_metadata
            .try_reserve(1)
            .map_err(|_| DecodeError::AllocationFailed)?;
        self.segment_metadata.insert(
            header.segment_number,
            SegmentMetadata {
                kind,
                page,
                used_by_non_extension: false,
            },
        );
        Ok(())
    }

    fn strict_segment(
        &mut self,
        header: &Jbig2SegmentHeader,
        data: &[u8],
        actual_rows: Option<u32>,
    ) -> DecodeResult<()> {
        match header.segment_type {
            segment_types::TABLES => {
                let table = crate::parser::filter_impls::huffman_bounded::parse_custom(
                    data,
                    &mut self.budget,
                )?;
                self.segments
                    .insert(header.segment_number, DecodedSegment::HuffmanTable(table));
                Ok(())
            }
            segment_types::COLOUR_PALETTE => {
                if !header.referred_to_segments.is_empty() {
                    return Err(invalid(
                        "colour palette segment cannot refer to other segments",
                    ));
                }
                let palette = super::colour_palette::decode(data, &mut self.budget)?;
                self.segments.insert(
                    header.segment_number,
                    DecodedSegment::ColourPalette(palette),
                );
                Ok(())
            }
            segment_types::PROFILES => self.process_profiles(header.page_association, data),
            segment_types::PAGE_INFORMATION => {
                if data.len() != 19
                    || header.page_association == 0
                    || self.pages.contains_key(&header.page_association)
                {
                    return Err(invalid("invalid or duplicate page information"));
                }
                let width = u32::from_be_bytes(data[0..4].try_into().unwrap());
                let height = u32::from_be_bytes(data[4..8].try_into().unwrap());
                let flags = data[16];
                let stripe_field = u16::from_be_bytes([data[17], data[18]]);
                let is_striped = height == u32::MAX || stripe_field & 0x8000 != 0;
                let max_stripe_size = u32::from(stripe_field & 0x7fff);
                if flags & 0x20 != 0
                    || width == 0
                    || (height == u32::MAX && stripe_field & 0x8000 == 0)
                    || (is_striped && max_stripe_size == 0)
                    || (height == 0 && !is_striped)
                {
                    return Err(invalid("invalid page dimensions, flags, or stripe size"));
                }
                let initial_height = if height == u32::MAX {
                    max_stripe_size
                } else {
                    height
                };
                let budget = &mut self.budget;
                let size = u64::from(width).div_ceil(8) * u64::from(initial_height);
                let output = if height == u32::MAX { 0 } else { size };
                budget.reserve(&[(LimitKind::Pages, 1), (LimitKind::Output, output)])?;
                let info = PageInfo {
                    width,
                    height,
                    x_resolution: u32::from_be_bytes(data[8..12].try_into().unwrap()),
                    y_resolution: u32::from_be_bytes(data[12..16].try_into().unwrap()),
                    is_striped,
                    may_contain_color: flags & 0x80 != 0,
                    default_operator_override: flags & 0x40 != 0,
                    max_stripe_size,
                    default_pixel: (flags >> 2) & 1,
                    combination_operator: CombinationOperator::from_u8((flags >> 3) & 3).unwrap(),
                    is_lossless: flags & 1 != 0,
                };
                self.pages
                    .try_reserve(1)
                    .map_err(|_| DecodeError::AllocationFailed)?;
                self.pages.insert(
                    header.page_association,
                    PageBuffer::from_checked_bitmap(
                        info.clone(),
                        budget.allocate_bitmap(width, initial_height, info.default_pixel)?,
                    ),
                );
                self.segments
                    .insert(header.segment_number, DecodedSegment::PageInfo(info));
                Ok(())
            }
            segment_types::INTERMEDIATE_GENERIC_REGION
            | segment_types::IMMEDIATE_GENERIC_REGION
            | segment_types::IMMEDIATE_LOSSLESS_GENERIC_REGION => {
                self.check_region(header, data, actual_rows)?;
                self.process_generic_region(header, data, actual_rows)
            }
            segment_types::SYMBOL_DICTIONARY => self.process_symbol_dict(header, data),
            segment_types::PATTERN_DICTIONARY => self.process_pattern_dict(header, data),
            segment_types::INTERMEDIATE_HALFTONE_REGION
            | segment_types::IMMEDIATE_HALFTONE_REGION
            | segment_types::IMMEDIATE_LOSSLESS_HALFTONE_REGION => {
                self.check_region(header, data, None)?;
                self.process_halftone_region(header, data)
            }
            segment_types::INTERMEDIATE_TEXT_REGION
            | segment_types::IMMEDIATE_TEXT_REGION
            | segment_types::IMMEDIATE_LOSSLESS_TEXT_REGION => {
                self.check_region(header, data, None)?;
                self.process_text_region(header, data)
            }
            40 | 42 | 43 => {
                self.check_region(header, data, None)?;
                self.process_refinement_region(header, data)
            }
            segment_types::END_OF_PAGE | segment_types::END_OF_FILE => {
                if !data.is_empty()
                    || (header.segment_type == segment_types::END_OF_PAGE
                        && !self.pages.contains_key(&header.page_association))
                {
                    return Err(invalid("invalid end segment"));
                }
                if header.segment_type == segment_types::END_OF_PAGE {
                    let page = self.pages.get_mut(&header.page_association).unwrap();
                    if page.is_ended() {
                        return Err(invalid("duplicate end-of-page segment"));
                    }
                    if page.info.height == u32::MAX {
                        let last_y = page
                            .last_stripe_end()
                            .ok_or_else(|| invalid("unknown-height page has no end-of-stripe"))?;
                        if page.region_after_last_stripe() {
                            return Err(invalid("region follows the final end-of-stripe"));
                        }
                        let height = last_y
                            .checked_add(1)
                            .ok_or_else(|| invalid("striped page height overflow"))?;
                        page.trim_checked(height, &mut self.budget)?;
                    }
                    page.mark_ended();
                } else if self.pages.values().any(|page| !page.is_ended()) {
                    return Err(invalid("end-of-file precedes a page end marker"));
                }
                Ok(())
            }
            segment_types::END_OF_STRIPE => {
                if data.len() != 4 {
                    return Err(invalid("end-of-stripe segment must contain one row number"));
                }
                let y = u32::from_be_bytes(data.try_into().unwrap());
                let page = self
                    .pages
                    .get_mut(&header.page_association)
                    .ok_or_else(|| invalid("end-of-stripe refers to a missing page"))?;
                if page.is_ended() {
                    return Err(invalid("end-of-stripe follows end-of-page"));
                }
                if !page.info.is_striped {
                    return Err(invalid("end-of-stripe used on a non-striped page"));
                }
                let end_height = y
                    .checked_add(1)
                    .ok_or_else(|| invalid("striped page height overflow"))?;
                let previous_end_height = page
                    .last_stripe_end()
                    .and_then(|previous| previous.checked_add(1))
                    .unwrap_or(0);
                let stripe_height = end_height
                    .checked_sub(previous_end_height)
                    .ok_or_else(|| invalid("end-of-stripe rows are not increasing"))?;
                if stripe_height == 0 || stripe_height > page.info.max_stripe_size {
                    return Err(invalid("stripe exceeds declared maximum size"));
                }
                if page.info.height != u32::MAX && end_height > page.info.height {
                    return Err(invalid("end-of-stripe exceeds declared page height"));
                }
                if page.info.height == u32::MAX {
                    let additional =
                        u64::from(page.info.width).div_ceil(8) * u64::from(stripe_height);
                    self.budget.reserve(&[(LimitKind::Output, additional)])?;
                    page.grow_checked(end_height, &mut self.budget)?;
                }
                page.record_stripe_end(y);
                Ok(())
            }
            segment_types::EXTENSION => {
                self.process_extension(data)?;
                self.segments
                    .insert(header.segment_number, DecodedSegment::Extension);
                Ok(())
            }
            _ => Err(invalid("segment type has no strict bounded implementation")),
        }
    }

    fn process_profiles(&mut self, page: u32, data: &[u8]) -> DecodeResult<()> {
        let count_bytes: [u8; 4] = data
            .get(..4)
            .ok_or_else(|| invalid("truncated profiles segment"))?
            .try_into()
            .unwrap();
        let count = u32::from_be_bytes(count_bytes) as usize;
        let expected = count
            .checked_mul(4)
            .and_then(|bytes| bytes.checked_add(4))
            .ok_or_else(|| invalid("profiles segment length overflow"))?;
        if data.len() != expected {
            return Err(invalid("profiles count does not match segment length"));
        }
        let count_u64 = count as u64;
        let sort_work = count_u64
            .checked_mul(u64::from(
                usize::BITS - count.saturating_sub(1).leading_zeros(),
            ))
            .ok_or_else(|| invalid("profiles work count overflow"))?;
        let comparison_work = if page == 0 {
            0
        } else {
            count_u64
                .checked_add(
                    self.global_profiles
                        .as_ref()
                        .map_or(0, |items| items.len() as u64),
                )
                .ok_or_else(|| invalid("profiles comparison work overflow"))?
        };
        self.budget.reserve(&[
            (LimitKind::Allocation, count_u64.saturating_mul(4)),
            (
                LimitKind::Work,
                count_u64
                    .checked_add(1)
                    .and_then(|work| work.checked_add(count_u64))
                    .and_then(|work| work.checked_add(sort_work))
                    .and_then(|work| work.checked_add(comparison_work))
                    .ok_or_else(|| invalid("profiles work count overflow"))?,
            ),
        ])?;
        let mut profiles = Vec::new();
        profiles
            .try_reserve_exact(count)
            .map_err(|_| DecodeError::AllocationFailed)?;
        for bytes in data[4..].chunks_exact(4) {
            profiles.push(u32::from_be_bytes(bytes.try_into().unwrap()));
        }
        profiles.sort_unstable();
        profiles.dedup();
        if page == 0 {
            if self.global_profiles.is_some() {
                return Err(invalid("duplicate global profiles segment"));
            }
            self.global_profiles = Some(profiles);
        } else {
            let global = self
                .global_profiles
                .as_ref()
                .ok_or_else(|| invalid("page profiles have no global profiles list"))?;
            let mut page_profiles = profiles.iter().copied().peekable();
            for profile in global {
                while page_profiles
                    .peek()
                    .is_some_and(|page_profile| page_profile < profile)
                {
                    page_profiles.next();
                }
                if page_profiles.peek() != Some(&profile) {
                    return Err(invalid("page profiles do not include global profiles"));
                }
            }
            self.page_profiles
                .try_reserve(1)
                .map_err(|_| DecodeError::AllocationFailed)?;
            self.page_profiles.insert(page, profiles);
        }
        Ok(())
    }

    fn process_extension(&mut self, data: &[u8]) -> DecodeResult<()> {
        let extension_type = u32::from_be_bytes(
            data.get(..4)
                .ok_or_else(|| invalid("truncated extension header"))?
                .try_into()
                .unwrap(),
        );
        self.budget
            .reserve(&[(LimitKind::Work, data.len() as u64)])?;
        let necessary = extension_type & 0x8000_0000 != 0;
        let reserved = extension_type & 0x2000_0000 != 0;
        if necessary && !reserved {
            return Err(invalid(
                "necessary extension does not set the reserved extension bit",
            ));
        }
        let payload = &data[4..];
        match extension_type {
            0x2000_0000 => {
                if payload.last() != Some(&0)
                    || payload.iter().filter(|byte| **byte == 0).count() % 2 != 1
                {
                    return Err(invalid("invalid single-byte comment termination"));
                }
            }
            0x2000_0002 => {
                if payload.len() < 2
                    || payload.len() % 2 != 0
                    || payload[payload.len() - 2..] != [0, 0]
                    || payload
                        .chunks_exact(2)
                        .filter(|unit| *unit == [0, 0])
                        .count()
                        % 2
                        != 1
                {
                    return Err(invalid("invalid multi-byte comment termination"));
                }
            }
            _ if necessary => return Err(DecodeError::UnknownNecessaryExtension(extension_type)),
            _ => {}
        }
        Ok(())
    }

    fn check_region(
        &mut self,
        header: &Jbig2SegmentHeader,
        data: &[u8],
        actual_rows: Option<u32>,
    ) -> DecodeResult<()> {
        let mut info = RegionSegmentInfo::from_bytes(data)?;
        if let Some(rows) = actual_rows {
            info.height = rows;
        }
        if data[16] & !7 != 0 || data[16] & 7 > 4 {
            return Err(invalid("invalid region combination operator"));
        }
        if matches!(header.segment_type, 6 | 7 | 22 | 23 | 38 | 39 | 42 | 43)
            && !self.pages.contains_key(&header.page_association)
        {
            return Err(invalid("region has no associated page"));
        }
        if matches!(header.segment_type, 6 | 7 | 22 | 23 | 38 | 39 | 42 | 43)
            && self.pages[&header.page_association].is_ended()
        {
            return Err(invalid("region follows end-of-page"));
        }
        if info.height != 0 {
            self.budget.pixels(info.width, info.height)?;
        }
        Ok(())
    }
}

fn is_intermediate_region(kind: u8) -> bool {
    matches!(kind, 4 | 20 | 36 | 40)
}

#[cfg(test)]
#[path = "bounded/tests.rs"]
mod tests;
