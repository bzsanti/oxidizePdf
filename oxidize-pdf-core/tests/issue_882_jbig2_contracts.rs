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
    // The generic embedded decoder contract uses an explicit page end marker.
    data.extend([255, 255, 255, 254, 49, 0, 1, 0, 0, 0, 0]);
    data
}

#[test]
fn colour_page_output_limit_covers_indices_and_coverage() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, LimitKind,
    };

    let mut data = blank_page(2, 1);
    data[11 + 16] |= 0x80; // Page might contain coloured segments.
    let exact = DecodeLimits {
        max_output_bytes: 10, // Two u32 indices and two coverage bytes.
        ..DecodeLimits::default()
    };
    assert_eq!(
        decode_embedded(&data, &[], exact).unwrap().pages[0].pixels,
        PagePixels::Color {
            palette: vec![],
            indices: vec![0, 0],
            coverage: vec![false, false],
        }
    );
    let short = DecodeLimits {
        max_output_bytes: 9,
        ..DecodeLimits::default()
    };
    assert!(matches!(
        decode_embedded(&data, &[], short),
        Err(DecodeError::ResourceLimit {
            resource: LimitKind::Output,
            ..
        })
    ));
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
fn pdf_bounded_jbig2_decodes_annex_h_without_page_end_marker() {
    use oxidize_pdf::parser::{
        filters,
        objects::{PdfDictionary, PdfName, PdfObject, PdfStream},
        ParseOptions,
    };

    let globals = include_bytes!("fixtures/issue882/annex-h-globals.jb2");
    let page = include_bytes!("fixtures/issue882/annex-h-page.jb2");
    let expected = include_bytes!("fixtures/issue882/annex-h-samples.bin");
    assert_eq!(
        &page[page.len() - 11..],
        &[255, 255, 255, 254, 49, 0, 2, 0, 0, 0, 0]
    );
    let page = &page[..page.len() - 11];
    let mut params = PdfDictionary::new();
    params.insert(
        "JBIG2Globals".into(),
        PdfObject::Stream(PdfStream {
            dict: PdfDictionary::new(),
            data: globals.to_vec(),
        }),
    );
    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JBIG2Decode".into())),
    );
    dict.insert("DecodeParms".into(), PdfObject::Dictionary(params));
    assert_eq!(
        filters::decode_stream_with_limit(page, &dict, &ParseOptions::default(), expected.len())
            .unwrap(),
        expected
    );
    assert!(filters::decode_stream_with_limit(
        page,
        &dict,
        &ParseOptions::default(),
        expected.len() - 1
    )
    .is_err());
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
    let mut page = blank_page(8, 2);
    page[30..34].copy_from_slice(&2u32.to_be_bytes());
    file.extend(page);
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
fn two_page_files_match_independent_decoder_in_both_organizations() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_file, DecodeError, DecodeLimits, LimitKind,
    };
    use sha2::{Digest, Sha256};

    for (label, file, digest) in [
        (
            "sequential",
            include_bytes!("fixtures/issue882/two-page-sequential.jb2").as_slice(),
            "c8f9e1a900e51f0f9c51faa1c868d540d6cde7a7c5204415458f198651976fbd",
        ),
        (
            "random-access",
            include_bytes!("fixtures/issue882/two-page-random.jb2").as_slice(),
            "848126dc4982a7340daf0cd87b8ee8140631950da64b3b050e53060143ff8d87",
        ),
    ] {
        assert_eq!(format!("{:x}", Sha256::digest(file)), digest, "{label}");
        let exact = DecodeLimits {
            max_output_bytes: 3,
            max_pages: 2,
            max_segments: 7,
            ..DecodeLimits::default()
        };
        let decoded = decode_file(file, exact).unwrap();
        assert_eq!(decoded.pages.len(), 2, "{label}");
        assert_eq!(
            (
                decoded.pages[0].number,
                decoded.pages[0].width,
                decoded.pages[0].height
            ),
            (1, 2, 1)
        );
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel { data: vec![0x40] }
        );
        assert_eq!(
            (
                decoded.pages[1].number,
                decoded.pages[1].width,
                decoded.pages[1].height
            ),
            (2, 3, 2)
        );
        assert_eq!(
            decoded.pages[1].pixels,
            PagePixels::Bilevel {
                data: vec![0xa0, 0x40]
            }
        );

        for (limits, resource) in [
            (
                DecodeLimits {
                    max_output_bytes: 2,
                    ..exact
                },
                LimitKind::Output,
            ),
            (
                DecodeLimits {
                    max_pages: 1,
                    ..exact
                },
                LimitKind::Pages,
            ),
            (
                DecodeLimits {
                    max_segments: 6,
                    ..exact
                },
                LimitKind::Segments,
            ),
        ] {
            assert!(
                matches!(
                    decode_file(file, limits),
                    Err(DecodeError::ResourceLimit { resource: actual, .. }) if actual == resource
                ),
                "{label}: {resource:?}"
            );
        }
    }
}

#[test]
fn two_pages_reuse_a_retained_global_pattern_in_both_organizations() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_file, DecodeError, DecodeLimits, LimitKind,
    };
    use sha2::{Digest, Sha256};

    for (label, file, digest) in [
        (
            "sequential",
            include_bytes!("fixtures/issue882/two-page-shared-pattern-sequential.jb2").as_slice(),
            "af59eb36e5d0f13443339140fa09357b88f58033713c80d856c614bad625ee3c",
        ),
        (
            "random-access",
            include_bytes!("fixtures/issue882/two-page-shared-pattern-random.jb2").as_slice(),
            "e9d00131076de8d114e2212e7588a8cccf6d71f2c3b62811e8659a21ce0e3412",
        ),
    ] {
        assert_eq!(format!("{:x}", Sha256::digest(file)), digest, "{label}");
        let exact = DecodeLimits {
            max_output_bytes: 3,
            max_pages: 2,
            max_segments: 8,
            max_references: 2,
            ..DecodeLimits::default()
        };
        let decoded = decode_file(file, exact).unwrap();
        assert_eq!(decoded.pages.len(), 2, "{label}");
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel { data: vec![0x40] }
        );
        assert_eq!(
            decoded.pages[1].pixels,
            PagePixels::Bilevel {
                data: vec![0xa0, 0x40]
            }
        );
        assert!(matches!(
            decode_file(
                file,
                DecodeLimits {
                    max_references: 1,
                    ..exact
                }
            ),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::References,
                ..
            })
        ));

        // Releasing global segment 0 after page 1 makes page 2's reference invalid.
        let mut released = file.to_vec();
        let first_use = released
            .windows(8)
            .position(|bytes| bytes == [0, 0, 0, 2, 23, 0x23, 0, 1])
            .unwrap();
        released[first_use + 5] = 0x21;
        assert!(
            decode_file(&released, DecodeLimits::default())
                .unwrap_err()
                .to_string()
                .contains("missing or forward segment reference"),
            "{label}"
        );
    }
}

#[test]
fn two_pdf_images_reuse_one_jbig2_globals_stream() {
    use oxidize_pdf::parser::{
        filters,
        objects::{PdfDictionary, PdfName, PdfObject, PdfStream},
        ParseOptions, PdfDocument, PdfReader,
    };
    use std::io::Cursor;

    let globals = include_bytes!("fixtures/issue882/two-page-shared-pdf-globals.jb2");
    let pages: [(&[u8], &[u8]); 2] = [
        (
            include_bytes!("fixtures/issue882/two-page-shared-pdf-page1.jb2"),
            &[0xbf],
        ),
        (
            include_bytes!("fixtures/issue882/two-page-shared-pdf-page2.jb2"),
            &[0x5f, 0xbf],
        ),
    ];
    let mut params = PdfDictionary::new();
    params.insert(
        "JBIG2Globals".into(),
        PdfObject::Stream(PdfStream {
            dict: PdfDictionary::new(),
            data: globals.to_vec(),
        }),
    );
    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JBIG2Decode".into())),
    );
    dict.insert("DecodeParms".into(), PdfObject::Dictionary(params));

    for (page, expected) in pages {
        assert_eq!(
            filters::decode_stream_with_limit(
                page,
                &dict,
                &ParseOptions::default(),
                expected.len()
            )
            .unwrap(),
            expected
        );
        assert!(filters::decode_stream_with_limit(
            page,
            &dict,
            &ParseOptions::default(),
            expected.len() - 1
        )
        .is_err());
    }

    let pdf = include_bytes!("fixtures/issue882/two-page-shared-pdf.pdf");
    let document = PdfDocument::new(PdfReader::new(Cursor::new(pdf)).unwrap());
    assert_eq!(document.page_count().unwrap(), 2);
    for (object_number, expected) in [(4, &[0xbf][..]), (7, &[0x5f, 0xbf][..])] {
        let PdfObject::Stream(image) = document
            .resolve(&PdfObject::Reference(object_number, 0))
            .unwrap()
        else {
            panic!("image XObject {object_number} must be a stream");
        };
        assert_eq!(
            document
                .decode_stream_with_limit(&image, expected.len())
                .unwrap(),
            expected
        );
        assert!(document
            .decode_stream_with_limit(&image, expected.len() - 1)
            .is_err());
    }
}

#[test]
fn standalone_segment_numbers_must_increase_in_both_organizations() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_file, DecodeLimits};

    let mut sequential = sequential_file();
    // Page information 1, end-of-page 5, end-of-file 3: unique but unordered.
    sequential[13 + 30..13 + 34].copy_from_slice(&5u32.to_be_bytes());
    let error = decode_file(&sequential, DecodeLimits::default()).unwrap_err();
    assert!(error
        .to_string()
        .contains("segment numbers are not increasing"));

    let mut random_access = random_access_file();
    // The third and fourth headers are end-of-page and end-of-file.
    random_access[35..39].copy_from_slice(&5u32.to_be_bytes());
    let error = decode_file(&random_access, DecodeLimits::default()).unwrap_err();
    assert!(error
        .to_string()
        .contains("segment numbers are not increasing"));
}

#[test]
fn random_access_page_extension_cannot_follow_end_of_page() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_file, DecodeLimits};

    let source = random_access_file();
    let mut file = source[..46].to_vec(); // Table, page information, end-of-page headers.
    file.extend_from_slice(&[0, 0, 0, 4, 62, 0, 1, 0, 0, 0, 4]);
    let mut end_of_file = source[46..57].to_vec();
    end_of_file[..4].copy_from_slice(&5u32.to_be_bytes());
    file.extend_from_slice(&end_of_file);
    file.extend_from_slice(&source[57..]); // Table and page information bodies.
    file.extend_from_slice(&1u32.to_be_bytes()); // Valid optional extension body.

    let error = decode_file(&file, DecodeLimits::default()).unwrap_err();
    assert!(error.to_string().contains("segment follows end-of-page"));
}

#[test]
fn embedded_segments_may_be_stored_out_of_number_order() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits, PagePixels};

    let page = blank_page(8, 2);
    let mut stream = vec![0, 0, 0, 3, 62, 0, 0, 0, 0, 0, 4];
    stream.extend_from_slice(&1u32.to_be_bytes()); // Optional global extension.
    stream.extend_from_slice(&page); // Page info 1, end-of-page 0xFFFFFFFE.
    let decoded = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0, 0] }
    );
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
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_file, DecodeError, DecodeLimits};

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
    with_global.extend(profile_segment(0, 0, &[1]));
    with_global.extend_from_slice(&base[13..]);
    assert_eq!(
        decode_file(&with_global, DecodeLimits::default())
            .unwrap()
            .pages
            .len(),
        1
    );

    let mut page_profile = base[..13].to_vec();
    page_profile.extend(profile_segment(0, 0, &[1]));
    page_profile.extend_from_slice(&base[13..43]);
    page_profile.extend(profile_segment(2, 1, &[1, 0x0100_0001]));
    let mut end_of_page = base[43..54].to_vec();
    end_of_page[..4].copy_from_slice(&3u32.to_be_bytes());
    let mut end_of_file = base[54..].to_vec();
    end_of_file[..4].copy_from_slice(&4u32.to_be_bytes());
    page_profile.extend_from_slice(&end_of_page);
    page_profile.extend_from_slice(&end_of_file);
    assert!(decode_file(&page_profile, DecodeLimits::default()).is_ok());

    let mut profile_before_page_information = base[..13].to_vec();
    profile_before_page_information.extend(profile_segment(0, 0, &[1]));
    profile_before_page_information.extend(profile_segment(1, 1, &[1]));
    let mut page_information = base[13..43].to_vec();
    page_information[..4].copy_from_slice(&2u32.to_be_bytes());
    profile_before_page_information.extend_from_slice(&page_information);
    profile_before_page_information.extend_from_slice(&end_of_page);
    profile_before_page_information.extend_from_slice(&end_of_file);
    assert!(matches!(
        decode_file(&profile_before_page_information, DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("precedes page information")
    ));

    let global = profile_segment(0, 0, &[1]);
    let early_page_profile = profile_segment(1, 1, &[1]);
    let mut random_access = base[..13].to_vec();
    random_access[8] = 0;
    for header in [
        &global[..11],
        &early_page_profile[..11],
        &page_information[..11],
        &end_of_page,
        &end_of_file,
    ] {
        random_access.extend_from_slice(header);
    }
    random_access.extend_from_slice(&global[11..]);
    random_access.extend_from_slice(&early_page_profile[11..]);
    random_access.extend_from_slice(&page_information[11..]);
    assert!(matches!(
        decode_file(&random_access, DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("precedes page information")
    ));

    let page_info = &base[13..43];
    let late_page_profile = profile_segment(2, 1, &[1]);
    let mut valid_random_access = base[..13].to_vec();
    valid_random_access[8] = 0;
    for header in [
        &global[..11],
        &page_info[..11],
        &late_page_profile[..11],
        &end_of_page,
        &end_of_file,
    ] {
        valid_random_access.extend_from_slice(header);
    }
    valid_random_access.extend_from_slice(&global[11..]);
    valid_random_access.extend_from_slice(&page_info[11..]);
    valid_random_access.extend_from_slice(&late_page_profile[11..]);
    assert!(decode_file(&valid_random_access, DecodeLimits::default()).is_ok());

    let mut page_profile_drops_global = base[..13].to_vec();
    page_profile_drops_global.extend(profile_segment(0, 0, &[1]));
    page_profile_drops_global.extend_from_slice(&base[13..43]);
    page_profile_drops_global.extend(profile_segment(2, 1, &[0x0100_0001]));
    page_profile_drops_global.extend_from_slice(&end_of_page);
    page_profile_drops_global.extend_from_slice(&end_of_file);
    assert!(decode_file(&page_profile_drops_global, DecodeLimits::default()).is_err());

    let mut malformed = base[..13].to_vec();
    malformed.extend(profile_segment(0, 0, &[1, 2]));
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
fn page_associated_comment_cannot_precede_page_information() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_file, DecodeError, DecodeLimits};

    let base = sequential_file();
    let mut file = base[..13].to_vec();
    file.extend([0, 0, 0, 0, 62, 0, 1, 0, 0, 0, 9]);
    file.extend([0x20, 0, 0, 0, b'a', 0, b'b', 0, 0]);
    file.extend_from_slice(&base[13..]);
    assert!(matches!(
        decode_file(&file, DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("precedes page information")
    ));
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
    let mut segment = 0u32.to_be_bytes().to_vec();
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
    page[3] = 0;

    let mut wrong_type = page[..30].to_vec();
    wrong_type.extend_from_slice(&segment(1, 53, 1, &[], &table));
    wrong_type.extend_from_slice(&segment(2, 53, 1, &[1], &table));
    wrong_type.extend_from_slice(&page[30..]);
    assert!(decode_embedded(&wrong_type, &[], DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("invalid segment reference type"));

    let mut cross_page = page[..30].to_vec();
    cross_page.extend_from_slice(&segment(1, 53, 1, &[], &table));
    let mut second_page = page[..30].to_vec();
    second_page[3] = 2;
    second_page[6] = 2;
    cross_page.extend_from_slice(&second_page);
    cross_page.extend_from_slice(&segment(3, 53, 2, &[1], &table));
    assert!(decode_embedded(&cross_page, &[], DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("different page"));

    let mut self_reference = page[..30].to_vec();
    self_reference.extend_from_slice(&segment(1, 53, 1, &[1], &table));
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
    page[3] = 2;
    let comment_8bit = [0x20, 0, 0, 0, b'T', b'i', b't', b'l', b'e', 0, 0xff, 0, 0];
    let mut stream = segment(1, 62, 0, &[], &comment_8bit);
    stream.extend_from_slice(&page[..30]);
    let comment_16bit = [0x20, 0, 0, 2, 0, b'N', 0, 0, 0x04, 0x38, 0, 0, 0, 0];
    stream.extend_from_slice(&segment(3, 62, 1, &[1], &comment_16bit));
    stream.extend_from_slice(&segment(4, 62, 0, &[], &[0x40, 0, 0, 9, 0xaa]));
    stream.extend_from_slice(&page[30..]);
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
fn t45_colour_text_instance_renders_through_public_decoder() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    let globals = include_bytes!("fixtures/issue882/custom-text-globals.jb2");
    let mut page = include_bytes!("fixtures/issue882/custom-text-page.jb2").to_vec();
    page[27] = 0xc0; // Page may contain colour and override its operator.
    page[61] = 0x0c; // Text region: colour extension and external REPLACE.
    page[41..45].copy_from_slice(&56u32.to_be_bytes());
    // T.45: one component, one-byte ID, one instance in default palette red.
    page.splice(89..89, [1, 1, 0, 0, 0, 1, 1, 4, 0, 0, 0, 12]);
    let decoded = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Color {
            palette: vec![PaletteColor {
                color_space: ColorSpace::Rgb,
                samples: ComponentSamples::U8([255, 0, 0]),
            }],
            indices: vec![0],
            coverage: vec![true],
        }
    );

    let mut invalid_operator = page.clone();
    invalid_operator[61] = 0x08; // COLEXTFLAG with external OR, forbidden by T.88 Amd. 3.
    let error = decode_embedded(&invalid_operator, globals, DecodeLimits::default()).unwrap_err();
    assert!(error.to_string().contains("requires REPLACE"), "{error}");

    page[96] = 32;
    let error = decode_embedded(&page, globals, DecodeLimits::default()).unwrap_err();
    assert!(
        error.to_string().contains("exceeds referred palettes"),
        "{error}"
    );
}

#[test]
fn t45_colour_text_resolves_referred_palette_through_public_decoder() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    let mut globals = include_bytes!("fixtures/issue882/custom-text-globals.jb2").to_vec();
    // Segment 7: one RGB entry. It follows the four global dictionary/table segments.
    globals.extend_from_slice(&[
        0, 0, 0, 7, 54, 1, 0, 0, 0, 0, 10, 0, 3, 1, 0, 0, 0, 1, 12, 34, 56,
    ]);
    let mut page = include_bytes!("fixtures/issue882/custom-text-page.jb2").to_vec();
    page[27] = 0xc0; // Colour capable page with operator override.
    page[61] = 0x0c; // Coloured text with external REPLACE.
    page.splice(89..89, [1, 1, 0, 0, 0, 1, 1, 32, 0, 0, 0, 12]);
    // Long reference form allows the four existing references plus palette 7.
    let mut header = 8u32.to_be_bytes().to_vec();
    header.push(7);
    header.extend_from_slice(&0xe000_0005u32.to_be_bytes());
    header.extend_from_slice(&[0x3f, 2, 1, 4, 3, 7, 1]);
    header.extend_from_slice(&56u32.to_be_bytes());
    page.splice(30..45, header);

    let decoded = decode_embedded(&page, &globals, DecodeLimits::default()).unwrap();
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Color {
            palette: vec![PaletteColor {
                color_space: ColorSpace::Rgb,
                samples: ComponentSamples::U8([12, 34, 56]),
            }],
            indices: vec![0],
            coverage: vec![true],
        }
    );
    for (component_len, samples, expected) in [
        (
            2u8,
            vec![0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc],
            ComponentSamples::U16([0x1234, 0x5678, 0x9abc]),
        ),
        (
            4,
            vec![0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3],
            ComponentSamples::U32([1, 2, 3]),
        ),
    ] {
        let mut wide_globals = include_bytes!("fixtures/issue882/custom-text-globals.jb2").to_vec();
        let mut palette_data = vec![0, 3, component_len, 0, 0, 0, 1];
        palette_data.extend_from_slice(&samples);
        wide_globals.extend_from_slice(&[0, 0, 0, 7, 54, 1, 0]);
        wide_globals.extend_from_slice(&(palette_data.len() as u32).to_be_bytes());
        wide_globals.extend_from_slice(&palette_data);
        let document = decode_embedded(&page, &wide_globals, DecodeLimits::default()).unwrap();
        assert_eq!(
            document.pages[0].pixels,
            PagePixels::Color {
                palette: vec![PaletteColor {
                    color_space: ColorSpace::Rgb,
                    samples: expected,
                }],
                indices: vec![0],
                coverage: vec![true],
            },
            "component length {component_len}"
        );
    }
    let missing_palette = include_bytes!("fixtures/issue882/custom-text-globals.jb2");
    assert!(
        decode_embedded(&page, missing_palette, DecodeLimits::default())
            .unwrap_err()
            .to_string()
            .contains("missing or forward segment reference")
    );
}

#[test]
fn t45_colours_each_annex_h_text_instance_including_refinement() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let mut page = include_bytes!("fixtures/issue882/annex-h-refinement-page.jb2").to_vec();
    page[27] |= 0xc0; // Colour capable page and region operator override.
    page[102] = 0x0c; // Text colour extension and external REPLACE.
    page[82..86].copy_from_slice(&55u32.to_be_bytes());
    // T.45: NCOMP=1, COMPLEN=1, four one-instance runs, total length 18.
    page.splice(
        123..123,
        [1, 1, 0, 0, 0, 4, 1, 4, 1, 6, 1, 5, 1, 9, 0, 0, 0, 18],
    );
    let decoded = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
    assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (37, 8));
    let PagePixels::Color {
        palette,
        indices,
        coverage,
    } = &decoded.pages[0].pixels
    else {
        panic!("expected colour output");
    };
    let expected_colours = [[255, 0, 0], [0, 0, 255], [0, 255, 0], [255, 0, 255]];
    assert_eq!(
        palette,
        &expected_colours
            .map(|rgb| PaletteColor {
                color_space: ColorSpace::Rgb,
                samples: ComponentSamples::U8(rgb),
            })
            .to_vec()
    );
    // Annex H describes instance starts x=0, 8, 16, 23; their bitmaps do not
    // overlap. The Poppler-checked PDF samples use 0 for visible black.
    let source = include_bytes!("fixtures/issue882/annex-h-refinement-samples.bin");
    for y in 0..8usize {
        for x in 0..37usize {
            let covered = source[y * 5 + x / 8] & (0x80 >> (x % 8)) == 0;
            let offset = y * 37 + x;
            assert_eq!(coverage[offset], covered, "coverage at ({x},{y})");
            let colour = match x {
                0..=5 => 0,
                8..=13 => 1,
                16..=20 => 2,
                23..=36 => 3,
                _ => 0,
            };
            assert_eq!(
                indices[offset],
                if covered { colour } else { 0 },
                "colour at ({x},{y})"
            );
        }
    }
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
fn huffman_symbol_dictionary_exports_the_selected_referred_bitmap() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let cases: [(&[u8], &[u8], &[u8]); 2] = [
        (
            include_bytes!("fixtures/issue882/huffman-export-first-page.jb2"),
            include_bytes!("fixtures/issue882/huffman-export-first-globals.jb2"),
            include_bytes!("fixtures/issue882/huffman-export-first-samples.bin"),
        ),
        (
            include_bytes!("fixtures/issue882/huffman-export-second-page.jb2"),
            include_bytes!("fixtures/issue882/huffman-export-second-globals.jb2"),
            include_bytes!("fixtures/issue882/huffman-export-second-samples.bin"),
        ),
    ];
    assert_ne!(cases[0].2, cases[1].2, "selected symbols must differ");
    for (page, globals, poppler_samples) in cases {
        let document = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
        assert_eq!((document.pages[0].width, document.pages[0].height), (6, 6));
        assert_eq!(
            document.pages[0].pixels,
            PagePixels::Bilevel {
                data: poppler_samples.iter().map(|sample| !sample).collect(),
            }
        );
    }
}

#[test]
fn huffman_multi_export_keeps_referred_symbol_order() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/huffman-export-pair-0-globals.jb2");
    let cases: [(&[u8], &[u8]); 2] = [
        (
            include_bytes!("fixtures/issue882/huffman-export-pair-0-page.jb2"),
            include_bytes!("fixtures/issue882/huffman-export-pair-0-samples.bin"),
        ),
        (
            include_bytes!("fixtures/issue882/huffman-export-pair-1-page.jb2"),
            include_bytes!("fixtures/issue882/huffman-export-pair-1-samples.bin"),
        ),
    ];
    assert_eq!(
        cases[0].1,
        include_bytes!("fixtures/issue882/huffman-export-first-samples.bin")
    );
    assert_eq!(
        cases[1].1,
        include_bytes!("fixtures/issue882/huffman-export-second-samples.bin")
    );
    assert_ne!(cases[0].1, cases[1].1);
    for (page, poppler_samples) in cases {
        let document = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
        assert_eq!((document.pages[0].width, document.pages[0].height), (6, 6));
        assert_eq!(
            document.pages[0].pixels,
            PagePixels::Bilevel {
                data: poppler_samples.iter().map(|sample| !sample).collect(),
            }
        );
    }
}

#[test]
fn arithmetic_iaex_exports_multiple_referred_symbols_in_order() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/arithmetic-export-pair-0-globals.jb2");
    let cases: [(&[u8], &[u8], &[u8]); 2] = [
        (
            include_bytes!("fixtures/issue882/arithmetic-export-pair-0-page.jb2"),
            include_bytes!("fixtures/issue882/arithmetic-export-pair-0-samples.bin"),
            include_bytes!("fixtures/issue882/huffman-export-pair-0-samples.bin"),
        ),
        (
            include_bytes!("fixtures/issue882/arithmetic-export-pair-1-page.jb2"),
            include_bytes!("fixtures/issue882/arithmetic-export-pair-1-samples.bin"),
            include_bytes!("fixtures/issue882/huffman-export-pair-1-samples.bin"),
        ),
    ];
    assert_ne!(cases[0].1, cases[1].1);
    for (page, poppler_samples, huffman_samples) in cases {
        assert_eq!(poppler_samples, huffman_samples);
        let document = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
        assert_eq!((document.pages[0].width, document.pages[0].height), (6, 6));
        assert_eq!(
            document.pages[0].pixels,
            PagePixels::Bilevel {
                data: poppler_samples.iter().map(|sample| !sample).collect(),
            }
        );
    }

    let third_page = include_bytes!("fixtures/issue882/arithmetic-export-pair-2-page.jb2");
    let third_samples = include_bytes!("fixtures/issue882/arithmetic-export-pair-2-samples.bin");
    assert_ne!(third_samples, cases[0].1);
    assert_ne!(third_samples, cases[1].1);
    let third = decode_embedded(third_page, globals, DecodeLimits::default()).unwrap();
    assert_eq!(
        third.pages[0].pixels,
        PagePixels::Bilevel {
            data: third_samples.iter().map(|sample| !sample).collect(),
        }
    );
}

#[test]
fn arithmetic_dictionary_exports_two_new_bitmaps_in_order() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let cases: [(&[u8], &[u8], [u8; 6]); 2] = [
        (
            include_bytes!("fixtures/issue882/arithmetic-new-symbol-pair-0-page.jb2"),
            include_bytes!("fixtures/issue882/arithmetic-new-symbol-pair-0-samples.bin"),
            [0x80, 0, 0, 0, 0, 0],
        ),
        (
            include_bytes!("fixtures/issue882/arithmetic-new-symbol-pair-1-page.jb2"),
            include_bytes!("fixtures/issue882/arithmetic-new-symbol-pair-1-samples.bin"),
            [0; 6],
        ),
    ];
    for (page, poppler_samples, expected) in cases {
        let document = decode_embedded(page, &[], DecodeLimits::default()).unwrap();
        assert_eq!((document.pages[0].width, document.pages[0].height), (6, 6));
        let PagePixels::Bilevel { data } = &document.pages[0].pixels else {
            panic!("expected bilevel page");
        };
        assert_eq!(data, &expected);
        assert_eq!(
            data,
            &poppler_samples
                .iter()
                .map(|sample| !sample)
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn arithmetic_symbol_dictionary_advances_height_classes() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let cases: [(&[u8], &[u8], [u8; 6]); 2] = [
        (
            include_bytes!("fixtures/issue882/arithmetic-height-classes-0-page.jb2"),
            include_bytes!("fixtures/issue882/arithmetic-height-classes-0-samples.bin"),
            [0x80, 0, 0, 0, 0, 0],
        ),
        (
            include_bytes!("fixtures/issue882/arithmetic-height-classes-1-page.jb2"),
            include_bytes!("fixtures/issue882/arithmetic-height-classes-1-samples.bin"),
            [0, 0x80, 0, 0, 0, 0],
        ),
    ];
    for (page, poppler_samples, expected) in cases {
        let document = decode_embedded(page, &[], DecodeLimits::default()).unwrap();
        assert_eq!((document.pages[0].width, document.pages[0].height), (6, 6));
        let PagePixels::Bilevel { data } = &document.pages[0].pixels else {
            panic!("expected bilevel page");
        };
        assert_eq!(data, &expected);
        let normalized_poppler: Vec<_> = poppler_samples.iter().map(|sample| !sample).collect();
        assert_eq!(data, &normalized_poppler);
    }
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
    page_info.extend_from_slice(&[0x26, 0, 0]); // Black default; refinements and auxiliaries permitted.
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

    let mut white_refinement = refinement.clone();
    white_refinement.truncate(18);
    white_refinement.extend_from_slice(&[0, 0xff, 0xac]);
    let mut white_stream = segment(0, 48, 1, &page_info);
    white_stream.extend(segment(1, 42, 1, &white_refinement));
    white_stream.extend(segment(2, 49, 1, &[]));
    let white = decode_embedded(&white_stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!(white.pages[0].pixels, PagePixels::Bilevel { data: vec![0] });

    let mut striped_page_info = page_info.clone();
    striped_page_info[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
    striped_page_info[17..19].copy_from_slice(&0x8001u16.to_be_bytes());
    let mut second_stripe_refinement = refinement.clone();
    second_stripe_refinement[12..16].copy_from_slice(&1u32.to_be_bytes());
    let striped_stream = |body: &[u8]| {
        let mut stream = segment(0, 48, 1, &striped_page_info);
        stream.extend(segment(1, 50, 1, &0u32.to_be_bytes()));
        stream.extend(segment(2, 42, 1, body));
        stream.extend(segment(3, 50, 1, &1u32.to_be_bytes()));
        stream.extend(segment(4, 49, 1, &[]));
        stream
    };
    let striped_page = decode_embedded(
        &striped_stream(&second_stripe_refinement),
        &[],
        DecodeLimits::default(),
    )
    .unwrap();
    assert_eq!(
        striped_page.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0x80, 0x80]
        }
    );
    let mut predicted_refinement = second_stripe_refinement.clone();
    predicted_refinement[17] |= 2;
    let predicted_page = decode_embedded(
        &striped_stream(&predicted_refinement),
        &[],
        DecodeLimits::default(),
    )
    .unwrap();
    assert_eq!(
        predicted_page.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0x80, 0x80]
        }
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
    let mut invalid_intermediate = segment(0, 48, 1, &page_info);
    let mut orphan = segment(1, 40, 1, &supported_refinement);
    orphan[5] = 1;
    invalid_intermediate.extend(orphan);
    invalid_intermediate.extend(referenced_segment(2, 42, 1, 1, &supported_refinement));
    invalid_intermediate.extend(segment(3, 49, 1, &[]));
    assert!(
        decode_embedded(&invalid_intermediate, &[], DecodeLimits::default())
            .unwrap_err()
            .to_string()
            .contains("invalid segment reference type or count")
    );
    let mut auxiliary_page_info = page_info.clone();
    auxiliary_page_info[16] |= 0x40; // Permit the generic region's REPLACE operator.
    let mut generic_region = refinement[..17].to_vec();
    generic_region.extend_from_slice(&[1, 0x80]); // MMR, one white row.
    for immediate_kind in [42, 43] {
        let mut referenced = segment(0, 48, 1, &auxiliary_page_info);
        let mut generic = segment(1, 36, 1, &generic_region);
        generic[5] = 1; // Retain the intermediate bitmap for its refinement.
        referenced.extend(generic);
        referenced.extend(referenced_segment(2, 40, 1, 1, &supported_refinement));
        referenced.extend(referenced_segment(
            3,
            immediate_kind,
            1,
            2,
            &supported_refinement,
        ));
        referenced.extend(segment(4, 49, 1, &[]));
        let document = decode_embedded(&referenced, &[], DecodeLimits::default()).unwrap();
        assert_eq!(
            document.pages[0].pixels,
            PagePixels::Bilevel { data: vec![0x80] },
            "segment type {immediate_kind}"
        );
    }

    // Embedded storage order may differ from segment-number order.
    let mut reordered = segment(0, 48, 1, &auxiliary_page_info);
    reordered.extend(referenced_segment(3, 42, 1, 2, &supported_refinement));
    reordered.extend(referenced_segment(2, 40, 1, 1, &supported_refinement));
    let mut generic = segment(1, 36, 1, &generic_region);
    generic[5] = 1;
    reordered.extend(generic);
    reordered.extend(segment(4, 49, 1, &[]));
    let decoded = decode_embedded(&reordered, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0x80] }
    );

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

    let mut mismatched_reference = segment(0, 48, 1, &auxiliary_page_info);
    let mut generic = segment(1, 36, 1, &generic_region);
    generic[5] = 1;
    mismatched_reference.extend(generic);
    mismatched_reference.extend(referenced_segment(2, 40, 1, 1, &supported_refinement));
    let mut moved = supported_refinement;
    moved[11] = 1; // Different X position from the referenced region.
    mismatched_reference.extend(referenced_segment(3, 42, 1, 2, &moved));
    mismatched_reference.extend(segment(4, 49, 1, &[]));
    assert!(
        decode_embedded(&mismatched_reference, &[], DecodeLimits::default())
            .unwrap_err()
            .to_string()
            .contains("differs from its reference")
    );
}

#[test]
fn auxiliary_refinement_pdf_filter_matches_poppler_oracle() {
    use oxidize_pdf::parser::{
        filters::decode_stream_with_limit,
        objects::{PdfDictionary, PdfName, PdfObject},
        ParseOptions,
    };

    // Generated by generate_jbig2_auxiliary_oracle.py; Poppler renders one
    // black pixel from both PDF image XObjects.
    let streams: [(&str, &[u8]); 2] = [
        (
            "intermediate refinement",
            include_bytes!("fixtures/issue882/jbig2-auxiliary-refinement-page.jb2"),
        ),
        (
            "intermediate generic",
            include_bytes!("fixtures/issue882/jbig2-auxiliary-generic-page.jb2"),
        ),
    ];
    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JBIG2Decode".into())),
    );
    for (label, stream) in streams {
        assert_eq!(
            decode_stream_with_limit(stream, &dict, &ParseOptions::default(), 1).unwrap(),
            [0x7f], // PDF samples invert native JBIG2 polarity; only the MSB is visible.
            "{label}"
        );
        assert!(
            decode_stream_with_limit(stream, &dict, &ParseOptions::default(), 0).is_err(),
            "{label}"
        );
    }
}

#[test]
fn annex_h_halftone_region_matches_poppler_pixels_and_output_limit() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, LimitKind,
    };
    use oxidize_pdf::parser::{
        filters::decode_stream_with_limit,
        objects::{PdfDictionary, PdfName, PdfObject},
        ParseOptions,
    };
    use sha2::{Digest, Sha256};

    // Keep Annex H page information, pattern dictionary 12, halftone region 13
    // and end-of-page; omit text and generic regions from the source page.
    let source = include_bytes!("fixtures/issue882/annex-h-halftone-page.jb2");
    assert_eq!(&source[120..124], &12u32.to_be_bytes());
    assert_eq!(&source[159..163], &13u32.to_be_bytes());
    let mut isolated = source[..30].to_vec();
    isolated.extend_from_slice(&source[120..]);

    let mut limits = DecodeLimits {
        max_output_bytes: 448,
        ..DecodeLimits::default()
    };
    let document = decode_embedded(&isolated, &[], limits).unwrap();
    assert_eq!(
        (document.pages[0].width, document.pages[0].height),
        (64, 56)
    );
    let PagePixels::Bilevel { data } = &document.pages[0].pixels else {
        panic!("expected a bilevel halftone page");
    };
    assert_eq!(data.len(), 448);
    assert_eq!(data.iter().map(|byte| byte.count_ones()).sum::<u32>(), 568);
    // Golden digest: Poppler 24.02.0 `pdfimages` extracted the isolated PDF.
    assert_eq!(
        format!("{:x}", Sha256::digest(data)),
        "42444cb15d891b0574fffe070f08ae0ddf281a9c1d3c2ff5a764871f5fb06019"
    );
    limits.max_output_bytes = 447;
    assert!(matches!(
        decode_embedded(&isolated, &[], limits),
        Err(DecodeError::ResourceLimit {
            resource: LimitKind::Output,
            ..
        })
    ));

    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JBIG2Decode".into())),
    );
    let pdf_samples = decode_stream_with_limit(
        &isolated[..isolated.len() - 11],
        &dict,
        &ParseOptions::default(),
        448,
    )
    .unwrap();
    assert_eq!(
        pdf_samples,
        data.iter().map(|byte| !byte).collect::<Vec<_>>()
    );
    assert!(decode_stream_with_limit(
        &isolated[..isolated.len() - 11],
        &dict,
        &ParseOptions::default(),
        447,
    )
    .is_err());
}

#[test]
fn annex_h_halftone_composition_variants_match_poppler_pixels() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let source = include_bytes!("fixtures/issue882/annex-h-halftone-page.jb2");
    let mut isolated = source[..30].to_vec();
    isolated.extend_from_slice(&source[120..]);
    assert_eq!((isolated[73], isolated[98]), (23, 2));
    assert_eq!(&isolated[41..44], &[0x06, 4, 4]); // Arithmetic template 3, 4×4 patterns.
    assert_eq!(&isolated[81..89], &[0, 0, 0, 32, 0, 0, 0, 36]);
    assert_eq!(&isolated[99..107], &[0, 0, 0, 8, 0, 0, 0, 9]);
    assert_eq!(&isolated[107..119], &[0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0]);

    // Poppler 24.02.0 `pdfimages` extracted each PDF built by changing only
    // the segment type or halftone flags of the same isolated Annex H stream.
    for (label, segment_type, flags, black_bits, digest) in [
        (
            "immediate type 22",
            22,
            0x02,
            568,
            "42444cb15d891b0574fffe070f08ae0ddf281a9c1d3c2ff5a764871f5fb06019",
        ),
        (
            "AND",
            23,
            0x12,
            0,
            "5c55c8f4db4010ba9203d83536d0609856af8c847ac039e37e7dde8fbd574b61",
        ),
        (
            "XOR",
            23,
            0x22,
            568,
            "42444cb15d891b0574fffe070f08ae0ddf281a9c1d3c2ff5a764871f5fb06019",
        ),
        (
            "XNOR",
            23,
            0x32,
            584,
            "cd4a7c56b19286911fc05089c0e82f66ea0de4550fbff5af73f86126ea1f1fa4",
        ),
        (
            "REPLACE",
            23,
            0x42,
            568,
            "42444cb15d891b0574fffe070f08ae0ddf281a9c1d3c2ff5a764871f5fb06019",
        ),
        (
            "default 1 OR",
            23,
            0x82,
            1152,
            "cfd0d2bb54d7e95388ab8290253387f3c5f2ae55a935fbb017f62dd5e02092f5",
        ),
    ] {
        isolated[73] = segment_type;
        isolated[98] = flags;
        let document = decode_embedded(&isolated, &[], DecodeLimits::default()).unwrap();
        let PagePixels::Bilevel { data } = &document.pages[0].pixels else {
            panic!("{label}: expected bilevel page");
        };
        assert_eq!(
            data.iter().map(|byte| byte.count_ones()).sum::<u32>(),
            black_bits,
            "{label}"
        );
        assert_eq!(format!("{:x}", Sha256::digest(data)), digest, "{label}");
    }

    // The 8×9 grid tiles this 32×36 region with non-overlapping 4×4 patterns.
    // Under T.88 §6.6.5, AND from one and OR from zero must render identically.
    isolated[73] = 23;
    isolated[98] = 0x02;
    let from_zero = decode_embedded(&isolated, &[], DecodeLimits::default()).unwrap();
    isolated[98] = 0x92;
    let from_one = decode_embedded(&isolated, &[], DecodeLimits::default()).unwrap();
    assert_eq!(from_one.pages[0].pixels, from_zero.pages[0].pixels);
}

#[test]
fn annex_h_halftone_shifted_grid_matches_poppler_pixels() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let source = include_bytes!("fixtures/issue882/annex-h-halftone-page.jb2");
    let mut isolated = source[..30].to_vec();
    isolated.extend_from_slice(&source[120..]);
    assert_eq!(&isolated[107..115], &[0; 8]);
    for (label, x, y, black_bits, digest) in [
        (
            "grid left by four pixels",
            -1024i32,
            0i32,
            532,
            "566a17998b519115ca7e8734698ddcf59448e958a97a0aba20beb49151a9dab7",
        ),
        (
            "grid up by four pixels",
            0,
            -1024,
            540,
            "d1b40db36f7f297187acf3370f7bf764064f7bd42139bb8d51ef882e7d25c8d3",
        ),
    ] {
        isolated[107..111].copy_from_slice(&x.to_be_bytes());
        isolated[111..115].copy_from_slice(&y.to_be_bytes());
        let document = decode_embedded(&isolated, &[], DecodeLimits::default()).unwrap();
        let PagePixels::Bilevel { data } = &document.pages[0].pixels else {
            panic!("{label}: expected bilevel page");
        };
        assert_eq!(
            data.iter().map(|byte| byte.count_ones()).sum::<u32>(),
            black_bits,
            "{label}"
        );
        assert_eq!(format!("{:x}", Sha256::digest(data)), digest, "{label}");
    }
}
#[test]
fn annex_h_halftone_empty_skip_mask_preserves_pixels() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let source = include_bytes!("fixtures/issue882/annex-h-halftone-page.jb2");
    let mut isolated = source[..30].to_vec();
    isolated.extend_from_slice(&source[120..]);
    assert_eq!(isolated[98], 0x02);
    let without_skip = decode_embedded(&isolated, &[], DecodeLimits::default()).unwrap();
    isolated[98] = 0x0a;
    let with_empty_skip = decode_embedded(&isolated, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        with_empty_skip.pages[0].pixels,
        without_skip.pages[0].pixels
    );
}
#[test]
fn annex_h_halftone_shifted_skip_matches_jbig2dec_pixels() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let source = include_bytes!("fixtures/issue882/annex-h-halftone-page.jb2");
    let mut isolated = source[..30].to_vec();
    isolated.extend_from_slice(&source[120..]);
    // jbig2dec 0.20 `-e` decoded each generated embedded stream to PBM P4.
    for (label, x, y, black_bits, digest) in [
        (
            "left",
            -1024i32,
            0i32,
            435,
            "ecd3fbe316e46397e14d815f0362c1a49cbd894d06e7020870507e62c338a31f",
        ),
        (
            "up",
            0,
            -1024,
            414,
            "53dcaffa8e41df6a61308fe7cfc25c18277d616739ccdbf12388eec4f33b867b",
        ),
        (
            "left and up",
            -1024,
            -1024,
            441,
            "a54d0917edd285810e279b7b3477375c019ccf941940542854dc946fb3eea5f1",
        ),
    ] {
        isolated[98] = 0x0a;
        isolated[107..111].copy_from_slice(&x.to_be_bytes());
        isolated[111..115].copy_from_slice(&y.to_be_bytes());
        let document = decode_embedded(&isolated, &[], DecodeLimits::default()).unwrap();
        let PagePixels::Bilevel { data } = &document.pages[0].pixels else {
            panic!("{label}: expected bilevel page");
        };
        assert_eq!(
            data.iter().map(|byte| byte.count_ones()).sum::<u32>(),
            black_bits,
            "{label}"
        );
        assert_eq!(format!("{:x}", Sha256::digest(data)), digest, "{label}");
    }
}

#[test]
fn annex_h_pattern_dictionary_templates_match_two_decoders() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let source = include_bytes!("fixtures/issue882/annex-h-halftone-page.jb2");
    let mut isolated = source[..30].to_vec();
    isolated.extend_from_slice(&source[120..]);
    assert_eq!(&isolated[41..44], &[6, 4, 4]);
    // Poppler 24.02.0 `pdfimages` and jbig2dec 0.20 `-e` agree on each raster.
    for (template, black_bits, digest) in [
        (
            0,
            543,
            "04f28f423e0c3f56224c6bcfc3fbeea7feda3a3455d58018c2d7d69ff3913292",
        ),
        (
            1,
            597,
            "bb58522f33964bee1cd90b3007cee7959eda4eef00d19216cfb1a59dd1920ac2",
        ),
        (
            2,
            597,
            "9e78cd64cf5b27014e872d70004addb27c56b0bd08dcaa2911ab31a68e13d973",
        ),
        (
            3,
            568,
            "42444cb15d891b0574fffe070f08ae0ddf281a9c1d3c2ff5a764871f5fb06019",
        ),
    ] {
        isolated[41] = template << 1;
        let document = decode_embedded(&isolated, &[], DecodeLimits::default()).unwrap();
        let PagePixels::Bilevel { data } = &document.pages[0].pixels else {
            panic!("template {template}: expected bilevel page");
        };
        assert_eq!(
            data.iter().map(|byte| byte.count_ones()).sum::<u32>(),
            black_bits,
            "template {template}"
        );
        assert_eq!(
            format!("{:x}", Sha256::digest(data)),
            digest,
            "template {template}"
        );
    }
}

#[test]
fn libtiff_mmr_pattern_dictionary_matches_two_decoders() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let source = include_bytes!("fixtures/issue882/annex-h-halftone-page.jb2");
    let mmr = include_bytes!("fixtures/issue882/pattern-mmr-4x4x16.mmr");
    assert_eq!(mmr.len(), 70);
    assert_eq!(
        format!("{:x}", Sha256::digest(mmr)),
        "0940561c52e8117de23a5247d36ed69041537ad5df739d75ff38bbec321956e5"
    );
    let mut pattern_header = source[120..131].to_vec();
    let mut pattern_payload = vec![1, 4, 4, 0, 0, 0, 15];
    pattern_payload.extend_from_slice(mmr);
    pattern_header[7..11].copy_from_slice(&(pattern_payload.len() as u32).to_be_bytes());
    let mut isolated = source[..30].to_vec();
    isolated.extend_from_slice(&pattern_header);
    isolated.extend_from_slice(&pattern_payload);
    isolated.extend_from_slice(&source[159..]);

    let document = decode_embedded(&isolated, &[], DecodeLimits::default()).unwrap();
    let PagePixels::Bilevel { data } = &document.pages[0].pixels else {
        panic!("expected a bilevel MMR pattern page");
    };
    assert_eq!(
        (document.pages[0].width, document.pages[0].height),
        (64, 56)
    );
    assert_eq!(data.iter().map(|byte| byte.count_ones()).sum::<u32>(), 576);
    // Poppler 24.02.0 `pdfimages` and jbig2dec 0.20 `-e` agree on the raster.
    assert_eq!(
        format!("{:x}", Sha256::digest(data)),
        "6bce11b20563bb90da35f12660a8768705f1689f049455c51060f90492d32f9a"
    );
}

#[test]
fn libtiff_mmr_halftone_plane_matches_two_decoders() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, LimitKind,
    };
    use oxidize_pdf::parser::{
        filters::decode_stream_with_limit,
        objects::{PdfDictionary, PdfName, PdfObject},
        ParseOptions,
    };
    use sha2::{Digest, Sha256};

    let mmr = include_bytes!("fixtures/issue882/mmr-halftone-plane-2x1.mmr");
    assert_eq!(
        format!("{:x}", Sha256::digest(mmr)),
        "0fee6f66757dbdf606952e5f2a9a491f4a2c9decaae6ca78cda749250ca3444d"
    );
    let stream = include_bytes!("fixtures/issue882/mmr-halftone-plane-page.jb2");
    assert_eq!(
        format!("{:x}", Sha256::digest(stream)),
        "c00e131989a3b524c487ef8456577743fe739e337746bff08ee0f8a3d04577f0"
    );
    let limits = DecodeLimits {
        max_output_bytes: 1,
        ..DecodeLimits::default()
    };
    let document = decode_embedded(stream, &[], limits).unwrap();
    assert_eq!((document.pages[0].width, document.pages[0].height), (2, 1));
    // Both Poppler 24.02.0 `pdfimages` and jbig2dec 0.20 `-e` produce
    // P4 2x1 with the one raster byte 0x40.
    assert_eq!(
        document.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0x40] }
    );
    assert!(matches!(
        decode_embedded(
            stream,
            &[],
            DecodeLimits {
                max_output_bytes: 0,
                ..DecodeLimits::default()
            }
        ),
        Err(DecodeError::ResourceLimit {
            resource: LimitKind::Output,
            ..
        })
    ));

    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JBIG2Decode".into())),
    );
    assert_eq!(
        decode_stream_with_limit(
            &stream[..stream.len() - 11],
            &dict,
            &ParseOptions::default(),
            1
        )
        .unwrap(),
        [0xbf]
    );

    // The frozen stream ends the halftone payload at byte 106, immediately
    // before its 11-byte End of Page segment. A declared extra byte must
    // not be silently ignored after the MMR plane's EOFB.
    let mut trailing = stream.to_vec();
    trailing[60..64].copy_from_slice(&43u32.to_be_bytes());
    trailing.insert(106, 0x42);
    assert!(matches!(
        decode_embedded(&trailing, &[], DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("trailing halftone data")
    ));
}

#[test]
fn colour_capable_page_accepts_binary_replace_halftone() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let mut stream = include_bytes!("fixtures/issue882/mmr-halftone-plane-page.jb2").to_vec();
    stream[27] |= 0x80; // Page information: colour capability.
    stream[0x50] = 4; // Halftone region external operator: REPLACE.
    for kind in [22, 23] {
        stream[0x38] = kind; // Immediate or lossless immediate halftone.
        let document = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
        assert_eq!(
            document.pages[0].pixels,
            PagePixels::Color {
                palette: vec![PaletteColor {
                    color_space: ColorSpace::Rgb,
                    samples: ComponentSamples::U8([0, 0, 0]),
                }],
                indices: vec![0, 0],
                coverage: vec![false, true],
            },
            "halftone type {kind}"
        );
        stream[0x50] = 0; // Binary OR still requires colour composition semantics.
        assert!(decode_embedded(&stream, &[], DecodeLimits::default())
            .unwrap_err()
            .to_string()
            .contains("colour page region composition"));
        stream[0x50] = 4;
    }
}

#[test]
fn colour_capable_page_accepts_binary_replace_text() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let mut page = include_bytes!("fixtures/issue882/huffman-export-first-page.jb2").to_vec();
    let globals = include_bytes!("fixtures/issue882/huffman-export-first-globals.jb2");
    page[27] |= 0xc0; // Colour capability and region operator override.
    page[0x53] = 4; // Immediate text region external operator: REPLACE.
    let raster = include_bytes!("fixtures/issue882/huffman-export-first-samples.bin");
    let coverage: Vec<bool> = raster
        .iter()
        // Poppler's PDF samples use the opposite polarity to JBIG2 black bits.
        .flat_map(|byte| (0..6).map(move |x| byte & (0x80 >> x) == 0))
        .collect();
    for kind in [6, 7] {
        page[0x3b] = kind; // Immediate or lossless immediate text.
        let document = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
        assert_eq!(
            document.pages[0].pixels,
            PagePixels::Color {
                palette: vec![PaletteColor {
                    color_space: ColorSpace::Rgb,
                    samples: ComponentSamples::U8([0, 0, 0]),
                }],
                indices: vec![0; 36],
                coverage: coverage.clone(),
            },
            "text type {kind}"
        );
    }
}

#[test]
fn colour_capable_page_accepts_binary_replace_refinement() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let mut page = include_bytes!("fixtures/issue882/jbig2-auxiliary-refinement-page.jb2").to_vec();
    page[27] |= 0x80; // Colour capability; default pixel must become transparent.
    page.extend_from_slice(&[0, 0, 0, 4, 49, 0, 1, 0, 0, 0, 0]);
    for kind in [42, 43] {
        page[0x60] = kind; // Immediate or lossless immediate refinement.
        let document = decode_embedded(&page, &[], DecodeLimits::default()).unwrap();
        assert_eq!(
            document.pages[0].pixels,
            PagePixels::Color {
                palette: vec![PaletteColor {
                    color_space: ColorSpace::Rgb,
                    samples: ComponentSamples::U8([0, 0, 0]),
                }],
                indices: vec![0],
                coverage: vec![true],
            },
            "refinement type {kind}"
        );
    }
}

#[test]
fn libtiff_mmr_halftone_two_planes_reconstruct_gray_indices() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use oxidize_pdf::parser::{
        filters::decode_stream_with_limit,
        objects::{PdfDictionary, PdfName, PdfObject},
        ParseOptions,
    };
    use sha2::{Digest, Sha256};

    let zero_plane = include_bytes!("fixtures/issue882/mmr-halftone-zero-2x1.mmr");
    assert_eq!(
        format!("{:x}", Sha256::digest(zero_plane)),
        "5a82dec7e06435059e67e674c31367da635cfa6819f7060a71492fede8cfa44f"
    );
    let stream = include_bytes!("fixtures/issue882/mmr-halftone-two-planes-page.jb2");
    assert_eq!(
        format!("{:x}", Sha256::digest(stream)),
        "c09246e47b558ade33d47d4e436ca1fca56153310a431ac06841bdaf3b72580c"
    );
    // The four 1x1 patterns are white, white, white, black. The encoded
    // high plane is 01 and the encoded low plane is 00; XOR reconstruction
    // yields index 3 only in the second cell. Both Poppler 24.02.0 and
    // jbig2dec 0.20 produce P4 2x1 with raster 0x40.
    let document = decode_embedded(stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!((document.pages[0].width, document.pages[0].height), (2, 1));
    assert_eq!(
        document.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0x40] }
    );
    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JBIG2Decode".into())),
    );
    assert_eq!(
        decode_stream_with_limit(
            &stream[..stream.len() - 11],
            &dict,
            &ParseOptions::default(),
            1
        )
        .unwrap(),
        [0xbf]
    );
}

#[test]
fn libtiff_mmr_halftone_three_planes_reconstruct_index_five() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let patterns = include_bytes!("fixtures/issue882/mmr-halftone-patterns-8x1.mmr");
    assert_eq!(
        format!("{:x}", Sha256::digest(patterns)),
        "ddd06d90e9a69771e0d304777353897d8f50083b8d5d08c6c6d0cf566db1a57c"
    );
    let stream = include_bytes!("fixtures/issue882/mmr-halftone-three-planes-page.jb2");
    assert_eq!(
        format!("{:x}", Sha256::digest(stream)),
        "421929d5c4db67d270c246d66ed0349b78433db209aa262fc9abc092bca3fbac"
    );
    // Eight 1x1 patterns are white except index 5. The three encoded
    // planes are 01, 01, 01; successive XOR produces index 5 at x=1.
    // Poppler 24.02.0 and jbig2dec 0.20 both extract P4 2x1, raster 0x40.
    let document = decode_embedded(stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!((document.pages[0].width, document.pages[0].height), (2, 1));
    assert_eq!(
        document.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0x40] }
    );
}

#[test]
fn libtiff_mmr_halftone_two_row_grid_matches_two_decoders() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use oxidize_pdf::parser::{
        filters::decode_stream_with_limit,
        objects::{PdfDictionary, PdfName, PdfObject},
        ParseOptions,
    };
    use sha2::{Digest, Sha256};

    let mmr = include_bytes!("fixtures/issue882/mmr-halftone-grid-2x2.mmr");
    assert_eq!(
        format!("{:x}", Sha256::digest(mmr)),
        "bd28b4b5e961b3b2e0e8948a9569f040b44beb8eae406cd952277fe543f06dc5"
    );
    let stream = include_bytes!("fixtures/issue882/mmr-halftone-grid-2x2-page.jb2");
    assert_eq!(
        format!("{:x}", Sha256::digest(stream)),
        "93491fea075bfe5c38c5a200b80f2e2c460e1f80aa1c7fc25d36a0481eeabd65"
    );
    // The two 1x1 patterns are white and black. The MMR grid rows are 01
    // and 10; both Poppler 24.02.0 and jbig2dec 0.20 extract P4 2x2
    // with raster bytes 0x40, 0x80.
    let document = decode_embedded(stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!((document.pages[0].width, document.pages[0].height), (2, 2));
    assert_eq!(
        document.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0x40, 0x80]
        }
    );
    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JBIG2Decode".into())),
    );
    assert_eq!(
        decode_stream_with_limit(
            &stream[..stream.len() - 11],
            &dict,
            &ParseOptions::default(),
            2
        )
        .unwrap(),
        [0xbf, 0x7f]
    );
}

#[test]
fn libtiff_mmr_halftone_three_column_grid_matches_two_decoders() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use oxidize_pdf::parser::{
        filters::decode_stream_with_limit,
        objects::{PdfDictionary, PdfName, PdfObject},
        ParseOptions,
    };
    use sha2::{Digest, Sha256};

    let mmr = include_bytes!("fixtures/issue882/mmr-halftone-grid-3x2.mmr");
    assert_eq!(
        format!("{:x}", Sha256::digest(mmr)),
        "5093282a152ab36ed4b975cc047c33c9026ca9969fa9dfe6f9ef39df389da07e"
    );
    let stream = include_bytes!("fixtures/issue882/mmr-halftone-grid-3x2-page.jb2");
    assert_eq!(
        format!("{:x}", Sha256::digest(stream)),
        "1f27b0428bca9ba5eee805b0f905b9208fa216b65f34deba9408c043b7f834bf"
    );
    // Two 1x1 patterns (white and black), MMR grid rows 101 and 010.
    // Poppler 24.02.0 and jbig2dec 0.20 extract P4 3x2: 0xa0, 0x40.
    let document = decode_embedded(stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!((document.pages[0].width, document.pages[0].height), (3, 2));
    assert_eq!(
        document.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0xa0, 0x40]
        }
    );
    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JBIG2Decode".into())),
    );
    assert_eq!(
        decode_stream_with_limit(
            &stream[..stream.len() - 11],
            &dict,
            &ParseOptions::default(),
            2
        )
        .unwrap(),
        [0x5f, 0xbf]
    );
    assert!(decode_stream_with_limit(
        &stream[..stream.len() - 11],
        &dict,
        &ParseOptions::default(),
        1
    )
    .is_err());
}

#[test]
fn libtiff_mmr_two_plane_grid_reconstructs_indices_across_rows() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use oxidize_pdf::parser::{
        filters::decode_stream_with_limit,
        objects::{PdfDictionary, PdfName, PdfObject},
        ParseOptions,
    };
    use sha2::{Digest, Sha256};

    let low_plane = include_bytes!("fixtures/issue882/mmr-halftone-grid-3x2-low.mmr");
    assert_eq!(
        format!("{:x}", Sha256::digest(low_plane)),
        "e3bfb065e1456d37a5c1c92953c4dee25bafc4f7155d31c65585c3bb82622e24"
    );
    let stream = include_bytes!("fixtures/issue882/mmr-halftone-two-planes-grid-3x2-page.jb2");
    assert_eq!(
        format!("{:x}", Sha256::digest(stream)),
        "091c6b60437abbecb632d0947a787c5374f99bfdd2c343294526afef8f754e98"
    );
    // Gray high-plane rows 101/010 and low-plane rows 001/000 reconstruct
    // indices 3,0,2 and 0,3,0. Only index 3 contains a black pattern.
    // Poppler 24.02.0 and jbig2dec 0.20 agree on P4 3x2: 0x80,0x40.
    let document = decode_embedded(stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!((document.pages[0].width, document.pages[0].height), (3, 2));
    assert_eq!(
        document.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0x80, 0x40]
        }
    );
    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JBIG2Decode".into())),
    );
    assert_eq!(
        decode_stream_with_limit(
            &stream[..stream.len() - 11],
            &dict,
            &ParseOptions::default(),
            2
        )
        .unwrap(),
        [0x7f, 0xbf]
    );
}

#[test]
fn annex_h_halftone_grid_vectors_match_independent_oracles() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let source = include_bytes!("fixtures/issue882/annex-h-halftone-page.jb2");
    let mut isolated = source[..30].to_vec();
    isolated.extend_from_slice(&source[120..]);
    assert_eq!(&isolated[107..119], &[0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0]);

    // The first three raster digests agree between Poppler 24.02.0 and
    // jbig2dec 0.20. The final negative/fractional origin agrees only with
    // jbig2dec; Poppler produces a different raster with the same bit count.
    for (label, vector_x, vector_y, origin_x, origin_y, black_bits, digest) in [
        (
            "small rotation",
            1024u16,
            128u16,
            0i32,
            0i32,
            493,
            "c4cd87963e3c26ce418821693336f34e46a32040efd1f7d7a48510c14d8e4d35",
        ),
        (
            "large rotation",
            768,
            256,
            0,
            0,
            476,
            "b77318f119ee0fa9b0503d63ac77a3c846b57205f76aa50176507fcf4ee66de5",
        ),
        (
            "fractional origin",
            1024,
            0,
            128,
            -128,
            565,
            "1a51d2ae6871022dfe9064199ce5ba6fcbd25f283a12f43b645c86bb52f25e18",
        ),
        (
            "negative fractional rotated origin",
            896,
            192,
            -256,
            384,
            518,
            "98240d55db40c4b1fe1ef187514203a578e4944cb5d2468bac011f079ed253cb",
        ),
    ] {
        isolated[107..111].copy_from_slice(&origin_x.to_be_bytes());
        isolated[111..115].copy_from_slice(&origin_y.to_be_bytes());
        isolated[115..117].copy_from_slice(&vector_x.to_be_bytes());
        isolated[117..119].copy_from_slice(&vector_y.to_be_bytes());
        let document = decode_embedded(&isolated, &[], DecodeLimits::default()).unwrap();
        let PagePixels::Bilevel { data } = &document.pages[0].pixels else {
            panic!("{label}: expected bilevel page");
        };
        assert_eq!(
            data.iter().map(|byte| byte.count_ones()).sum::<u32>(),
            black_bits,
            "{label}"
        );
        assert_eq!(format!("{:x}", Sha256::digest(data)), digest, "{label}");
    }
}

#[test]
fn intermediate_halftone_is_consumed_by_immediate_refinement() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};
    use oxidize_pdf::parser::{
        filters::decode_stream_with_limit,
        objects::{PdfDictionary, PdfName, PdfObject},
        ParseOptions,
    };

    fn segment(number: u32, kind: u8, body: &[u8], reference: Option<u8>) -> Vec<u8> {
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.push(kind);
        bytes.push(if reference.is_some() { 0x23 } else { 1 });
        if let Some(reference) = reference {
            bytes.push(reference);
        }
        bytes.push(1); // Page association.
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }

    let mut page_info = Vec::new();
    page_info.extend_from_slice(&1u32.to_be_bytes());
    page_info.extend_from_slice(&1u32.to_be_bytes());
    page_info.extend_from_slice(&[0; 8]);
    page_info.extend_from_slice(&[0x62, 0, 0]); // White page, auxiliary buffers allowed.
    let mut pattern_dict = vec![1, 4, 4, 0, 0, 0, 15];
    pattern_dict.extend_from_slice(include_bytes!("fixtures/issue882/pattern-mmr-4x4x16.mmr"));
    let mut region_info = Vec::new();
    region_info.extend_from_slice(&1u32.to_be_bytes());
    region_info.extend_from_slice(&1u32.to_be_bytes());
    region_info.extend_from_slice(&[0; 8]);
    region_info.push(4); // REPLACE onto the page.
    let mut halftone = region_info.clone();
    halftone.push(0); // Arithmetic template 0, OR, default pixel 0.
    halftone.extend_from_slice(&1u32.to_be_bytes()); // Grid width.
    halftone.extend_from_slice(&1u32.to_be_bytes()); // Grid height.
    halftone.extend_from_slice(&[0; 8]); // Grid origin.
    halftone.extend_from_slice(&256u16.to_be_bytes());
    halftone.extend_from_slice(&0u16.to_be_bytes());
    halftone.extend_from_slice(&[0xff, 0xac]); // Terminated MQ bitplane.
    let mut refinement = region_info;
    refinement.extend_from_slice(&[1, 0xff, 0xac]); // Template 1, black pixel.

    let mut stream = segment(0, 48, &page_info, None);
    stream.extend(segment(1, 16, &pattern_dict, None));
    stream.extend(segment(2, 20, &halftone, Some(1)));
    stream.extend(segment(3, 42, &refinement, Some(2)));
    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JBIG2Decode".into())),
    );
    assert_eq!(
        decode_stream_with_limit(&stream, &dict, &ParseOptions::default(), 1).unwrap(),
        [0x7f]
    );
    assert!(decode_stream_with_limit(&stream, &dict, &ParseOptions::default(), 0).is_err());

    let mut standalone = stream.clone();
    standalone.extend(segment(4, 49, &[], None));
    let document = decode_embedded(&standalone, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        document.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0x80] }
    );

    let mut missing_reference = segment(0, 48, &page_info, None);
    missing_reference.extend(segment(1, 16, &pattern_dict, None));
    missing_reference.extend(segment(3, 42, &refinement, Some(2)));
    missing_reference.extend(segment(4, 49, &[], None));
    assert!(decode_embedded(&missing_reference, &[], DecodeLimits::default()).is_err());

    let mut unused_auxiliary = segment(0, 48, &page_info, None);
    unused_auxiliary.extend(segment(1, 16, &pattern_dict, None));
    unused_auxiliary.extend(segment(2, 20, &halftone, Some(1)));
    unused_auxiliary.extend(segment(3, 49, &[], None));
    assert!(matches!(
        decode_embedded(&unused_auxiliary, &[], DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("unused auxiliary buffer")
    ));
}
