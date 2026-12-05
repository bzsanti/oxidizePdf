use super::*;
use crate::parser::objects::PdfObject;

fn metadata_decoder() -> BoundedDecoder {
    BoundedDecoder {
        budget: DecodeBudget::configured(DecodeLimits::default(), 0).unwrap(),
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
    }
}

#[test]
fn final_page_sort_charges_shared_work_budget() {
    let mut info = Vec::new();
    info.extend_from_slice(&8u32.to_be_bytes());
    info.extend_from_slice(&1u32.to_be_bytes());
    info.extend_from_slice(&[0; 11]);
    let info = PageInfo::from_bytes(&info).unwrap();
    for (limit, should_succeed) in [(1, false), (2, true)] {
        let mut decoder = metadata_decoder();
        decoder.budget = DecodeBudget::configured(
            DecodeLimits {
                max_work: limit,
                ..DecodeLimits::default()
            },
            0,
        )
        .unwrap();
        decoder
            .pages
            .insert(2, PageBuffer::new(info.clone()).unwrap());
        decoder
            .pages
            .insert(1, PageBuffer::new(info.clone()).unwrap());
        let result = finish_document(decoder, true);
        if should_succeed {
            assert_eq!(
                result
                    .unwrap()
                    .pages
                    .iter()
                    .map(|page| page.number)
                    .collect::<Vec<_>>(),
                [1, 2]
            );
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
fn final_bilevel_row_padding_charges_shared_work_budget() {
    let mut info = Vec::new();
    info.extend_from_slice(&1u32.to_be_bytes());
    info.extend_from_slice(&2u32.to_be_bytes());
    info.extend_from_slice(&[0; 8]);
    info.extend_from_slice(&[4, 0, 0]); // Black default pixel.
    let info = PageInfo::from_bytes(&info).unwrap();
    for (limit, should_succeed) in [(1, false), (2, true)] {
        let mut decoder = metadata_decoder();
        decoder.budget = DecodeBudget::configured(
            DecodeLimits {
                max_work: limit,
                ..DecodeLimits::default()
            },
            0,
        )
        .unwrap();
        decoder
            .pages
            .insert(1, PageBuffer::new(info.clone()).unwrap());
        let result = finish_document(decoder, true);
        if should_succeed {
            assert_eq!(
                result.unwrap().pages[0].pixels,
                PagePixels::Bilevel {
                    data: vec![0x80; 2]
                }
            );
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
fn auxiliary_buffer_closeout_charges_metadata_scan_work() {
    let mut decoder = metadata_decoder();
    for (number, kind) in [(1, 0), (2, 36), (3, 53)] {
        decoder.segment_metadata.insert(
            number,
            SegmentMetadata {
                kind,
                page: 1,
                used_by_non_extension: true,
                generic_coding: None,
                refinement_template: None,
                halftone_skip: false,
                numerical_huffman: None,
                multiple_refinement_instances: false,
            },
        );
    }
    decoder.budget = DecodeBudget::configured(
        DecodeLimits {
            max_work: 2,
            ..DecodeLimits::default()
        },
        0,
    )
    .unwrap();
    assert!(matches!(
        decoder.ensure_no_unused_auxiliary_buffers(1),
        Err(DecodeError::ResourceLimit {
            resource: LimitKind::Work,
            ..
        })
    ));
    decoder.budget = DecodeBudget::configured(
        DecodeLimits {
            max_work: 3,
            ..DecodeLimits::default()
        },
        0,
    )
    .unwrap();
    decoder.ensure_no_unused_auxiliary_buffers(1).unwrap();
    assert_eq!(decoder.budget.remaining(LimitKind::Work), 0);
}

#[test]
fn retention_application_charges_reference_and_self_flag_work() {
    let header = metadata_header(62, 1, &[1, 2, 3]);
    for (limit, should_succeed) in [(3, false), (4, true)] {
        let mut decoder = metadata_decoder();
        decoder.budget = DecodeBudget::configured(
            DecodeLimits {
                max_work: limit,
                ..DecodeLimits::default()
            },
            0,
        )
        .unwrap();
        let result = decoder.apply_retention(&header, &[true; 4], false);
        if should_succeed {
            result.unwrap();
            assert_eq!(decoder.budget.remaining(LimitKind::Work), 0);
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
fn segment_reference_validation_charges_each_scan() {
    // A dictionary scans twice to validate and once to mark the references.
    // An extension only checks page association, so it scans once.
    for (kind, limit, should_succeed) in
        [(0, 5, false), (0, 6, true), (62, 1, false), (62, 2, true)]
    {
        let mut decoder = metadata_decoder();
        for number in [1, 2] {
            decoder.segment_metadata.insert(
                number,
                SegmentMetadata {
                    kind: 53,
                    page: 1,
                    used_by_non_extension: false,
                    generic_coding: None,
                    refinement_template: None,
                    halftone_skip: false,
                    numerical_huffman: None,
                    multiple_refinement_instances: false,
                },
            );
        }
        decoder.budget = DecodeBudget::configured(
            DecodeLimits {
                max_work: limit,
                ..DecodeLimits::default()
            },
            0,
        )
        .unwrap();
        let result = decoder.validate_segment_header(&metadata_header(kind, 1, &[1, 2]), false);
        if should_succeed {
            result.unwrap();
            assert_eq!(decoder.budget.remaining(LimitKind::Work), 0);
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
fn comment_extensions_require_an_extra_terminator_after_the_final_pair() {
    let mut decoder = metadata_decoder();
    let single_byte = [0x20, 0, 0, 0];
    let valid_single = [single_byte.as_slice(), b"a\0b\0\0"].concat();
    let incomplete_single = [single_byte.as_slice(), b"a\0b\0c\0"].concat();
    decoder.process_extension(&valid_single).unwrap();
    assert!(decoder.process_extension(&incomplete_single).is_err());

    let multi_byte = [0x20, 0, 0, 2];
    let valid_multi = [multi_byte.as_slice(), &[0, b'a', 0, 0, 0, b'b', 0, 0, 0, 0]].concat();
    let incomplete_multi = [
        multi_byte.as_slice(),
        &[0, b'a', 0, 0, 0, b'b', 0, 0, 0, b'c', 0, 0],
    ]
    .concat();
    decoder.process_extension(&valid_multi).unwrap();
    assert!(decoder.process_extension(&incomplete_multi).is_err());
}

#[test]
fn comment_extension_flags_do_not_change_the_comment_type() {
    let mut decoder = metadata_decoder();
    for high in [0x60, 0xa0, 0xe0] {
        for (kind, valid, incomplete) in [
            (0, b"a\0b\0\0".as_slice(), b"a\0b\0c\0".as_slice()),
            (
                2,
                &[0, b'a', 0, 0, 0, b'b', 0, 0, 0, 0][..],
                &[0, b'a', 0, 0, 0, b'b', 0, 0, 0, b'c', 0, 0][..],
            ),
        ] {
            let header = [high, 0, 0, kind];
            let complete = [header.as_slice(), valid].concat();
            let truncated = [header.as_slice(), incomplete].concat();
            decoder.process_extension(&complete).unwrap();
            assert!(
                decoder.process_extension(&truncated).is_err(),
                "extension header {header:02x?} skipped comment validation"
            );
        }
    }
    assert!(decoder
        .process_extension(&[0x80, 0, 0, 0, b'a', 0, b'b', 0, 0])
        .is_err()); // Necessary extensions still require the reserved bit.
    assert!(matches!(
        decoder.process_extension(&[0xa0, 0, 0, 3]),
        Err(DecodeError::UnknownNecessaryExtension(0xa000_0003))
    ));
}

fn metadata_header(kind: u8, page: u32, references: &[u32]) -> Jbig2SegmentHeader {
    Jbig2SegmentHeader {
        segment_number: 100,
        flags: kind,
        segment_type: kind,
        page_association: page,
        data_length: 0,
        referred_to_segments: references.to_vec(),
        header_length: 0,
    }
}

fn validate_reference_kinds(kind: u8, target_kinds: &[u8]) -> DecodeResult<()> {
    let mut decoder = metadata_decoder();
    let references: Vec<u32> = (1..=target_kinds.len() as u32).collect();
    for (&number, &target_kind) in references.iter().zip(target_kinds) {
        decoder.segment_metadata.insert(
            number,
            SegmentMetadata {
                kind: target_kind,
                page: 1,
                used_by_non_extension: false,
                generic_coding: None,
                refinement_template: None,
                halftone_skip: false,
                numerical_huffman: None,
                multiple_refinement_instances: false,
            },
        );
    }
    decoder.validate_segment_header(&metadata_header(kind, 1, &references), false)
}

#[test]
fn intermediate_refinement_requires_exactly_one_intermediate_reference() {
    assert!(validate_reference_kinds(40, &[]).is_err());
    for intermediate in [4, 20, 36, 40] {
        validate_reference_kinds(40, &[intermediate]).unwrap();
    }
    assert!(validate_reference_kinds(40, &[36, 40]).is_err());
    validate_reference_kinds(42, &[]).unwrap();
    validate_reference_kinds(43, &[]).unwrap();
}

#[test]
fn strict_segment_routes_colour_palette_type_54() {
    let mut decoder = metadata_decoder();
    let header = Jbig2SegmentHeader {
        segment_number: 1,
        flags: segment_types::COLOUR_PALETTE,
        segment_type: segment_types::COLOUR_PALETTE,
        page_association: 0,
        data_length: 10,
        referred_to_segments: Vec::new(),
        header_length: 11,
    };
    decoder
        .strict_segment(&header, &[0, 3, 1, 0, 0, 0, 1, 11, 22, 33], None)
        .unwrap();
    let DecodedSegment::ColourPalette(palette) = &decoder.segments[&1] else {
        panic!("type 54 must retain its decoded palette");
    };
    assert_eq!(palette.len(), 1);
    assert_eq!(palette[0].color_space, ColorSpace::Rgb);
    assert_eq!(palette[0].samples, ComponentSamples::U8([11, 22, 33]));
}

#[test]
fn referred_colour_lookup_charges_reference_scan_to_work_budget() {
    let mut decoder = metadata_decoder();
    for number in 1..=3 {
        decoder
            .segments
            .insert(number, DecodedSegment::HuffmanTable(Vec::new()));
    }
    let expected = PaletteColor {
        color_space: ColorSpace::Rgb,
        samples: ComponentSamples::U8([12, 34, 56]),
    };
    decoder
        .segments
        .insert(4, DecodedSegment::ColourPalette(vec![expected.clone()]));
    let header = metadata_header(7, 1, &[1, 2, 3, 4]);
    decoder.budget = DecodeBudget::configured(
        DecodeLimits {
            max_work: 4,
            ..DecodeLimits::default()
        },
        0,
    )
    .unwrap();
    assert!(matches!(
        decoder.generic_colour(&header, 32),
        Err(DecodeError::ResourceLimit {
            resource: LimitKind::Work,
            ..
        })
    ));
    decoder.budget = DecodeBudget::configured(
        DecodeLimits {
            max_work: 5,
            ..DecodeLimits::default()
        },
        0,
    )
    .unwrap();
    assert_eq!(decoder.generic_colour(&header, 32).unwrap(), expected);
}

#[test]
fn segment_reference_type_matrix_matches_section_7_3_1() {
    for (kind, targets) in [
        (0, vec![0, 53, 53, 53, 53]),
        (0, vec![0; 5]),
        (4, vec![0, 53]),
        (4, vec![53; 8]),
        (4, vec![0, 54]),
        (6, vec![0, 53]),
        (6, vec![53; 8]),
        (6, vec![0, 54]),
        (7, vec![0, 53]),
        (7, vec![53; 8]),
        (7, vec![0, 54]),
        (20, vec![16]),
        (22, vec![16]),
        (23, vec![16]),
        (36, vec![]),
        (36, vec![54]),
        (38, vec![]),
        (38, vec![54]),
        (39, vec![]),
        (39, vec![54]),
        (40, vec![36]),
        (42, vec![]),
        (42, vec![4]),
        (42, vec![20]),
        (42, vec![36]),
        (42, vec![40]),
        (43, vec![]),
        (43, vec![20]),
        (43, vec![4]),
        (43, vec![36]),
        (43, vec![40]),
        (62, vec![0, 16, 36, 53]),
    ] {
        assert!(
            validate_reference_kinds(kind, &targets).is_ok(),
            "kind {kind}"
        );
    }
    for kind in [16, 48, 49, 50, 53, 54] {
        assert!(validate_reference_kinds(kind, &[]).is_ok(), "kind {kind}");
    }
    let mut profiles = metadata_decoder();
    assert!(profiles
        .validate_segment_header(&metadata_header(52, 0, &[]), false)
        .is_ok());
    assert!(profiles
        .validate_segment_header(&metadata_header(52, 1, &[]), false)
        .is_ok());
    let mut decoder = metadata_decoder();
    assert!(decoder
        .validate_segment_header(&metadata_header(51, 0, &[]), false)
        .is_ok());
    for (kind, targets) in [
        (0, vec![16]),
        (0, vec![53; 5]),
        (4, vec![16]),
        (4, vec![53; 9]),
        (6, vec![53; 9]),
        (7, vec![53; 9]),
        (16, vec![0]),
        (20, vec![]),
        (22, vec![0]),
        (23, vec![16, 16]),
        (36, vec![0]),
        (40, vec![]),
        (40, vec![0]),
        (42, vec![0]),
        (43, vec![36, 36]),
        (48, vec![0]),
        (49, vec![0]),
        (50, vec![0]),
        (53, vec![53]),
        (54, vec![0]),
    ] {
        assert!(
            validate_reference_kinds(kind, &targets).is_err(),
            "kind {kind}"
        );
    }
    for reserved in [1, 5, 8, 17, 37, 41, 55, 61, 63] {
        assert!(validate_reference_kinds(reserved, &[]).is_err());
    }
}

#[test]
fn page_associations_and_single_intermediate_user_match_section_7_3() {
    for kind in [4, 6, 7, 20, 22, 23, 36, 38, 39, 40, 42, 43, 48, 49, 50] {
        let mut decoder = metadata_decoder();
        assert!(decoder
            .validate_segment_header(&metadata_header(kind, 0, &[]), false)
            .is_err());
    }
    let mut decoder = metadata_decoder();
    assert!(decoder
        .validate_segment_header(&metadata_header(51, 1, &[]), false)
        .is_err());

    for (current_page, target_page, valid) in [
        (0, 0, true),
        (0, 1, false),
        (1, 0, true),
        (1, 1, true),
        (1, 2, false),
    ] {
        let mut decoder = metadata_decoder();
        decoder.segment_metadata.insert(
            1,
            SegmentMetadata {
                kind: 53,
                page: target_page,
                used_by_non_extension: false,
                generic_coding: None,
                refinement_template: None,
                halftone_skip: false,
                numerical_huffman: None,
                multiple_refinement_instances: false,
            },
        );
        assert_eq!(
            decoder
                .validate_segment_header(&metadata_header(0, current_page, &[1]), false)
                .is_ok(),
            valid
        );
    }

    let mut decoder = metadata_decoder();
    decoder.segment_metadata.insert(
        1,
        SegmentMetadata {
            kind: 36,
            page: 1,
            used_by_non_extension: false,
            generic_coding: None,
            refinement_template: None,
            halftone_skip: false,
            numerical_huffman: None,
            multiple_refinement_instances: false,
        },
    );
    decoder
        .validate_segment_header(&metadata_header(42, 1, &[1]), false)
        .unwrap();
    assert!(decoder
        .validate_segment_header(
            &Jbig2SegmentHeader {
                segment_number: 101,
                ..metadata_header(43, 1, &[1])
            },
            false
        )
        .unwrap_err()
        .to_string()
        .contains("multiple non-extension users"));
}

#[test]
fn profile_six_rejects_arithmetic_multiple_aggregation_after_template_check() {
    fn body(ids: &[u32]) -> Vec<u8> {
        let mut data = (ids.len() as u32).to_be_bytes().to_vec();
        for id in ids {
            data.extend_from_slice(&id.to_be_bytes());
        }
        data
    }

    for (profiles, expected) in [
        (vec![1], None),
        (vec![1, 6], Some("profile requires one refinement instance")),
    ] {
        let mut decoder = metadata_decoder();
        decoder.global_profiles = Some(vec![1]);
        decoder.segment_metadata.insert(
            17,
            SegmentMetadata {
                kind: 0,
                page: 3,
                used_by_non_extension: true,
                generic_coding: None,
                refinement_template: Some(1), // Ten-pixel template permitted by F.6.
                halftone_skip: false,
                numerical_huffman: Some(false),
                multiple_refinement_instances: true,
            },
        );
        let result = decoder.process_profiles(3, &body(&profiles));
        match expected {
            None => assert!(result.is_ok(), "{result:?}"),
            Some(message) => assert!(result.unwrap_err().to_string().contains(message)),
        }
    }
}

fn test_segment(id: u32, kind: u8, page: u8, length: u32, body: &[u8]) -> Vec<u8> {
    let mut bytes = id.to_be_bytes().to_vec();
    bytes.extend_from_slice(&[kind, 0, page]);
    bytes.extend_from_slice(&length.to_be_bytes());
    bytes.extend_from_slice(body);
    bytes
}

#[test]
fn direct_region_composition_charges_clipped_work_before_drawing() {
    let mut page_bytes = Vec::new();
    page_bytes.extend_from_slice(&10u32.to_be_bytes());
    page_bytes.extend_from_slice(&10u32.to_be_bytes());
    page_bytes.extend_from_slice(&[0; 11]);
    let page_info = PageInfo::from_bytes(&page_bytes).unwrap();
    let mut bitmap = Bitmap::new(10, 10).unwrap();
    bitmap.set_pixel(0, 0, 1);
    for (x, y, work_limit, should_succeed) in [
        (0, 0, 99, false),
        (0, 0, 100, true),
        (5, 5, 24, false),
        (5, 5, 25, true),
    ] {
        let mut decoder = metadata_decoder();
        decoder.budget = DecodeBudget::configured(
            DecodeLimits {
                max_work: work_limit,
                ..DecodeLimits::default()
            },
            0,
        )
        .unwrap();
        decoder
            .pages
            .insert(1, PageBuffer::new(page_info.clone()).unwrap());
        let info = RegionSegmentInfo {
            width: 10,
            height: 10,
            x,
            y,
            combination_operator: CombinationOperator::Or,
        };
        let result = decoder.store_region(&metadata_header(38, 1, &[]), info, bitmap.clone(), None);
        if should_succeed {
            result.unwrap();
            assert_eq!(decoder.pages[&1].bitmap.get_pixel(x, y), 1);
        } else {
            assert!(matches!(
                result,
                Err(DecodeError::ResourceLimit {
                    resource: LimitKind::Work,
                    ..
                })
            ));
            assert_eq!(decoder.pages[&1].bitmap.get_pixel(x, y), 0);
        }
    }
}

#[test]
fn page_and_intermediate_refinement_copies_charge_work() {
    let stream = include_bytes!(
        "../../../../../tests/fixtures/issue882/jbig2-auxiliary-refinement-page.jb2"
    );
    // The valid chain 36 -> 40 -> 42 makes two 1x1 refinement copies,
    // checks both references and masks the final row's padding bits.
    // The total work charge is 59 units.
    for (limit, should_succeed) in [(58, false), (59, true)] {
        let budget = DecodeBudget::configured(
            DecodeLimits {
                max_work: limit,
                ..DecodeLimits::default()
            },
            stream.len(),
        )
        .unwrap();
        let result = decode_pdf_internal(stream, &[], 1, budget);
        if should_succeed {
            assert_eq!(result.unwrap(), [0x7f]);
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

fn striped_unknown_page() -> Vec<u8> {
    let mut page_info = Vec::new();
    page_info.extend_from_slice(&8u32.to_be_bytes());
    page_info.extend_from_slice(&u32::MAX.to_be_bytes());
    page_info.extend_from_slice(&[0; 8]);
    page_info.push(0);
    page_info.extend_from_slice(&0x8002u16.to_be_bytes());
    let mut data = test_segment(1, 48, 1, page_info.len() as u32, &page_info);
    data.extend_from_slice(&test_segment(2, 50, 1, 4, &1u32.to_be_bytes()));
    data.extend_from_slice(&test_segment(3, 50, 1, 4, &3u32.to_be_bytes()));
    data.extend_from_slice(&test_segment(4, 49, 1, 0, &[]));
    data
}

#[test]
fn unknown_height_striped_page_grows_under_shared_output_and_allocation_limits() {
    let data = striped_unknown_page();
    let decoded = decode_embedded(&data, &[], DecodeLimits::default()).unwrap();
    assert_eq!(decoded.pages[0].height, 4);
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0; 4] }
    );

    let limits = DecodeLimits {
        max_output_bytes: 3,
        ..DecodeLimits::default()
    };
    assert!(matches!(
        decode_embedded(&data, &[], limits),
        Err(DecodeError::ResourceLimit {
            resource: LimitKind::Output,
            limit: 3
        })
    ));
}

#[test]
fn first_stripe_end_row_may_equal_declared_maximum_size() {
    for height in [3u32, u32::MAX] {
        let mut page_info = Vec::new();
        page_info.extend_from_slice(&8u32.to_be_bytes());
        page_info.extend_from_slice(&height.to_be_bytes());
        page_info.extend_from_slice(&[0; 8]);
        page_info.push(0);
        page_info.extend_from_slice(&0x8002u16.to_be_bytes());
        let mut stream = test_segment(1, 48, 1, 19, &page_info);
        stream.extend_from_slice(&test_segment(2, 50, 1, 4, &2u32.to_be_bytes()));
        stream.extend_from_slice(&test_segment(3, 49, 1, 0, &[]));
        let decoded = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
        assert_eq!(decoded.pages[0].height, 3);
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel { data: vec![0; 3] }
        );
    }

    let mut too_large = striped_unknown_page();
    // The first end-of-stripe data starts after page information and its
    // eleven-byte segment header.
    too_large[41..45].copy_from_slice(&3u32.to_be_bytes());
    assert!(decode_embedded(&too_large, &[], DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("stripe exceeds declared maximum size"));
}

#[test]
fn unknown_height_colour_page_accounts_for_transparent_output() {
    let mut data = striped_unknown_page();
    data[11 + 16] = 0x80;
    let decoded = decode_embedded(&data, &[], DecodeLimits::default()).unwrap();
    assert_eq!(decoded.pages[0].height, 4);
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Color {
            palette: vec![],
            indices: vec![0; 32],
            coverage: vec![false; 32],
        }
    );
    let limits = DecodeLimits {
        max_output_bytes: 159,
        ..DecodeLimits::default()
    };
    assert!(matches!(
        decode_embedded(&data, &[], limits),
        Err(DecodeError::ResourceLimit {
            resource: LimitKind::Output,
            limit: 159
        })
    ));
}

fn unknown_height_page_with_region(region_y: u32, last_stripe_y: u32) -> Vec<u8> {
    let mut page_info = Vec::new();
    for value in [2u32, u32::MAX, 0, 0] {
        page_info.extend_from_slice(&value.to_be_bytes());
    }
    page_info.extend_from_slice(&[0x40, 0x80, 0x02]);
    let source = indeterminate_page(2, 2, 1, &[0x26, 0xaa, 0, 0x20, 0x02]);
    let mut region = source[11 + 19..source.len() - 11].to_vec();
    region[..4].copy_from_slice(&3u32.to_be_bytes());
    region[11 + 12..11 + 16].copy_from_slice(&region_y.to_be_bytes());

    let mut stream = test_segment(1, 48, 1, 19, &page_info);
    stream.extend_from_slice(&test_segment(2, 50, 1, 4, &1u32.to_be_bytes()));
    stream.extend_from_slice(&region);
    stream.extend_from_slice(&test_segment(4, 50, 1, 4, &last_stripe_y.to_be_bytes()));
    stream.extend_from_slice(&test_segment(5, 49, 1, 0, &[]));
    stream
}

#[test]
fn unknown_height_page_keeps_region_in_second_stripe() {
    let stream = unknown_height_page_with_region(2, 3);
    let decoded = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!(decoded.pages[0].height, 4);
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0, 0, 0x80, 0]
        }
    );
    let exact = DecodeLimits {
        max_output_bytes: 4,
        ..DecodeLimits::default()
    };
    assert_eq!(
        decode_embedded(&stream, &[], exact).unwrap().pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0, 0, 0x80, 0]
        }
    );
    let one_over = DecodeLimits {
        max_output_bytes: 3,
        ..DecodeLimits::default()
    };
    assert!(matches!(
        decode_embedded(&stream, &[], one_over),
        Err(DecodeError::ResourceLimit {
            resource: LimitKind::Output,
            limit: 3
        })
    ));
}

#[test]
fn end_of_stripe_rejects_regions_crossing_closed_rows() {
    for (region_y, last_stripe_y, reason) in [
        (1, 3, "region modifies a closed stripe"),
        (3, 2, "end-of-stripe closes before region bottom"),
    ] {
        let stream = unknown_height_page_with_region(region_y, last_stripe_y);
        let error = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap_err();
        assert!(
            error.to_string().contains(reason),
            "region_y={region_y}, last_stripe_y={last_stripe_y}: {error}"
        );
    }
}

#[test]
fn page_without_refinement_flag_rejects_refinement_region() {
    let mut page_info = Vec::new();
    page_info.extend_from_slice(&1u32.to_be_bytes());
    page_info.extend_from_slice(&1u32.to_be_bytes());
    page_info.extend_from_slice(&[0; 8]);
    page_info.extend_from_slice(&[0x24, 0, 0]); // Auxiliary bit set; refinement bit 1 clear.
    for kind in [42, 43] {
        let mut stream = test_segment(1, 48, 1, 19, &page_info);
        stream.extend_from_slice(&test_segment(2, kind, 1, 17, &[0; 17]));
        let error = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("page does not permit refinement regions"),
            "segment type {kind}: {error}"
        );
    }
    let mut decoder = metadata_decoder();
    decoder.pages.insert(
        1,
        PageBuffer::from_checked_bitmap(
            PageInfo::from_bytes(&page_info).unwrap(),
            Bitmap::new(1, 1).unwrap(),
            false,
            false,
            false,
            true,
        ),
    );
    let error = decoder
        .check_region(&metadata_header(40, 1, &[1]), &[0; 17], None)
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("page does not permit refinement regions"),
        "{error}"
    );
}

#[test]
fn standalone_decodes_multiple_pages_in_page_number_order() {
    fn page_info(width: u32, height: u32) -> Vec<u8> {
        let mut data = Vec::new();
        data.extend_from_slice(&width.to_be_bytes());
        data.extend_from_slice(&height.to_be_bytes());
        data.extend_from_slice(&[0; 8]);
        data.extend_from_slice(&[0, 0, 0]);
        data
    }

    let mut data = test_segment(1, 48, 2, 19, &page_info(16, 1));
    data.extend_from_slice(&test_segment(2, 49, 2, 0, &[]));
    data.extend_from_slice(&test_segment(3, 48, 1, 19, &page_info(8, 1)));
    data.extend_from_slice(&test_segment(4, 49, 1, 0, &[]));
    data.extend_from_slice(&test_segment(5, 51, 0, 0, &[]));

    let mut file = JBIG2_FILE_ID.to_vec();
    file.push(3); // Sequential organization with an unknown page count.
    file.extend_from_slice(&data);
    let decoded = decode_file(&file, DecodeLimits::default()).unwrap();
    assert_eq!(
        decoded
            .pages
            .iter()
            .map(|page| page.number)
            .collect::<Vec<_>>(),
        [1, 2]
    );
    assert_eq!(decoded.pages[0].width, 8);
    assert_eq!(decoded.pages[1].width, 16);
}

#[test]
fn standalone_requires_page_number_one() {
    let mut page_info = Vec::new();
    page_info.extend_from_slice(&8u32.to_be_bytes());
    page_info.extend_from_slice(&1u32.to_be_bytes());
    page_info.extend_from_slice(&[0; 11]);
    let mut file = JBIG2_FILE_ID.to_vec();
    file.push(3); // Sequential organization with an unknown page count.
    file.extend_from_slice(&test_segment(1, 48, 2, 19, &page_info));
    file.extend_from_slice(&test_segment(2, 49, 2, 0, &[]));
    file.extend_from_slice(&test_segment(3, 51, 0, 0, &[]));
    let error = decode_file(&file, DecodeLimits::default()).unwrap_err();
    assert!(error.to_string().contains("page 1"), "{error}");
}

#[test]
fn page_information_allows_auxiliary_buffer_capability_without_auxiliary_regions() {
    let mut page_info = Vec::new();
    page_info.extend_from_slice(&8u32.to_be_bytes());
    page_info.extend_from_slice(&1u32.to_be_bytes());
    page_info.extend_from_slice(&[0; 8]);
    page_info.extend_from_slice(&[0x20, 0, 0]); // T.88 7.4.8.5 bit 5.
    let mut stream = test_segment(1, 48, 1, 19, &page_info);
    stream.extend_from_slice(&test_segment(2, 49, 1, 0, &[]));
    let decoded = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0] }
    );

    // T.88 7.4.8.5 forbids an intermediate region when bit 5 is clear.
    page_info[16] = 0;
    let mut region = Vec::new();
    region.extend_from_slice(&1u32.to_be_bytes());
    region.extend_from_slice(&1u32.to_be_bytes());
    region.extend_from_slice(&[0; 9]);
    let mut forbidden = test_segment(1, 48, 1, 19, &page_info);
    forbidden.extend_from_slice(&test_segment(2, 36, 1, 17, &region));
    let error = decode_embedded(&forbidden, &[], DecodeLimits::default()).unwrap_err();
    assert!(error.to_string().contains("auxiliary buffer"), "{error}");
}

#[test]
fn colour_capable_blank_page_has_transparent_background() {
    let mut page_info = Vec::new();
    page_info.extend_from_slice(&3u32.to_be_bytes());
    page_info.extend_from_slice(&2u32.to_be_bytes());
    page_info.extend_from_slice(&[0; 8]);
    page_info.extend_from_slice(&[0x84, 0, 0]); // Colour bit and black default pixel.
    let mut stream = test_segment(1, 48, 1, 19, &page_info);
    stream.extend_from_slice(&test_segment(2, 49, 1, 0, &[]));
    let exact = DecodeLimits {
        max_output_bytes: 30, // Six u32 indices and six coverage flags.
        ..DecodeLimits::default()
    };
    let page = decode_embedded(&stream, &[], exact).unwrap();
    assert_eq!(
        page.pages[0].pixels,
        PagePixels::Color {
            palette: vec![],
            indices: vec![0; 6],
            coverage: vec![false; 6],
        }
    );
    let too_small = DecodeLimits {
        max_output_bytes: 29,
        ..DecodeLimits::default()
    };
    assert!(decode_embedded(&stream, &[], too_small).is_err());

    let pdf_stream = &stream[..stream.len() - 11]; // PDF omits End of page.
    let budget = DecodeBudget::configured(DecodeLimits::default(), pdf_stream.len()).unwrap();
    let error = decode_pdf_internal(pdf_stream, &[], 30, budget).unwrap_err();
    assert!(error.to_string().contains("bilevel output"), "{error}");
}

#[test]
fn colour_capable_page_accepts_existing_binary_region() {
    let mut stream = indeterminate_page(2, 2, 1, &[0x26, 0xaa, 0, 0x20, 0x02]);
    stream[11 + 16] |= 0x80; // Page information bit 7.
    let decoded = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Color {
            palette: vec![colour::black()],
            indices: vec![0; 4],
            coverage: vec![true, false, false, false],
        }
    );
}

#[test]
fn colour_capable_page_renders_bilevel_replace_region_as_black() {
    let mut page_info = Vec::new();
    for value in [2u32, 1, 0, 0] {
        page_info.extend_from_slice(&value.to_be_bytes());
    }
    page_info.extend_from_slice(&[0xc0, 0, 0]);
    let mut region = Vec::new();
    for value in [2u32, 1, 0, 0] {
        region.extend_from_slice(&value.to_be_bytes());
    }
    region.extend_from_slice(&[0x04, 1]); // Binary REPLACE, MMR.
    region.extend_from_slice(&[0x26, 0xaa, 0, 0x20, 0x02]);
    let mut stream = test_segment(1, 48, 1, 19, &page_info);
    stream.extend_from_slice(&test_segment(2, 38, 1, region.len() as u32, &region));
    stream.extend_from_slice(&test_segment(3, 49, 1, 0, &[]));
    let decoded = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Color {
            palette: vec![PaletteColor {
                color_space: ColorSpace::Rgb,
                samples: ComponentSamples::U8([0, 0, 0]),
            }],
            indices: vec![0; 2],
            coverage: vec![true, false],
        }
    );
    let mut unsupported_operator = stream.clone();
    unsupported_operator[30 + 11 + 16] = 0; // Binary OR on a colour page.
    assert!(
        decode_embedded(&unsupported_operator, &[], DecodeLimits::default())
            .unwrap_err()
            .to_string()
            .contains("colour page region composition")
    );
}

#[test]
fn coloured_intermediate_generic_refines_to_bilevel_black() {
    let mut stream =
        include_bytes!("../../../../../tests/fixtures/issue882/jbig2-auxiliary-generic-page.jb2")
            .to_vec();
    stream[27] |= 0x80; // Page may contain coloured segments.
    stream[57] |= 0x08; // Intermediate generic region COLEXTFLAG.
    stream[37..41].copy_from_slice(&23u32.to_be_bytes());
    stream.splice(60..60, 4u32.to_be_bytes()); // Default palette red ID.
    stream.extend_from_slice(&test_segment(3, 49, 1, 0, &[]));
    let decoded = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Color {
            palette: vec![PaletteColor {
                color_space: ColorSpace::Rgb,
                samples: ComponentSamples::U8([0, 0, 0]),
            }],
            indices: vec![0],
            coverage: vec![true],
        }
    );
    let mut file = JBIG2_FILE_ID.to_vec();
    file.push(0x0b); // Sequential, unknown page count, colour capability.
    file.extend_from_slice(&stream);
    file.extend_from_slice(&test_segment(4, 51, 0, 0, &[]));
    assert_eq!(
        decode_file(&file, DecodeLimits::default()).unwrap().pages[0].pixels,
        decoded.pages[0].pixels
    );
    file[8] &= !8;
    assert!(decode_file(&file, DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("not declared"));
    let mut unused = stream[..64].to_vec();
    unused.extend_from_slice(&test_segment(2, 49, 1, 0, &[]));
    assert!(decode_embedded(&unused, &[], DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("unused auxiliary buffer"));
}

#[test]
fn colour_generic_region_uses_default_palette_and_transparent_background() {
    let mut page_info = Vec::new();
    for value in [2u32, 2, 0, 0] {
        page_info.extend_from_slice(&value.to_be_bytes());
    }
    page_info.extend_from_slice(&[0xc0, 0, 0]); // Colour page, region operator override.
    let mut region = Vec::new();
    for value in [2u32, 1, 0, 0] {
        region.extend_from_slice(&value.to_be_bytes());
    }
    region.extend_from_slice(&[0x0c, 1]); // Colour extension, REPLACE, MMR.
    region.extend_from_slice(&[0x26, 0xaa, 0, 0x20, 0x02]);
    region.extend_from_slice(&4u32.to_be_bytes()); // Default palette red.
    let mut stream = test_segment(1, 48, 1, 19, &page_info);
    stream.extend_from_slice(&test_segment(2, 38, 1, region.len() as u32, &region));
    stream.extend_from_slice(&test_segment(3, 49, 1, 0, &[]));
    let page = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        page.pages[0].pixels,
        PagePixels::Color {
            palette: vec![PaletteColor {
                color_space: ColorSpace::Rgb,
                samples: ComponentSamples::U8([255, 0, 0]),
            }],
            indices: vec![0; 4],
            coverage: vec![true, false, false, false],
        }
    );

    let mut no_page_capability = stream.clone();
    no_page_capability[11 + 16] &= !0x80;
    let error = decode_embedded(&no_page_capability, &[], DecodeLimits::default()).unwrap_err();
    assert!(
        error.to_string().contains("page colour capability"),
        "{error}"
    );

    let mut wrong_operator = stream.clone();
    wrong_operator[30 + 11 + 16] = 0x08;
    let error = decode_embedded(&wrong_operator, &[], DecodeLimits::default()).unwrap_err();
    assert!(error.to_string().contains("requires REPLACE"), "{error}");

    let mut binary_or = region.clone();
    binary_or.truncate(binary_or.len() - 4); // No foreground colour ID.
    binary_or[16] = 0; // OR with the page's OR default.
    let mut page_operator_info = page_info.clone();
    page_operator_info[16] &= !0x40; // Disable region operator override.
    let mut page_operator = test_segment(1, 48, 1, 19, &page_operator_info);
    page_operator.extend_from_slice(&test_segment(2, 38, 1, binary_or.len() as u32, &binary_or));
    page_operator.extend_from_slice(&test_segment(3, 49, 1, 0, &[]));
    let error = decode_embedded(&page_operator, &[], DecodeLimits::default()).unwrap_err();
    assert!(error.to_string().contains("requires REPLACE"), "{error}");

    let mut missing_palette = stream.clone();
    let id_start = missing_palette.len() - 11 - 4;
    missing_palette[id_start..id_start + 4].copy_from_slice(&32u32.to_be_bytes());
    let error = decode_embedded(&missing_palette, &[], DecodeLimits::default()).unwrap_err();
    assert!(
        error.to_string().contains("exceeds referred palettes"),
        "{error}"
    );

    let mut file = JBIG2_FILE_ID.to_vec();
    file.push(0x0b); // Sequential, unknown page count, colour capability.
    file.extend_from_slice(&stream);
    file.extend_from_slice(&test_segment(4, 51, 0, 0, &[]));
    assert!(matches!(
        decode_file(&file, DecodeLimits::default()).unwrap().pages[0].pixels,
        PagePixels::Color { .. }
    ));
    file[8] &= !8;
    let error = decode_file(&file, DecodeLimits::default()).unwrap_err();
    assert!(error.to_string().contains("not declared"), "{error}");

    let mut indeterminate = indeterminate_page(2, 2, 1, &[0x26, 0xaa, 0, 0x20, 0x02]);
    indeterminate[11 + 16] |= 0x80;
    indeterminate[30 + 11 + 16] = 0x0c;
    let error = decode_embedded(&indeterminate, &[], DecodeLimits::default()).unwrap_err();
    assert!(
        error.to_string().contains("foreground ID boundary"),
        "{error}"
    );

    // REPLACE also replaces the first region's foreground with transparency.
    stream.truncate(stream.len() - 11);
    let mut transparent = Vec::new();
    for value in [2u32, 1, 0, 0] {
        transparent.extend_from_slice(&value.to_be_bytes());
    }
    transparent.extend_from_slice(&[0x0c, 1, 0x80]);
    transparent.extend_from_slice(&6u32.to_be_bytes());
    stream.extend_from_slice(&test_segment(
        3,
        38,
        1,
        transparent.len() as u32,
        &transparent,
    ));
    stream.extend_from_slice(&test_segment(4, 49, 1, 0, &[]));
    let replaced = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
    let PagePixels::Color { coverage, .. } = &replaced.pages[0].pixels else {
        panic!("expected colour output");
    };
    assert_eq!(coverage, &[false; 4]);
}

#[test]
fn colour_generic_region_resolves_referred_palette() {
    let mut page_info = Vec::new();
    for value in [2u32, 1, 0, 0] {
        page_info.extend_from_slice(&value.to_be_bytes());
    }
    page_info.extend_from_slice(&[0xc0, 0, 0]);
    let mut region = Vec::new();
    for value in [2u32, 1, 0, 0] {
        region.extend_from_slice(&value.to_be_bytes());
    }
    region.extend_from_slice(&[0x0c, 1, 0x26, 0xaa, 0, 0x20, 0x02]);
    region.extend_from_slice(&32u32.to_be_bytes());
    let mut stream = test_segment(1, 48, 1, 19, &page_info);
    let palette_data = [0, 3, 1, 0, 0, 0, 1, 12, 34, 56];
    let mut palette_segment = test_segment(2, 54, 1, 10, &palette_data);
    palette_segment[5] = 1; // Retain the palette until the region refers to it.
    stream.extend_from_slice(&palette_segment);
    stream.extend_from_slice(&3u32.to_be_bytes());
    stream.extend_from_slice(&[38, 0x20, 2, 1]); // One reference to palette segment 2.
    stream.extend_from_slice(&(region.len() as u32).to_be_bytes());
    stream.extend_from_slice(&region);
    stream.extend_from_slice(&test_segment(4, 49, 1, 0, &[]));
    let decoded = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Color {
            palette: vec![PaletteColor {
                color_space: ColorSpace::Rgb,
                samples: ComponentSamples::U8([12, 34, 56]),
            }],
            indices: vec![0; 2],
            coverage: vec![true, false],
        }
    );
}

#[test]
fn coloured_regions_keep_distinct_pixels_and_transparent_replace() {
    let mut page_info = Vec::new();
    for value in [2u32, 1, 0, 0] {
        page_info.extend_from_slice(&value.to_be_bytes());
    }
    page_info.extend_from_slice(&[0xc0, 0, 0]);
    let mut stream = test_segment(1, 48, 1, 19, &page_info);
    let region = |width: u32, x: u32, id: u32, mmr: &[u8]| {
        let mut data = Vec::new();
        for value in [width, 1, x, 0] {
            data.extend_from_slice(&value.to_be_bytes());
        }
        data.extend_from_slice(&[0x0c, 1]);
        data.extend_from_slice(mmr);
        data.extend_from_slice(&id.to_be_bytes());
        data
    };
    let black_then_white = [0x26, 0xaa, 0, 0x20, 0x02];
    let first = region(2, 0, 4, &black_then_white);
    let second = region(2, 1, 6, &black_then_white);
    stream.extend_from_slice(&test_segment(2, 38, 1, first.len() as u32, &first));
    stream.extend_from_slice(&test_segment(3, 38, 1, second.len() as u32, &second));
    let mut with_end = stream.clone();
    with_end.extend_from_slice(&test_segment(4, 49, 1, 0, &[]));
    let decoded = decode_embedded(&with_end, &[], DecodeLimits::default()).unwrap();
    let palette = vec![
        PaletteColor {
            color_space: ColorSpace::Rgb,
            samples: ComponentSamples::U8([255, 0, 0]),
        },
        PaletteColor {
            color_space: ColorSpace::Rgb,
            samples: ComponentSamples::U8([0, 0, 255]),
        },
    ];
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Color {
            palette: palette.clone(),
            indices: vec![0, 1],
            coverage: vec![true, true],
        }
    );

    let mut binary_replace = Vec::new();
    for value in [2u32, 1, 0, 0] {
        binary_replace.extend_from_slice(&value.to_be_bytes());
    }
    binary_replace.extend_from_slice(&[0x04, 1]);
    binary_replace.extend_from_slice(&black_then_white);
    let mut mixed = stream.clone();
    mixed.extend_from_slice(&test_segment(
        4,
        38,
        1,
        binary_replace.len() as u32,
        &binary_replace,
    ));
    mixed.extend_from_slice(&test_segment(5, 49, 1, 0, &[]));
    let mixed = decode_embedded(&mixed, &[], DecodeLimits::default()).unwrap();
    let mut mixed_palette = palette.clone();
    mixed_palette.push(colour::black());
    assert_eq!(
        mixed.pages[0].pixels,
        PagePixels::Color {
            palette: mixed_palette,
            indices: vec![2, 0],
            coverage: vec![true, false],
        }
    );

    // A white REPLACE bitmap clears red while leaving the adjacent blue pixel.
    let transparent = region(1, 0, 6, &[0x80]);
    stream.extend_from_slice(&test_segment(
        4,
        38,
        1,
        transparent.len() as u32,
        &transparent,
    ));
    stream.extend_from_slice(&test_segment(5, 49, 1, 0, &[]));
    let cleared = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        cleared.pages[0].pixels,
        PagePixels::Color {
            palette,
            indices: vec![0, 1],
            coverage: vec![false, true],
        }
    );
}

#[test]
fn colour_text_section_is_checked_before_entropy() {
    let mut page_info = Vec::new();
    for value in [1u32, 1, 0, 0] {
        page_info.extend_from_slice(&value.to_be_bytes());
    }
    page_info.extend_from_slice(&[0xc0, 0, 0]);
    let mut region = Vec::new();
    for value in [1u32, 1, 0, 0] {
        region.extend_from_slice(&value.to_be_bytes());
    }
    region.push(0x0c); // Colour and external REPLACE.
    region.extend_from_slice(&0u16.to_be_bytes()); // Text flags.
    region.extend_from_slice(&0u32.to_be_bytes()); // Zero symbol instances.
    region.extend_from_slice(&[1, 1, 0, 0, 0, 0, 0, 0, 0, 10]);
    let mut stream = test_segment(1, 48, 1, 19, &page_info);
    stream.extend_from_slice(&test_segment(2, 6, 1, region.len() as u32, &region));
    stream.extend_from_slice(&test_segment(3, 49, 1, 0, &[]));
    let error = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap_err();
    assert!(error.to_string().contains("arithmetic"), "{error}");

    let section_count_offset = 30 + 11 + 17 + 2 + 4 + 2;
    stream[section_count_offset] = 1;
    let error = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap_err();
    assert!(error.to_string().contains("count differs"), "{error}");
}

#[test]
fn unused_intermediate_region_cannot_leave_an_auxiliary_buffer_at_page_end() {
    let mut page_info = Vec::new();
    page_info.extend_from_slice(&8u32.to_be_bytes());
    page_info.extend_from_slice(&1u32.to_be_bytes());
    page_info.extend_from_slice(&[0; 8]);
    page_info.extend_from_slice(&[0x20, 0, 0]);
    let mut region = Vec::new();
    region.extend_from_slice(&8u32.to_be_bytes());
    region.extend_from_slice(&1u32.to_be_bytes());
    region.extend_from_slice(&[0; 8]);
    region.extend_from_slice(&[0, 1, 0x80]); // OR, MMR, one white row.
    let mut stream = test_segment(1, 48, 1, 19, &page_info);
    stream.extend_from_slice(&test_segment(2, 36, 1, region.len() as u32, &region));
    let budget = DecodeBudget::configured(DecodeLimits::default(), stream.len()).unwrap();
    let pdf_error = decode_pdf_internal(&stream, &[], 1, budget).unwrap_err();
    assert!(
        pdf_error.to_string().contains("auxiliary buffer"),
        "{pdf_error}"
    );
    stream.extend_from_slice(&test_segment(3, 49, 1, 0, &[]));
    let error = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap_err();
    assert!(error.to_string().contains("auxiliary buffer"), "{error}");
}

#[test]
fn standalone_extended_template_requires_file_capability_bit() {
    let mut segments = include_bytes!(
        "../../../../../tests/fixtures/issue882/extended-template-indeterminate-page.jb2"
    )
    .to_vec();
    segments.extend_from_slice(&test_segment(4, 51, 0, 0, &[]));

    let mut unmarked = JBIG2_FILE_ID.to_vec();
    unmarked.push(3); // Sequential, unknown page count; no EXTTEMPLATE bit.
    unmarked.extend_from_slice(&segments);
    assert!(decode_file(&unmarked, DecodeLimits::default()).is_err());

    let mut marked = JBIG2_FILE_ID.to_vec();
    marked.push(7); // Bit 2 declares the extended generic template.
    marked.extend_from_slice(&segments);
    let decoded = decode_file(&marked, DecodeLimits::default()).unwrap();
    assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (1, 1));
}

#[test]
fn page_associated_extension_cannot_follow_end_of_page() {
    let mut page_info = Vec::new();
    for value in [1u32, 1, 0, 0] {
        page_info.extend_from_slice(&value.to_be_bytes());
    }
    page_info.extend_from_slice(&[0, 0, 0]);
    let mut stream = test_segment(1, 48, 1, 19, &page_info);
    stream.extend_from_slice(&test_segment(2, 49, 1, 0, &[]));
    stream.extend_from_slice(&test_segment(3, 62, 1, 4, &1u32.to_be_bytes()));
    let error = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap_err();
    assert!(error.to_string().contains("segment follows end-of-page"));
}

fn indeterminate_page(width: u32, declared_height: u32, flags: u8, coded: &[u8]) -> Vec<u8> {
    let mut page_info = Vec::new();
    for value in [width, 2, 0, 0] {
        page_info.extend_from_slice(&value.to_be_bytes());
    }
    page_info.extend_from_slice(&[0x40, 0, 0]); // Region operator overrides the page default.
    let mut region = Vec::new();
    for value in [width, declared_height, 0, 0] {
        region.extend_from_slice(&value.to_be_bytes());
    }
    region.extend_from_slice(&[4, flags]); // REPLACE and generic-region flags.
    region.extend_from_slice(coded);
    let marker = if flags & 1 == 0 { [0xff, 0xac] } else { [0, 0] };
    region.extend_from_slice(&marker);
    region.extend_from_slice(&1u32.to_be_bytes());
    let mut data = test_segment(1, 48, 1, page_info.len() as u32, &page_info);
    data.extend_from_slice(&test_segment(2, 38, 1, u32::MAX, &region));
    data.extend_from_slice(&test_segment(3, 49, 1, 0, &[]));
    data
}

#[test]
fn indeterminate_generic_regions_stop_at_marker_and_use_actual_rows() {
    let mmr = indeterminate_page(2, 2, 1, &[0x26, 0xaa, 0, 0x20, 0x02]);
    let decoded = decode_embedded(&mmr, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0x80, 0]
        }
    );

    // Template 3 with nominal AT (-1,0); FF AC is both MQ termination and trailer marker.
    let arithmetic = indeterminate_page(1, 2, 6, &[0xff, 0]);
    let decoded = decode_embedded(&arithmetic, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0x80, 0]
        }
    );
}

#[test]
fn standalone_sequential_accepts_indeterminate_mmr_and_arithmetic_lengths() {
    for (width, flags, coded, expected) in [
        (2, 1, &[0x26, 0xaa, 0, 0x20, 0x02][..], vec![0x80, 0]),
        (1, 6, &[0xff, 0][..], vec![0x80, 0]),
    ] {
        let mut file = b"\x97JB2\r\n\x1a\n\x01\x00\x00\x00\x01".to_vec();
        file.extend_from_slice(&indeterminate_page(width, 2, flags, coded));
        file.extend_from_slice(&test_segment(4, 51, 0, 0, &[]));
        let decoded = decode_file(&file, DecodeLimits::default()).unwrap();
        assert_eq!(decoded.pages.len(), 1);
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel { data: expected }
        );
    }
}

#[test]
fn immediate_region_coordinates_outside_page_do_not_wrap() {
    let source = indeterminate_page(2, 2, 1, &[0x26, 0xaa, 0, 0x20, 0x02]);
    // Page header/body: 11+19 bytes; region header: 11 bytes; region info
    // starts with width and height before its x/y coordinates.
    let x_offset = 11 + 19 + 11 + 8;
    for offset in [x_offset, x_offset + 4] {
        let mut data = source.clone();
        data[offset..offset + 4].copy_from_slice(&u32::MAX.to_be_bytes());
        let decoded = decode_embedded(&data, &[], DecodeLimits::default()).unwrap();
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel { data: vec![0; 2] }
        );
    }
}

#[test]
fn direct_region_operator_must_match_page_default_without_override() {
    let mut stream = indeterminate_page(2, 2, 1, &[0x26, 0xaa, 0, 0x20, 0x02]);
    stream[11 + 16] = 0; // Page default OR; region override disabled.
    let region_operator_offset = 11 + 19 + 11 + 16;
    assert!(decode_embedded(&stream, &[], DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("region operator differs from page default"));
    stream[region_operator_offset] = 0; // The same region now declares OR.
    let decoded = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0x80, 0]
        }
    );
}

#[test]
fn immediate_region_combination_operators_match_pixel_truth_tables() {
    // The MMR region contains one row with only pixel (0,0) set. The second
    // page row retains its default. Each row is masked to its two visible bits.
    let cases = [
        (false, 0, [0x80, 0]),   // OR
        (false, 1, [0, 0]),      // AND
        (false, 2, [0x80, 0]),   // XOR
        (false, 3, [0x40, 0]),   // XNOR
        (false, 4, [0x80, 0]),   // REPLACE
        (true, 0, [0xc0, 0xc0]), // OR
        (true, 1, [0x80, 0xc0]), // AND
        (true, 2, [0x40, 0xc0]), // XOR
        (true, 3, [0x80, 0xc0]), // XNOR
        (true, 4, [0x80, 0xc0]), // REPLACE
    ];
    for (black_default, operator, expected) in cases {
        for override_page in [true, false] {
            if !override_page && operator == 4 {
                continue; // The page default operator has only four values.
            }
            let mut stream = indeterminate_page(2, 2, 1, &[0x26, 0xaa, 0, 0x20, 0x02]);
            stream[11 + 16] = if override_page { 0x40 } else { operator << 3 }
                | if black_default { 4 } else { 0 };
            stream[11 + 19 + 11 + 16] = operator;
            let decoded = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
            let PagePixels::Bilevel { data } = &decoded.pages[0].pixels else {
                panic!("expected bilevel page");
            };
            assert_eq!(
                data.iter().map(|byte| byte & 0xc0).collect::<Vec<_>>(),
                expected,
                "default={black_default}, operator={operator}, override={override_page}"
            );
        }
    }
}

#[test]
fn immediate_regions_overlap_and_clip_at_the_page_edge() {
    let source = indeterminate_page(2, 2, 1, &[0x26, 0xaa, 0, 0x20, 0x02]);
    let page_info_end = 11 + 19;
    let end_of_page_start = source.len() - 11;
    let region = &source[page_info_end..end_of_page_start];
    let mut stream = source[..end_of_page_start].to_vec();

    let mut xor = region.to_vec();
    xor[..4].copy_from_slice(&3u32.to_be_bytes());
    xor[11 + 16] = 2; // XOR the first black pixel back to white.
    stream.extend_from_slice(&xor);

    let mut clipped = region.to_vec();
    clipped[..4].copy_from_slice(&4u32.to_be_bytes());
    clipped[11 + 8..11 + 12].copy_from_slice(&1u32.to_be_bytes());
    clipped[11 + 16] = 0; // OR the black pixel at the right page edge.
    stream.extend_from_slice(&clipped);
    stream.extend_from_slice(&test_segment(5, 49, 1, 0, &[]));

    let decoded = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0x40, 0]
        }
    );
}

#[test]
fn indeterminate_generic_framing_rejects_invalid_boundaries() {
    let valid = indeterminate_page(2, 2, 1, &[0x26, 0xaa, 0, 0x20, 0x02]);
    let marker = valid
        .windows(6)
        .position(|bytes| bytes == [0, 0, 0, 0, 0, 1])
        .unwrap();

    let mut excessive_rows = valid.clone();
    excessive_rows[marker + 2..marker + 6].copy_from_slice(&3u32.to_be_bytes());
    assert!(
        decode_embedded(&excessive_rows, &[], DecodeLimits::default())
            .unwrap_err()
            .to_string()
            .contains("row count exceeds declared height")
    );

    let mut missing = valid.clone();
    missing[marker] = 1;
    assert!(decode_embedded(&missing, &[], DecodeLimits::default()).is_err());

    let mut wrong_kind = valid;
    let unknown_length = wrong_kind
        .windows(4)
        .position(|bytes| bytes == [0xff; 4])
        .unwrap();
    wrong_kind[unknown_length - 3] = 39;
    assert!(decode_embedded(&wrong_kind, &[], DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("only valid for an immediate generic region"));
}

#[test]
fn indeterminate_marker_and_row_count_have_exact_byte_boundaries() {
    for (source, marker) in [
        (
            indeterminate_page(2, 2, 1, &[0x26, 0xaa, 0, 0x20, 0x02]),
            [0, 0],
        ),
        (indeterminate_page(1, 2, 6, &[0xff, 0]), [0xff, 0xac]),
    ] {
        let remaining = &source[41..]; // After page data and region header.
        let marker_at = 18
            + remaining[18..]
                .windows(2)
                .position(|pair| pair == marker)
                .unwrap();
        let header = Jbig2SegmentHeader {
            segment_number: 2,
            flags: 38,
            segment_type: 38,
            page_association: 1,
            data_length: u32::MAX,
            referred_to_segments: Vec::new(),
            header_length: 11,
        };
        for cut in marker_at..marker_at + 6 {
            let mut budget =
                DecodeBudget::configured(DecodeLimits::default(), source.len()).unwrap();
            assert!(
                segment_body(&header, &remaining[..cut], &mut budget).is_err(),
                "marker={marker:02x?} cut={cut}"
            );
        }
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), source.len()).unwrap();
        let body = segment_body(&header, remaining, &mut budget).unwrap();
        assert_eq!(body.consumed, marker_at + 6);
        assert_eq!(body.actual_rows, Some(1));
        assert!(
            remaining.len() > body.consumed,
            "following segment must remain"
        );
    }
}

#[test]
fn indeterminate_generic_region_may_report_zero_actual_rows() {
    let mut data = indeterminate_page(2, 2, 1, &[]);
    let trailer = data
        .windows(6)
        .position(|bytes| bytes == [0, 0, 0, 0, 0, 1])
        .unwrap();
    data[trailer + 5] = 0;
    let decoded = decode_embedded(&data, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0, 0] }
    );
}

#[test]
fn zero_row_indeterminate_generic_region_rejects_entropy_data() {
    let mut data = indeterminate_page(2, 2, 1, &[0x7f]);
    let trailer = data
        .windows(6)
        .position(|bytes| bytes == [0, 0, 0, 0, 0, 1])
        .unwrap();
    data[trailer + 5] = 0;
    assert!(
        decode_embedded(&data, &[], DecodeLimits::default()).is_err(),
        "a zero-row generic region cannot discard a coded byte"
    );
}

#[test]
fn indeterminate_marker_scan_uses_the_shared_work_budget() {
    let data = indeterminate_page(2, 2, 1, &[0x26, 0xaa, 0, 0x20, 0x02]);
    let remaining = &data[41..]; // Page segment (30), generic header (11).
    let header = Jbig2SegmentHeader {
        segment_number: 2,
        flags: 38,
        segment_type: 38,
        page_association: 1,
        data_length: u32::MAX,
        referred_to_segments: Vec::new(),
        header_length: 11,
    };
    for limit in [5, 6] {
        let mut budget = DecodeBudget::configured(
            DecodeLimits {
                max_work: limit,
                ..DecodeLimits::default()
            },
            data.len(),
        )
        .unwrap();
        let result = segment_body(&header, remaining, &mut budget);
        if limit == 5 {
            assert!(matches!(
                result.unwrap_err(),
                DecodeError::ResourceLimit {
                    resource: LimitKind::Work,
                    ..
                }
            ));
        } else {
            let body = result.unwrap();
            assert_eq!(
                (body.payload.len(), body.consumed, body.actual_rows),
                (23, 29, Some(1))
            );
        }
    }
}

#[test]
fn refinement_and_composition_share_the_cumulative_pixel_budget() {
    let globals =
        include_bytes!("../../../../../tests/fixtures/issue882/huffman-refined-text-1-globals.jb2");
    let page =
        include_bytes!("../../../../../tests/fixtures/issue882/huffman-refined-text-1-page.jb2");
    // Six 6x6 bitmap/composition operations + four headers + one reference =220.
    // The fixture has one active length1 run-code and one length1 symbol-code:
    // two canonical constructions at97 units, two export runs and one
    // declared text instance uses417 work units; the EOP header consumes one more.
    // The immediate 6x6 region also composes 36 pixels onto the page.
    // Header references and retention flags add five units across both streams.
    // End-of-page scans four metadata entries (global, page, text, EOP), and
    // retention application checks five flags across those four segments.
    // The text region's dictionary reference adds three validation scans
    // and one strict forward-reference check. Importing the one symbol
    // charges two reference scans, one clone and one Huffman-table scan.
    for limit in [475, 476] {
        let mut decoder = BoundedDecoder {
            budget: DecodeBudget::with_work_limit(6, limit),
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
        decoder.strict_segments(globals, true, &mut seen).unwrap();
        let result = decoder.strict_segments(page, false, &mut seen);
        if limit == 475 {
            assert!(matches!(
                result.unwrap_err(),
                DecodeError::ResourceLimit {
                    resource: LimitKind::Work,
                    ..
                }
            ));
        } else {
            result.unwrap();
            let samples: Vec<_> = decoder.pages[&3]
                .finalize()
                .iter()
                .map(|byte| !byte)
                .collect();
            assert_eq!(
                samples,
                include_bytes!(
                    "../../../../../tests/fixtures/issue882/huffman-refined-text-1-samples.bin"
                )
            );
        }
    }
}

#[test]
fn repeated_regions_share_one_work_budget() {
    fn segment(id: u32, kind: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = id.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[kind, 0, 1]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }
    let mut decoder = BoundedDecoder {
        // Two MMR regions each charge their encoded byte as eight work units
        // and 16 pixels for direct page composition.
        // Parsing and applying one retention flag for each of the first three
        // headers adds six units to the original threshold.
        budget: DecodeBudget::with_work_limit(2, 137),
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
    let mut page = Vec::new();
    for value in [8u32, 2, 0, 0] {
        page.extend_from_slice(&value.to_be_bytes());
    }
    page.extend_from_slice(&[0, 0, 0]);
    decoder
        .strict_segments(&segment(1, 48, &page), false, &mut seen)
        .unwrap();
    let mut region = page[..16].to_vec();
    region.extend_from_slice(&[0, 1, 0xc0]); // Two all-white rows, vertical(0).
    for id in [2, 3] {
        decoder
            .strict_segments(&segment(id, 38, &region), false, &mut seen)
            .unwrap();
    }
    let error = decoder
        .strict_segments(&segment(4, 38, &region), false, &mut seen)
        .unwrap_err();
    assert!(
        matches!(
            error,
            DecodeError::ResourceLimit {
                resource: LimitKind::Work,
                ..
            }
        ),
        "{error}"
    );
}

#[cfg(test)]
mod globals_storage_tests {
    use super::*;
    use std::borrow::Cow;

    fn params(data: Vec<u8>, filtered: bool) -> PdfDictionary {
        let mut dict = PdfDictionary::new();
        if filtered {
            dict.insert(
                "Filter".into(),
                PdfObject::Name(crate::parser::objects::PdfName("ASCIIHexDecode".into())),
            );
        }
        let mut params = PdfDictionary::new();
        params.insert(
            "JBIG2Globals".into(),
            PdfObject::Stream(crate::parser::objects::PdfStream { dict, data }),
        );
        params
    }

    #[test]
    fn unfiltered_globals_are_borrowed_without_payload_allocation() {
        let params = params(vec![1, 2, 3], false);
        let mut budget = DecodeBudget::configured(
            DecodeLimits {
                max_allocation_bytes: 0,
                ..DecodeLimits::default()
            },
            0,
        )
        .unwrap();
        let globals =
            crate::parser::filters::decode_jbig2_globals(Some(&params), 3, &mut budget).unwrap();
        assert!(matches!(globals, Cow::Borrowed(_)));
        assert_eq!(globals.as_ref(), &[1, 2, 3]);
    }

    #[test]
    fn filtered_globals_storage_is_charged_to_the_codec_budget() {
        let params = params(b"010203>".to_vec(), true);
        let mut budget = DecodeBudget::configured(
            DecodeLimits {
                max_allocation_bytes: 2,
                ..DecodeLimits::default()
            },
            0,
        )
        .unwrap();
        assert!(matches!(
            crate::parser::filters::decode_jbig2_globals(Some(&params), 7, &mut budget),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Allocation,
                limit: 2
            })
        ));
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
        assert_eq!(
            crate::parser::filters::decode_jbig2_globals(Some(&params), 7, &mut budget)
                .unwrap()
                .as_ref(),
            &[1, 2, 3]
        );
    }

    #[test]
    fn globals_filter_name_storage_and_stage_dispatch_are_budgeted() {
        let params = params(b">".to_vec(), true);
        // One borrowed filter name adds a Vec envelope plus one &str.
        // ASCIIHex's empty output adds another 128-byte Vec envelope.
        // Its one input byte costs three Work units; dispatch costs one.
        let allocation = 256 + std::mem::size_of::<&str>() as u64;
        for (allocation, work, expected) in [
            (allocation - 1, 4, Some(LimitKind::Allocation)),
            (allocation, 3, Some(LimitKind::Work)),
            (allocation, 4, None),
        ] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_allocation_bytes: allocation,
                    max_work: work,
                    ..DecodeLimits::default()
                },
                0,
            )
            .unwrap();
            let result =
                crate::parser::filters::decode_jbig2_globals(Some(&params), 1, &mut budget);
            match expected {
                Some(kind) => assert!(matches!(
                    result,
                    Err(DecodeError::ResourceLimit { resource, .. }) if resource == kind
                )),
                None => assert!(result.unwrap().is_empty()),
            }
        }
    }

    #[test]
    fn globals_hex_storage_is_reserved_before_decoding() {
        let params = params(b"GG>".to_vec(), true);
        let mut budget = DecodeBudget::configured(
            DecodeLimits {
                max_allocation_bytes: 0,
                ..DecodeLimits::default()
            },
            0,
        )
        .unwrap();
        assert!(matches!(
            crate::parser::filters::decode_jbig2_globals(Some(&params), 3, &mut budget),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Allocation,
                ..
            })
        ));
    }

    #[test]
    fn hex_filter_chain_charges_intermediate_storage_and_work() {
        use crate::parser::objects::{PdfArray, PdfName};
        let mut stream_dict = PdfDictionary::new();
        stream_dict.insert(
            "Filter".into(),
            PdfObject::Array(PdfArray(vec![
                PdfObject::Name(PdfName("ASCIIHexDecode".into())),
                PdfObject::Name(PdfName("ASCIIHexDecode".into())),
            ])),
        );
        let mut params = PdfDictionary::new();
        params.insert(
            "JBIG2Globals".into(),
            PdfObject::Stream(crate::parser::objects::PdfStream {
                dict: stream_dict,
                data: b"30313e>".to_vec(),
            }),
        );
        // Outputs "01>" then [1], with one vector envelope per stage and
        // another for the two borrowed filter names.
        let name_storage = 128 + 2 * std::mem::size_of::<&str>() as u64;
        let exact_allocation = 260 + name_storage;
        for (allocation, work, expected) in [
            (exact_allocation - 1, 24, Some(LimitKind::Allocation)),
            (exact_allocation, 23, Some(LimitKind::Work)),
            (exact_allocation, 24, None),
        ] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_allocation_bytes: allocation,
                    max_work: work,
                    ..DecodeLimits::default()
                },
                0,
            )
            .unwrap();
            let result =
                crate::parser::filters::decode_jbig2_globals(Some(&params), 7, &mut budget);
            match expected {
                Some(kind) => assert!(
                    matches!(result, Err(DecodeError::ResourceLimit { resource, .. }) if resource == kind)
                ),
                None => assert_eq!(result.unwrap().as_ref(), [1]),
            }
        }
    }

    #[test]
    fn empty_globals_filter_chain_borrows_the_original_bytes() {
        use crate::parser::objects::PdfArray;
        let mut stream_dict = PdfDictionary::new();
        stream_dict.insert("Filter".into(), PdfObject::Array(PdfArray(vec![])));
        let mut params = PdfDictionary::new();
        params.insert(
            "JBIG2Globals".into(),
            PdfObject::Stream(crate::parser::objects::PdfStream {
                dict: stream_dict,
                data: vec![1, 2, 3],
            }),
        );
        let mut budget = DecodeBudget::configured(
            DecodeLimits {
                max_allocation_bytes: 0,
                ..DecodeLimits::default()
            },
            0,
        )
        .unwrap();
        let globals =
            crate::parser::filters::decode_jbig2_globals(Some(&params), 3, &mut budget).unwrap();
        assert!(matches!(globals, Cow::Borrowed(_)));
        assert_eq!(globals.as_ref(), [1, 2, 3]);
    }

    #[test]
    fn mixed_hex_runlength_globals_charge_intermediates_and_work() {
        use crate::parser::objects::{PdfArray, PdfName};
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Array(PdfArray(vec![
                PdfObject::Name(PdfName("ASCIIHexDecode".into())),
                PdfObject::Name(PdfName("RunLengthDecode".into())),
            ])),
        );
        let mut params = PdfDictionary::new();
        params.insert(
            "JBIG2Globals".into(),
            PdfObject::Stream(crate::parser::objects::PdfStream {
                dict,
                data: b"004180>".to_vec(),
            }),
        );
        let exact_allocation = 260 + 128 + 2 * std::mem::size_of::<&str>() as u64;
        for (allocation, work, expected) in [
            (exact_allocation - 1, 100, Some(LimitKind::Allocation)),
            (exact_allocation, 0, Some(LimitKind::Work)),
            (exact_allocation, 100, None),
        ] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_allocation_bytes: allocation,
                    max_work: work,
                    ..DecodeLimits::default()
                },
                0,
            )
            .unwrap();
            let result =
                crate::parser::filters::decode_jbig2_globals(Some(&params), 7, &mut budget);
            match expected {
                Some(kind) => assert!(
                    matches!(result, Err(DecodeError::ResourceLimit { resource, .. }) if resource == kind)
                ),
                None => assert_eq!(result.unwrap().as_ref(), b"A"),
            }
        }
    }

    #[test]
    fn lzw_globals_use_shared_work_and_storage_limits() {
        use crate::parser::objects::PdfName;
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("LZWDecode".into())),
        );
        let mut params = PdfDictionary::new();
        // Nine-bit codes 65, 257 (EOD), padded to bytes.
        params.insert(
            "JBIG2Globals".into(),
            PdfObject::Stream(crate::parser::objects::PdfStream {
                dict,
                data: vec![0x20, 0xc0, 0x40],
            }),
        );
        let exact_allocation = 129 + 128 + std::mem::size_of::<&str>() as u64;
        for (allocation, work, expected) in [
            (exact_allocation, 0, Some(LimitKind::Work)),
            (exact_allocation, 100, Some(LimitKind::Work)),
            (exact_allocation - 1, 50_000, Some(LimitKind::Allocation)),
            (exact_allocation, 50_000, None),
        ] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_allocation_bytes: allocation,
                    max_work: work,
                    ..DecodeLimits::default()
                },
                0,
            )
            .unwrap();
            let result =
                crate::parser::filters::decode_jbig2_globals(Some(&params), 3, &mut budget);
            match expected {
                Some(kind) => assert!(
                    matches!(result, Err(DecodeError::ResourceLimit { resource, .. }) if resource == kind)
                ),
                None => assert_eq!(result.unwrap().as_ref(), b"A"),
            }
        }
    }

    #[test]
    fn lzw_png_globals_preserve_budget_and_bytes() {
        use crate::parser::objects::PdfName;
        let encoded = weezl::encode::Encoder::with_tiff_size_switch(weezl::BitOrder::Msb, 8)
            .encode(&[1, 1, 1, 1])
            .unwrap();
        let mut decode_params = PdfDictionary::new();
        decode_params.insert("Predictor".into(), PdfObject::Integer(15));
        decode_params.insert("Columns".into(), PdfObject::Integer(3));
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("LZWDecode".into())),
        );
        dict.insert("DecodeParms".into(), PdfObject::Dictionary(decode_params));
        let mut params = PdfDictionary::new();
        params.insert(
            "JBIG2Globals".into(),
            PdfObject::Stream(crate::parser::objects::PdfStream {
                dict,
                data: encoded,
            }),
        );
        let exact_allocation = 132 + 128 + std::mem::size_of::<&str>() as u64;
        for (allocation, work, expected) in [
            (exact_allocation, 0, Some(LimitKind::Work)),
            (exact_allocation - 1, 50_000, Some(LimitKind::Allocation)),
            (exact_allocation, 50_000, None),
        ] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_allocation_bytes: allocation,
                    max_work: work,
                    ..DecodeLimits::default()
                },
                0,
            )
            .unwrap();
            let result =
                crate::parser::filters::decode_jbig2_globals(Some(&params), 128, &mut budget);
            match expected {
                Some(kind) => assert!(
                    matches!(result, Err(DecodeError::ResourceLimit { resource, .. }) if resource == kind)
                ),
                None => assert_eq!(result.unwrap().as_ref(), [1, 2, 3]),
            }
        }
    }

    #[cfg(feature = "compression")]
    #[test]
    fn flate_globals_reserve_backend_storage_and_work() {
        use crate::parser::objects::PdfName;
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Name(PdfName("FlateDecode".into())),
        );
        let mut params = PdfDictionary::new();
        // Frozen Python zlib encoding of ABC.
        params.insert(
            "JBIG2Globals".into(),
            PdfObject::Stream(crate::parser::objects::PdfStream {
                dict,
                data: vec![120, 156, 115, 116, 114, 6, 0, 1, 141, 0, 199],
            }),
        );
        for (allocation, work, expected) in [
            (1024, 1_000_000, LimitKind::Allocation),
            (1_000_000, 0, LimitKind::Work),
        ] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_allocation_bytes: allocation,
                    max_work: work,
                    ..DecodeLimits::default()
                },
                0,
            )
            .unwrap();
            let result =
                crate::parser::filters::decode_jbig2_globals(Some(&params), 128, &mut budget);
            assert!(
                matches!(&result, Err(DecodeError::ResourceLimit { resource, .. }) if *resource == expected),
                "expected {expected:?} limit, got {result:?}"
            );
        }
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), 0).unwrap();
        assert_eq!(
            crate::parser::filters::decode_jbig2_globals(Some(&params), 128, &mut budget)
                .unwrap()
                .as_ref(),
            b"ABC"
        );
    }

    #[cfg(feature = "compression")]
    #[test]
    fn mixed_hex_flate_png_globals_share_all_storage() {
        use crate::parser::objects::{PdfArray, PdfName};
        let mut predictor = PdfDictionary::new();
        predictor.insert("Predictor".into(), PdfObject::Integer(15));
        predictor.insert("Columns".into(), PdfObject::Integer(3));
        let mut dict = PdfDictionary::new();
        dict.insert(
            "Filter".into(),
            PdfObject::Array(PdfArray(vec![
                PdfObject::Name(PdfName("ASCIIHexDecode".into())),
                PdfObject::Name(PdfName("FlateDecode".into())),
            ])),
        );
        dict.insert(
            "DecodeParms".into(),
            PdfObject::Array(PdfArray(vec![
                PdfObject::Null,
                PdfObject::Dictionary(predictor),
            ])),
        );
        let mut params = PdfDictionary::new();
        // Python zlib then hexadecimal transport; reconstructed rows are independent samples.
        params.insert(
            "JBIG2Globals".into(),
            PdfObject::Stream(crate::parser::objects::PdfStream {
                dict,
                data: b"789c63646464640262000030000a>".to_vec(),
            }),
        );
        let exact = (std::mem::size_of::<miniz_oxide::inflate::stream::InflateState>()
            + 14
            + 8
            + 4 * 128
            + 2 * std::mem::size_of::<&str>()) as u64;
        for delta in [0, 1] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_allocation_bytes: exact - delta,
                    ..DecodeLimits::default()
                },
                0,
            )
            .unwrap();
            let result =
                crate::parser::filters::decode_jbig2_globals(Some(&params), 128, &mut budget);
            if delta == 0 {
                assert_eq!(result.unwrap().as_ref(), [1, 2, 3, 2, 3, 4]);
            } else {
                assert!(
                    matches!(
                        &result,
                        Err(DecodeError::ResourceLimit {
                            resource: LimitKind::Allocation,
                            ..
                        })
                    ),
                    "expected allocation limit, got {result:?}"
                );
            }
        }
    }

    #[test]
    fn encoded_globals_count_toward_combined_input_budget() {
        for (encoded, filtered) in [(vec![1, 2, 3], false), (b"010203>".to_vec(), true)] {
            let params = params(encoded.clone(), filtered);
            let exact = 2 + encoded.len() as u64;
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_input_bytes: exact,
                    ..DecodeLimits::default()
                },
                2,
            )
            .unwrap();
            assert_eq!(
                crate::parser::filters::decode_jbig2_globals(
                    Some(&params),
                    encoded.len(),
                    &mut budget
                )
                .unwrap()
                .as_ref(),
                &[1, 2, 3]
            );

            let mut below = DecodeBudget::configured(
                DecodeLimits {
                    max_input_bytes: exact - 1,
                    ..DecodeLimits::default()
                },
                2,
            )
            .unwrap();
            assert!(matches!(
                crate::parser::filters::decode_jbig2_globals(
                    Some(&params),
                    encoded.len(),
                    &mut below
                ),
                Err(DecodeError::ResourceLimit {
                    resource: LimitKind::Input,
                    limit
                }) if limit == exact - 1
            ));
        }
    }
}
