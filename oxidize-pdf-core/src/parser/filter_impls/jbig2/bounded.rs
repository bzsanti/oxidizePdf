//! Checked embedded and standalone driver. Legacy recovery is never used here.
use super::*;
use crate::parser::filter_impls::decode_budget::DecodeBudget;
use crate::parser::filter_impls::jbig2::contracts::DecodeResult;
mod colour;
mod regions;

struct BoundedDecoder {
    budget: DecodeBudget,
    allow_extended_generic: bool,
    allow_colour: bool,
    segments: HashMap<u32, DecodedSegment>,
    segment_metadata: HashMap<u32, SegmentMetadata>,
    deferred_target: Option<u32>,
    segment_header_count: u64,
    first_segment_is_profiles: bool,
    global_profiles: Option<Vec<u32>>,
    page_profiles: HashMap<u32, Vec<u32>>,
    pages: HashMap<u32, PageBuffer>,
    coloured_regions: HashMap<u32, Vec<colour::ColourLayer>>,
}

#[derive(Clone, Copy)]
struct SegmentMetadata {
    kind: u8,
    page: u32,
    used_by_non_extension: bool,
    generic_coding: Option<GenericCoding>,
    refinement_template: Option<u8>,
    halftone_skip: bool,
    numerical_huffman: Option<bool>,
    multiple_refinement_instances: bool,
}

#[derive(Clone, Copy)]
struct GenericCoding {
    mmr: bool,
    template: Template,
    extended: bool,
    outside_profile_eight_at: bool,
}

fn profile_allows_generic(profiles: &[u32], coding: GenericCoding) -> bool {
    profiles.iter().all(|profile| match profile {
        2 => !coding.mmr && !coding.extended,
        3 | 6 => !coding.mmr && coding.template != Template::Template0 && !coding.extended,
        4 | 5 | 7 => coding.mmr,
        8 => !coding.mmr && coding.template == Template::Template0 && coding.extended,
        _ => true,
    })
}

fn profile_forbids_refinement(profiles: &[u32]) -> bool {
    profiles.iter().any(|profile| matches!(profile, 5 | 7 | 8))
}

fn profile_requires_ten_pixel_refinement(profiles: &[u32]) -> bool {
    profiles.iter().any(|profile| matches!(profile, 3 | 4 | 6))
}

fn profile_forbids_halftone_skip(profiles: &[u32]) -> bool {
    profiles.iter().any(|profile| matches!(profile, 3..=8))
}

fn profile_forbids_nongeneric_kind(profiles: &[u32], kind: u8) -> bool {
    matches!(kind, 0 | 4 | 6 | 7 | 16 | 20 | 22 | 23 | 53) && profiles.contains(&8)
}

fn profile_forbids_intermediate(profiles: &[u32]) -> bool {
    profiles.iter().any(|profile| matches!(profile, 6 | 7))
}

fn profile_requires_single_refinement_instance(profiles: &[u32]) -> bool {
    profiles.iter().any(|profile| matches!(profile, 6 | 7))
}

fn profile_numerical_error(profiles: &[u32], huffman: bool) -> Option<&'static str> {
    if huffman
        && profiles
            .iter()
            .any(|profile| matches!(profile, 2 | 3 | 6 | 8))
    {
        Some("profile requires arithmetic numerical data")
    } else if !huffman && profiles.iter().any(|profile| matches!(profile, 4 | 5 | 7)) {
        Some("profile requires Huffman numerical data")
    } else {
        None
    }
}

use crate::parser::filter_impls::decode_budget::invalid;
use std::collections::HashSet;

fn decode_pdf_internal(
    data: &[u8],
    globals: &[u8],
    max_bytes: usize,
    budget: DecodeBudget,
) -> DecodeResult<Vec<u8>> {
    let document = decode_embedded_with_budget(data, &globals, budget, true)?;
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
    decode_embedded_with_limits(data, globals, limits, false)
}

pub(crate) fn decode_pdf_native(
    data: &[u8],
    globals: &[u8],
    limits: DecodeLimits,
) -> DecodeResult<DecodedDocument> {
    decode_embedded_with_limits(data, globals, limits, true)
}

fn decode_embedded_with_limits(
    data: &[u8],
    globals: &[u8],
    limits: DecodeLimits,
    pdf_mode: bool,
) -> DecodeResult<DecodedDocument> {
    let input = data
        .len()
        .checked_add(globals.len())
        .ok_or(DecodeError::ResourceLimit {
            resource: LimitKind::Input,
            limit: limits.max_input_bytes,
        })?;
    let budget = DecodeBudget::configured(limits, input)?;
    decode_embedded_with_budget(data, globals, budget, pdf_mode)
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
        allow_extended_generic: flags & 4 != 0,
        allow_colour: flags & 8 != 0,
        segments: HashMap::new(),
        segment_metadata: HashMap::new(),
        deferred_target: None,
        segment_header_count: 0,
        first_segment_is_profiles: false,
        global_profiles: None,
        page_profiles: HashMap::new(),
        pages: HashMap::new(),
        coloured_regions: HashMap::new(),
    };
    let last = if sequential {
        decoder.strict_segments_in_order(&data[offset..], false, &mut HashSet::new(), true)?
    } else {
        decoder.random_access_segments(&data[offset..])?
    };
    if last != Some(segment_types::END_OF_FILE) {
        return Err(invalid("standalone file is missing end-of-file segment"));
    }
    if count.is_some_and(|count| count as usize != decoder.pages.len()) {
        return Err(invalid("file page count does not match decoded pages"));
    }
    if !decoder.pages.contains_key(&1) {
        return Err(invalid("standalone JBIG2 file has no page 1"));
    }
    finish_document(decoder, false)
}

fn decode_embedded_with_budget(
    data: &[u8],
    globals: &[u8],
    budget: DecodeBudget,
    pdf_mode: bool,
) -> DecodeResult<DecodedDocument> {
    let mut decoder = BoundedDecoder {
        budget,
        allow_extended_generic: true,
        allow_colour: true,
        segments: HashMap::new(),
        segment_metadata: HashMap::new(),
        deferred_target: None,
        segment_header_count: 0,
        first_segment_is_profiles: false,
        global_profiles: None,
        page_profiles: HashMap::new(),
        pages: HashMap::new(),
        coloured_regions: HashMap::new(),
    };
    let mut seen = HashSet::new();
    decoder.strict_embedded_segments(globals, true, &mut seen, pdf_mode)?;
    decoder.strict_embedded_segments(data, false, &mut seen, pdf_mode)?;
    if decoder.pages.len() != 1 {
        return Err(invalid("an embedded image must contain exactly one page"));
    }
    finish_document(decoder, pdf_mode)
}

fn close_page(page: &mut PageBuffer, budget: &mut DecodeBudget) -> DecodeResult<()> {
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
        page.trim_checked(height, budget)?;
    }
    page.mark_ended();
    Ok(())
}

fn finish_document(mut decoder: BoundedDecoder, pdf_mode: bool) -> DecodeResult<DecodedDocument> {
    if decoder.pages.is_empty() {
        return Err(invalid("no decoded page"));
    }
    if pdf_mode {
        for page_number in decoder.pages.keys() {
            decoder.ensure_no_unused_auxiliary_buffers(*page_number)?;
        }
        for page in decoder.pages.values_mut() {
            close_page(page, &mut decoder.budget)?;
        }
    } else if decoder.pages.values().any(|page| !page.is_ended()) {
        return Err(invalid("page has no end-of-page segment"));
    }
    for (number, page) in &decoder.pages {
        let global = decoder.global_profiles.as_deref().unwrap_or(&[]);
        let local = decoder
            .page_profiles
            .get(number)
            .map_or(&[][..], Vec::as_slice);
        let work = global
            .len()
            .checked_add(local.len())
            .ok_or_else(|| invalid("profile validation work overflow"))?;
        decoder.budget.reserve(&[(LimitKind::Work, work as u64)])?;
        let mut requires_two_stripes = false;
        let mut forbids_mixed_stripe = false;
        for profile in global.iter().chain(local) {
            requires_two_stripes |= matches!(profile, 6..=8);
            forbids_mixed_stripe |= matches!(profile, 6 | 7);
        }
        if requires_two_stripes {
            let has_two_stripes = page.info.is_striped
                && (page.stripe_count() >= 2
                    || (page.stripe_count() == 1
                        && page.info.height != u32::MAX
                        && page
                            .last_stripe_end()
                            .is_some_and(|last| last < page.info.height.saturating_sub(1))));
            if !has_two_stripes {
                return Err(invalid("profile requires at least two stripes"));
            }
        }
        if forbids_mixed_stripe && page.has_mixed_text_and_other_stripe() {
            return Err(invalid(
                "profile forbids text with generic or halftone in one stripe",
            ));
        }
    }
    let count = decoder.pages.len();
    let sort_work = (count as u64)
        .checked_mul(u64::from(
            usize::BITS - count.saturating_sub(1).leading_zeros(),
        ))
        .ok_or_else(|| invalid("page sort work overflow"))?;
    decoder.budget.reserve(&[(LimitKind::Work, sort_work)])?;
    let mut page_entries = decoder.budget.vector(decoder.pages.len())?;
    page_entries.extend(decoder.pages);
    page_entries.sort_unstable_by_key(|(number, _)| *number);
    let mut pages = decoder.budget.vector(page_entries.len())?;
    for (number, page) in page_entries {
        let mut info = page.info.clone();
        info.height = page.current_height();
        if info.may_contain_color {
            let layers = decoder.coloured_regions.remove(&number).unwrap_or_default();
            if page.has_composed_regions() && layers.is_empty() {
                return Err(invalid("colour page region composition is not implemented"));
            }
            let pixels = colour::render(layers, info.width, info.height, &mut decoder.budget)?;
            pages.push(DecodedPage {
                number,
                width: info.width,
                height: info.height,
                x_resolution: info.x_resolution,
                y_resolution: info.y_resolution,
                pixels,
            });
            continue;
        }
        let mut data = page.into_finalize();
        if info.width % 8 != 0 {
            let stride = (info.width as usize).div_ceil(8);
            decoder
                .budget
                .reserve(&[(LimitKind::Work, (data.len() / stride) as u64)])?;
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
    if remaining.get(16).is_some_and(|flags| flags & 8 != 0) {
        return Err(invalid(
            "indeterminate colour region has no foreground ID boundary",
        ));
    }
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
    fn validate_refinement_template(
        &mut self,
        header: &Jbig2SegmentHeader,
        template: u8,
    ) -> DecodeResult<()> {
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
        if template == 0
            && (profile_requires_ten_pixel_refinement(global)
                || profile_requires_ten_pixel_refinement(local))
        {
            return Err(invalid("profile requires 10-pixel refinement template"));
        }
        self.segment_metadata
            .get_mut(&header.segment_number)
            .ok_or_else(|| invalid("missing refinement segment metadata"))?
            .refinement_template = Some(template);
        Ok(())
    }

    fn validate_generic_procedure(
        &mut self,
        header: &Jbig2SegmentHeader,
        coding: GenericCoding,
    ) -> DecodeResult<()> {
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
        self.segment_metadata
            .get_mut(&header.segment_number)
            .ok_or_else(|| invalid("missing generic procedure metadata"))?
            .generic_coding = Some(coding);
        Ok(())
    }

    fn validate_numerical_coding(
        &mut self,
        header: &Jbig2SegmentHeader,
        huffman: bool,
    ) -> DecodeResult<()> {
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
        if let Some(message) = profile_numerical_error(global, huffman)
            .or_else(|| profile_numerical_error(local, huffman))
        {
            return Err(invalid(message));
        }
        self.segment_metadata
            .get_mut(&header.segment_number)
            .ok_or_else(|| invalid("missing segment metadata"))?
            .numerical_huffman = Some(huffman);
        Ok(())
    }

    fn ensure_no_unused_auxiliary_buffers(&self, page_number: u32) -> DecodeResult<()> {
        // This scan runs once per page. Reserve its full traversal before
        // examining metadata so many pages cannot evade the shared Work cap.
        let mut budget = self.budget.clone();
        budget.reserve(&[(LimitKind::Work, self.segment_metadata.len() as u64)])?;
        if self.segment_metadata.values().any(|segment| {
            segment.page == page_number
                && is_intermediate_region(segment.kind)
                && !segment.used_by_non_extension
        }) {
            return Err(invalid("page ends with an unused auxiliary buffer"));
        }
        Ok(())
    }

    fn strict_embedded_segments(
        &mut self,
        data: &[u8],
        globals: bool,
        seen: &mut HashSet<u32>,
        pdf_mode: bool,
    ) -> DecodeResult<Option<u8>> {
        let mut pos = 0;
        let mut pending = Vec::new();
        while pos < data.len() {
            self.budget
                .reserve(&[(LimitKind::Segments, 1), (LimitKind::Work, 1)])?;
            self.budget.charge(4096)?;
            let parsed = header::parse_bounded(&data[pos..], &mut self.budget)?;
            let number = parsed.header.segment_number;
            seen.try_reserve(1)
                .map_err(|_| DecodeError::AllocationFailed)?;
            if !seen.insert(number) {
                return Err(invalid("duplicate segment number"));
            }
            let start = pos
                .checked_add(parsed.header.header_length)
                .ok_or_else(|| invalid("segment header offset overflow"))?;
            let remaining = data
                .get(start..)
                .ok_or_else(|| invalid("truncated segment header"))?;
            let body = segment_body(&parsed.header, remaining, &mut self.budget)?;
            pos = start
                .checked_add(body.consumed)
                .ok_or_else(|| invalid("segment data offset overflow"))?;
            pending
                .try_reserve(1)
                .map_err(|_| DecodeError::AllocationFailed)?;
            pending.push((parsed, body.payload, body.actual_rows));
        }
        let count = pending.len() as u64;
        let sort_work = count
            .checked_mul(u64::from(
                usize::BITS - pending.len().saturating_sub(1).leading_zeros(),
            ))
            .ok_or_else(|| invalid("segment sort work overflow"))?;
        self.budget.reserve(&[(LimitKind::Work, sort_work)])?;
        pending.sort_unstable_by_key(|(parsed, _, _)| parsed.header.segment_number);
        let last_index = pending.len().saturating_sub(1);
        let mut last = None;
        for (index, (parsed, body, actual_rows)) in pending.into_iter().enumerate() {
            let header = &parsed.header;
            if pdf_mode
                && matches!(
                    header.segment_type,
                    segment_types::END_OF_PAGE | segment_types::END_OF_FILE
                )
            {
                return Err(invalid("PDF JBIG2 stream contains an end marker"));
            }
            if pdf_mode && !globals && header.page_association == 0 {
                return Err(invalid("global segment is outside JBIG2Globals"));
            }
            if header.segment_type == segment_types::END_OF_FILE && index != last_index {
                return Err(invalid("segment follows end-of-file"));
            }
            let attached = self.prepare_deferred_segment(header);
            self.segments
                .try_reserve(1)
                .map_err(|_| DecodeError::AllocationFailed)?;
            self.budget
                .reserve(&[(LimitKind::Work, header.referred_to_segments.len() as u64)])?;
            for reference in &header.referred_to_segments {
                if *reference >= header.segment_number || !self.segments.contains_key(reference) {
                    return Err(invalid("missing or forward segment reference"));
                }
            }
            self.validate_segment_header(header, globals)?;
            self.strict_segment(header, body, actual_rows)?;
            self.apply_retention(header, &parsed.retention_flags, attached)?;
            last = Some(header.segment_type);
        }
        Ok(last)
    }

    fn random_access_segments(&mut self, data: &[u8]) -> DecodeResult<Option<u8>> {
        let mut header_pos = 0usize;
        let mut headers = Vec::new();
        let mut seen = HashSet::new();
        let mut previous_number = None;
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
            if previous_number.is_some_and(|previous| header.segment_number < previous) {
                return Err(invalid("segment numbers are not increasing"));
            }
            previous_number = Some(header.segment_number);
            self.budget
                .reserve(&[(LimitKind::Work, header.referred_to_segments.len() as u64)])?;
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
            self.budget
                .reserve(&[(LimitKind::Work, header.referred_to_segments.len() as u64)])?;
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

    #[cfg(test)]
    fn strict_segments(
        &mut self,
        data: &[u8],
        globals: bool,
        seen: &mut HashSet<u32>,
    ) -> DecodeResult<Option<u8>> {
        self.strict_segments_in_order(data, globals, seen, false)
    }

    fn strict_segments_in_order(
        &mut self,
        data: &[u8],
        globals: bool,
        seen: &mut HashSet<u32>,
        enforce_order: bool,
    ) -> DecodeResult<Option<u8>> {
        let mut pos = 0;
        let mut last = None;
        let mut previous_number = None;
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
            if enforce_order
                && previous_number.is_some_and(|previous| header.segment_number < previous)
            {
                return Err(invalid("segment numbers are not increasing"));
            }
            previous_number = Some(header.segment_number);
            let attached = self.prepare_deferred_segment(&header);
            self.budget
                .reserve(&[(LimitKind::Work, header.referred_to_segments.len() as u64)])?;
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
        // Parsing charged the input flags; applying them traverses the
        // references again and checks the current segment's own flag.
        self.budget
            .reserve(&[(LimitKind::Work, retention_flags.len() as u64)])?;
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
        if is_intermediate_region(kind) {
            let global = self.global_profiles.as_deref().unwrap_or(&[]);
            let local = self.page_profiles.get(&page).map_or(&[][..], Vec::as_slice);
            let work = global
                .len()
                .checked_add(local.len())
                .ok_or_else(|| invalid("profile validation work overflow"))?;
            self.budget.reserve(&[(LimitKind::Work, work as u64)])?;
            if profile_forbids_intermediate(global) || profile_forbids_intermediate(local) {
                return Err(invalid("profile requires immediate regions"));
            }
        }
        if matches!(kind, 0 | 4 | 6 | 7 | 16 | 20 | 22 | 23 | 53) {
            let global = self.global_profiles.as_deref().unwrap_or(&[]);
            let local = self.page_profiles.get(&page).map_or(&[][..], Vec::as_slice);
            let work = global
                .len()
                .checked_add(local.len())
                .ok_or_else(|| invalid("profile validation work overflow"))?;
            self.budget.reserve(&[(LimitKind::Work, work as u64)])?;
            if profile_forbids_nongeneric_kind(global, kind)
                || profile_forbids_nongeneric_kind(local, kind)
            {
                return Err(invalid("profile requires generic-only coding"));
            }
        }
        if matches!(kind, 40 | 42 | 43) {
            let global = self.global_profiles.as_deref().unwrap_or(&[]);
            let local = self.page_profiles.get(&page).map_or(&[][..], Vec::as_slice);
            let work = global
                .len()
                .checked_add(local.len())
                .ok_or_else(|| invalid("profile validation work overflow"))?;
            self.budget.reserve(&[(LimitKind::Work, work as u64)])?;
            if profile_forbids_refinement(global) || profile_forbids_refinement(local) {
                return Err(invalid("profile forbids refinement region"));
            }
        }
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

        // Reference metadata is checked for page association, then for kind,
        // then marked as used by a non-extension segment. Reserve each pass
        // before any reference metadata can be mutated.
        let references = header.referred_to_segments.len() as u64;
        let kind_scan = match kind {
            0 | 4 | 6 | 7 | 36 | 38 | 39 => references,
            20 | 22 | 23 | 40 | 42 | 43 => u64::from(references == 1),
            _ => 0,
        };
        let use_scan = if kind == segment_types::EXTENSION {
            0
        } else {
            references
        };
        let work = references
            .checked_add(kind_scan)
            .and_then(|work| work.checked_add(use_scan))
            .ok_or(DecodeError::AllocationFailed)?;
        self.budget.reserve(&[(LimitKind::Work, work)])?;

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

        let reference_kinds_valid = match kind {
            0 => {
                table_count <= 4
                    && header
                        .referred_to_segments
                        .iter()
                        .all(|reference| matches!(self.segment_metadata[reference].kind, 0 | 53))
            }
            4 | 6 | 7 => {
                table_count <= 8
                    && header.referred_to_segments.iter().all(|reference| {
                        matches!(self.segment_metadata[reference].kind, 0 | 53 | 54)
                    })
            }
            20 | 22 | 23 => {
                header.referred_to_segments.len() == 1
                    && self.segment_metadata[&header.referred_to_segments[0]].kind == 16
            }
            40 => {
                header.referred_to_segments.len() == 1
                    && is_intermediate_region(
                        self.segment_metadata[&header.referred_to_segments[0]].kind,
                    )
            }
            42 | 43 => {
                header.referred_to_segments.is_empty()
                    || (header.referred_to_segments.len() == 1
                        && is_intermediate_region(
                            self.segment_metadata[&header.referred_to_segments[0]].kind,
                        ))
            }
            36 | 38 | 39 => header.referred_to_segments.iter().all(|reference| {
                self.segment_metadata[reference].kind == segment_types::COLOUR_PALETTE
            }),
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
                generic_coding: None,
                refinement_template: None,
                halftone_skip: false,
                numerical_huffman: None,
                multiple_refinement_instances: false,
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
        if header.page_association != 0
            && header.segment_type != segment_types::PAGE_INFORMATION
            && !self.pages.contains_key(&header.page_association)
        {
            return Err(invalid("page-associated segment precedes page information"));
        }
        if header.page_association != 0
            && header.segment_type != segment_types::END_OF_PAGE
            && self
                .pages
                .get(&header.page_association)
                .is_some_and(PageBuffer::is_ended)
        {
            return Err(invalid("segment follows end-of-page"));
        }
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
                if width == 0 || (height == u32::MAX && stripe_field & 0x8000 == 0) || height == 0 {
                    return Err(invalid("invalid page dimensions, flags, or stripe size"));
                }
                let initial_height = if height == u32::MAX {
                    // The maximum is a bound on stripes, not a request to
                    // allocate that many rows before their extent is known.
                    1
                } else {
                    height
                };
                let budget = &mut self.budget;
                let size = u64::from(width).div_ceil(8) * u64::from(initial_height);
                let output = if height == u32::MAX {
                    0
                } else if flags & 0x80 != 0 {
                    u64::from(width)
                        .checked_mul(u64::from(height))
                        .and_then(|pixels| pixels.checked_mul(5))
                        .ok_or_else(|| invalid("colour page output size overflows"))?
                } else {
                    size
                };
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
                        flags & 0x02 != 0,
                        flags & 0x20 != 0,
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
                    self.ensure_no_unused_auxiliary_buffers(header.page_association)?;
                    let page = self.pages.get_mut(&header.page_association).unwrap();
                    close_page(page, &mut self.budget)?;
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
                // T.88 §7.4.8.6 measures a stripe by the distance between
                // end-row coordinates, using row zero for the first stripe.
                let previous_end_row = page.last_stripe_end().unwrap_or(0);
                let stripe_size = y
                    .checked_sub(previous_end_row)
                    .ok_or_else(|| invalid("end-of-stripe rows are not increasing"))?;
                if (page.last_stripe_end().is_some() && stripe_size == 0)
                    || stripe_size > page.info.max_stripe_size
                {
                    return Err(invalid("stripe exceeds declared maximum size"));
                }
                if page.info.height != u32::MAX && end_height > page.info.height {
                    return Err(invalid("end-of-stripe exceeds declared page height"));
                }
                if page
                    .current_stripe_region_bottom()
                    .is_some_and(|bottom| bottom > end_height)
                {
                    return Err(invalid("end-of-stripe closes before region bottom"));
                }
                if page.info.height == u32::MAX {
                    page.reserve_output_height(end_height, &mut self.budget)?;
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
        if page == 0 && self.global_profiles.is_some() {
            return Err(invalid("duplicate global profiles segment"));
        }
        if page != 0 && self.page_profiles.contains_key(&page) {
            return Err(invalid("duplicate page profiles segment"));
        }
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
        if profiles.iter().any(|profile| matches!(profile, 2..=8)) {
            let work = (self.segment_metadata.len() as u64)
                .checked_mul(profiles.len() as u64 + 1)
                .ok_or_else(|| invalid("profile validation work overflow"))?;
            self.budget.reserve(&[(LimitKind::Work, work)])?;
            for metadata in self.segment_metadata.values() {
                if page != 0 && metadata.page != page {
                    continue;
                }
                if is_intermediate_region(metadata.kind) && profile_forbids_intermediate(&profiles)
                {
                    return Err(invalid("profile requires immediate regions"));
                }
                if profile_forbids_nongeneric_kind(&profiles, metadata.kind) {
                    return Err(invalid("profile requires generic-only coding"));
                }
                if matches!(metadata.kind, 40 | 42 | 43) && profile_forbids_refinement(&profiles) {
                    return Err(invalid("profile forbids refinement region"));
                }
                if let Some(template) = metadata.refinement_template {
                    if template == 0 && profile_requires_ten_pixel_refinement(&profiles) {
                        return Err(invalid("profile requires 10-pixel refinement template"));
                    }
                }
                if metadata
                    .generic_coding
                    .is_some_and(|coding| !profile_allows_generic(&profiles, coding))
                {
                    return Err(invalid("profile forbids generic coding"));
                }
                if metadata
                    .generic_coding
                    .is_some_and(|coding| coding.outside_profile_eight_at && profiles.contains(&8))
                {
                    return Err(invalid("profile forbids generic AT location"));
                }
                if metadata.halftone_skip && profile_forbids_halftone_skip(&profiles) {
                    return Err(invalid("profile forbids halftone skip"));
                }
                if let Some(huffman) = metadata.numerical_huffman {
                    if let Some(message) = profile_numerical_error(&profiles, huffman) {
                        return Err(invalid(message));
                    }
                }
                if metadata.multiple_refinement_instances
                    && profile_requires_single_refinement_instance(&profiles)
                {
                    return Err(invalid("profile requires one refinement instance"));
                }
            }
        }
        if page == 0 {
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
        // Bits 31 and 30 describe necessity and dependency; they do not
        // change the registered extension format in the lower 30 bits.
        match extension_type & 0x3fff_ffff {
            0x2000_0000 => {
                if payload.last() != Some(&0)
                    || (payload.len() != 1 && !payload.ends_with(&[0, 0]))
                    || payload.iter().filter(|byte| **byte == 0).count() % 2 != 1
                {
                    return Err(invalid("invalid single-byte comment termination"));
                }
            }
            0x2000_0002 => {
                if payload.len() < 2
                    || payload.len() % 2 != 0
                    || payload[payload.len() - 2..] != [0, 0]
                    || (payload.len() != 2 && !payload.ends_with(&[0, 0, 0, 0]))
                    || payload
                        .chunks_exact(2)
                        .filter(|unit| *unit == [0, 0])
                        .count()
                        % 2
                        != 1
                {
                    return Err(invalid("invalid multi-byte comment termination"));
                }
                if payload
                    .chunks_exact(2)
                    .any(|unit| (0xd8..=0xdf).contains(&unit[0]))
                {
                    return Err(invalid("multi-byte comment contains a non-UCS-2 code unit"));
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
        let colour_extended = data[16] & 8 != 0;
        if data[16] & !15 != 0 || data[16] & 7 > 4 {
            return Err(invalid("invalid region combination operator"));
        }
        if colour_extended {
            if !matches!(header.segment_type, 4 | 6 | 7 | 36 | 38 | 39) {
                return Err(invalid(
                    "colour extension for this region type is not implemented",
                ));
            }
            if info.combination_operator != CombinationOperator::Replace {
                return Err(invalid("colour region requires REPLACE operator"));
            }
            if !self.allow_colour {
                return Err(invalid(
                    "colour extension is not declared in the JBIG2 file header",
                ));
            }
            if !self
                .pages
                .get(&header.page_association)
                .is_some_and(|page| page.info.may_contain_color)
            {
                return Err(invalid("colour region requires page colour capability"));
            }
        }
        if is_intermediate_region(header.segment_type)
            && self
                .pages
                .get(&header.page_association)
                .is_some_and(|page| !page.may_use_auxiliary_buffers())
        {
            return Err(invalid("page does not permit auxiliary buffers"));
        }
        if matches!(header.segment_type, 40 | 42 | 43)
            && self
                .pages
                .get(&header.page_association)
                .is_some_and(|page| !page.may_contain_refinements())
        {
            return Err(invalid("page does not permit refinement regions"));
        }
        if matches!(header.segment_type, 4 | 6 | 7 | 20 | 22 | 23 | 36 | 38 | 39)
            && self
                .pages
                .get(&header.page_association)
                .is_some_and(|page| {
                    !page.info.default_operator_override
                        && info.combination_operator != page.info.combination_operator
                })
        {
            return Err(invalid("region operator differs from page default"));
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
