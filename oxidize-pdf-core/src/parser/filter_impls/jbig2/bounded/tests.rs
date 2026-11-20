use super::*;
use crate::parser::objects::PdfObject;

fn metadata_decoder() -> BoundedDecoder {
    BoundedDecoder {
        budget: DecodeBudget::configured(DecodeLimits::default(), 0).unwrap(),
        segments: HashMap::new(),
        segment_metadata: HashMap::new(),
        deferred_target: None,
        segment_header_count: 0,
        first_segment_is_profiles: false,
        global_profiles: None,
        page_profiles: HashMap::new(),
        pages: HashMap::new(),
    }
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
            },
        );
    }
    decoder.validate_segment_header(&metadata_header(kind, 1, &references), false)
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
fn segment_reference_type_matrix_matches_section_7_3_1() {
    for (kind, targets) in [
        (0, vec![0, 53, 53, 53, 53]),
        (4, vec![0, 53]),
        (6, vec![0, 53]),
        (7, vec![0, 53]),
        (20, vec![16]),
        (22, vec![16]),
        (23, vec![16]),
        (36, vec![]),
        (38, vec![]),
        (39, vec![]),
        (40, vec![]),
        (40, vec![36]),
        (42, vec![]),
        (42, vec![4]),
        (43, vec![]),
        (43, vec![20]),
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
        (4, vec![54]),
        (6, vec![54]),
        (7, vec![54]),
        (6, vec![53; 9]),
        (16, vec![0]),
        (20, vec![]),
        (22, vec![0]),
        (23, vec![16, 16]),
        (36, vec![0]),
        (36, vec![54]),
        (38, vec![54]),
        (39, vec![54]),
        (40, vec![0]),
        (42, vec![0]),
        (43, vec![36, 36]),
        (48, vec![0]),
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

fn test_segment(id: u32, kind: u8, page: u8, length: u32, body: &[u8]) -> Vec<u8> {
    let mut bytes = id.to_be_bytes().to_vec();
    bytes.extend_from_slice(&[kind, 0, page]);
    bytes.extend_from_slice(&length.to_be_bytes());
    bytes.extend_from_slice(body);
    bytes
}

fn striped_unknown_page() -> Vec<u8> {
    let mut page_info = Vec::new();
    page_info.extend_from_slice(&8u32.to_be_bytes());
    page_info.extend_from_slice(&u32::MAX.to_be_bytes());
    page_info.extend_from_slice(&[0; 8]);
    page_info.push(0x80);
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
    for limit in [417, 418] {
        let mut decoder = BoundedDecoder {
            budget: DecodeBudget::with_work_limit(6, limit),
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
        decoder.strict_segments(globals, true, &mut seen).unwrap();
        let result = decoder.strict_segments(page, false, &mut seen);
        if limit == 417 {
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
fn repeated_regions_share_one_pixel_budget() {
    fn segment(id: u32, kind: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = id.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[kind, 0, 1]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }
    let mut decoder = BoundedDecoder {
        budget: DecodeBudget::with_work_limit(2, 83),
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
        // Outputs "01>" then [1], with one 128-byte vector envelope per stage.
        for (allocation, work, expected) in [
            (259, 22, Some(LimitKind::Allocation)),
            (260, 21, Some(LimitKind::Work)),
            (260, 22, None),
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
        for (allocation, work, expected) in [
            (259, 100, Some(LimitKind::Allocation)),
            (260, 0, Some(LimitKind::Work)),
            (260, 100, None),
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
        for (allocation, work, expected) in [
            (129, 0, Some(LimitKind::Work)),
            (129, 100, Some(LimitKind::Work)),
            (128, 50_000, Some(LimitKind::Allocation)),
            (129, 50_000, None),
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
        for (allocation, work, expected) in [
            (132, 0, Some(LimitKind::Work)),
            (131, 50_000, Some(LimitKind::Allocation)),
            (132, 50_000, None),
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
        let exact =
            (std::mem::size_of::<miniz_oxide::inflate::stream::InflateState>() + 14 + 8 + 3 * 128)
                as u64;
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
        let params = params(vec![1, 2, 3], false);
        let mut budget = DecodeBudget::configured(
            DecodeLimits {
                max_input_bytes: 4,
                ..DecodeLimits::default()
            },
            2,
        )
        .unwrap();
        assert!(matches!(
            crate::parser::filters::decode_jbig2_globals(Some(&params), 3, &mut budget),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Input,
                limit: 4
            })
        ));
    }
}
