use oxidize_pdf::parser::filter_impls::jbig2::{
    ColorSpace, ComponentSamples, DecodedDocument, DecodedPage, PagePixels, PaletteColor,
};

#[test]
fn owned_pages_preserve_order_precision_color_and_transparency() {
    let samples = [0x1234_5678, u32::MAX, 7];
    let document = DecodedDocument {
        pages: vec![
            DecodedPage {
                number: 3,
                width: 1,
                height: 1,
                x_resolution: 300,
                y_resolution: 600,
                pixels: PagePixels::Color {
                    palette: vec![PaletteColor {
                        color_space: ColorSpace::AdobeRgb,
                        samples: ComponentSamples::U32(samples),
                    }],
                    indices: vec![0],
                    coverage: vec![false],
                },
            },
            DecodedPage {
                number: 7,
                width: 8,
                height: 1,
                x_resolution: 0,
                y_resolution: 0,
                pixels: PagePixels::Bilevel { data: vec![0xa5] },
            },
        ],
    };
    assert_eq!(
        document.pages.iter().map(|p| p.number).collect::<Vec<_>>(),
        [3, 7]
    );
    let PagePixels::Color {
        palette,
        indices,
        coverage,
    } = &document.pages[0].pixels
    else {
        panic!("color precision must not be reduced to bilevel");
    };
    assert_eq!(palette[0].color_space, ColorSpace::AdobeRgb);
    assert_eq!(indices, &[0]);
    assert_eq!(
        palette[0].samples,
        ComponentSamples::U32([0x1234_5678, u32::MAX, 7])
    );
    assert_eq!(coverage, &[false]);
}

fn blank_page(width: u32, height: u32) -> Vec<u8> {
    let mut data = vec![0, 0, 0, 1, 48, 0, 1, 0, 0, 0, 19];
    for value in [width, height, 300, 600] {
        data.extend_from_slice(&value.to_be_bytes());
    }
    data.extend_from_slice(&[0, 0, 0]);
    // Every valid page stream closes its page before end-of-file or stream end.
    data.extend([255, 255, 255, 254, 49, 0, 1, 0, 0, 0, 0]);
    data
}

#[test]
fn public_decode_applies_each_resource_limit_and_returns_owned_pixels() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, LimitKind,
    };
    let data = blank_page(8, 2);
    let exact = DecodeLimits {
        max_input_bytes: data.len() as u64,
        max_output_bytes: 2,
        ..DecodeLimits::default()
    };
    let document = decode_embedded(&data, &[], exact).unwrap();
    assert_eq!(
        document.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0, 0] }
    );
    assert_eq!(
        (
            document.pages[0].x_resolution,
            document.pages[0].y_resolution
        ),
        (300, 600)
    );
    for kind in [
        LimitKind::Input,
        LimitKind::Output,
        LimitKind::Allocation,
        LimitKind::Work,
        LimitKind::Segments,
        LimitKind::Pages,
    ] {
        let mut limits = exact;
        match kind {
            LimitKind::Input => limits.max_input_bytes -= 1,
            LimitKind::Output => limits.max_output_bytes = 1,
            LimitKind::Allocation => limits.max_allocation_bytes = 0,
            LimitKind::Work => limits.max_work = 0,
            LimitKind::Segments => limits.max_segments = 0,
            LimitKind::Pages => limits.max_pages = 0,
            _ => unreachable!(),
        }
        assert!(
            matches!(decode_embedded(&data, &[], limits), Err(DecodeError::ResourceLimit { resource, .. }) if resource == kind),
            "{kind:?}"
        );
    }
}

#[test]
fn public_decode_distinguishes_invalid_data_and_combined_input_limit() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, LimitKind,
    };
    assert!(matches!(
        decode_embedded(&[0; 6], &[], DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
    let data = blank_page(8, 2);
    let limits = DecodeLimits {
        max_input_bytes: data.len() as u64,
        ..DecodeLimits::default()
    };
    assert!(matches!(
        decode_embedded(&data, &[0], limits),
        Err(DecodeError::ResourceLimit {
            resource: LimitKind::Input,
            ..
        })
    ));
}

#[test]
fn public_decode_accepts_wide_page_when_budget_permits() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    let document = decode_embedded(&blank_page(70_000, 1), &[], DecodeLimits::default()).unwrap();
    assert_eq!(document.pages[0].width, 70_000);
    assert_eq!(
        document.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0; 8_750]
        }
    );
}

#[test]
fn public_decode_matches_independent_pixels_and_limits_shared_references() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, LimitKind,
    };
    let globals = include_bytes!("fixtures/issue882/annex-h-globals.jb2");
    let page = include_bytes!("fixtures/issue882/annex-h-page.jb2");
    let pdf_samples = include_bytes!("fixtures/issue882/annex-h-samples.bin");
    let document = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
    let PagePixels::Bilevel { data } = &document.pages[0].pixels else {
        panic!("expected bilevel");
    };
    assert_eq!(
        (document.pages[0].width, document.pages[0].height),
        (64, 56)
    );
    assert_eq!(
        *data,
        pdf_samples.iter().map(|value| !value).collect::<Vec<_>>()
    );
    let limits = DecodeLimits {
        max_references: 0,
        ..DecodeLimits::default()
    };
    assert!(matches!(
        decode_embedded(page, globals, limits),
        Err(DecodeError::ResourceLimit {
            resource: LimitKind::References,
            ..
        })
    ));
}

#[test]
fn pdf_entrypoints_share_refinement_globals_and_sample_polarity() {
    use oxidize_pdf::parser::{
        filter_impls::jbig2::{decode_jbig2, Jbig2DecodeParams, Jbig2Decoder},
        filters,
        objects::{PdfDictionary, PdfName, PdfObject, PdfStream},
        ParseOptions,
    };
    let globals = include_bytes!("fixtures/issue882/huffman-refined-text-1-globals.jb2");
    let page = include_bytes!("fixtures/issue882/huffman-refined-text-1-page.jb2");
    let expected = include_bytes!("fixtures/issue882/huffman-refined-text-1-samples.bin");
    let mut params = PdfDictionary::new();
    params.insert(
        "JBIG2Globals".into(),
        PdfObject::Stream(PdfStream {
            dict: PdfDictionary::new(),
            data: globals.to_vec(),
        }),
    );
    assert_eq!(decode_jbig2(page, Some(&params)).unwrap(), expected);
    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JBIG2Decode".into())),
    );
    dict.insert("DecodeParms".into(), PdfObject::Dictionary(params));
    assert_eq!(
        filters::decode_stream(page, &dict, &ParseOptions::default()).unwrap(),
        expected
    );
    let native = Jbig2Decoder::new(Jbig2DecodeParams::with_globals(globals.to_vec()))
        .decode(page)
        .unwrap();
    assert_eq!(
        native,
        expected.iter().map(|value| !value).collect::<Vec<_>>()
    );
}

#[test]
fn reused_decoder_does_not_return_old_pixels_for_a_truncated_stream() {
    use oxidize_pdf::parser::filter_impls::jbig2::{Jbig2DecodeParams, Jbig2Decoder};
    let mut decoder = Jbig2Decoder::new(Jbig2DecodeParams::default());
    assert_eq!(decoder.decode(&blank_page(8, 2)).unwrap(), [0, 0]);
    assert!(decoder.decode(&[0, 0, 0, 1]).is_err());
}

// T.88 D.4.2: bit 0 = 1 is sequential; bit 1 = 0 includes page count.
fn sequential_file() -> Vec<u8> {
    let mut file = b"\x97JB2\r\n\x1a\n\x01\x00\x00\x00\x01".to_vec();
    file.extend(blank_page(8, 2));
    file.extend([0, 0, 0, 3, 51, 0, 0, 0, 0, 0, 0]);
    file
}

// T.88 D.4.3: random-access files place every segment header first, followed by
// the segment data parts in the same order. End-of-page and end-of-file have no
// data part.
fn random_access_file() -> Vec<u8> {
    // Annex B.4's code-table body makes the payload ordering observable rather
    // than testing a random-access file with only one non-empty data part.
    let table_body = [0x42, 0, 0, 0, 0, 0, 1, 1, 0x10, 0x49, 0x23, 0x81, 0x80];
    let mut sequential = blank_page(8, 2);
    sequential[3] = 2;
    let page_header = &sequential[..11];
    let page_body = &sequential[11..30];
    let mut file = b"\x97JB2\r\n\x1a\n\x00\x00\x00\x00\x01".to_vec();
    file.extend([0, 0, 0, 1, 53, 0, 0, 0, 0, 0, table_body.len() as u8]);
    file.extend_from_slice(page_header);
    file.extend([0, 0, 0, 3, 49, 0, 1, 0, 0, 0, 0]);
    file.extend([0, 0, 0, 4, 51, 0, 0, 0, 0, 0, 0]);
    file.extend_from_slice(&table_body);
    file.extend_from_slice(page_body);
    file
}

#[test]
fn standalone_sequential_flag_and_native_pixels_follow_annex_d() {
    use oxidize_pdf::parser::filter_impls::jbig2::{Jbig2DecodeParams, Jbig2Decoder};
    let mut decoder = Jbig2Decoder::new(Jbig2DecodeParams::default());
    assert_eq!(decoder.decode(&sequential_file()).unwrap(), [0, 0]);
}

#[test]
fn standalone_random_access_headers_and_data_parts_follow_annex_d() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_file, DecodeLimits, PagePixels};
    let file = random_access_file();
    let decoded = decode_file(&file, DecodeLimits::default()).unwrap();
    assert_eq!(decoded.pages.len(), 1);
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0, 0] }
    );

    let payload_start = 13 + 4 * 11;
    let mut swapped = file[..payload_start].to_vec();
    swapped.extend_from_slice(&file[payload_start + 13..]);
    swapped.extend_from_slice(&file[payload_start..payload_start + 13]);
    assert!(decode_file(&swapped, DecodeLimits::default()).is_err());

    let mut indeterminate = file.clone();
    indeterminate[20..24].fill(0xff);
    assert!(decode_file(&indeterminate, DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("invalid in random-access organization"));

    let mut trailing = file.clone();
    trailing.push(0);
    assert!(decode_file(&trailing, DecodeLimits::default()).is_err());

    let mut duplicate = file.clone();
    duplicate[24..28].copy_from_slice(&1u32.to_be_bytes());
    assert!(decode_file(&duplicate, DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("duplicate segment number"));

    let mut gapped = file.clone();
    for (offset, number) in [(13, 10u32), (24, 20), (35, 30), (46, 40)] {
        gapped[offset..offset + 4].copy_from_slice(&number.to_be_bytes());
    }
    assert_eq!(
        decode_file(&gapped, DecodeLimits::default()).unwrap().pages[0].pixels,
        PagePixels::Bilevel { data: vec![0, 0] }
    );

    for end in 13..file.len() {
        assert!(
            decode_file(&file[..end], DecodeLimits::default()).is_err(),
            "prefix {end}"
        );
    }
}

#[test]
fn standalone_truncation_never_returns_a_partial_or_previous_page() {
    use oxidize_pdf::parser::filter_impls::jbig2::{Jbig2DecodeParams, Jbig2Decoder};
    let file = sequential_file();
    let mut decoder = Jbig2Decoder::new(Jbig2DecodeParams::default());
    assert_eq!(decoder.decode(&file).unwrap(), [0, 0]);
    for end in 8..file.len() {
        assert!(decoder.decode(&file[..end]).is_err(), "prefix {end}");
    }
}

#[test]
fn standalone_checks_page_count_reserved_flags_and_explicit_limits() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_file, DecodeError, DecodeLimits, LimitKind,
    };
    let file = sequential_file();
    let exact = DecodeLimits {
        max_input_bytes: file.len() as u64,
        max_output_bytes: 2,
        max_segments: 3,
        max_pages: 1,
        ..DecodeLimits::default()
    };
    assert_eq!(decode_file(&file, exact).unwrap().pages[0].width, 8);
    for kind in [
        LimitKind::Input,
        LimitKind::Output,
        LimitKind::Segments,
        LimitKind::Pages,
        LimitKind::Allocation,
        LimitKind::Work,
    ] {
        let mut limits = exact;
        match kind {
            LimitKind::Input => limits.max_input_bytes -= 1,
            LimitKind::Output => limits.max_output_bytes -= 1,
            LimitKind::Segments => limits.max_segments -= 1,
            LimitKind::Pages => limits.max_pages = 0,
            LimitKind::Allocation => limits.max_allocation_bytes = 0,
            LimitKind::Work => limits.max_work = 0,
            _ => unreachable!(),
        }
        assert!(
            matches!(decode_file(&file, limits), Err(DecodeError::ResourceLimit { resource, .. }) if resource == kind),
            "{kind:?}"
        );
    }
    let mut unknown_count = file.clone();
    unknown_count[8] = 3;
    unknown_count.drain(9..13);
    assert_eq!(decode_file(&unknown_count, exact).unwrap().pages.len(), 1);
    for count in [0u32, 2, u32::MAX] {
        let mut invalid = file.clone();
        invalid[9..13].copy_from_slice(&count.to_be_bytes());
        assert!(matches!(
            decode_file(&invalid, exact),
            Err(DecodeError::InvalidData(_))
        ));
    }
    for flag in [0x10, 0x20, 0x40, 0x80] {
        let mut invalid = file.clone();
        invalid[8] |= flag;
        assert!(matches!(
            decode_file(&invalid, exact),
            Err(DecodeError::InvalidData(_))
        ));
    }
}

#[test]
fn standalone_end_markers_require_legal_associations_and_zero_payloads() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_file, DecodeLimits};

    let valid = sequential_file();
    assert_eq!(
        decode_file(&valid, DecodeLimits::default())
            .unwrap()
            .pages
            .len(),
        1
    );

    // End-of-page must name its page, while end-of-file is global (page 0).
    let mut page_zero = valid.clone();
    page_zero[49] = 0;
    assert!(decode_file(&page_zero, DecodeLimits::default()).is_err());

    let mut file_page = valid.clone();
    file_page[60] = 1;
    assert!(decode_file(&file_page, DecodeLimits::default()).is_err());

    // Neither marker has a data payload. Insert one byte and keep framing valid
    // so the failure comes from marker semantics, not a truncated following header.
    let mut page_payload = valid[..54].to_vec();
    page_payload[50..54].copy_from_slice(&1u32.to_be_bytes());
    page_payload.push(0xaa);
    page_payload.extend_from_slice(&valid[54..]);
    assert!(decode_file(&page_payload, DecodeLimits::default()).is_err());

    let mut file_payload = valid.clone();
    file_payload[61..65].copy_from_slice(&1u32.to_be_bytes());
    file_payload.push(0xaa);
    assert!(decode_file(&file_payload, DecodeLimits::default()).is_err());

    assert!(decode_file(&valid[..54], DecodeLimits::default()).is_err());
    let mut after_file = valid;
    after_file.push(0);
    assert!(decode_file(&after_file, DecodeLimits::default()).is_err());
}

#[test]
fn standalone_profiles_are_parsed_before_segments_and_page_profiles_are_more_restrictive() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_file, DecodeLimits};

    fn profile_segment(number: u32, page: u8, profiles: &[u32]) -> Vec<u8> {
        let mut body = (profiles.len() as u32).to_be_bytes().to_vec();
        for profile in profiles {
            body.extend_from_slice(&profile.to_be_bytes());
        }
        let mut segment = number.to_be_bytes().to_vec();
        segment.extend_from_slice(&[52, 0, page]);
        segment.extend_from_slice(&(body.len() as u32).to_be_bytes());
        segment.extend_from_slice(&body);
        segment
    }

    let base = sequential_file();
    let mut with_global = base[..13].to_vec();
    with_global.extend(profile_segment(10, 0, &[1]));
    with_global.extend_from_slice(&base[13..]);
    assert_eq!(
        decode_file(&with_global, DecodeLimits::default())
            .unwrap()
            .pages
            .len(),
        1
    );

    let mut page_profile = base[..13].to_vec();
    page_profile.extend(profile_segment(10, 0, &[1]));
    page_profile.extend_from_slice(&base[13..43]);
    page_profile.extend(profile_segment(11, 1, &[1, 0x0100_0001]));
    page_profile.extend_from_slice(&base[43..]);
    assert!(decode_file(&page_profile, DecodeLimits::default()).is_ok());

    let mut page_profile_drops_global = base[..13].to_vec();
    page_profile_drops_global.extend(profile_segment(10, 0, &[1]));
    page_profile_drops_global.extend_from_slice(&base[13..43]);
    page_profile_drops_global.extend(profile_segment(11, 1, &[0x0100_0001]));
    page_profile_drops_global.extend_from_slice(&base[43..]);
    assert!(decode_file(&page_profile_drops_global, DecodeLimits::default()).is_err());

    let mut malformed = base[..13].to_vec();
    malformed.extend(profile_segment(10, 0, &[1, 2]));
    let mut first = malformed.clone();
    first[24..28].copy_from_slice(&3u32.to_be_bytes());
    assert!(decode_file(&first, DecodeLimits::default()).is_err());

    let mut late = base[..13].to_vec();
    late.extend_from_slice(&base[13..]);
    late.truncate(54);
    late.extend(profile_segment(11, 1, &[1]));
    late.extend_from_slice(&base[54..]);
    assert!(decode_file(&late, DecodeLimits::default()).is_err());
}

#[test]
fn profile_membership_validation_charges_sorting_work_before_comparison() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_file, DecodeError, DecodeLimits, LimitKind,
    };

    let mut file = sequential_file();
    let mut profiles = Vec::with_capacity(2_048);
    for id in 0..2_048u32 {
        profiles.push(0x1234_5600 | id);
    }
    let mut body = (profiles.len() as u32).to_be_bytes().to_vec();
    for profile in profiles {
        body.extend_from_slice(&profile.to_be_bytes());
    }
    let mut segment = 10u32.to_be_bytes().to_vec();
    segment.extend_from_slice(&[52, 0, 0]);
    segment.extend_from_slice(&(body.len() as u32).to_be_bytes());
    segment.extend(body);
    file.splice(13..13, segment);

    let limits = DecodeLimits {
        max_work: 4_096,
        ..DecodeLimits::default()
    };
    let result = decode_file(&file, limits);
    assert!(
        matches!(
            result,
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Work,
                ..
            })
        ),
        "{result:?}"
    );
}

#[test]
fn public_embedded_validates_annex_b_code_table_segments() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};
    // Exact Annex B.4 example: an encoded version of standard table B.1.
    let table = [0x42, 0, 0, 0, 0, 0, 1, 1, 0x10, 0x49, 0x23, 0x81, 0x80];
    let segment = |body: &[u8]| {
        let mut bytes = vec![0, 0, 0, 0, 53, 0, 0];
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    };
    let page = blank_page(1, 1);
    let decoded = decode_embedded(&page, &segment(&table), DecodeLimits::default()).unwrap();
    assert_eq!(decoded.pages.len(), 1);
    for length in 0..table.len() {
        assert!(matches!(
            decode_embedded(&page, &segment(&table[..length]), DecodeLimits::default()),
            Err(DecodeError::InvalidData(_))
        ));
    }
    let mut reserved = table;
    reserved[0] |= 128;
    assert!(matches!(
        decode_embedded(&page, &segment(&reserved), DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
}

#[test]
fn segment_reference_type_and_page_rules_are_enforced() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    fn segment(id: u32, kind: u8, page: u8, references: &[u8], body: &[u8]) -> Vec<u8> {
        let mut bytes = id.to_be_bytes().to_vec();
        bytes.push(kind);
        let retention = (1u8 << (references.len() + 1)) - 1;
        bytes.push((references.len() as u8) << 5 | retention);
        bytes.extend_from_slice(references);
        bytes.push(page);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }

    let table = [0x42, 0, 0, 0, 0, 0, 1, 1, 0x10, 0x49, 0x23, 0x81, 0x80];
    let mut page = blank_page(1, 1);
    page[3] = 3;

    let mut wrong_type = segment(1, 53, 1, &[], &table);
    wrong_type.extend_from_slice(&segment(2, 53, 1, &[1], &table));
    wrong_type.extend_from_slice(&page);
    assert!(decode_embedded(&wrong_type, &[], DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("invalid segment reference type"));

    let mut cross_page = segment(1, 53, 1, &[], &table);
    cross_page.extend_from_slice(&segment(2, 53, 2, &[1], &table));
    page[6] = 2;
    cross_page.extend_from_slice(&page);
    assert!(decode_embedded(&cross_page, &[], DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("different page"));

    let mut self_reference = segment(1, 53, 1, &[1], &table);
    page[6] = 1;
    self_reference.extend_from_slice(&page);
    assert!(
        decode_embedded(&self_reference, &[], DecodeLimits::default())
            .unwrap_err()
            .to_string()
            .contains("missing or forward segment reference")
    );
}

#[test]
fn extension_payloads_and_necessity_follow_sections_7_4_14_and_7_4_15() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    fn segment(id: u32, flags: u8, page: u8, references: &[u8], body: &[u8]) -> Vec<u8> {
        let mut bytes = id.to_be_bytes().to_vec();
        bytes.push(flags);
        let retention = (1u8 << (references.len() + 1)) - 1;
        bytes.push((references.len() as u8) << 5 | retention);
        bytes.extend_from_slice(references);
        bytes.push(page);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }

    let mut page = blank_page(1, 1);
    page[3] = 4;
    let comment_8bit = [0x20, 0, 0, 0, b'T', b'i', b't', b'l', b'e', 0, 0xff, 0, 0];
    let mut stream = segment(1, 62, 0, &[], &comment_8bit);
    let comment_16bit = [0x20, 0, 0, 2, 0, b'N', 0, 0, 0x04, 0x38, 0, 0, 0, 0];
    stream.extend_from_slice(&segment(2, 62, 1, &[1], &comment_16bit));
    stream.extend_from_slice(&segment(3, 62, 0, &[], &[0x40, 0, 0, 9, 0xaa]));
    stream.extend_from_slice(&page);
    assert_eq!(
        decode_embedded(&stream, &[], DecodeLimits::default())
            .unwrap()
            .pages
            .len(),
        1
    );

    for malformed in [
        vec![0x20, 0, 0, 0, b'n', 0],
        vec![0x20, 0, 0, 2, 0, b'n', 0],
    ] {
        assert!(matches!(
            decode_embedded(
                &segment(1, 62, 0, &[], &malformed),
                &[],
                DecodeLimits::default()
            ),
            Err(DecodeError::InvalidData(_))
        ));
    }
    assert!(matches!(
        decode_embedded(
            &segment(1, 62, 0, &[], &[0xa0, 0, 0, 9]),
            &[],
            DecodeLimits::default()
        ),
        Err(DecodeError::UnknownNecessaryExtension(0xa000_0009))
    ));
    assert!(matches!(
        decode_embedded(
            &segment(1, 62, 0, &[], &[0x80, 0, 0, 9]),
            &[],
            DecodeLimits::default()
        ),
        Err(DecodeError::InvalidData(_))
    ));
}

#[test]
fn deferred_non_retain_lives_only_through_attached_extensions() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    fn segment(
        id: u32,
        flags: u8,
        page: u8,
        reference: Option<(u8, bool)>,
        retain_self: bool,
        body: &[u8],
    ) -> Vec<u8> {
        let mut bytes = id.to_be_bytes().to_vec();
        bytes.push(flags);
        let (count, mut retention) = if let Some((_, retain_reference)) = reference {
            (1, u8::from(retain_reference) << 1)
        } else {
            (0, 0)
        };
        retention |= u8::from(retain_self);
        bytes.push(count << 5 | retention);
        if let Some((reference, _)) = reference {
            bytes.push(reference);
        }
        bytes.push(page);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }

    let table = [0x42, 0, 0, 0, 0, 0, 1, 1, 0x10, 0x49, 0x23, 0x81, 0x80];
    let mut globals = segment(1, 0x80 | 53, 0, None, false, &table);
    globals.extend_from_slice(&segment(2, 62, 0, Some((1, true)), false, &[0x40, 0, 0, 9]));
    globals.extend_from_slice(&segment(
        3,
        62,
        0,
        Some((1, false)),
        false,
        &[0x40, 0, 0, 10],
    ));
    let mut page = blank_page(1, 1);
    page[..4].copy_from_slice(&10u32.to_be_bytes());
    let decoded = decode_embedded(&page, &globals, DecodeLimits::default());
    assert!(decoded.is_ok(), "{decoded:?}");

    let mut stale = globals;
    stale.extend_from_slice(&segment(
        4,
        62,
        0,
        Some((1, false)),
        false,
        &[0x40, 0, 0, 11],
    ));
    assert!(decode_embedded(&page, &stale, DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("missing or forward segment reference"));

    let mut interrupted = segment(1, 0x80 | 53, 0, None, false, &table);
    interrupted.extend_from_slice(&segment(2, 62, 0, Some((1, true)), false, &[0x40, 0, 0, 9]));
    interrupted.extend_from_slice(&segment(3, 62, 0, None, false, &[0x40, 0, 0, 10]));
    interrupted.extend_from_slice(&segment(
        4,
        62,
        0,
        Some((1, false)),
        false,
        &[0x40, 0, 0, 11],
    ));
    assert!(
        decode_embedded(&page, &interrupted, DecodeLimits::default())
            .unwrap_err()
            .to_string()
            .contains("missing or forward segment reference")
    );
}

#[test]
fn custom_text_tables_follow_reference_order_and_render_independent_pixel() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    let globals = include_bytes!("fixtures/issue882/custom-text-globals.jb2");
    let page = include_bytes!("fixtures/issue882/custom-text-page.jb2");
    let decoded = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
    let PagePixels::Bilevel { data } = &decoded.pages[0].pixels else {
        panic!("expected bilevel");
    };
    assert_eq!(data, &[0x80]);
    // Swapping the non-OOB FS and DT references changes the valid rendering.
    let mut swapped = page.to_vec();
    swapped.swap(36, 39);
    let changed = decode_embedded(&swapped, globals, DecodeLimits::default()).unwrap();
    let PagePixels::Bilevel { data } = &changed.pages[0].pixels else {
        panic!("expected bilevel");
    };
    assert_eq!(data, &[0]);
    // Putting the OOB-only table in the FS role must be rejected.
    let mut wrong_oob = page.to_vec();
    wrong_oob.swap(36, 38);
    assert!(decode_embedded(&wrong_oob, globals, DecodeLimits::default()).is_err());
}

#[test]
fn custom_dictionary_tables_decode_independent_collective_bitmap() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    let globals = include_bytes!("fixtures/issue882/custom-dictionary-globals.jb2");
    let page = include_bytes!("fixtures/issue882/custom-dictionary-page.jb2");
    let decoded = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
    assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (2, 1));
    let PagePixels::Bilevel { data } = &decoded.pages[0].pixels else {
        panic!("expected bilevel")
    };
    assert_eq!(data, &[0x80]);
    assert_eq!(&globals[69..72], &[1, 3, 2]);
    let mut swapped = globals.to_vec();
    swapped.swap(69, 71);
    assert!(decode_embedded(page, &swapped, DecodeLimits::default()).is_err());

    let mut discarded_table = globals.to_vec();
    discarded_table[5] = 0; // Segment1 says that no later segment may refer to it.
    assert!(
        decode_embedded(page, &discarded_table, DecodeLimits::default())
            .unwrap_err()
            .to_string()
            .contains("missing or forward segment reference")
    );

    let mut discarded_dictionary = globals.to_vec();
    discarded_dictionary[68] &= !1; // Current-segment retention bit for segment4.
    assert!(
        decode_embedded(page, &discarded_dictionary, DecodeLimits::default())
            .unwrap_err()
            .to_string()
            .contains("missing or forward segment reference")
    );

    let mut discarded_reference = globals.to_vec();
    discarded_reference[68] &= !2; // Segment4 is the last permitted user of table1.
    let mut later_dictionary = globals[63..].to_vec();
    later_dictionary[3] = 5;
    discarded_reference.extend_from_slice(&later_dictionary);
    assert!(
        decode_embedded(page, &discarded_reference, DecodeLimits::default())
            .unwrap_err()
            .to_string()
            .contains("missing or forward segment reference")
    );
}

#[test]
fn custom_aggregation_count_combines_two_independent_symbol_instances() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    let globals = include_bytes!("fixtures/issue882/custom-aggregation-globals.jb2");
    let page = include_bytes!("fixtures/issue882/custom-aggregation-page.jb2");
    let decoded = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
    let PagePixels::Bilevel { data } = &decoded.pages[0].pixels else {
        panic!("expected bilevel")
    };
    assert_eq!(data, &[0xc0]);
}

#[test]
fn custom_refinement_tables_match_independent_pixels_for_both_templates() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    let cases: &[(&[u8], &[u8], &[u8])] = &[
        (
            include_bytes!("fixtures/issue882/custom-refinement-0-page.jb2"),
            include_bytes!("fixtures/issue882/custom-refinement-0-globals.jb2"),
            include_bytes!("fixtures/issue882/custom-refinement-0-samples.bin"),
        ),
        (
            include_bytes!("fixtures/issue882/custom-refinement-1-page.jb2"),
            include_bytes!("fixtures/issue882/custom-refinement-1-globals.jb2"),
            include_bytes!("fixtures/issue882/custom-refinement-1-samples.bin"),
        ),
    ];
    for &(page, globals, expected) in cases {
        let decoded = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
        let native: Vec<_> = expected.iter().map(|byte| byte ^ 255).collect();
        assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (12, 12));
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel { data: native }
        );
        let refs = page
            .windows(6)
            .position(|bytes| bytes == [20, 16, 21, 22, 23, 24])
            .unwrap();
        let mut swapped = page.to_vec();
        swapped.swap(refs + 3, refs + 4);
        let changed = decode_embedded(&swapped, globals, DecodeLimits::default()).unwrap();
        assert_ne!(changed.pages[0].pixels, decoded.pages[0].pixels);
        swapped = page.to_vec();
        swapped.swap(refs + 3, refs + 5);
        assert!(decode_embedded(&swapped, globals, DecodeLimits::default()).is_err());
    }
}

#[test]
fn custom_dictionary_bitmap_size_decodes_independent_mmr() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    let decoded = decode_embedded(
        include_bytes!("fixtures/issue882/custom-dictionary-mmr-page.jb2"),
        include_bytes!("fixtures/issue882/custom-dictionary-mmr-globals.jb2"),
        DecodeLimits::default(),
    )
    .unwrap();
    assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (2, 1));
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0x80] }
    );
}

#[test]
fn custom_dictionary_single_refinement_matches_independent_pixels() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    let page = include_bytes!("fixtures/issue882/custom-single-refinement-page.jb2");
    let globals = include_bytes!("fixtures/issue882/custom-single-refinement-globals.jb2");
    let samples = include_bytes!("fixtures/issue882/custom-single-refinement-samples.bin");
    let decoded = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
    assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (6, 6));
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel {
            data: samples.iter().map(|byte| byte ^ 255).collect()
        }
    );
    let refs = globals
        .windows(4)
        .position(|bytes| bytes == [20, 16, 21, 22])
        .unwrap();
    let mut swapped = globals.to_vec();
    swapped.swap(refs, refs + 3);
    assert!(decode_embedded(page, &swapped, DecodeLimits::default()).is_err());
}

#[test]
fn indeterminate_generic_regions_decode_actual_rows_and_preserve_next_segment() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    let cases: &[(&[u8], &[u8], &[u8])] = &[
        (
            include_bytes!("fixtures/issue882/indeterminate-mmr-page.jb2"),
            include_bytes!("fixtures/issue882/indeterminate-mmr-globals.jb2"),
            include_bytes!("fixtures/issue882/indeterminate-mmr-samples.bin"),
        ),
        (
            include_bytes!("fixtures/issue882/indeterminate-arithmetic-page.jb2"),
            include_bytes!("fixtures/issue882/indeterminate-arithmetic-globals.jb2"),
            include_bytes!("fixtures/issue882/indeterminate-arithmetic-samples.bin"),
        ),
    ];
    for &(page, globals, pdf_samples) in cases {
        let decoded = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel {
                data: pdf_samples.iter().map(|byte| byte ^ 255).collect()
            }
        );
    }
}

#[test]
fn extended_template_indeterminate_region_uses_all_twelve_at_pixels() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    let page = include_bytes!("fixtures/issue882/extended-template-indeterminate-page.jb2");
    let globals = include_bytes!("fixtures/issue882/extended-template-indeterminate-globals.jb2");
    let samples = include_bytes!("fixtures/issue882/extended-template-indeterminate-samples.bin");
    let decoded = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
    assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (1, 1));
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel {
            data: samples.iter().map(|byte| byte ^ 255).collect()
        }
    );

    // Without EXTTEMPLATE, the 16 extra AT bytes must not be accepted as image data.
    let mut standard = page.to_vec();
    let flags = standard
        .windows(4)
        .position(|window| window == [0x04, 0x10, 0xfe, 0x00])
        .unwrap()
        + 1;
    standard[flags] = 0;
    assert!(decode_embedded(&standard, globals, DecodeLimits::default()).is_err());

    for illegal in [0x11, 0x12, 0x20] {
        let mut malformed = page.to_vec();
        malformed[flags] = illegal;
        assert!(
            decode_embedded(&malformed, globals, DecodeLimits::default()).is_err(),
            "generic flags {illegal:#04x} must be rejected"
        );
    }
}

#[test]
fn symbol_dictionary_reuses_only_retained_bitmap_contexts() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};
    let page = include_bytes!("fixtures/issue882/context-reuse-page.jb2");
    let globals = include_bytes!("fixtures/issue882/context-reuse-globals.jb2");
    let decoded = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0x80] }
    );

    // Clearing SDCONTEXTUSED makes the independently encoded MQ stream discriminant.
    let mut reset = globals.to_vec();
    let used = reset
        .windows(4)
        .position(|bytes| bytes == [1, 0, 3, 255])
        .unwrap();
    reset[used] = 0;
    assert_ne!(
        decode_embedded(page, &reset, DecodeLimits::default())
            .map(|document| document.pages[0].pixels.clone())
            .ok(),
        Some(PagePixels::Bilevel { data: vec![0x80] })
    );

    let mut source_did_not_retain = globals.to_vec();
    let retained = source_did_not_retain
        .windows(4)
        .position(|bytes| bytes == [2, 0, 3, 255])
        .unwrap();
    source_did_not_retain[retained] = 0;
    assert!(matches!(
        decode_embedded(page, &source_did_not_retain, DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));

    let mut incompatible_at = globals.to_vec();
    incompatible_at[used + 2] = 4;
    assert!(matches!(
        decode_embedded(page, &incompatible_at, DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
}

#[test]
fn symbol_dictionary_accepts_redundant_zero_length_export_runs() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    let decoded = decode_embedded(
        include_bytes!("fixtures/issue882/zero-export-runs-page.jb2"),
        include_bytes!("fixtures/issue882/zero-export-runs-globals.jb2"),
        DecodeLimits::default(),
    )
    .unwrap();
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0x80] }
    );
}

#[test]
fn symbol_dictionary_reuses_retained_refinement_contexts() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    let page = include_bytes!("fixtures/issue882/refinement-context-reuse-page.jb2");
    let globals = include_bytes!("fixtures/issue882/refinement-context-reuse-globals.jb2");
    let decoded = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0x80] }
    );

    let mut reset = globals.to_vec();
    let used = reset
        .windows(4)
        .position(|bytes| bytes == [0x11, 2, 3, 255])
        .unwrap();
    reset[used] = 0x10;
    assert_ne!(
        decode_embedded(page, &reset, DecodeLimits::default())
            .map(|document| document.pages[0].pixels.clone())
            .ok(),
        Some(PagePixels::Bilevel { data: vec![0x80] })
    );
}

#[test]
fn generic_refinement_segments_decode_against_the_page_buffer() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    fn segment(number: u32, kind: u8, page: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[kind, 0, page]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }
    fn referenced_segment(number: u32, kind: u8, page: u8, reference: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[kind, 0x23, reference, page]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }

    let mut page_info = Vec::new();
    page_info.extend_from_slice(&1u32.to_be_bytes());
    page_info.extend_from_slice(&1u32.to_be_bytes());
    page_info.extend_from_slice(&[0; 8]);
    page_info.extend_from_slice(&[4, 0, 0]); // Default page pixel is black.
    let mut refinement = Vec::new();
    refinement.extend_from_slice(&1u32.to_be_bytes());
    refinement.extend_from_slice(&1u32.to_be_bytes());
    refinement.extend_from_slice(&[0; 8]);
    refinement.push(4); // REPLACE
    refinement.extend_from_slice(&[1, 0xff, 0xac]); // Template 1, arithmetic flush.

    let mut stream = segment(0, 48, 1, &page_info);
    stream.extend(segment(1, 42, 1, &refinement));
    stream.extend(segment(2, 49, 1, &[]));
    let decoded = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (1, 1));
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0x80] }
    );

    refinement[17] |= 2; // Enable TPGRON.
    let mut typical = segment(0, 48, 1, &page_info);
    typical.extend(segment(1, 42, 1, &refinement));
    typical.extend(segment(2, 49, 1, &[]));
    let predicted = decode_embedded(&typical, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        predicted.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0x80] }
    );

    let mut supported_refinement = refinement.clone();
    supported_refinement[17] &= !2;
    for immediate_kind in [42, 43] {
        let mut referenced = segment(0, 48, 1, &page_info);
        let mut intermediate = segment(1, 40, 1, &supported_refinement);
        intermediate[5] = 1; // Retain the intermediate bitmap for the immediate user.
        referenced.extend(intermediate);
        referenced.truncate(30 + 11 + 20);
        referenced.extend(referenced_segment(
            2,
            immediate_kind,
            1,
            1,
            &supported_refinement,
        ));
        referenced.extend(segment(3, 49, 1, &[]));
        let document = decode_embedded(&referenced, &[], DecodeLimits::default()).unwrap();
        assert_eq!(
            document.pages[0].pixels,
            PagePixels::Bilevel { data: vec![0x80] },
            "segment type {immediate_kind}"
        );
    }

    let mut invalid_page_reference = supported_refinement.clone();
    invalid_page_reference[16] = 0; // Page-buffer references require REPLACE.
    let mut invalid_operator = segment(0, 48, 1, &page_info);
    invalid_operator.extend(segment(1, 42, 1, &invalid_page_reference));
    invalid_operator.extend(segment(2, 49, 1, &[]));
    assert!(
        decode_embedded(&invalid_operator, &[], DecodeLimits::default())
            .unwrap_err()
            .to_string()
            .contains("REPLACE operator")
    );

    let mut mismatched_reference = segment(0, 48, 1, &page_info);
    let mut intermediate = segment(1, 40, 1, &supported_refinement);
    intermediate[5] = 1;
    mismatched_reference.extend(intermediate);
    let mut moved = supported_refinement;
    moved[11] = 1; // Different X position from the referenced region.
    mismatched_reference.extend(referenced_segment(2, 42, 1, 1, &moved));
    mismatched_reference.extend(segment(3, 49, 1, &[]));
    assert!(
        decode_embedded(&mismatched_reference, &[], DecodeLimits::default())
            .unwrap_err()
            .to_string()
            .contains("differs from its reference")
    );
}
