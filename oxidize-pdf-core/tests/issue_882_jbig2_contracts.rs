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
fn page_information_all_flags_preserve_resolution_and_background() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    // T.88 7.4.8.5 assigns every bit of the PageInfo flags byte. With no
    // regions, the operator and permission bits do not change the background.
    let mut page = blank_page(1, 1);
    for flags in 0u8..=255 {
        page[27] = flags;
        let decoded = decode_embedded(&page, &[], DecodeLimits::default()).unwrap();
        let output = &decoded.pages[0];
        assert_eq!((output.width, output.height), (1, 1), "flags={flags:#04x}");
        assert_eq!((output.x_resolution, output.y_resolution), (300, 600));
        match &output.pixels {
            PagePixels::Bilevel { data } if flags & 0x80 == 0 => {
                assert_eq!(data.as_slice(), &[if flags & 4 == 0 { 0 } else { 0x80 }]);
            }
            PagePixels::Color { coverage, .. } if flags & 0x80 != 0 => {
                assert_eq!(coverage.as_slice(), &[false]);
            }
            pixels => panic!("flags={flags:#04x}, pixels={pixels:?}"),
        }
    }
}

#[test]
fn page_information_rejects_zero_dimensions_even_when_striped() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let base = blank_page(8, 1);
    for (label, offset) in [("width", 11), ("height", 15)] {
        let mut page = base.clone();
        page[offset..offset + 4].fill(0);
        page[28..30].copy_from_slice(&0x8000u16.to_be_bytes());
        assert!(
            matches!(
                decode_embedded(&page, &[], DecodeLimits::default()),
                Err(DecodeError::InvalidData(message)) if message.contains("invalid page dimensions")
            ),
            "{label}"
        );
    }
}

#[test]
fn page_information_unknown_height_requires_striping_and_final_end_row() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let mut page = blank_page(8, u32::MAX);
    assert!(matches!(
        decode_embedded(&page, &[], DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("invalid page dimensions")
    ));
    page[28..30].copy_from_slice(&0x8003u16.to_be_bytes());
    assert!(matches!(
        decode_embedded(&page, &[], DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("no end-of-stripe")
    ));
    // T.88 7.4.9 requires at least one EOS when PageInfo height is unknown.
    // Its final end row determines the resulting page height.
    let eos = [0, 0, 0, 2, 50, 0, 1, 0, 0, 0, 4, 0, 0, 0, 2];
    let eop = page.split_off(page.len() - 11);
    page.extend_from_slice(&eos);
    page.extend_from_slice(&eop);
    let decoded = decode_embedded(&page, &[], DecodeLimits::default()).unwrap();
    assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (8, 3));
    assert_eq!(
        (decoded.pages[0].x_resolution, decoded.pages[0].y_resolution),
        (300, 600)
    );
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0; 3] }
    );
}

#[test]
fn page_information_order_length_and_packed_dimension_boundaries() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, LimitKind,
    };

    let mut page = blank_page(9, 2);
    page[19..23].fill(0); // Unknown X resolution.
    page[23..27].copy_from_slice(&u32::MAX.to_be_bytes());
    page[27] = 4; // Black initial pixel with non-byte-aligned rows.
    let decoded = decode_embedded(&page, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        (decoded.pages[0].x_resolution, decoded.pages[0].y_resolution),
        (0, u32::MAX)
    );
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0xff, 0x80, 0xff, 0x80]
        }
    );

    let mut global_info = page.clone();
    global_info[6] = 0;
    assert!(matches!(
        decode_embedded(&global_info, &[], DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
    let mut duplicate = page[..30].to_vec();
    let mut second = page[..30].to_vec();
    second[..4].copy_from_slice(&2u32.to_be_bytes());
    duplicate.extend_from_slice(&second);
    duplicate.extend_from_slice(&page[30..]);
    assert!(matches!(
        decode_embedded(&duplicate, &[], DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("duplicate page information")
    ));
    for length in [18u32, 20] {
        let mut malformed = page.clone();
        malformed[7..11].copy_from_slice(&length.to_be_bytes());
        if length == 18 {
            malformed.remove(29);
        } else {
            malformed.insert(30, 0);
        }
        assert!(matches!(
            decode_embedded(&malformed, &[], DecodeLimits::default()),
            Err(DecodeError::InvalidData(_))
        ));
    }
    let mut huge = blank_page(u32::MAX, 1);
    huge[27] = 0;
    let limits = DecodeLimits {
        max_output_bytes: 1,
        ..DecodeLimits::default()
    };
    assert!(matches!(
        decode_embedded(&huge, &[], limits),
        Err(DecodeError::ResourceLimit {
            resource: LimitKind::Output,
            limit: 1
        })
    ));
}

#[test]
fn striped_page_without_stripe_markers_allows_zero_maximum_stripe_size() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    // T.88 7.4.8.6 permits end-of-stripe segments on a striped page; it does
    // not require one when the page height is known. With none present, the
    // maximum stripe-size condition has no stripe to constrain.
    let mut data = blank_page(8, 1);
    data[11 + 17..11 + 19].copy_from_slice(&0x8000u16.to_be_bytes());
    let page = &decode_embedded(&data, &[], DecodeLimits::default())
        .unwrap()
        .pages[0];
    assert_eq!((page.width, page.height), (8, 1));
    assert_eq!(page.pixels, PagePixels::Bilevel { data: vec![0] });

    // With unknown height, the first stripe may end at row zero. Its size is
    // measured from row zero, so a zero maximum permits this one-row page.
    let mut unknown = data.clone();
    unknown[11 + 4..11 + 8].copy_from_slice(&u32::MAX.to_be_bytes());
    let end_of_stripe = [0, 0, 0, 2, 50, 0, 1, 0, 0, 0, 4, 0, 0, 0, 0];
    let end_of_page = unknown.split_off(unknown.len() - 11);
    unknown.extend_from_slice(&end_of_stripe);
    unknown.extend_from_slice(&end_of_page);
    let page = &decode_embedded(&unknown, &[], DecodeLimits::default())
        .unwrap()
        .pages[0];
    assert_eq!((page.width, page.height), (8, 1));
    assert_eq!(page.pixels, PagePixels::Bilevel { data: vec![0] });

    let mut large_maximum = unknown.clone();
    large_maximum[11 + 17..11 + 19].copy_from_slice(&0xffffu16.to_be_bytes());
    let bounded = DecodeLimits {
        max_allocation_bytes: 20_000,
        ..DecodeLimits::default()
    };
    assert_eq!(
        decode_embedded(&large_maximum, &[], bounded).unwrap().pages[0].pixels,
        PagePixels::Bilevel { data: vec![0] }
    );

    let last = unknown.len() - 12;
    unknown[last] = 1; // End row one would exceed the zero maximum.
    assert!(decode_embedded(&unknown, &[], DecodeLimits::default()).is_err());
}

#[test]
fn striped_page_maximum_and_end_row_boundaries_follow_t88() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let stream = |height: u32, max: u16, rows: &[u32]| {
        let mut page = blank_page(8, height);
        page[28..30].copy_from_slice(&(0x8000 | max).to_be_bytes());
        let eop = page.split_off(page.len() - 11);
        for (index, row) in rows.iter().enumerate() {
            page.extend_from_slice(&((index + 2) as u32).to_be_bytes());
            page.extend_from_slice(&[50, 0, 1]);
            page.extend_from_slice(&4u32.to_be_bytes());
            page.extend_from_slice(&row.to_be_bytes());
        }
        page.extend_from_slice(&eop);
        page
    };
    for (height, max, rows, output_height) in [
        (3, 2, vec![2], 3),
        (u32::MAX, 2, vec![0, 2], 3),
        (u32::MAX, 0, vec![0], 1),
    ] {
        let decoded =
            decode_embedded(&stream(height, max, &rows), &[], DecodeLimits::default()).unwrap();
        assert_eq!(decoded.pages[0].height, output_height);
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel {
                data: vec![0; output_height as usize]
            }
        );
    }
    for (height, max, rows) in [
        (3, 1, vec![2]),                           // Stripe wider than declared maximum.
        (3, 3, vec![3]),                           // End row beyond known page height.
        (u32::MAX, 2, vec![0, 0]),                 // Repeated EOS row.
        (u32::MAX, 2, vec![2, 1]),                 // Decreasing EOS row.
        (u32::MAX, 2, vec![0, 3]),                 // Second stripe too tall.
        (u32::MAX, u16::MAX >> 1, vec![u32::MAX]), // End height overflows.
    ] {
        assert!(
            matches!(
                decode_embedded(&stream(height, max, &rows), &[], DecodeLimits::default()),
                Err(DecodeError::InvalidData(_))
            ),
            "height={height}, max={max}, rows={rows:?}"
        );
    }
    let mut non_striped = stream(3, 2, &[0]);
    non_striped[28..30].fill(0);
    assert!(matches!(
        decode_embedded(&non_striped, &[], DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("non-striped page")
    ));
}

#[test]
fn budgeted_jbig2_mmr_region_allows_wide_row() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    fn segment(number: u32, kind: u8, body: &[u8]) -> Vec<u8> {
        let mut encoded = number.to_be_bytes().to_vec();
        encoded.extend_from_slice(&[kind, 0, 1]);
        encoded.extend_from_slice(&(body.len() as u32).to_be_bytes());
        encoded.extend_from_slice(body);
        encoded
    }

    let width = 500_000u32;
    let mut page_info = Vec::new();
    for field in [width, 1, 0, 0] {
        page_info.extend_from_slice(&field.to_be_bytes());
    }
    page_info.extend_from_slice(&[0, 0, 0]);
    let mut region = Vec::new();
    for field in [width, 1, 0, 0] {
        region.extend_from_slice(&field.to_be_bytes());
    }
    region.extend_from_slice(&[0, 1, 0x80]); // OR, MMR, one white T.6 V(0) row.
    let mut stream = segment(0, 48, &page_info);
    stream.extend(segment(1, 38, &region));
    stream.extend(segment(2, 49, &[]));
    let decoded = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0; width as usize / 8]
        }
    );
    let constrained = DecodeLimits {
        max_allocation_bytes: 4_000_000,
        ..DecodeLimits::default()
    };
    assert!(matches!(
        decode_embedded(&stream, &[], constrained),
        Err(
            oxidize_pdf::parser::filter_impls::jbig2::DecodeError::ResourceLimit {
                resource: oxidize_pdf::parser::filter_impls::jbig2::LimitKind::Allocation,
                ..
            }
        )
    ));
}

#[test]
fn three_rectangular_patterns_render_non_power_of_two_indices() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use oxidize_pdf::parser::{
        filters::decode_stream_with_limit,
        objects::{PdfDictionary, PdfName, PdfObject},
        ParseOptions,
    };
    use sha2::{Digest, Sha256};

    let stream = include_bytes!("fixtures/issue882/mmr-three-patterns-2x3-page.jb2");
    assert_eq!(
        format!("{:x}", Sha256::digest(stream)),
        "0eca40b60943db9be6f84d6552f0a1538f8b7ed943dbeb64c8213b77c5497506"
    );
    let decoded = decode_embedded(stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (6, 3));
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0x8c, 0x4c, 0x8c]
        }
    );
    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JBIG2Decode".into())),
    );
    let embedded = &stream[..stream.len() - 11]; // PDF omits End of Page.
    assert_eq!(
        decode_stream_with_limit(embedded, &dict, &ParseOptions::default(), 3).unwrap(),
        [0x73, 0xb3, 0x73]
    );
    assert!(decode_stream_with_limit(embedded, &dict, &ParseOptions::default(), 2).is_err());

    let low = include_bytes!("fixtures/issue882/mmr-three-patterns-grid-low-3x1.mmr");
    let invalid_low =
        include_bytes!("fixtures/issue882/mmr-three-patterns-grid-invalid-low-3x1.mmr");
    let mut invalid = stream.to_vec();
    let low_start = invalid.len() - 11 - low.len();
    assert_eq!(&invalid[low_start..low_start + low.len()], low);
    invalid.splice(
        low_start..low_start + low.len(),
        invalid_low.iter().copied(),
    );
    // The type-23 segment follows the 30-byte page and 24-byte dictionary.
    let region_length = u32::from_be_bytes(invalid[62..66].try_into().unwrap());
    invalid[62..66].copy_from_slice(&(region_length - 2).to_be_bytes());
    let error = decode_embedded(&invalid, &[], DecodeLimits::default()).unwrap_err();
    assert!(error
        .to_string()
        .contains("halftone pattern index out of range"));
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
fn page_output_budget_counts_row_padding_and_checked_colour_dimensions() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, LimitKind,
    };

    for (colour, exact_bytes) in [(false, 4), (true, 90)] {
        let mut page = blank_page(9, 2);
        if colour {
            page[27] |= 0x80;
        }
        let exact = DecodeLimits {
            max_output_bytes: exact_bytes,
            ..DecodeLimits::default()
        };
        let decoded = decode_embedded(&page, &[], exact).unwrap();
        assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (9, 2));
        assert!(matches!(
            decode_embedded(
                &page,
                &[],
                DecodeLimits {
                    max_output_bytes: exact_bytes - 1,
                    ..exact
                }
            ),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Output,
                ..
            })
        ));

        // u32::MAX is the sentinel for an unknown height, so use the
        // largest explicitly known height for this product check.
        let mut huge = blank_page(u32::MAX, u32::MAX - 1);
        if colour {
            huge[27] |= 0x80;
        }
        let result = decode_embedded(&huge, &[], DecodeLimits::default());
        if colour {
            assert!(matches!(
                result,
                Err(DecodeError::InvalidData(message)) if message.contains("output size overflows")
            ));
        } else {
            assert!(matches!(
                result,
                Err(DecodeError::ResourceLimit {
                    resource: LimitKind::Output,
                    ..
                })
            ));
        }
    }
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
fn huffman_text_reference_corners_match_jbig2dec_and_poppler() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let globals = include_bytes!("fixtures/issue882/annex-h-huffman-globals.jb2");
    let source = include_bytes!("fixtures/issue882/annex-h-huffman-page.jb2");
    // Segment 3 is a Huffman text region. Bytes 60-61 hold its big-endian
    // flags; bits 4-5 of the low byte encode REFCORNER per T.88 §7.4.3.1.1.
    assert_eq!(&source[60..62], &[0x0c, 0x09]);
    let expected = [
        "975e63be32f6dd9c4367dd25ae268cd5701b888717656236c98c31ee8bb35db4",
        "868bea19bbbaa660c781ad1ecd844aa1f5bb986b1f0d7ad0586da09c25d27cd2",
        "975e63be32f6dd9c4367dd25ae268cd5701b888717656236c98c31ee8bb35db4",
        "868bea19bbbaa660c781ad1ecd844aa1f5bb986b1f0d7ad0586da09c25d27cd2",
    ];
    for (corner, digest) in expected.into_iter().enumerate() {
        let mut page = source.to_vec();
        page[61] = (page[61] & !0x30) | ((corner as u8) << 4);
        let document = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
        assert_eq!(
            (document.pages[0].width, document.pages[0].height),
            (64, 56)
        );
        let PagePixels::Bilevel { data } = &document.pages[0].pixels else {
            panic!("expected bilevel page")
        };
        assert_eq!(data.len(), 448);
        assert_eq!(
            format!("{:x}", Sha256::digest(data)),
            digest,
            "corner {corner}"
        );
    }
}

#[test]
fn huffman_text_sbdsoffset_variants_match_jbig2dec_and_poppler() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let globals = include_bytes!("fixtures/issue882/annex-h-huffman-globals.jb2");
    let source = include_bytes!("fixtures/issue882/annex-h-huffman-page.jb2");
    assert_eq!(&source[60..62], &[0x0c, 0x09]);
    // Bits 10-14 of the big-endian flags encode signed SBDSOFFSET.
    // Varying bits 12-13 changes that offset while leaving REFCORNER=0.
    let expected = [
        "975e63be32f6dd9c4367dd25ae268cd5701b888717656236c98c31ee8bb35db4",
        "e1374263c58dc4eb5ca2cd38ae63b4ba773b91e4057418bd79d081fe62aa9a5c",
        "155ddfd98dab0eb1cd2434e9f300be13dbe6e0081350c58f844039b39635bc4d",
        "720723937179b4a18528ba97ff7ef6f85ef5ed5b7823ef9b603f9da4587196d6",
    ];
    for (variant, digest) in expected.into_iter().enumerate() {
        let mut page = source.to_vec();
        page[60] = (page[60] & !0x30) | ((variant as u8) << 4);
        let document = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
        let PagePixels::Bilevel { data } = &document.pages[0].pixels else {
            panic!("expected bilevel page")
        };
        assert_eq!(data.len(), 448);
        assert_eq!(
            format!("{:x}", Sha256::digest(data)),
            digest,
            "SBDSOFFSET variant {variant}"
        );
    }
}

#[test]
fn huffman_text_signed_sbdsoffset_matches_jbig2dec() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let globals = include_bytes!("fixtures/issue882/annex-h-huffman-globals.jb2");
    let source = include_bytes!("fixtures/issue882/annex-h-huffman-page.jb2");
    assert_eq!(&source[60..62], &[0x0c, 0x09]);
    // Signed five-bit SBDSOFFSET occupies flags bits 10-14.
    let cases = [
        (
            -16,
            "cd09fcf58f068b36f246c46d077ea66d84b4c4703d5091783864ec29213e6d79",
        ),
        (
            -8,
            "6de6a65d5c50a02176a2b274ba3067f6cbf32edd1ec297894a1e85e8ee731f31",
        ),
        (
            -1,
            "b3d1ea6732419963d969e1409df9de4a247e7d0eb4bcff8942b26df60e0472ad",
        ),
        (
            0,
            "4c2b3087dd504ef84986ed36748a06ba26bd6d2a83593dbccfe9e2b5755413c5",
        ),
    ];
    for (offset, digest) in cases {
        let mut page = source.to_vec();
        page[60] = (page[60] & 0x83) | (((offset & 31) as u8) << 2);
        let document = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
        let PagePixels::Bilevel { data } = &document.pages[0].pixels else {
            panic!("expected bilevel page")
        };
        assert_eq!(data.len(), 448);
        assert_eq!(
            format!("{:x}", Sha256::digest(data)),
            digest,
            "SBDSOFFSET {offset}"
        );
    }
}

#[test]
fn huffman_text_strip_sizes_and_within_strip_offsets_match_two_oracles() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/huffman-export-first-globals.jb2");
    let source = include_bytes!("fixtures/issue882/huffman-export-first-page.jb2");
    // Segment 18 starts at 55; the 25-byte text header starts at 67 and
    // includes big-endian flags at 84-85. The Huffman code lengths follow.
    assert_eq!(&source[84..86], &[0x00, 0x11]);
    assert_eq!(&source[110..112], &[0x00, 0x04]);
    let cases: &[(u8, &[u8], &[u8])] = &[
        (0, &[0x00, 0x04], &[0xf0, 0x88, 0x88, 0x88, 0xf0, 0x80]),
        (1, &[0x00, 0x12], &[0x00, 0xf0, 0x88, 0x88, 0x88, 0xf0]),
        (2, &[0x00, 0x11], &[0x00, 0x00, 0xf0, 0x88, 0x88, 0x88]),
        (
            3,
            &[0x00, 0x0c, 0x80],
            &[0x00, 0x00, 0x00, 0xf0, 0x88, 0x88],
        ),
    ];
    for &(log_strip, entropy, expected) in cases {
        let mut body = source[67..110].to_vec();
        body[18] = (body[18] & !0x0c) | (log_strip << 2);
        body.extend_from_slice(entropy);
        let mut text_header = source[55..67].to_vec();
        text_header[8..12].copy_from_slice(&(body.len() as u32).to_be_bytes());
        let mut page = source[..55].to_vec();
        page.extend_from_slice(&text_header);
        page.extend_from_slice(&body);
        page.extend_from_slice(&source[112..]);
        if log_strip == 0 {
            assert_eq!(page, source);
        }
        let document = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
        assert_eq!((document.pages[0].width, document.pages[0].height), (6, 6));
        assert_eq!(
            document.pages[0].pixels,
            PagePixels::Bilevel {
                data: expected.to_vec()
            }
        );
    }
}

#[test]
fn huffman_text_symbol_clipping_at_region_edges_matches_jbig2dec() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let globals = include_bytes!("fixtures/issue882/huffman-export-first-globals.jb2");
    let source = include_bytes!("fixtures/issue882/huffman-export-first-page.jb2");
    // A 3x3 region clips the reference symbol at its lower edge. Switching
    // REFCORNER to bottom-left clips the same symbol at its upper edge.
    for (corner, expected) in [
        (1u8, [0xe0, 0x80, 0x80, 0, 0, 0]),
        (0, [0x80, 0, 0, 0, 0, 0]),
    ] {
        let mut page = source.to_vec();
        page[67..75].copy_from_slice(&[0, 0, 0, 3, 0, 0, 0, 3]);
        page[85] = (page[85] & !0x30) | (corner << 4);
        let decoded = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel {
                data: expected.to_vec()
            },
            "corner {corner}"
        );
    }

    // Annex B.6 FS=-2 starts a symbol left of the region; FS=9 places the
    // next symbol beyond its right edge. Both bitstreams contain three
    // instances across two strips and were rendered by jbig2dec 0.20.
    for (label, fs_code, digest) in [
        (
            "left",
            "101111110",
            "8c1ebb6934277e3c0bf9f879e811ec91979524aba407ec62b5535e7d5e3a2d06",
        ),
        (
            "right",
            "000001001",
            "5a730a274967f4befc6394db61be818d7db04d0413b4cefa88599d39ade1e0e2",
        ),
    ] {
        let bits = format!("00{fs_code}000001010010{fs_code}00001");
        let mut entropy = vec![0u8; bits.len().div_ceil(8)];
        for (index, bit) in bits.bytes().enumerate() {
            if bit == b'1' {
                entropy[index / 8] |= 0x80 >> (index % 8);
            }
        }
        let mut body = source[67..110].to_vec();
        body[0..8].copy_from_slice(&[0, 0, 0, 12, 0, 0, 0, 12]);
        body[18] = 0x19; // Four-row strips.
        body[21..25].copy_from_slice(&3u32.to_be_bytes());
        body.extend_from_slice(&entropy);
        let mut header = source[55..67].to_vec();
        header[8..12].copy_from_slice(&(body.len() as u32).to_be_bytes());
        let mut page = source[..55].to_vec();
        page[11..19].copy_from_slice(&[0, 0, 0, 12, 0, 0, 0, 12]);
        page.extend_from_slice(&header);
        page.extend_from_slice(&body);
        page.extend_from_slice(&source[112..]);
        let decoded = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
        assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (12, 12));
        let PagePixels::Bilevel { data } = &decoded.pages[0].pixels else {
            panic!("expected bilevel page")
        };
        assert_eq!(data.len(), 24);
        assert_eq!(format!("{:x}", Sha256::digest(data)), digest, "{label}");
    }
}

#[test]
fn huffman_text_rejects_accumulated_coordinate_overflow() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/huffman-export-first-globals.jb2");
    let source = include_bytes!("fixtures/issue882/huffman-export-first-page.jb2");
    // B.6 upper escape starts at 2048. Its 32-bit suffix can encode i32::MAX;
    // the next strip's FS=1 then pushes the accumulated first S past i32.
    let max_fs = format!("111111{:032b}", i32::MAX as u32 - 2048);
    let fs_one = "000000001";
    let bits = format!("00{max_fs}000010{fs_one}00001");
    let mut entropy = vec![0u8; bits.len().div_ceil(8)];
    for (index, bit) in bits.bytes().enumerate() {
        if bit == b'1' {
            entropy[index / 8] |= 0x80 >> (index % 8);
        }
    }
    let mut body = source[67..110].to_vec();
    body[18] = 0x19; // Four-row strips.
    body[21..25].copy_from_slice(&2u32.to_be_bytes());
    body.extend_from_slice(&entropy);
    let mut header = source[55..67].to_vec();
    header[8..12].copy_from_slice(&(body.len() as u32).to_be_bytes());
    let mut page = source[..55].to_vec();
    page.extend_from_slice(&header);
    page.extend_from_slice(&body);
    page.extend_from_slice(&source[112..]);
    let error = decode_embedded(&page, globals, DecodeLimits::default()).unwrap_err();
    assert!(
        matches!(&error, DecodeError::InvalidData(message) if message.contains("text coordinate overflow")),
        "{error}"
    );
}

#[test]
fn huffman_text_multiple_instances_cross_strip_boundary_match_two_oracles() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let globals = include_bytes!("fixtures/issue882/huffman-export-first-globals.jb2");
    let source = include_bytes!("fixtures/issue882/huffman-export-first-page.jb2");
    assert_eq!(&source[84..86], &[0x00, 0x11]);
    let mut body = source[67..110].to_vec();
    body[0..8].copy_from_slice(&[0, 0, 0, 12, 0, 0, 0, 12]);
    body[18] = 0x19; // Huffman, TOPLEFT, LOGSBSTRIPS=2 (four rows).
    body[21..25].copy_from_slice(&3u32.to_be_bytes());
    // Initial DT=1, first strip DT=1/FS=0, CURT=0/ID=0, DS=1,
    // CURT=1/ID=0, DS=OOB, second strip DT=1/FS=0/CURT=0/ID=0/DS=OOB.
    body.extend_from_slice(&[0x00, 0x00, 0xa4, 0x00, 0x08]);
    let mut text_header = source[55..67].to_vec();
    text_header[8..12].copy_from_slice(&(body.len() as u32).to_be_bytes());
    let mut page = source[..55].to_vec();
    page[11..19].copy_from_slice(&[0, 0, 0, 12, 0, 0, 0, 12]);
    page.extend_from_slice(&text_header);
    page.extend_from_slice(&body);
    page.extend_from_slice(&source[112..]);

    let document = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
    assert_eq!(
        (document.pages[0].width, document.pages[0].height),
        (12, 12)
    );
    assert_eq!(
        document.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![
                0xf0, 0x00, 0x8f, 0x80, 0x8c, 0x40, 0x8c, 0x40, 0xf4, 0x40, 0x8f, 0x80, 0x8c, 0x00,
                0x8c, 0x00, 0xf4, 0x00, 0x80, 0x00, 0x80, 0x00, 0x80, 0x00,
            ]
        }
    );

    page[85] |= 0x40; // TRANSPOSED with the same nonzero CURT and two strips.
    let transposed = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
    assert_eq!(
        transposed.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![
                0xff, 0x00, 0x88, 0x80, 0x88, 0x80, 0x88, 0x80, 0xff, 0x00, 0x88, 0x00, 0x88, 0x00,
                0x88, 0x00, 0x78, 0x00, 0x44, 0x00, 0x44, 0x00, 0x44, 0x00,
            ]
        }
    );

    // SBCOMBOP spans the high and low flag bytes (bits 7-8). The second
    // instance overlaps the first, so OR/XOR/XNOR have distinct outputs.
    let digests = [
        [
            "e515767d22b2fd0aba651c97ccbb6985cb96270b47779db8a9baf136ba8b2af4",
            "9d908ecfb6b256def8b49a7c504e6c889c4b0e41fe6ce3e01863dd7b61a20aa0",
            "668e28868d9822f788955132eb9c34ff48ebd739cc60aeeffe574f103b1acd27",
            "e9787ac2085011d2446372ab3212474ce9b664d07eddc4a9638410587fbce0cb",
        ],
        [
            "e4df46533118303f7ca080989ca17929ee10853a6b2820529665db2ce84e363f",
            "9d908ecfb6b256def8b49a7c504e6c889c4b0e41fe6ce3e01863dd7b61a20aa0",
            "9d5e5a981e6f4534e33d64ab5162b624704f29208319d45e536dbd7c9cc0fe1a",
            "e9ee2deaca63720b85f82f8120b095f71494811bdf5d362cc12ca31b8e1003fe",
        ],
    ];
    for (transposed, operators) in digests.into_iter().enumerate() {
        for (operator, digest) in operators.into_iter().enumerate() {
            page[84] = (page[84] & !1) | ((operator >> 1) as u8);
            page[85] =
                (page[85] & !0xc0) | ((transposed as u8) << 6) | (((operator & 1) as u8) << 7);
            let decoded = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
            let PagePixels::Bilevel { data } = &decoded.pages[0].pixels else {
                panic!("expected bilevel page")
            };
            assert_eq!(data.len(), 24);
            assert_eq!(
                format!("{:x}", Sha256::digest(data)),
                digest,
                "transposed={transposed}, operator={operator}"
            );
        }
    }

    // SBDEFPIXEL is bit 9, stored as bit 1 of the high flag byte.
    let default_one_digests = [
        [
            "3866945a17f2cc8983ee8976d7bf49b087b25e61128040c27dd0eeda91d5793a",
            "370aefbf919aace748e1fd6ebd1e8b704fb65de1b349809cd3dc2e55fb932780",
            "aa60de0af413839df9da3de01f22cd7b535e6d74dc36496332b8ff6cb23dc670",
            "90b303b63fc690cb2a9d9700e98eac38b8b0f8d5e9dce6b87f950744bd1bed30",
        ],
        [
            "3866945a17f2cc8983ee8976d7bf49b087b25e61128040c27dd0eeda91d5793a",
            "5ef8704e30fb5b03570c15880b3de01c839ab53960ee4132a337edadd05ae9fb",
            "9b8768cb45d9c5b04ed10d5dd957356192c7a91f54a6f56c905e965e0f42feac",
            "5ef8704e30fb5b03570c15880b3de01c839ab53960ee4132a337edadd05ae9fb",
        ],
    ];
    for (transposed, operators) in default_one_digests.into_iter().enumerate() {
        for (operator, digest) in operators.into_iter().enumerate() {
            page[84] = (page[84] & !3) | 2 | ((operator >> 1) as u8);
            page[85] =
                (page[85] & !0xc0) | ((transposed as u8) << 6) | (((operator & 1) as u8) << 7);
            let decoded = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
            let PagePixels::Bilevel { data } = &decoded.pages[0].pixels else {
                panic!("expected bilevel page")
            };
            assert_eq!(data.len(), 24);
            assert!(data.chunks_exact(2).all(|row| row[1] & 0x0f == 0));
            assert_eq!(
                format!("{:x}", Sha256::digest(data)),
                digest,
                "default=1, transposed={transposed}, operator={operator}"
            );
        }
    }
}

#[test]
fn huffman_text_all_standard_fs_ds_dt_selectors_match_two_oracles() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let globals = include_bytes!("fixtures/issue882/huffman-export-first-globals.jb2");
    let source = include_bytes!("fixtures/issue882/huffman-export-first-page.jb2");
    let fs_codes = ["000000000", "101100000"]; // B.6/B.7: FS=0.
    let ds_one = ["001", "0110", "0011"]; // B.8/B.9/B.10: DS=1.
    let ds_oob = ["01", "00", "10"];
    for (fs, fs_code) in fs_codes.into_iter().enumerate() {
        for (ds, (&one, &oob)) in ds_one.iter().zip(&ds_oob).enumerate() {
            for dt in 0..3u8 {
                // B.11/B.12/B.13 all encode DT=1 as one zero bit.
                let bits = format!("00{fs_code}000{one}010{oob}0{fs_code}000{oob}");
                let mut entropy = vec![0u8; bits.len().div_ceil(8)];
                for (index, bit) in bits.bytes().enumerate() {
                    if bit == b'1' {
                        entropy[index / 8] |= 0x80 >> (index % 8);
                    }
                }
                if fs == 0 && ds == 0 && dt == 0 {
                    assert_eq!(entropy, [0x00, 0x00, 0xa4, 0x00, 0x08]);
                }
                let mut body = source[67..110].to_vec();
                body[0..8].copy_from_slice(&[0, 0, 0, 12, 0, 0, 0, 12]);
                body[18] = 0x19;
                body[19..21].copy_from_slice(
                    &((fs as u16) | ((ds as u16) << 2) | ((dt as u16) << 4)).to_be_bytes(),
                );
                body[21..25].copy_from_slice(&3u32.to_be_bytes());
                body.extend_from_slice(&entropy);
                let mut text_header = source[55..67].to_vec();
                text_header[8..12].copy_from_slice(&(body.len() as u32).to_be_bytes());
                let mut page = source[..55].to_vec();
                page[11..19].copy_from_slice(&[0, 0, 0, 12, 0, 0, 0, 12]);
                page.extend_from_slice(&text_header);
                page.extend_from_slice(&body);
                page.extend_from_slice(&source[112..]);
                let decoded = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
                let PagePixels::Bilevel { data } = &decoded.pages[0].pixels else {
                    panic!("expected bilevel page")
                };
                assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (12, 12));
                assert_eq!(data.len(), 24);
                assert_eq!(
                    format!("{:x}", Sha256::digest(data)),
                    "e515767d22b2fd0aba651c97ccbb6985cb96270b47779db8a9baf136ba8b2af4",
                    "FS={fs}, DS={ds}, DT={dt}"
                );
            }
        }
    }
}

#[test]
fn huffman_text_signed_and_nonzero_standard_values_match_jbig2dec_pixels() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/huffman-export-first-globals.jb2");
    let source = include_bytes!("fixtures/issue882/huffman-export-first-page.jb2");
    // Annex B codes for FS=3 (B.6/B.7), DS=-2 (B.8/B.9/B.10), DT=2
    // (B.11/B.12/B.13), and the mandatory DS OOB after each strip.
    let fs_codes = ["000000011", "101100011"];
    let ds_codes = ["1111100", "10101", "0000"];
    let dt_codes = ["100", "10", "100"];
    let ds_oob = ["01", "00", "10"];
    let expected = vec![
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1e, 0x00, 0x17, 0x80, 0x15, 0x40, 0x15,
        0x40, 0x1f, 0xc0, 0x17, 0xa0, 0x16, 0x20, 0x16, 0x20,
    ];
    for (fs, fs_code) in fs_codes.into_iter().enumerate() {
        for (ds, (&ds_code, &oob)) in ds_codes.iter().zip(&ds_oob).enumerate() {
            for (dt, dt_code) in dt_codes.into_iter().enumerate() {
                // Initial DT=1; then two strips with FS=3. The first has
                // two instances separated by DS=-2, the second has one.
                let bits = format!("0{dt_code}{fs_code}000{ds_code}010{oob}0{fs_code}000{oob}");
                let mut entropy = vec![0u8; bits.len().div_ceil(8)];
                for (index, bit) in bits.bytes().enumerate() {
                    if bit == b'1' {
                        entropy[index / 8] |= 0x80 >> (index % 8);
                    }
                }
                let mut body = source[67..110].to_vec();
                body[0..8].copy_from_slice(&[0, 0, 0, 12, 0, 0, 0, 12]);
                body[18] = 0x19;
                body[19..21].copy_from_slice(
                    &((fs as u16) | ((ds as u16) << 2) | ((dt as u16) << 4)).to_be_bytes(),
                );
                body[21..25].copy_from_slice(&3u32.to_be_bytes());
                body.extend_from_slice(&entropy);
                let mut text_header = source[55..67].to_vec();
                text_header[8..12].copy_from_slice(&(body.len() as u32).to_be_bytes());
                let mut page = source[..55].to_vec();
                page[11..19].copy_from_slice(&[0, 0, 0, 12, 0, 0, 0, 12]);
                page.extend_from_slice(&text_header);
                page.extend_from_slice(&body);
                page.extend_from_slice(&source[112..]);

                let decoded = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
                assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (12, 12));
                assert_eq!(
                    decoded.pages[0].pixels,
                    PagePixels::Bilevel {
                        data: expected.clone()
                    },
                    "FS={fs}, DS={ds}, DT={dt}"
                );
            }
        }
    }
}

#[test]
fn huffman_text_refinement_delta_selectors_match_poppler_pixels() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/refinement-negative-delta-0-globals.jb2");
    let source = include_bytes!("fixtures/issue882/refinement-negative-delta-0-page.jb2");
    let pdf_samples = include_bytes!("fixtures/issue882/refinement-negative-delta-0-samples.bin");
    assert_eq!(&source[61..63], &[0, 0]);
    assert_eq!(&source[89..93], &[0, 0x0d, 0xd7, 0x20]);
    let expected: Vec<_> = pdf_samples.iter().map(|byte| !byte).collect();
    let b14 = ["101", "110", "101", "110"]; // RDW=-1, RDH=1, RDX=-1, RDY=1.
    let b15 = ["100", "101", "100", "101"];
    for mask in 0..16u16 {
        let mut bits = String::from("0000000000001"); // DT, FS, ID and RI=1.
        let mut selectors = 0u16;
        for role in 0..4 {
            if mask & (1 << role) == 0 {
                bits.push_str(b14[role]);
            } else {
                bits.push_str(b15[role]);
                selectors |= 1 << (6 + 2 * role);
            }
        }
        bits.push_str("0100000"); // B.1 RSIZE=8, then byte padding.
        let encoded = u32::from_str_radix(&bits, 2).unwrap().to_be_bytes();
        if mask == 0 {
            assert_eq!(encoded, [0, 0x0d, 0xd7, 0x20]);
        }
        let mut page = source.to_vec();
        page[61..63].copy_from_slice(&selectors.to_be_bytes());
        page[89..93].copy_from_slice(&encoded);
        let decoded = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
        assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (10, 10));
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel {
                data: expected.clone()
            }
        );
    }
}

#[test]
fn huffman_text_refinement_nondefault_deltas_match_poppler_pixels() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/refinement-negative-delta-0-globals.jb2");
    let source = include_bytes!("fixtures/issue882/refinement-negative-delta-0-page.jb2");
    // Poppler 24.02.0 rendered the source PDF after replacing the unique
    // four-byte Huffman word with each value below. The P4 raster uses the
    // same black-is-one convention as decode_embedded.
    for (role, encoded, expected) in [
        (
            "RDW=1",
            [0x00, 0x0e, 0xd7, 0x20],
            [
                0x7c, 0x00, 0x1e, 0x00, 0xfe, 0x00, 0xdc, 0x00, 0x40, 0x00, 0x44, 0x00, 0xf2, 0x00,
                0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            ],
        ),
        (
            "RDH=2",
            [0x00, 0x0d, 0xf7, 0x20],
            [
                0x68, 0x00, 0x98, 0x00, 0xf8, 0x00, 0xf8, 0x00, 0xf8, 0x00, 0xe8, 0x00, 0x00, 0x00,
                0x28, 0x00, 0x00, 0x00, 0x00, 0x00,
            ],
        ),
        (
            "RDX=-2",
            [0x00, 0x0d, 0xd3, 0x20],
            [
                0x70, 0x00, 0xc8, 0x00, 0xf8, 0x00, 0xf8, 0x00, 0xe8, 0x00, 0xe8, 0x00, 0xb8, 0x00,
                0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            ],
        ),
        (
            "RDY=2",
            [0x00, 0x0d, 0xd7, 0xa0],
            [
                0x68, 0x00, 0x98, 0x00, 0xf8, 0x00, 0xf8, 0x00, 0xf8, 0x00, 0xe8, 0x00, 0x00, 0x00,
                0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            ],
        ),
        (
            "RDX=-2, RDY=2",
            [0x00, 0x0d, 0xd3, 0xa0],
            [
                0x68, 0x00, 0x98, 0x00, 0xf8, 0x00, 0xf0, 0x00, 0xf8, 0x00, 0xd8, 0x00, 0x00, 0x00,
                0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            ],
        ),
    ] {
        let mut page = source.to_vec();
        page[89..93].copy_from_slice(&encoded);
        let decoded = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
        assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (10, 10));
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel {
                data: expected.to_vec()
            },
            "{role}"
        );
    }
}

#[test]
fn huffman_refined_text_rejects_reserved_delta_and_missing_size_tables() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/refinement-negative-delta-0-globals.jb2");
    let source = include_bytes!("fixtures/issue882/refinement-negative-delta-0-page.jb2");
    assert_eq!(&source[61..63], &[0, 0]);
    for (role, shift) in [("RDW", 6), ("RDH", 8), ("RDX", 10), ("RDY", 12)] {
        let mut invalid = source.to_vec();
        invalid[61..63].copy_from_slice(&(2u16 << shift).to_be_bytes());
        assert!(
            matches!(
                decode_embedded(&invalid, globals, DecodeLimits::default()),
                Err(DecodeError::InvalidData(message)) if message.contains("reserved Huffman selector")
            ),
            "{role}"
        );
    }
    let mut missing_rsize = source.to_vec();
    missing_rsize[61..63].copy_from_slice(&0x4000u16.to_be_bytes());
    assert!(matches!(
        decode_embedded(&missing_rsize, globals, DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("missing custom Huffman table reference")
    ));
}

#[test]
fn arithmetic_refined_text_operators_and_default_match_two_oracles() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let source = include_bytes!("fixtures/issue882/annex-h-refinement-page.jb2");
    assert_eq!(&source[103..105], &[0x8c, 0x12]);
    let digests = [
        [
            "b4808b8cad01a10e426a955fd02d4d3da6525fb2951681911a4ed91e37131276",
            "2c34ce1df23b838c5abf2a7f6437cca3d3067ed509ff25f11df6b11b582b51eb",
            "b4808b8cad01a10e426a955fd02d4d3da6525fb2951681911a4ed91e37131276",
            "421fed60dee3074ffff8cc7d0b557be64090eb3c4b1faabf023fba0f49b2fb00",
        ],
        [
            "cc4e43973c2a13b358753abb94c290d9ad958db9fd28d34b77abd0c04c5a1919",
            "1ad93a4cce4814aa82cefffdd47ae8d29a0922d65474484e1282774e623e9480",
            "e3695c570cb32d63f6eed2d33c883d11ea448e2ff334f8763051c8a055eb0f20",
            "1ad93a4cce4814aa82cefffdd47ae8d29a0922d65474484e1282774e623e9480",
        ],
    ];
    for (default, operators) in digests.into_iter().enumerate() {
        for (operator, digest) in operators.into_iter().enumerate() {
            let mut page = source.to_vec();
            page[103] = (page[103] & !3) | ((default as u8) << 1) | ((operator >> 1) as u8);
            page[104] = (page[104] & !0x80) | (((operator & 1) as u8) << 7);
            let decoded = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
            assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (37, 8));
            let PagePixels::Bilevel { data } = &decoded.pages[0].pixels else {
                panic!("expected bilevel page")
            };
            assert_eq!(data.len(), 40);
            assert!(data.chunks_exact(5).all(|row| row[4] & 0x07 == 0));
            assert_eq!(
                format!("{:x}", Sha256::digest(data)),
                digest,
                "default={default}, operator={operator}"
            );
        }
    }
}

#[test]
fn arithmetic_refined_text_corners_and_transposition_match_jbig2dec() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let source = include_bytes!("fixtures/issue882/annex-h-refinement-page.jb2");
    assert_eq!(&source[103..105], &[0x8c, 0x12]);
    let digests = [
        [
            "358b7d62f19c8cceaaeaa6f6dda5c91ae0bd5819d934a409d29f89eb1c1ea956",
            "b4808b8cad01a10e426a955fd02d4d3da6525fb2951681911a4ed91e37131276",
            "358b7d62f19c8cceaaeaa6f6dda5c91ae0bd5819d934a409d29f89eb1c1ea956",
            "b4808b8cad01a10e426a955fd02d4d3da6525fb2951681911a4ed91e37131276",
        ],
        [
            "0d999b3831d506ca4a35686e2521c26208acffb480c572a39e334d41fab20019",
            "0d999b3831d506ca4a35686e2521c26208acffb480c572a39e334d41fab20019",
            "29097ea5701e319c40db5426706f82e4b5aadd5d735d8b2049338f76d00934ce",
            "29097ea5701e319c40db5426706f82e4b5aadd5d735d8b2049338f76d00934ce",
        ],
    ];
    for (transposed, corners) in digests.into_iter().enumerate() {
        for (corner, digest) in corners.into_iter().enumerate() {
            let mut page = source.to_vec();
            page[104] = (page[104] & !0x70) | ((transposed as u8) << 6) | ((corner as u8) << 4);
            let decoded = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
            let PagePixels::Bilevel { data } = &decoded.pages[0].pixels else {
                panic!("expected bilevel page")
            };
            assert_eq!(data.len(), 40);
            assert_eq!(
                format!("{:x}", Sha256::digest(data)),
                digest,
                "transposed={transposed}, corner={corner}"
            );
        }
    }
}

#[test]
fn arithmetic_text_two_strips_and_three_iaid_values_match_two_oracles() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let source = include_bytes!("fixtures/issue882/arithmetic-template1-refined-text-page.jb2");
    // The official T.88 sample MQ encoder emits these bytes for two strips:
    // (DT=0, FS=0, ID=0, DS=0, ID=1, OOB), then
    // (DT=2, FS=2, ID=2, DS=0, ID=1, OOB). AC is the explicit terminator.
    let entropy = [0xa9, 0x71, 0x31, 0x89, 0x3c, 0xff, 0xac];
    let mut body = source[87..104].to_vec(); // 37x8 region at the page origin.
    body.extend_from_slice(&[0x00, 0x10]); // Arithmetic, no refinement, TOPLEFT.
    body.extend_from_slice(&4u32.to_be_bytes());
    body.extend_from_slice(&entropy);
    let mut header = source[75..87].to_vec(); // Reuse the three-symbol dictionary.
    header[8..12].copy_from_slice(&(body.len() as u32).to_be_bytes());
    let mut page = source[..75].to_vec();
    page.extend_from_slice(&header);
    page.extend_from_slice(&body);
    page.extend_from_slice(&source[124..]);
    let decoded = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
    assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (37, 8));
    let PagePixels::Bilevel { data } = &decoded.pages[0].pixels else {
        panic!("expected bilevel page")
    };
    assert_eq!(data.len(), 40);
    assert_eq!(
        format!("{:x}", Sha256::digest(data)),
        "3da33dd2a79cb5c684ae90a60da7f400a31ef2b1377e320339d4366412156a9d"
    );
}

#[test]
fn arithmetic_text_refinement_template_zero_and_adaptive_pixels_match_two_oracles() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let source = include_bytes!("fixtures/issue882/arithmetic-template1-refined-text-page.jb2");
    // T.88 Annex H.1 supplies the symbols and exact refined bitmap. The MQ
    // stream is reproduced by encode_arithmetic_text_refinement.cpp; Poppler
    // 24.02.0 and jbig2dec 0.20 agree on all three 37x8 native rasters.
    let cases = [
        (
            [-1, -1, -1, -1],
            [
                0xa9, 0x5c, 0x8b, 0xf4, 0xc3, 0x7d, 0x96, 0x6a, 0x28, 0xe5, 0x76, 0x8f, 0xff, 0xac,
            ],
        ),
        (
            [-2, -1, 0, 0],
            [
                0xa9, 0x5c, 0x8b, 0xf4, 0xc3, 0x7d, 0x96, 0x6a, 0x28, 0xe5, 0x0b, 0x0f, 0xff, 0xac,
            ],
        ),
    ];
    for (at, entropy) in cases {
        let mut body = source[87..104].to_vec();
        body.extend_from_slice(&[0x0c, 0x12]); // SBREFINE, SBRTEMPLATE=0.
        body.extend(at.map(|value| value as u8));
        body.extend_from_slice(&4u32.to_be_bytes());
        body.extend_from_slice(&entropy);
        let mut header = source[75..87].to_vec();
        header[8..12].copy_from_slice(&(body.len() as u32).to_be_bytes());
        let mut page = source[..75].to_vec();
        page.extend_from_slice(&header);
        page.extend_from_slice(&body);
        page.extend_from_slice(&source[124..]);
        let decoded = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
        let PagePixels::Bilevel { data } = &decoded.pages[0].pixels else {
            panic!("expected bilevel page")
        };
        assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (37, 8));
        assert_eq!(
            format!("{:x}", Sha256::digest(data)),
            "b4808b8cad01a10e426a955fd02d4d3da6525fb2951681911a4ed91e37131276",
            "at={at:?}"
        );
    }
}

#[test]
fn arithmetic_text_refinement_offsets_and_geometry_match_two_oracles() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let source = include_bytes!("fixtures/issue882/arithmetic-template1-refined-text-page.jb2");
    // Generated by encode_arithmetic_text_refinement.cpp. Poppler 24.02.0
    // and jbig2dec 0.20 produce byte-identical 37x8 PBMs without warnings.
    // The alternate refinement is 7x6 (RDW=1, RDH=0), with a changed shape.
    let cases: [(u8, [i8; 4], &[u8], &str); 4] = [
        (
            1,
            [-1, -1, -1, -1],
            &[
                0xa9, 0x5c, 0x8b, 0xf4, 0xc3, 0x69, 0x49, 0xc5, 0xf7, 0x3d, 0x19, 0x3f, 0xff, 0xac,
            ],
            "b4808b8cad01a10e426a955fd02d4d3da6525fb2951681911a4ed91e37131276",
        ),
        (
            0,
            [-2, -1, 0, 0],
            &[
                0xa9, 0x5c, 0x8b, 0xf4, 0xc3, 0x69, 0x49, 0xc5, 0xf7, 0x39, 0x8e, 0x5b, 0xff, 0xac,
            ],
            "b4808b8cad01a10e426a955fd02d4d3da6525fb2951681911a4ed91e37131276",
        ),
        (
            1,
            [-1, -1, -1, -1],
            &[
                0xa9, 0x5c, 0x8b, 0xf5, 0x9d, 0x51, 0xbc, 0xac, 0x93, 0xb3, 0x57, 0x20, 0x1f, 0xff,
                0xac,
            ],
            "46c98a3b99e76939a271ceb48ff4f7239853e2d0462a1d6b5d314fc791c44beb",
        ),
        (
            0,
            [-2, -1, 0, 0],
            &[
                0xa9, 0x5c, 0x8b, 0xf5, 0x9d, 0x51, 0xbc, 0xac, 0xd4, 0x52, 0xd5, 0x6e, 0x1f, 0xff,
                0xac,
            ],
            "46c98a3b99e76939a271ceb48ff4f7239853e2d0462a1d6b5d314fc791c44beb",
        ),
    ];
    for (index, (template, at, entropy, expected)) in cases.into_iter().enumerate() {
        let mut body = source[87..104].to_vec();
        body.extend_from_slice(&[if template == 0 { 0x0c } else { 0x8c }, 0x12]);
        if template == 0 {
            body.extend(at.map(|value| value as u8));
        }
        body.extend_from_slice(&4u32.to_be_bytes());
        body.extend_from_slice(entropy);
        let mut header = source[75..87].to_vec();
        header[8..12].copy_from_slice(&(body.len() as u32).to_be_bytes());
        let mut page = source[..75].to_vec();
        page.extend_from_slice(&header);
        page.extend_from_slice(&body);
        page.extend_from_slice(&source[124..]);
        let decoded = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
        let PagePixels::Bilevel { data } = &decoded.pages[0].pixels else {
            panic!("expected bilevel page")
        };
        assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (37, 8));
        assert_eq!(
            format!("{:x}", Sha256::digest(data)),
            expected,
            "case={index}"
        );
    }
}

#[test]
fn arithmetic_text_template_zero_rejects_invalid_and_truncated_adaptive_pixels() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let source = include_bytes!("fixtures/issue882/arithmetic-template1-refined-text-page.jb2");
    let mut body = source[87..104].to_vec();
    body.extend_from_slice(&[0x0c, 0x12, 0xfe, 0xff, 0x00, 0x00]);
    body.extend_from_slice(&4u32.to_be_bytes());
    body.extend_from_slice(&[
        0xa9, 0x5c, 0x8b, 0xf4, 0xc3, 0x7d, 0x96, 0x6a, 0x28, 0xe5, 0x0b, 0x0f, 0xff, 0xac,
    ]);
    let assemble = |body: &[u8]| {
        let mut header = source[75..87].to_vec();
        header[8..12].copy_from_slice(&(body.len() as u32).to_be_bytes());
        let mut page = source[..75].to_vec();
        page.extend_from_slice(&header);
        page.extend_from_slice(body);
        page.extend_from_slice(&source[124..]);
        page
    };
    assert!(decode_embedded(&assemble(&body), globals, DecodeLimits::default()).is_ok());

    let mut future_pixel = body.clone();
    future_pixel[19..21].copy_from_slice(&[0, 0]); // RA1 cannot be the current pixel.
    assert!(matches!(
        decode_embedded(&assemble(&future_pixel), globals, DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("adaptive pixels")
    ));
    let mut positive_row = body.clone();
    positive_row[20] = 1; // RA1 cannot be in a future row.
    assert!(matches!(
        decode_embedded(&assemble(&positive_row), globals, DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("adaptive pixels")
    ));
    for prefix in 0..8 {
        let keep = 19 + prefix;
        assert!(
            matches!(
                decode_embedded(&assemble(&body[..keep]), globals, DecodeLimits::default()),
                Err(DecodeError::InvalidData(_))
            ),
            "AT/count prefix={prefix}"
        );
    }
    for prefix in 0..13 {
        assert!(
            matches!(
                decode_embedded(
                    &assemble(&body[..27 + prefix]),
                    globals,
                    DecodeLimits::default()
                ),
                Err(DecodeError::InvalidData(_))
            ),
            "template 0 MQ prefix={prefix}"
        );
    }
    assert!(decode_embedded(
        &assemble(&body[..body.len() - 1]),
        globals,
        DecodeLimits::default()
    )
    .is_ok());
    let mut trailing = body;
    trailing.push(0x5a);
    assert!(matches!(
        decode_embedded(&assemble(&trailing), globals, DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
}

#[test]
fn arithmetic_text_refinement_rejects_zero_dimensions_in_both_templates() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let source = include_bytes!("fixtures/issue882/arithmetic-template1-refined-text-page.jb2");
    // The official T.88 MQ encoder emits the integer deltas up to the
    // refinement bitmap. jbig2dec 0.20 rejects all four with zero-size errors.
    let cases: [(&str, &[u8]); 2] = [
        (
            "width",
            &[0xa9, 0x5c, 0x8b, 0xf4, 0x80, 0x16, 0x7f, 0xff, 0xac],
        ),
        (
            "height",
            &[0xa9, 0x5c, 0x8b, 0xf4, 0xb5, 0xd7, 0x1f, 0xff, 0xac],
        ),
    ];
    for template in [0u8, 1] {
        for (dimension, entropy) in cases {
            let mut body = source[87..104].to_vec();
            body.extend_from_slice(&[if template == 0 { 0x0c } else { 0x8c }, 0x12]);
            if template == 0 {
                body.extend_from_slice(&[0xfe, 0xff, 0x00, 0x00]);
            }
            body.extend_from_slice(&4u32.to_be_bytes());
            body.extend_from_slice(entropy);
            let mut header = source[75..87].to_vec();
            header[8..12].copy_from_slice(&(body.len() as u32).to_be_bytes());
            let mut page = source[..75].to_vec();
            page.extend_from_slice(&header);
            page.extend_from_slice(&body);
            page.extend_from_slice(&source[124..]);
            assert!(
                matches!(
                    decode_embedded(&page, globals, DecodeLimits::default()),
                    Err(DecodeError::InvalidData(_))
                ),
                "template={template}, dimension={dimension}"
            );
        }
    }
}

#[test]
fn arithmetic_text_rejects_out_of_range_symbol_id_and_refinement_flag() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let source = include_bytes!("fixtures/issue882/arithmetic-template1-refined-text-page.jb2");
    // The official T.88 MQ encoder stops after ID=3 (three available symbols)
    // or RI=2. These prefixes must fail before any refinement pixels are read.
    let cases: [(&str, &[u8]); 2] = [
        ("id", &[0xa9, 0x5c, 0x8b, 0xcb, 0xff, 0xac]),
        ("ri", &[0xa9, 0x5c, 0x8b, 0xf3, 0xff, 0xac]),
    ];
    for template in [0u8, 1] {
        for (field, entropy) in cases {
            let mut body = source[87..104].to_vec();
            body.extend_from_slice(&[if template == 0 { 0x0c } else { 0x8c }, 0x12]);
            if template == 0 {
                body.extend_from_slice(&[0xff; 4]);
            }
            body.extend_from_slice(&4u32.to_be_bytes());
            body.extend_from_slice(entropy);
            let mut header = source[75..87].to_vec();
            header[8..12].copy_from_slice(&(body.len() as u32).to_be_bytes());
            let mut page = source[..75].to_vec();
            page.extend_from_slice(&header);
            page.extend_from_slice(&body);
            page.extend_from_slice(&source[124..]);
            let error = decode_embedded(&page, globals, DecodeLimits::default()).unwrap_err();
            assert!(matches!(&error, DecodeError::InvalidData(_)), "{error}");
            assert!(
                error.to_string().contains(if field == "id" {
                    "symbol ID"
                } else {
                    "RefineFlag"
                }),
                "template={template}, field={field}, error={error}"
            );
        }
    }
}

#[test]
fn immediate_arithmetic_text_types_and_page_clipping_match_two_oracles() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let source = include_bytes!("fixtures/issue882/arithmetic-template1-refined-text-page.jb2");
    assert_eq!(source[79], 7);
    // generate_arithmetic_text_composition.py changes only the text type and
    // region placement. Poppler 24.02.0 and jbig2dec 0.20 agree on each P4.
    for kind in [6u8, 7] {
        for (x, y, expected) in [
            (
                0u32,
                0u32,
                "b4808b8cad01a10e426a955fd02d4d3da6525fb2951681911a4ed91e37131276",
            ),
            (
                3,
                2,
                "12d722000d59829c7e2fe9753cea8466012f2d2ccc266d9c1f2a7586dcfebb49",
            ),
        ] {
            let mut page = source.to_vec();
            page[79] = kind;
            page[95..99].copy_from_slice(&x.to_be_bytes());
            page[99..103].copy_from_slice(&y.to_be_bytes());
            let decoded = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
            let PagePixels::Bilevel { data } = &decoded.pages[0].pixels else {
                panic!("expected bilevel page")
            };
            assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (37, 8));
            assert_eq!(
                format!("{:x}", Sha256::digest(data)),
                expected,
                "kind={kind}, x={x}, y={y}"
            );
        }
    }
}

fn arithmetic_text_intermediate_stream(consume: bool) -> Vec<u8> {
    let source = include_bytes!("fixtures/issue882/arithmetic-template1-refined-text-page.jb2");
    let mut intermediate = source.to_vec();
    intermediate[27] |= 0x22; // Permit auxiliary buffers and refinement.
    intermediate[79] = 4;
    intermediate[80] = 0x23; // Retain text segment 18.
    if !consume {
        return intermediate;
    }
    // encode_text_intermediate_refinement_copy.cpp encodes a 37x8 generic
    // refinement from the intermediate bitmap to itself. Both jbig2dec 0.20
    // and Poppler 24.02.0 yield this same native raster without warnings.
    let entropy = [
        0x17, 0x92, 0xac, 0x06, 0x09, 0x61, 0x1c, 0x36, 0x28, 0x2e, 0xe7, 0xcc, 0x30, 0x5f, 0xff,
        0xac,
    ];
    let mut body = source[87..104].to_vec();
    body.push(1); // Refinement template 1.
    body.extend_from_slice(&entropy);
    let mut header = 19u32.to_be_bytes().to_vec();
    header.extend_from_slice(&[42, 0x23, 18, 3]); // Refer to retained text 18.
    header.extend_from_slice(&(body.len() as u32).to_be_bytes());
    let mut consumed = intermediate[..124].to_vec();
    consumed.extend_from_slice(&header);
    consumed.extend_from_slice(&body);
    consumed.extend_from_slice(&intermediate[124..]);
    consumed
}

#[test]
fn intermediate_arithmetic_text_is_drawn_only_after_refinement_consumes_it() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let intermediate = arithmetic_text_intermediate_stream(false);
    assert!(matches!(
        decode_embedded(&intermediate, globals, DecodeLimits::default()),
        Err(oxidize_pdf::parser::filter_impls::jbig2::DecodeError::InvalidData(message))
            if message.contains("unused auxiliary buffer")
    ));
    let mut consumed = arithmetic_text_intermediate_stream(true);
    let decoded = decode_embedded(&consumed, globals, DecodeLimits::default()).unwrap();
    let PagePixels::Bilevel { data } = &decoded.pages[0].pixels else {
        panic!("expected bilevel page")
    };
    assert_eq!(
        format!("{:x}", Sha256::digest(data)),
        "b4808b8cad01a10e426a955fd02d4d3da6525fb2951681911a4ed91e37131276"
    );
    consumed[106..110].copy_from_slice(&5u32.to_be_bytes());
    assert!(decode_embedded(&consumed, globals, DecodeLimits::default()).is_err());
}

#[test]
fn arithmetic_text_types_have_exact_public_resource_boundaries() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, LimitKind,
    };

    fn minimum_limit(data: &[u8], globals: &[u8], kind: LimitKind) -> u64 {
        let mut low = 0;
        let mut high = match kind {
            LimitKind::Allocation => DecodeLimits::default().max_allocation_bytes,
            LimitKind::Work => DecodeLimits::default().max_work,
            _ => unreachable!(),
        };
        while low < high {
            let middle = low + (high - low) / 2;
            let mut limits = DecodeLimits::default();
            match kind {
                LimitKind::Allocation => limits.max_allocation_bytes = middle,
                LimitKind::Work => limits.max_work = middle,
                _ => unreachable!(),
            }
            match decode_embedded(data, globals, limits) {
                Ok(_) => high = middle,
                Err(DecodeError::ResourceLimit { resource, .. }) if resource == kind => {
                    low = middle + 1;
                }
                Err(error) => panic!("unexpected error at {kind:?}={middle}: {error}"),
            }
        }
        assert!(high > 0);
        let mut below = DecodeLimits::default();
        let mut exact = DecodeLimits::default();
        match kind {
            LimitKind::Allocation => {
                below.max_allocation_bytes = high - 1;
                exact.max_allocation_bytes = high;
            }
            LimitKind::Work => {
                below.max_work = high - 1;
                exact.max_work = high;
            }
            _ => unreachable!(),
        }
        assert!(matches!(
            decode_embedded(data, globals, below),
            Err(DecodeError::ResourceLimit { resource, .. }) if resource == kind
        ));
        assert!(decode_embedded(data, globals, exact).is_ok());
        high
    }

    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let source = include_bytes!("fixtures/issue882/arithmetic-template1-refined-text-page.jb2");
    let mut immediate6 = source.to_vec();
    immediate6[79] = 6;
    let cases = [
        ("type 6", immediate6),
        ("type 7", source.to_vec()),
        ("type 4 consumed", arithmetic_text_intermediate_stream(true)),
    ];
    for (label, data) in cases {
        let exact = DecodeLimits {
            max_input_bytes: (data.len() + globals.len()) as u64,
            max_output_bytes: 40,
            ..DecodeLimits::default()
        };
        assert!(decode_embedded(&data, globals, exact).is_ok(), "{label}");
        for kind in [LimitKind::Input, LimitKind::Output] {
            let mut below = exact;
            match kind {
                LimitKind::Input => below.max_input_bytes -= 1,
                LimitKind::Output => below.max_output_bytes -= 1,
                _ => unreachable!(),
            }
            assert!(
                matches!(decode_embedded(&data, globals, below), Err(DecodeError::ResourceLimit { resource, .. }) if resource == kind),
                "{label}: {kind:?}"
            );
        }
        let allocation = minimum_limit(&data, globals, LimitKind::Allocation);
        let work = minimum_limit(&data, globals, LimitKind::Work);
        assert!(allocation >= 40 && work >= 4, "{label}");
    }
}

#[test]
fn arithmetic_text_types_reject_instance_mismatch_and_truncation_without_partial_page() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let source = include_bytes!("fixtures/issue882/arithmetic-template1-refined-text-page.jb2");
    let mut immediate6 = source.to_vec();
    immediate6[79] = 6;
    let cases = [
        ("type 6", immediate6),
        ("type 7", source.to_vec()),
        ("type 4 consumed", arithmetic_text_intermediate_stream(true)),
    ];
    for (label, stream) in cases {
        assert!(decode_embedded(&stream, globals, DecodeLimits::default()).is_ok());
        for count in [0u32, 5] {
            let mut wrong_count = stream.clone();
            wrong_count[106..110].copy_from_slice(&count.to_be_bytes());
            assert!(
                matches!(
                    decode_embedded(&wrong_count, globals, DecodeLimits::default()),
                    Err(DecodeError::InvalidData(_))
                ),
                "{label}: declared count={count}"
            );
        }
        for prefix in 0..13u32 {
            let mut truncated = stream.clone();
            truncated[82..86].copy_from_slice(&(23 + prefix).to_be_bytes());
            truncated.drain(110 + prefix as usize..124);
            assert!(
                matches!(
                    decode_embedded(&truncated, globals, DecodeLimits::default()),
                    Err(DecodeError::InvalidData(_))
                ),
                "{label}: MQ prefix={prefix}"
            );
        }
    }
}

#[test]
fn arithmetic_text_public_header_rejects_wrong_reference_count_and_truncation() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, LimitKind,
    };

    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let source = include_bytes!("fixtures/issue882/annex-h-refinement-page.jb2");
    assert!(decode_embedded(source, globals, DecodeLimits::default()).is_ok());

    let mut wrong_reference_type = source.to_vec();
    wrong_reference_type[80] = 15; // PageInfo cannot supply text symbols.
    assert!(matches!(
        decode_embedded(&wrong_reference_type, globals, DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
    let mut no_symbols = source.to_vec();
    no_symbols[79] = 0;
    no_symbols.remove(80);
    assert!(matches!(
        decode_embedded(&no_symbols, globals, DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("text instances require available symbols")
    ));

    let mut huge_count = source.to_vec();
    huge_count[105..109].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(matches!(
        decode_embedded(&huge_count, globals, DecodeLimits::default()),
        Err(DecodeError::ResourceLimit {
            resource: LimitKind::Work,
            ..
        })
    ));

    for count in [0u32, 5] {
        let mut wrong_count = source.to_vec();
        wrong_count[105..109].copy_from_slice(&count.to_be_bytes());
        assert!(
            matches!(
                decode_embedded(&wrong_count, globals, DecodeLimits::default()),
                Err(DecodeError::InvalidData(_))
            ),
            "declared instance count {count}"
        );
    }

    for prefix in 0..4 {
        let mut truncated = source.to_vec();
        truncated[82..86].copy_from_slice(&(19u32 + prefix).to_be_bytes());
        truncated.drain(105 + prefix as usize..123);
        assert!(
            matches!(
                decode_embedded(&truncated, globals, DecodeLimits::default()),
                Err(DecodeError::InvalidData(_))
            ),
            "arithmetic instance count prefix {prefix}"
        );
    }
}

#[test]
fn arithmetic_text_entropy_requires_complete_mq_and_no_trailing_data() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let source = include_bytes!("fixtures/issue882/annex-h-refinement-page.jb2");
    assert_eq!(&source[82..86], &37u32.to_be_bytes());
    let expected = decode_embedded(source, globals, DecodeLimits::default())
        .unwrap()
        .pages[0]
        .pixels
        .clone();
    for keep in 0..13u32 {
        let mut truncated = source.to_vec();
        truncated[82..86].copy_from_slice(&(23 + keep).to_be_bytes());
        truncated.drain(109 + keep as usize..123);
        let error = match decode_embedded(&truncated, globals, DecodeLimits::default()) {
            Ok(_) => panic!("arithmetic entropy prefix {keep} accepted"),
            Err(error) => error,
        };
        assert!(
            matches!(error, DecodeError::InvalidData(_)),
            "prefix {keep}: {error}"
        );
    }

    // Annex G FLUSH can finish at FF. The final AC in this fixture is an
    // explicit marker; omitting only AC retains the exact decoded raster.
    let mut flush_only = source.to_vec();
    flush_only[82..86].copy_from_slice(&36u32.to_be_bytes());
    flush_only.remove(122);
    assert_eq!(
        decode_embedded(&flush_only, globals, DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        expected
    );

    let mut trailing = source.to_vec();
    trailing[82..86].copy_from_slice(&38u32.to_be_bytes());
    trailing.insert(123, 0x5a);
    let error = decode_embedded(&trailing, globals, DecodeLimits::default()).unwrap_err();
    assert!(matches!(&error, DecodeError::InvalidData(_)), "{error}");
}

#[test]
fn transposed_huffman_text_reference_corners_match_jbig2dec() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let globals = include_bytes!("fixtures/issue882/annex-h-huffman-globals.jb2");
    let source = include_bytes!("fixtures/issue882/annex-h-huffman-page.jb2");
    assert_eq!(&source[60..62], &[0x0c, 0x09]);
    let expected = [
        "02127a2cf88d7c4a14325256ee09c05716d88c887f08e1b94e780a2bedb613de",
        "02127a2cf88d7c4a14325256ee09c05716d88c887f08e1b94e780a2bedb613de",
        "cd09fcf58f068b36f246c46d077ea66d84b4c4703d5091783864ec29213e6d79",
        "cd09fcf58f068b36f246c46d077ea66d84b4c4703d5091783864ec29213e6d79",
    ];
    for (corner, digest) in expected.into_iter().enumerate() {
        let mut page = source.to_vec();
        page[61] = (page[61] & !0x70) | 0x40 | ((corner as u8) << 4);
        let document = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
        let PagePixels::Bilevel { data } = &document.pages[0].pixels else {
            panic!("expected bilevel page")
        };
        assert_eq!(data.len(), 448);
        assert_eq!(
            format!("{:x}", Sha256::digest(data)),
            digest,
            "corner {corner}"
        );
    }
}

#[test]
fn pdf_bounded_jbig2_decodes_annex_h_without_page_end_marker() {
    use oxidize_pdf::parser::{
        filters,
        objects::{PdfDictionary, PdfName, PdfObject, PdfStream},
        ParseError, ParseOptions,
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
    let error = filters::decode_stream_with_limit(
        page,
        &dict,
        &ParseOptions::default(),
        expected.len() - 1,
    )
    .unwrap_err();
    assert!(
        matches!(&error, ParseError::StreamDecodeError(message) if message.contains("Output limit exceeded (447)")),
        "{error}"
    );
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
    use oxidize_pdf::parser::ParseError;
    let mut decoder = Jbig2Decoder::new(Jbig2DecodeParams::default());
    assert_eq!(decoder.decode(&blank_page(8, 2)).unwrap(), [0, 0]);
    assert!(matches!(
        decoder.decode(&[0, 0, 0, 1]),
        Err(ParseError::StreamDecodeError(_))
    ));
}

#[test]
fn empty_jbig2_stream_does_not_synthesize_a_page() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, Jbig2DecodeParams, Jbig2Decoder,
    };
    use oxidize_pdf::parser::ParseError;

    assert!(matches!(
        decode_embedded(&[], &[], DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
    let blank = blank_page(1, 1);
    let page_end_without_page_info = &blank[30..];
    assert!(matches!(
        decode_embedded(page_end_without_page_info, &[], DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
    assert!(matches!(
        Jbig2Decoder::new(Jbig2DecodeParams::default()).decode(&[]),
        Err(ParseError::StreamDecodeError(_))
    ));

    use oxidize_pdf::parser::{
        filters,
        objects::{PdfDictionary, PdfName, PdfObject},
        ParseOptions,
    };
    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JBIG2Decode".into())),
    );
    let file = sequential_file();
    let file_header_without_page = &file[..13];
    for incomplete in [
        &[][..],
        &[0, 0, 0, 1][..],
        page_end_without_page_info,
        file_header_without_page,
    ] {
        assert!(matches!(
            filters::decode_stream_with_limit(incomplete, &dict, &ParseOptions::default(), 1),
            Err(ParseError::StreamDecodeError(_))
        ));
    }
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
fn random_access_payload_boundaries_and_all_prefixes_are_exact() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_file, DecodeLimits};

    let file = random_access_file();
    assert!(decode_file(&file, DecodeLimits::default()).is_ok());
    for end in 8..file.len() {
        assert!(
            decode_file(&file[..end], DecodeLimits::default()).is_err(),
            "prefix {end}"
        );
    }

    for (length_offset, actual_length) in [(20, 13u32), (31, 19u32)] {
        for declared_length in [actual_length - 1, actual_length + 1] {
            let mut wrong = file.clone();
            wrong[length_offset..length_offset + 4].copy_from_slice(&declared_length.to_be_bytes());
            assert!(
                decode_file(&wrong, DecodeLimits::default()).is_err(),
                "header at {length_offset}, declared length {declared_length}"
            );
        }
    }
}

#[test]
fn long_form_seven_references_matches_jbig2dec_page() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_file, DecodeError, DecodeLimits, LimitKind, PagePixels,
    };

    let fixture = include_bytes!("fixtures/issue882/long-header-seven-references.jb2");
    let document = decode_file(fixture, DecodeLimits::default()).unwrap();
    assert_eq!(document.pages.len(), 1);
    let page = &document.pages[0];
    assert_eq!((page.width, page.height), (8, 1));
    assert_eq!(page.pixels, PagePixels::Bilevel { data: vec![0] });

    // This fixture has seven global extensions, one extension referring to
    // all seven with long-form retention, and page/EOP/EOF segments.
    let limits = DecodeLimits {
        max_segments: 11,
        max_references: 7,
        max_pages: 1,
        max_output_bytes: 1,
        ..DecodeLimits::default()
    };
    assert_eq!(
        decode_file(fixture, limits).unwrap().pages[0].pixels,
        page.pixels
    );
    for (lowered, kind) in [
        (
            DecodeLimits {
                max_segments: 10,
                ..limits
            },
            LimitKind::Segments,
        ),
        (
            DecodeLimits {
                max_references: 6,
                ..limits
            },
            LimitKind::References,
        ),
    ] {
        assert!(matches!(
            decode_file(fixture, lowered),
            Err(DecodeError::ResourceLimit { resource, .. }) if resource == kind
        ));
    }
}

#[test]
fn maximum_segment_number_and_four_byte_reference_do_not_wrap() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_file, DecodeLimits, PagePixels};

    fn segment(number: u32, kind: u8, page: u8, reference: Option<u32>, body: &[u8]) -> Vec<u8> {
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.push(kind);
        if let Some(reference) = reference {
            bytes.push(0x23); // One reference; retain it and this segment.
            bytes.extend_from_slice(&reference.to_be_bytes());
        } else {
            bytes.push(1);
        }
        bytes.push(page);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }

    let mut page_info = Vec::new();
    for value in [8u32, 1, 300, 300] {
        page_info.extend_from_slice(&value.to_be_bytes());
    }
    page_info.extend_from_slice(&[0, 0, 0]);
    let base = u32::MAX - 4;
    let mut file = b"\x97JB2\r\n\x1a\n\x01\x00\x00\x00\x01".to_vec();
    file.extend_from_slice(&segment(base, 62, 0, None, &[0x40, 0, 0, 1]));
    let referred_offset = file.len();
    file.extend_from_slice(&segment(base + 1, 62, 0, Some(base), &[0x40, 0, 0, 2]));
    file.extend_from_slice(&segment(base + 2, 48, 1, None, &page_info));
    file.extend_from_slice(&segment(base + 3, 49, 1, None, &[]));
    file.extend_from_slice(&segment(u32::MAX, 51, 0, None, &[]));

    let mut random = file[..13].to_vec();
    random[8] = 0; // Random-access organization: all headers precede all bodies.
    let mut headers = Vec::new();
    let mut bodies = Vec::new();
    let mut cursor = 13;
    for header_length in [11, 15, 11, 11, 11] {
        let length = u32::from_be_bytes(
            file[cursor + header_length - 4..cursor + header_length]
                .try_into()
                .unwrap(),
        ) as usize;
        headers.extend_from_slice(&file[cursor..cursor + header_length]);
        bodies.extend_from_slice(&file[cursor + header_length..cursor + header_length + length]);
        cursor += header_length + length;
    }
    assert_eq!(cursor, file.len());
    random.extend_from_slice(&headers);
    random.extend_from_slice(&bodies);

    for (organization, valid, reference_offset) in [
        ("sequential", &file, referred_offset + 6),
        ("random-access", &random, 13 + 11 + 6),
    ] {
        let decoded = decode_file(valid, DecodeLimits::default()).unwrap();
        assert_eq!(decoded.pages.len(), 1, "{organization}");
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel { data: vec![0] },
            "{organization}"
        );

        for reference in [base - 1, base + 1, base + 2, u32::MAX] {
            let mut invalid = valid.to_vec();
            invalid[reference_offset..reference_offset + 4]
                .copy_from_slice(&reference.to_be_bytes());
            assert!(
                decode_file(&invalid, DecodeLimits::default())
                    .unwrap_err()
                    .to_string()
                    .contains("missing or forward segment reference"),
                "{organization}: reference={reference}"
            );
        }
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
            max_input_bytes: file.len() as u64,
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
                    max_input_bytes: file.len() as u64 - 1,
                    ..exact
                },
                LimitKind::Input,
            ),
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
fn two_page_output_follows_page_associations_in_both_organizations() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_file, DecodeLimits};

    for (label, source, headers) in [
        (
            "sequential",
            include_bytes!("fixtures/issue882/two-page-sequential.jb2").as_slice(),
            [13usize, 43, 76, 87, 117, 152],
        ),
        (
            "random-access",
            include_bytes!("fixtures/issue882/two-page-random.jb2").as_slice(),
            [13, 24, 35, 46, 57, 68],
        ),
    ] {
        let mut swapped = source.to_vec();
        for (index, header) in headers.into_iter().enumerate() {
            assert_eq!(swapped[header + 6], if index < 3 { 1 } else { 2 });
            swapped[header + 6] = if index < 3 { 2 } else { 1 };
        }
        // jbig2dec 0.20 yields the two native PBMs in physical segment order:
        // 2x1 0x40, then 3x2 0xa0/0x40. T.88 7.2.6 defines the page
        // association as its number, so the owned result uses numeric order.
        let decoded = decode_file(&swapped, DecodeLimits::default()).unwrap();
        assert_eq!(decoded.pages.len(), 2, "{label}");
        assert_eq!(decoded.pages[0].number, 1, "{label}");
        assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (3, 2));
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel {
                data: vec![0xa0, 0x40]
            }
        );
        assert_eq!(decoded.pages[1].number, 2, "{label}");
        assert_eq!((decoded.pages[1].width, decoded.pages[1].height), (2, 1));
        assert_eq!(
            decoded.pages[1].pixels,
            PagePixels::Bilevel { data: vec![0x40] }
        );
    }
}

#[test]
fn two_page_declared_count_matches_both_file_organizations() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_file, DecodeError, DecodeLimits};

    for (label, source) in [
        (
            "sequential",
            include_bytes!("fixtures/issue882/two-page-sequential.jb2").as_slice(),
        ),
        (
            "random-access",
            include_bytes!("fixtures/issue882/two-page-random.jb2").as_slice(),
        ),
    ] {
        assert_eq!(&source[9..13], &2u32.to_be_bytes());
        for count in [0u32, 1, 3, u32::MAX] {
            let mut wrong = source.to_vec();
            wrong[9..13].copy_from_slice(&count.to_be_bytes());
            assert!(
                matches!(
                    decode_file(&wrong, DecodeLimits::default()),
                    Err(DecodeError::InvalidData(_))
                ),
                "{label}: declared count={count}"
            );
        }
        let mut unknown = source.to_vec();
        unknown[8] |= 2; // Header omits the count when it is unknown.
        unknown.drain(9..13);
        let decoded = decode_file(&unknown, DecodeLimits::default()).unwrap();
        assert_eq!(
            decoded
                .pages
                .iter()
                .map(|page| page.number)
                .collect::<Vec<_>>(),
            [1, 2]
        );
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

        for (reference, expected_error) in [
            (1, "invalid segment reference type or count"), // Page information.
            (2, "missing or forward segment reference"),    // This segment.
            (3, "missing or forward segment reference"),    // Later segment.
        ] {
            let mut invalid = file.to_vec();
            invalid[first_use + 6] = reference;
            assert!(
                decode_file(&invalid, DecodeLimits::default())
                    .unwrap_err()
                    .to_string()
                    .contains(expected_error),
                "{label}: reference={reference}"
            );
        }
    }
}

#[test]
fn embedded_globals_have_exact_combined_input_boundary() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, LimitKind, PagePixels,
    };

    let globals = include_bytes!("fixtures/issue882/two-page-shared-pdf-globals.jb2");
    for (page, end_number, expected) in [
        (
            include_bytes!("fixtures/issue882/two-page-shared-pdf-page1.jb2").as_slice(),
            3u32,
            [0x40].as_slice(),
        ),
        (
            include_bytes!("fixtures/issue882/two-page-shared-pdf-page2.jb2").as_slice(),
            6u32,
            [0xa0, 0x40].as_slice(),
        ),
    ] {
        // The PDF adapter supplies page closeout; the strict native API
        // requires its explicit End of Page segment.
        let mut closed_page = page.to_vec();
        closed_page.extend_from_slice(&end_number.to_be_bytes());
        closed_page.extend_from_slice(&[49, 0, 1, 0, 0, 0, 0]);
        let exact_input = (closed_page.len() + globals.len()) as u64;
        let limits = DecodeLimits {
            max_input_bytes: exact_input,
            ..DecodeLimits::default()
        };
        assert_eq!(
            decode_embedded(&closed_page, globals, limits)
                .unwrap()
                .pages[0]
                .pixels,
            PagePixels::Bilevel {
                data: expected.to_vec(),
            }
        );
        assert!(matches!(
            decode_embedded(
                &closed_page,
                globals,
                DecodeLimits {
                    max_input_bytes: exact_input - 1,
                    ..limits
                }
            ),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Input,
                ..
            })
        ));
    }
}

#[test]
fn embedded_segment_families_enforce_resource_and_error_contracts() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, LimitKind, PagePixels,
    };

    fn with_page_end(source: &[u8], number: u32) -> Vec<u8> {
        let mut page = source.to_vec();
        page.extend_from_slice(&number.to_be_bytes());
        page.extend_from_slice(&[49, 0, 1, 0, 0, 0, 0]);
        page
    }

    fn minimum_allocation(page: &[u8], globals: &[u8]) -> u64 {
        let mut low = 0;
        let mut high = DecodeLimits::default().max_allocation_bytes;
        while low < high {
            let middle = low + (high - low) / 2;
            match decode_embedded(
                page,
                globals,
                DecodeLimits {
                    max_allocation_bytes: middle,
                    ..DecodeLimits::default()
                },
            ) {
                Ok(_) => high = middle,
                Err(DecodeError::ResourceLimit {
                    resource: LimitKind::Allocation,
                    ..
                }) => low = middle + 1,
                Err(error) => panic!("unexpected allocation boundary error: {error}"),
            }
        }
        high
    }

    fn minimum_work(page: &[u8], globals: &[u8]) -> u64 {
        let mut low = 0;
        let mut high = DecodeLimits::default().max_work;
        while low < high {
            let middle = low + (high - low) / 2;
            match decode_embedded(
                page,
                globals,
                DecodeLimits {
                    max_work: middle,
                    ..DecodeLimits::default()
                },
            ) {
                Ok(_) => high = middle,
                Err(DecodeError::ResourceLimit {
                    resource: LimitKind::Work,
                    ..
                }) => low = middle + 1,
                Err(error) => panic!("unexpected work boundary error: {error}"),
            }
        }
        high
    }

    let cases: Vec<(&str, Vec<u8>, &[u8])> = vec![
        (
            "Huffman symbols and text",
            include_bytes!("fixtures/issue882/huffman-export-first-page.jb2").to_vec(),
            include_bytes!("fixtures/issue882/huffman-export-first-globals.jb2"),
        ),
        (
            "arithmetic symbols and refined text",
            include_bytes!("fixtures/issue882/arithmetic-template1-refined-text-page.jb2").to_vec(),
            include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2"),
        ),
        (
            "arithmetic patterns and halftone",
            include_bytes!("fixtures/issue882/annex-h-halftone-page.jb2").to_vec(),
            include_bytes!("fixtures/issue882/annex-h-halftone-globals.jb2"),
        ),
        (
            "MMR patterns and halftone",
            include_bytes!("fixtures/issue882/mmr-halftone-two-planes-page.jb2").to_vec(),
            &[],
        ),
        (
            "MMR generic",
            with_page_end(
                include_bytes!("fixtures/issue882/jbig2-auxiliary-generic-page.jb2"),
                3,
            ),
            &[],
        ),
        (
            "arithmetic generic refinement",
            with_page_end(
                include_bytes!("fixtures/issue882/generic-refinement-page-template-1-page.jb2"),
                2,
            ),
            &[],
        ),
        (
            "T.45 colour composition",
            include_bytes!("fixtures/issue882/colour-composite-page.jb2").to_vec(),
            include_bytes!("fixtures/issue882/custom-text-globals.jb2"),
        ),
        (
            "profile metadata and symbol aggregation",
            include_bytes!("fixtures/issue882/arithmetic-profile6-multiple-aggregation-page.jb2")
                .to_vec(),
            include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2"),
        ),
        (
            "retained MQ contexts",
            include_bytes!("fixtures/issue882/context-reuse-page.jb2").to_vec(),
            include_bytes!("fixtures/issue882/context-reuse-globals.jb2"),
        ),
        (
            "halftone skip mask",
            include_bytes!("fixtures/issue882/arithmetic-halftone-skip-mixed-page.jb2").to_vec(),
            &[],
        ),
        (
            "auxiliary refinement buffer",
            with_page_end(
                include_bytes!("fixtures/issue882/jbig2-auxiliary-refinement-page.jb2"),
                4,
            ),
            &[],
        ),
    ];
    for (label, page, globals) in cases {
        let input = (page.len() + globals.len()) as u64;
        let exact = DecodeLimits {
            max_input_bytes: input,
            ..DecodeLimits::default()
        };
        let decoded = decode_embedded(&page, globals, exact).unwrap();
        assert!(
            matches!(
                decode_embedded(
                    &page,
                    globals,
                    DecodeLimits {
                        max_input_bytes: input - 1,
                        ..exact
                    }
                ),
                Err(DecodeError::ResourceLimit {
                    resource: LimitKind::Input,
                    ..
                })
            ),
            "{label}"
        );
        let output = decoded.pages.iter().fold(0u64, |total, page| {
            total
                + match &page.pixels {
                    PagePixels::Bilevel { data } => data.len() as u64,
                    PagePixels::Color {
                        indices, coverage, ..
                    } => (indices.len() * 4 + coverage.len()) as u64,
                }
        });
        let exact_output = DecodeLimits {
            max_output_bytes: output,
            ..DecodeLimits::default()
        };
        assert!(
            decode_embedded(&page, globals, exact_output).is_ok(),
            "{label}"
        );
        assert!(
            matches!(
                decode_embedded(
                    &page,
                    globals,
                    DecodeLimits {
                        max_output_bytes: output - 1,
                        ..exact_output
                    }
                ),
                Err(DecodeError::ResourceLimit {
                    resource: LimitKind::Output,
                    ..
                })
            ),
            "{label}"
        );
        let allocation = minimum_allocation(&page, globals);
        assert!(allocation > 0, "{label}");
        assert!(
            decode_embedded(
                &page,
                globals,
                DecodeLimits {
                    max_allocation_bytes: allocation,
                    ..DecodeLimits::default()
                }
            )
            .is_ok(),
            "{label}"
        );
        assert!(
            matches!(
                decode_embedded(
                    &page,
                    globals,
                    DecodeLimits {
                        max_allocation_bytes: allocation - 1,
                        ..DecodeLimits::default()
                    }
                ),
                Err(DecodeError::ResourceLimit {
                    resource: LimitKind::Allocation,
                    ..
                })
            ),
            "{label}"
        );
        let work = minimum_work(&page, globals);
        assert!(work > 0, "{label}");
        assert!(
            decode_embedded(
                &page,
                globals,
                DecodeLimits {
                    max_work: work,
                    ..DecodeLimits::default()
                }
            )
            .is_ok(),
            "{label}"
        );
        assert!(
            matches!(
                decode_embedded(
                    &page,
                    globals,
                    DecodeLimits {
                        max_work: work - 1,
                        ..DecodeLimits::default()
                    }
                ),
                Err(DecodeError::ResourceLimit {
                    resource: LimitKind::Work,
                    ..
                })
            ),
            "{label}"
        );
        for end in 0..page.len() {
            let result = decode_embedded(&page[..end], globals, DecodeLimits::default());
            assert!(
                matches!(result, Err(DecodeError::InvalidData(_))),
                "{label}: truncated page at {end}: {result:?}"
            );
        }
        if matches!(label, "Huffman symbols and text" | "retained MQ contexts") {
            for end in 0..globals.len() {
                let result = decode_embedded(&page, &globals[..end], DecodeLimits::default());
                assert!(
                    matches!(result, Err(DecodeError::InvalidData(_))),
                    "{label}: truncated globals at {end}: {result:?}"
                );
            }
        }
        let mut reserved_kind = page.clone();
        reserved_kind[4] = 55; // Reserved by T.88, regardless of later valid segments.
        let result = decode_embedded(&reserved_kind, globals, DecodeLimits::default());
        assert!(
            matches!(result, Err(DecodeError::InvalidData(_))),
            "{label}: reserved first segment kind: {result:?}"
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
fn pdf_globals_cross_stream_order_retention_and_associations_are_checked() {
    use oxidize_pdf::parser::filter_impls::jbig2::{Jbig2DecodeParams, Jbig2Decoder};

    let globals = include_bytes!("fixtures/issue882/two-page-shared-pdf-globals.jb2");
    let page = include_bytes!("fixtures/issue882/two-page-shared-pdf-page1.jb2");
    assert_eq!((globals.len(), page.len()), (22, 84));
    let mut decoder = Jbig2Decoder::new(Jbig2DecodeParams::with_globals(globals.to_vec()));
    assert_eq!(decoder.decode(page).unwrap(), [0x40]);

    // PDF streams may store segments in physical order different from their
    // segment numbers; the page's reference to global segment 0 still resolves.
    let mut reordered = page[30..].to_vec();
    reordered.extend_from_slice(&page[..30]);
    assert_eq!(decoder.decode(&reordered).unwrap(), [0x40]);

    let mut unretained = globals.to_vec();
    unretained[5] = 0;
    let mut decoder = Jbig2Decoder::new(Jbig2DecodeParams::with_globals(unretained));
    assert!(decoder
        .decode(page)
        .unwrap_err()
        .to_string()
        .contains("missing or forward segment reference"));

    let mut duplicate = globals.to_vec();
    duplicate[..4].copy_from_slice(&1u32.to_be_bytes());
    let mut decoder = Jbig2Decoder::new(Jbig2DecodeParams::with_globals(duplicate));
    assert!(decoder
        .decode(page)
        .unwrap_err()
        .to_string()
        .contains("duplicate segment number"));

    let mut associated_global = globals.to_vec();
    associated_global[6] = 1;
    let mut decoder = Jbig2Decoder::new(Jbig2DecodeParams::with_globals(associated_global));
    let error = decoder.decode(page).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("global segment has nonzero page association"),
        "{error}"
    );

    let mut wrong_page = page.to_vec();
    wrong_page[37] = 2; // Region refers to a page without PageInfo.
    let mut decoder = Jbig2Decoder::new(Jbig2DecodeParams::with_globals(globals.to_vec()));
    assert!(decoder
        .decode(&wrong_page)
        .unwrap_err()
        .to_string()
        .contains("page-associated segment precedes page information"));

    let mut misplaced_global = globals.to_vec();
    misplaced_global[..4].copy_from_slice(&3u32.to_be_bytes());
    let mut wrong_stream = page.to_vec();
    wrong_stream.extend(misplaced_global);
    let mut decoder = Jbig2Decoder::new(Jbig2DecodeParams::with_globals(globals.to_vec()));
    assert!(decoder
        .decode(&wrong_stream)
        .unwrap_err()
        .to_string()
        .contains("global segment is outside JBIG2Globals"));
}

#[test]
fn shared_jbig2_globals_resolve_indirect_filter_parameters() {
    use oxidize_pdf::parser::{objects::PdfObject, ParseError, PdfDocument, PdfReader};
    use std::io::Cursor;

    let pdf = include_bytes!("fixtures/issue882/two-page-shared-pdf-predictor.pdf");
    let document = PdfDocument::new(PdfReader::new(Cursor::new(pdf)).unwrap());
    assert_eq!(document.page_count().unwrap(), 2);
    // The Flate stage expands to 23 bytes before the PNG predictor removes
    // its filter byte; both image streams share this intermediate bound.
    for (object_number, expected) in [(4, &[0xbf][..]), (7, &[0x5f, 0xbf][..])] {
        let PdfObject::Stream(image) = document
            .resolve(&PdfObject::Reference(object_number, 0))
            .unwrap()
        else {
            panic!("image XObject {object_number} must be a stream");
        };
        assert!(matches!(
            document.decode_stream_with_limit(&image, 22),
            Err(ParseError::StreamDecodeError(message)) if message.contains("Output limit")
        ));
        assert_eq!(
            document.decode_stream_with_limit(&image, 23).unwrap(),
            expected
        );
    }
}

#[test]
fn shared_globals_decode_two_distinct_image_filter_chains() {
    use oxidize_pdf::parser::{objects::PdfObject, ParseError, PdfDocument, PdfReader};
    use std::io::Cursor;

    // The two images share object 9: Flate + PNG predictor with an indirect
    // Filter name and indirect DecodeParms. Their own filters differ:
    // ASCIIHex -> JBIG2 and Flate -> JBIG2. Poppler 24.02.0 extracts native
    // PBM bytes 40 and a0 40, respectively (PDF samples bf and 5f bf).
    let pdf = include_bytes!("fixtures/issue882/two-page-shared-pdf-mixed-filters.pdf");
    let document = PdfDocument::new(PdfReader::new(Cursor::new(pdf)).unwrap());
    assert_eq!(document.page_count().unwrap(), 2);
    for (object_number, expected, exact_limit) in
        [(4, &[0xbf][..], 84usize), (7, &[0x5f, 0xbf][..], 86usize)]
    {
        let PdfObject::Stream(image) = document
            .resolve(&PdfObject::Reference(object_number, 0))
            .unwrap()
        else {
            panic!("image XObject {object_number} must be a stream");
        };
        let Some(PdfObject::Array(filters)) = image.dict.get("Filter") else {
            panic!("image {object_number} must have two filters");
        };
        assert_eq!(filters.len(), 2);
        let Some(PdfObject::Array(params)) = image.dict.get("DecodeParms") else {
            panic!("image {object_number} must have indexed DecodeParms");
        };
        assert!(matches!(params.0.first(), Some(PdfObject::Null)));
        let Some(PdfObject::Dictionary(jbig2_params)) = params.get(1) else {
            panic!("image {object_number} must select JBIG2 DecodeParms at index 1");
        };
        assert!(matches!(
            jbig2_params.get("JBIG2Globals"),
            Some(PdfObject::Reference(9, 0))
        ));
        assert_eq!(
            document.decode_stream_with_limit(&image, 200).unwrap(),
            expected,
            "image {object_number}"
        );
        let mut low = 0;
        let mut high = 200;
        while low < high {
            let middle = low + (high - low) / 2;
            match document.decode_stream_with_limit(&image, middle) {
                Ok(decoded) => {
                    assert_eq!(decoded, expected, "image {object_number}");
                    high = middle;
                }
                Err(ParseError::StreamDecodeError(message)) if message.contains("limit") => {
                    low = middle + 1;
                }
                Err(error) => panic!("image {object_number}, limit {middle}: {error}"),
            }
        }
        assert_eq!(high, exact_limit, "image {object_number}");
        assert_eq!(
            document.decode_stream_with_limit(&image, high).unwrap(),
            expected
        );
        assert!(matches!(
            document.decode_stream_with_limit(&image, high - 1),
            Err(ParseError::StreamDecodeError(message)) if message.contains("limit")
        ));
    }
}

#[test]
fn pdf_globals_failures_are_typed_and_do_not_poison_later_images() {
    use oxidize_pdf::parser::{
        objects::{PdfDictionary, PdfName, PdfObject, PdfStream},
        ParseError, PdfDocument, PdfReader,
    };
    use std::io::Cursor;

    let pdf = include_bytes!("fixtures/issue882/two-page-shared-pdf.pdf");
    let document = PdfDocument::new(PdfReader::new(Cursor::new(pdf)).unwrap());
    let PdfObject::Stream(image) = document.resolve(&PdfObject::Reference(4, 0)).unwrap() else {
        panic!("image 4 must be a stream");
    };
    let Some(PdfObject::Dictionary(params)) = image.dict.get("DecodeParms") else {
        panic!("image 4 must have JBIG2 parameters");
    };
    for (label, value, expected_error, syntax) in [
        (
            "missing",
            None,
            "missing or forward segment reference",
            false,
        ),
        (
            "wrong type",
            Some(PdfObject::Integer(9)),
            "JBIG2Globals must resolve to a stream",
            true,
        ),
        (
            "corrupt stream",
            Some(PdfObject::Stream(PdfStream {
                dict: PdfDictionary::new(),
                data: vec![0xff],
            })),
            "truncated header",
            false,
        ),
    ] {
        let mut invalid = image.clone();
        let mut params = params.clone();
        if let Some(value) = value {
            params.insert("JBIG2Globals".into(), value);
        } else {
            params.0.remove(&PdfName("JBIG2Globals".into()));
        }
        invalid
            .dict
            .insert("DecodeParms".into(), PdfObject::Dictionary(params));
        let error = document.decode_stream_with_limit(&invalid, 1).unwrap_err();
        assert!(
            match (&error, syntax) {
                (ParseError::SyntaxError { message, .. }, true)
                | (ParseError::StreamDecodeError(message), false) => {
                    message.contains(expected_error)
                }
                _ => false,
            },
            "{label}: {error}"
        );
        assert_eq!(
            document.decode_stream_with_limit(&image, 1).unwrap(),
            [0xbf]
        );
    }

    let cyclic = include_bytes!("fixtures/issue882/two-page-shared-pdf-cyclic-globals.pdf");
    let document = PdfDocument::new(PdfReader::new(Cursor::new(cyclic)).unwrap());
    let PdfObject::Stream(image) = document.resolve(&PdfObject::Reference(4, 0)).unwrap() else {
        panic!("cyclic fixture image 4 must be a stream");
    };
    assert!(matches!(
        document.decode_stream_with_limit(&image, 1),
        Err(ParseError::CircularReference)
    ));
}

#[test]
fn shared_jbig2_globals_resolve_indirect_filter_name() {
    use oxidize_pdf::parser::{objects::PdfObject, PdfDocument, PdfReader};
    use std::io::Cursor;

    let pdf = include_bytes!("fixtures/issue882/two-page-shared-pdf-indirect-filter.pdf");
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
            document.decode_stream_with_limit(&image, 23).unwrap(),
            expected
        );
    }
}

#[test]
fn pdf_filter_and_decode_parms_shapes_have_typed_errors() {
    use oxidize_pdf::parser::{
        objects::{PdfArray, PdfDictionary, PdfObject},
        ParseError, PdfDocument, PdfReader,
    };
    use std::io::Cursor;

    let pdf = include_bytes!("fixtures/issue882/two-page-shared-pdf-mixed-filters.pdf");
    let document = PdfDocument::new(PdfReader::new(Cursor::new(pdf)).unwrap());
    let PdfObject::Stream(image) = document.resolve(&PdfObject::Reference(4, 0)).unwrap() else {
        panic!("image 4 must be a stream");
    };
    assert_eq!(
        document.decode_stream_with_limit(&image, 200).unwrap(),
        [0xbf]
    );

    for (key, value, reason) in [
        ("Filter", PdfObject::Integer(1), "Filter must resolve"),
        (
            "DecodeParms",
            PdfObject::Integer(1),
            "DecodeParms must resolve",
        ),
        (
            "DecodeParms",
            PdfObject::Dictionary(PdfDictionary::new()),
            "DecodeParms must be an array",
        ),
        (
            "DecodeParms",
            PdfObject::Array(PdfArray(vec![PdfObject::Null])),
            "DecodeParms array length must match",
        ),
        (
            "DecodeParms",
            PdfObject::Array(PdfArray(vec![PdfObject::Null, PdfObject::Integer(1)])),
            "DecodeParms must resolve",
        ),
    ] {
        let mut invalid = image.clone();
        invalid.dict.insert(key.into(), value);
        let error = document
            .decode_stream_with_limit(&invalid, 200)
            .unwrap_err();
        assert!(
            matches!(&error, ParseError::SyntaxError { message, .. } if message.contains(reason)),
            "{key}: {error}"
        );
    }

    let cyclic = include_bytes!("fixtures/issue882/two-page-shared-pdf-cyclic-globals.pdf");
    let document = PdfDocument::new(PdfReader::new(Cursor::new(cyclic)).unwrap());
    let PdfObject::Stream(mut image) = document.resolve(&PdfObject::Reference(4, 0)).unwrap()
    else {
        panic!("cyclic fixture image 4 must be a stream");
    };
    image
        .dict
        .insert("DecodeParms".into(), PdfObject::Reference(9, 0));
    assert!(matches!(
        document.decode_stream_with_limit(&image, 200),
        Err(ParseError::CircularReference)
    ));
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
fn embedded_physical_orders_preserve_independent_two_page_sample_pixels() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits, PagePixels};

    let source = include_bytes!("fixtures/issue882/two-page-sequential.jb2");
    let mut cursor = 13; // Standalone file identifier, flags and page count.
    let mut segments = Vec::new();
    for _ in 0..3 {
        let length =
            u32::from_be_bytes(source[cursor + 7..cursor + 11].try_into().unwrap()) as usize;
        let end = cursor + 11 + length;
        segments.push(&source[cursor..end]);
        cursor = end;
    }
    assert_eq!(
        segments
            .iter()
            .map(|segment| segment[4])
            .collect::<Vec<_>>(),
        [48, 38, 49]
    );
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let mut stream = Vec::new();
        for index in order {
            stream.extend_from_slice(segments[index]);
        }
        let decoded = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
        assert_eq!(decoded.pages.len(), 1, "order={order:?}");
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel { data: vec![0x40] },
            "order={order:?}"
        );
    }

    let shared = include_bytes!("fixtures/issue882/two-page-shared-pattern-sequential.jb2");
    let mut cursor = 13;
    let mut shared_segments = Vec::new();
    for _ in 0..4 {
        let references = (shared[cursor + 5] >> 5) as usize;
        assert!(references <= 4);
        let header_length = 11 + references;
        let length = u32::from_be_bytes(
            shared[cursor + header_length - 4..cursor + header_length]
                .try_into()
                .unwrap(),
        ) as usize;
        let end = cursor + header_length + length;
        shared_segments.push(&shared[cursor..end]);
        cursor = end;
    }
    assert_eq!(
        shared_segments
            .iter()
            .map(|segment| segment[4])
            .collect::<Vec<_>>(),
        [16, 48, 23, 49]
    );
    for order in [
        [0, 1, 2, 3],
        [2, 3, 1, 0],
        [3, 2, 0, 1],
        [1, 3, 0, 2],
        [0, 3, 2, 1],
        [2, 0, 1, 3],
    ] {
        let mut stream = Vec::new();
        for index in order {
            stream.extend_from_slice(shared_segments[index]);
        }
        let decoded = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
        assert_eq!(decoded.pages.len(), 1, "shared order={order:?}");
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel { data: vec![0x40] },
            "shared order={order:?}"
        );
    }

    // Physical order is irrelevant; reference validity uses segment numbers.
    let mut out_of_order = Vec::new();
    for index in [2, 3, 1, 0] {
        out_of_order.extend_from_slice(shared_segments[index]);
    }
    for (reference, expected_error) in [
        (1, "invalid segment reference type or count"),
        (2, "missing or forward segment reference"),
        (3, "missing or forward segment reference"),
    ] {
        let mut invalid = out_of_order.clone();
        invalid[6] = reference;
        assert!(
            decode_embedded(&invalid, &[], DecodeLimits::default())
                .unwrap_err()
                .to_string()
                .contains(expected_error),
            "embedded reference={reference}"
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
fn two_page_files_and_embedded_page_reject_every_truncated_prefix() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, decode_file, DecodeError, DecodeLimits, PagePixels,
    };

    for (organization, file) in [
        (
            "sequential",
            include_bytes!("fixtures/issue882/two-page-sequential.jb2").as_slice(),
        ),
        (
            "random access",
            include_bytes!("fixtures/issue882/two-page-random.jb2").as_slice(),
        ),
    ] {
        let complete = decode_file(file, DecodeLimits::default()).unwrap();
        assert_eq!(complete.pages.len(), 2, "{organization}");
        for end in 0..file.len() {
            let result = decode_file(&file[..end], DecodeLimits::default());
            assert!(
                matches!(result, Err(DecodeError::InvalidData(_))),
                "{organization}: prefix {end}/{}: {result:?}",
                file.len()
            );
        }
    }

    // Embedded JBIG2 uses an explicit EOP. A complete first region still
    // cannot be returned if the EOP segment is absent or partly truncated.
    let page = include_bytes!("fixtures/issue882/mixed-composition-page.jb2");
    let complete = decode_embedded(page, &[], DecodeLimits::default()).unwrap();
    assert_eq!(complete.pages.len(), 1);
    assert!(matches!(
        complete.pages[0].pixels,
        PagePixels::Bilevel { .. }
    ));
    for end in 0..page.len() {
        let result = decode_embedded(&page[..end], &[], DecodeLimits::default());
        assert!(
            matches!(result, Err(DecodeError::InvalidData(_))),
            "embedded: prefix {end}/{}: {result:?}",
            page.len()
        );
    }
}

#[test]
fn end_markers_close_pages_once_before_standalone_eof() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, decode_file, DecodeLimits};

    let file = sequential_file();
    assert_eq!(file.len(), 65);
    let mut eof_without_eop = file[..43].to_vec();
    let mut eof = file[54..65].to_vec();
    eof[..4].copy_from_slice(&2u32.to_be_bytes());
    eof_without_eop.extend(eof);
    assert!(decode_file(&eof_without_eop, DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("end-of-file precedes a page end marker"));

    let mut duplicate_eop = file[..54].to_vec();
    let mut eop = file[43..54].to_vec();
    eop[..4].copy_from_slice(&3u32.to_be_bytes());
    duplicate_eop.extend(eop);
    let mut eof = file[54..65].to_vec();
    eof[..4].copy_from_slice(&4u32.to_be_bytes());
    duplicate_eop.extend(eof);
    assert!(decode_file(&duplicate_eop, DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("duplicate end-of-page segment"));

    let mut embedded = blank_page(8, 2);
    let mut eop = embedded[30..41].to_vec();
    eop[..4].copy_from_slice(&u32::MAX.to_be_bytes());
    embedded.extend(eop);
    assert!(decode_embedded(&embedded, &[], DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("duplicate end-of-page segment"));
}

#[test]
fn pdf_stream_without_eop_requires_complete_final_region() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeLimits, Jbig2DecodeParams, Jbig2Decoder, PagePixels,
    };
    use oxidize_pdf::parser::{
        filters,
        objects::{PdfDictionary, PdfName, PdfObject},
        ParseError, ParseOptions,
    };

    let page = include_bytes!("fixtures/issue882/mixed-composition-page.jb2");
    let native = decode_embedded(page, &[], DecodeLimits::default()).unwrap();
    let PagePixels::Bilevel { data } = &native.pages[0].pixels else {
        panic!("expected bilevel page");
    };
    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JBIG2Decode".into())),
    );
    let options = ParseOptions::default();
    let expected: Vec<u8> = data.iter().map(|byte| !byte).collect();
    let mut native_decoder = Jbig2Decoder::new(Jbig2DecodeParams::default());
    assert_eq!(native_decoder.decode(&page[..270]).unwrap(), *data);
    assert_eq!(
        filters::decode_stream_with_limit(&page[..270], &dict, &options, 40).unwrap(),
        expected
    );
    for end in 238..270 {
        assert!(
            matches!(
                filters::decode_stream_with_limit(&page[..end], &dict, &options, 40),
                Err(ParseError::StreamDecodeError(_))
            ),
            "PDF accepted incomplete final region at {end}"
        );
        assert!(
            matches!(
                native_decoder.decode(&page[..end]),
                Err(ParseError::StreamDecodeError(_))
            ),
            "native API accepted incomplete final region at {end}"
        );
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
fn standalone_file_header_accepts_all_defined_flag_combinations() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_file, DecodeLimits, PagePixels};

    for flags in 0..16u8 {
        let mut file = if flags & 1 == 0 {
            random_access_file()
        } else {
            sequential_file()
        };
        if flags & 2 != 0 {
            file.drain(9..13); // Page count is absent when bit 1 is set.
        }
        file[8] = flags;
        let decoded = decode_file(&file, DecodeLimits::default()).unwrap();
        assert_eq!(decoded.pages.len(), 1, "flags={flags:04b}");
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel { data: vec![0, 0] },
            "flags={flags:04b}"
        );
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
fn random_access_end_of_file_requires_global_zero_length_and_no_trailing_data() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_file, DecodeLimits};

    let valid = random_access_file();
    assert!(decode_file(&valid, DecodeLimits::default()).is_ok());
    let mut missing = valid[..46].to_vec();
    missing.extend_from_slice(&valid[57..]);
    assert!(decode_file(&missing, DecodeLimits::default()).is_err());

    let mut associated = valid.clone();
    associated[52] = 1;
    assert!(decode_file(&associated, DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("invalid segment page association"));

    let mut payload = valid.clone();
    payload[53..57].copy_from_slice(&1u32.to_be_bytes());
    payload.push(0xaa);
    assert!(decode_file(&payload, DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("invalid end segment"));

    let mut trailing = valid;
    trailing.push(0xaa);
    assert!(decode_file(&trailing, DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("data follows random-access segment data parts"));
}

#[test]
fn profiles_are_parsed_in_logical_order_and_page_profiles_are_more_restrictive() {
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

    // Embedded organization may carry bodies out of physical order. The
    // global profile is still the first logical segment by segment number.
    let mut embedded = base[13..43].to_vec(); // Page information, segment 1.
    embedded.extend(profile_segment(0, 0, &[1]));
    embedded.extend_from_slice(&base[43..54]); // End of page, segment 2.
    assert_eq!(
        oxidize_pdf::parser::filter_impls::jbig2::decode_embedded(
            &embedded,
            &[],
            DecodeLimits::default()
        )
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

    let mut duplicate_page_profile = base[..13].to_vec();
    duplicate_page_profile.extend(profile_segment(0, 0, &[1]));
    duplicate_page_profile.extend_from_slice(&base[13..43]);
    duplicate_page_profile.extend(profile_segment(2, 1, &[1]));
    duplicate_page_profile.extend(profile_segment(3, 1, &[1, 0x0100_0001]));
    let mut duplicate_end_page = end_of_page.clone();
    duplicate_end_page[..4].copy_from_slice(&4u32.to_be_bytes());
    let mut duplicate_end_file = end_of_file.clone();
    duplicate_end_file[..4].copy_from_slice(&5u32.to_be_bytes());
    duplicate_page_profile.extend_from_slice(&duplicate_end_page);
    duplicate_page_profile.extend_from_slice(&duplicate_end_file);
    assert!(matches!(
        decode_file(&duplicate_page_profile, DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("duplicate page profiles")
    ));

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

    let second_page_profile = profile_segment(3, 1, &[1, 0x0100_0001]);
    let mut duplicate_random_access = base[..13].to_vec();
    duplicate_random_access[8] = 0;
    for header in [
        &global[..11],
        &page_info[..11],
        &late_page_profile[..11],
        &second_page_profile[..11],
        &duplicate_end_page,
        &duplicate_end_file,
    ] {
        duplicate_random_access.extend_from_slice(header);
    }
    duplicate_random_access.extend_from_slice(&global[11..]);
    duplicate_random_access.extend_from_slice(&page_info[11..]);
    duplicate_random_access.extend_from_slice(&late_page_profile[11..]);
    duplicate_random_access.extend_from_slice(&second_page_profile[11..]);
    assert!(matches!(
        decode_file(&duplicate_random_access, DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("duplicate page profiles")
    ));

    // The frozen two-page file has seven 11-byte headers and four nonempty
    // bodies. Insert one global and one profile per page in both sections.
    let two_page = include_bytes!("fixtures/issue882/two-page-random.jb2");
    let mut original_headers = two_page[13..90]
        .chunks_exact(11)
        .map(<[u8]>::to_vec)
        .collect::<Vec<_>>();
    for (header, number) in original_headers.iter_mut().zip([1u32, 3, 4, 5, 7, 8, 9]) {
        header[..4].copy_from_slice(&number.to_be_bytes());
    }
    let page_one_profile = profile_segment(2, 1, &[1]);
    let page_two_profile = profile_segment(6, 2, &[1, 0x0100_0001]);
    let mut two_page_profiles = two_page[..13].to_vec();
    for header in [
        &global[..11],
        &original_headers[0],
        &page_one_profile[..11],
        &original_headers[1],
        &original_headers[2],
        &original_headers[3],
        &page_two_profile[..11],
        &original_headers[4],
        &original_headers[5],
        &original_headers[6],
    ] {
        two_page_profiles.extend_from_slice(header);
    }
    for body in [
        &global[11..],
        &two_page[90..109],
        &page_one_profile[11..],
        &two_page[109..131],
        &two_page[131..150],
        &page_two_profile[11..],
        &two_page[150..174],
    ] {
        two_page_profiles.extend_from_slice(body);
    }
    assert_eq!(
        decode_file(&two_page_profiles, DecodeLimits::default())
            .unwrap()
            .pages,
        decode_file(two_page, DecodeLimits::default())
            .unwrap()
            .pages
    );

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
fn restrictive_profiles_reject_refinement_regions_even_when_declared_late() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, decode_file, DecodeLimits};

    fn segment(number: u32, kind: u8, page: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[kind, 0, page]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }
    fn profile(number: u32, page: u8, ids: &[u32]) -> Vec<u8> {
        let mut body = (ids.len() as u32).to_be_bytes().to_vec();
        for id in ids {
            body.extend_from_slice(&id.to_be_bytes());
        }
        segment(number, 52, page, &body)
    }

    let mut page = blank_page(1, 1);
    page[27] = 0x26; // Refinements and auxiliary buffers permitted by the page.
    let end = page.split_off(page.len() - 11);
    let mut refinement = Vec::new();
    for value in [1u32, 1, 0, 0] {
        refinement.extend_from_slice(&value.to_be_bytes());
    }
    refinement.extend_from_slice(&[4, 1, 0xff, 0xac]);
    page.extend(segment(2, 42, 1, &refinement));
    page.extend_from_slice(&end);

    for permitted in [1, 2, 3, 4] {
        assert!(
            decode_embedded(&page, &profile(0, 0, &[permitted]), DecodeLimits::default(),).is_ok(),
            "profile {permitted} allows template-1 refinement"
        );
    }
    for restricted in [5, 7, 8] {
        let error = decode_embedded(
            &page,
            &profile(0, 0, &[restricted]),
            DecodeLimits::default(),
        )
        .unwrap_err();
        let message = error.to_string();
        assert!(
            message.contains("profile forbids refinement"),
            "profile {restricted}: {message}"
        );

        let mut late = page[..page.len() - 11].to_vec();
        late.extend(profile(3, 1, &[1, restricted]));
        late.extend_from_slice(&end);
        let error =
            decode_embedded(&late, &profile(0, 0, &[1]), DecodeLimits::default()).unwrap_err();
        let message = error.to_string();
        assert!(
            message.contains("profile forbids refinement"),
            "late profile {restricted}: {message}"
        );
    }

    let global = profile(0, 0, &[1]);
    let page_info = &page[..30];
    let refinement_segment = segment(2, 42, 1, &refinement);
    let late_profile = profile(3, 1, &[1, 5]);
    let end_page = segment(4, 49, 1, &[]);
    let end_file = segment(5, 51, 0, &[]);
    let mut random = sequential_file()[..13].to_vec();
    random[8] = 0;
    for entry in [
        &global,
        page_info,
        &refinement_segment,
        &late_profile,
        &end_page,
        &end_file,
    ] {
        random.extend_from_slice(&entry[..11]);
    }
    for entry in [&global, page_info, &refinement_segment, &late_profile] {
        random.extend_from_slice(&entry[11..]);
    }
    assert!(decode_file(&random, DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("profile forbids refinement"));
}

#[test]
fn refinement_template_zero_uses_two_adaptive_pixels_and_respects_profiles() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, decode_file, DecodeLimits};

    fn segment(number: u32, kind: u8, page: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[kind, 0, page]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }
    fn profile(number: u32, page: u8, ids: &[u32]) -> Vec<u8> {
        let mut body = (ids.len() as u32).to_be_bytes().to_vec();
        for id in ids {
            body.extend_from_slice(&id.to_be_bytes());
        }
        segment(number, 52, page, &body)
    }

    let mut page = blank_page(1, 1);
    page[27] = 0x26;
    let end = page.split_off(page.len() - 11);
    let mut refinement = Vec::new();
    for value in [1u32, 1, 0, 0] {
        refinement.extend_from_slice(&value.to_be_bytes());
    }
    refinement.extend_from_slice(&[4, 0, 0xff, 0xff, 0, 0, 0xff, 0xac]);
    page.extend(segment(2, 42, 1, &refinement));
    page.extend_from_slice(&end);

    for permitted in [1, 2] {
        let decoded = decode_embedded(&page, &profile(0, 0, &[permitted]), DecodeLimits::default())
            .unwrap_or_else(|error| {
                panic!("profile {permitted} allows template-0 refinement: {error}")
            });
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel { data: vec![0x80] }
        );
    }
    for restricted in [3, 4, 6] {
        let error = decode_embedded(
            &page,
            &profile(0, 0, &[restricted]),
            DecodeLimits::default(),
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("profile requires 10-pixel refinement template"),
            "profile {restricted}: {error}"
        );

        let mut late = page[..page.len() - 11].to_vec();
        late.extend(profile(3, 1, &[1, restricted]));
        late.extend_from_slice(&end);
        let error =
            decode_embedded(&late, &profile(0, 0, &[1]), DecodeLimits::default()).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("profile requires 10-pixel refinement template"),
            "late profile {restricted}: {error}"
        );
    }

    let global = profile(0, 0, &[1]);
    let page_info = &page[..30];
    let refinement_segment = segment(2, 42, 1, &refinement);
    let late_profile = profile(3, 1, &[1, 3]);
    let end_page = segment(4, 49, 1, &[]);
    let end_file = segment(5, 51, 0, &[]);
    let mut random = sequential_file()[..13].to_vec();
    random[8] = 0;
    for entry in [
        &global,
        page_info,
        &refinement_segment,
        &late_profile,
        &end_page,
        &end_file,
    ] {
        random.extend_from_slice(&entry[..11]);
    }
    for entry in [&global, page_info, &refinement_segment, &late_profile] {
        random.extend_from_slice(&entry[11..]);
    }
    assert!(decode_file(&random, DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("profile requires 10-pixel refinement template"));
}

#[test]
fn profile_three_rejects_thirteen_pixel_text_refinement_before_numerical_coding() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/refinement-wide-template-1-globals.jb2");
    let page_ten = include_bytes!("fixtures/issue882/refinement-wide-template-1-page.jb2");
    let page_thirteen = include_bytes!("fixtures/issue882/refinement-wide-template-0-page.jb2");
    let expected_ten = include_bytes!("fixtures/issue882/refinement-wide-template-1-samples.bin");
    let expected_thirteen =
        include_bytes!("fixtures/issue882/refinement-wide-template-0-samples.bin");
    let mut profile = 0u32.to_be_bytes().to_vec();
    profile.extend_from_slice(&[52, 0, 0]);
    profile.extend_from_slice(&12u32.to_be_bytes());
    profile.extend_from_slice(&2u32.to_be_bytes());
    profile.extend_from_slice(&1u32.to_be_bytes());
    profile.extend_from_slice(&3u32.to_be_bytes());
    let mut profiled_globals = profile;
    profiled_globals.extend_from_slice(globals);

    for (page, expected) in [
        (page_ten.as_slice(), expected_ten.as_slice()),
        (page_thirteen.as_slice(), expected_thirteen.as_slice()),
    ] {
        let decoded = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
        let native: Vec<_> = expected.iter().map(|byte| byte ^ 255).collect();
        assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (12, 12));
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel { data: native }
        );
    }

    let error = decode_embedded(page_thirteen, &profiled_globals, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile requires 10-pixel refinement template"),
        "{error}"
    );
    let error = decode_embedded(page_ten, &profiled_globals, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile requires arithmetic numerical data"),
        "{error}"
    );
}

#[test]
fn profile_three_decodes_arithmetic_template_one_refined_text() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let page = include_bytes!("fixtures/issue882/arithmetic-template1-refined-text-page.jb2");
    let expected =
        include_bytes!("fixtures/issue882/arithmetic-template1-refined-text-samples.bin");
    let mut profile = 0u32.to_be_bytes().to_vec();
    profile.extend_from_slice(&[52, 0, 0]);
    profile.extend_from_slice(&12u32.to_be_bytes());
    profile.extend_from_slice(&2u32.to_be_bytes());
    profile.extend_from_slice(&1u32.to_be_bytes());
    profile.extend_from_slice(&3u32.to_be_bytes());
    profile.extend_from_slice(globals);

    let original = include_bytes!("fixtures/issue882/annex-h-refinement-page.jb2");
    assert!(decode_embedded(original, globals, DecodeLimits::default()).is_ok());
    let baseline = decode_embedded(page, globals, DecodeLimits::default());
    assert!(baseline.is_ok(), "baseline: {baseline:?}");
    let decoded = decode_embedded(page, &profile, DecodeLimits::default()).unwrap();
    let native: Vec<_> = expected.iter().map(|byte| byte ^ 255).collect();
    assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (37, 8));
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel { data: native }
    );
}

#[test]
fn profile_three_decodes_transposed_arithmetic_refined_text() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    let page =
        include_bytes!("fixtures/issue882/arithmetic-template1-refined-text-transposed-page.jb2");
    let samples = include_bytes!(
        "fixtures/issue882/arithmetic-template1-refined-text-transposed-samples.bin"
    );
    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let mut profile = 0u32.to_be_bytes().to_vec();
    profile.extend_from_slice(&[52, 0, 0]);
    profile.extend_from_slice(&12u32.to_be_bytes());
    profile.extend_from_slice(&2u32.to_be_bytes());
    profile.extend_from_slice(&1u32.to_be_bytes());
    profile.extend_from_slice(&3u32.to_be_bytes());
    profile.extend_from_slice(globals);
    let expected: Vec<_> = samples.iter().map(|byte| byte ^ 255).collect();
    let decoded = decode_embedded(page, &profile, DecodeLimits::default()).unwrap();
    assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (37, 37));
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel { data: expected }
    );
}

#[test]
fn profile_three_decodes_refined_text_reference_corner_zero() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    let page =
        include_bytes!("fixtures/issue882/arithmetic-template1-refined-text-corner0-page.jb2");
    let samples =
        include_bytes!("fixtures/issue882/arithmetic-template1-refined-text-corner0-samples.bin");
    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let mut profile = 0u32.to_be_bytes().to_vec();
    profile.extend_from_slice(&[52, 0, 0]);
    profile.extend_from_slice(&12u32.to_be_bytes());
    profile.extend_from_slice(&2u32.to_be_bytes());
    profile.extend_from_slice(&1u32.to_be_bytes());
    profile.extend_from_slice(&3u32.to_be_bytes());
    profile.extend_from_slice(globals);
    let expected: Vec<_> = samples.iter().map(|byte| byte ^ 255).collect();
    let decoded = decode_embedded(page, &profile, DecodeLimits::default()).unwrap();
    assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (37, 8));
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel { data: expected }
    );
}

#[test]
fn text_without_refinement_rejects_nonzero_refinement_template() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/huffman-refined-symbol-globals.jb2");
    let mut page = include_bytes!("fixtures/issue882/huffman-refined-symbol-page.jb2").to_vec();
    assert!(decode_embedded(&page, globals, DecodeLimits::default()).is_ok());
    let text_header = page
        .windows(8)
        .position(|bytes| bytes == [0, 0, 0, 18, 7, 0x20, 17, 3])
        .unwrap();
    let flags = text_header + 12 + 17;
    assert_eq!(page[flags..flags + 2], [0, 0x11]);
    page[flags] = 0x80; // SBRTEMPLATE=1 with SBREFINE=0.
    let error = decode_embedded(&page, globals, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("text refinement template requires SBREFINE"),
        "{error}"
    );
}

#[test]
fn huffman_dictionary_without_aggregation_rejects_unused_flag_fields() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/huffman-export-first-globals.jb2");
    let page = include_bytes!("fixtures/issue882/huffman-export-first-page.jb2");
    assert!(decode_embedded(page, globals, DecodeLimits::default()).is_ok());
    let header = page
        .windows(9)
        .position(|bytes| bytes == [0, 0, 0, 17, 0, 0x41, 0, 2, 3])
        .unwrap();
    let flags = header + 13;
    assert_eq!(page[flags..flags + 2], [0, 1]);

    for (high, low, expected) in [
        (0, 0x81, "aggregation table requires refinement"),
        (
            1,
            1,
            "Huffman dictionaries without refinement cannot retain bitmap contexts",
        ),
        (0, 9, "reserved Huffman selector"),
    ] {
        let mut invalid = page.to_vec();
        invalid[flags] = high;
        invalid[flags + 1] = low;
        let error = decode_embedded(&invalid, globals, DecodeLimits::default())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(expected),
            "flags {high:02x}{low:02x}: {error}"
        );
    }
}

#[test]
fn profiles_enforce_generic_coding_even_when_page_profile_is_late() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, decode_file, DecodeLimits};

    fn segment(number: u32, kind: u8, page: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[kind, 0, page]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }
    fn profile(number: u32, page: u8, ids: &[u32]) -> Vec<u8> {
        let mut body = (ids.len() as u32).to_be_bytes().to_vec();
        for id in ids {
            body.extend_from_slice(&id.to_be_bytes());
        }
        segment(number, 52, page, &body)
    }

    let mut page = blank_page(1, 1);
    let end = page.split_off(page.len() - 11);
    let mut region = Vec::new();
    for value in [1u32, 1, 0, 0] {
        region.extend_from_slice(&value.to_be_bytes());
    }
    region.extend_from_slice(&[0, 1, 0x80]); // MMR, one white row.
    let generic = segment(2, 38, 1, &region);
    page.extend_from_slice(&generic);
    page.extend_from_slice(&end);
    let unrestricted = decode_embedded(&page, &profile(0, 0, &[1]), DecodeLimits::default());
    assert!(unrestricted.is_ok(), "{unrestricted:?}");
    for permitted in [4, 5] {
        assert!(
            decode_embedded(&page, &profile(0, 0, &[permitted]), DecodeLimits::default()).is_ok()
        );
    }
    for restricted in [2, 3, 6, 8] {
        let error = decode_embedded(
            &page,
            &profile(0, 0, &[restricted]),
            DecodeLimits::default(),
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("profile forbids generic coding"),
            "profile {restricted}: {error}"
        );
        let mut late = page[..page.len() - 11].to_vec();
        late.extend(profile(3, 1, &[1, restricted]));
        late.extend_from_slice(&end);
        let error = decode_embedded(&late, &profile(0, 0, &[1]), DecodeLimits::default())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("profile forbids generic coding"),
            "late profile {restricted}: {error}"
        );
    }

    let global = profile(0, 0, &[1]);
    let page_info = &page[..30];
    let late_profile = profile(3, 1, &[1, 2]);
    let end_page = segment(4, 49, 1, &[]);
    let end_file = segment(5, 51, 0, &[]);
    let mut random = sequential_file()[..13].to_vec();
    random[8] = 0;
    for entry in [
        &global,
        page_info,
        &generic,
        &late_profile,
        &end_page,
        &end_file,
    ] {
        random.extend_from_slice(&entry[..11]);
    }
    for entry in [&global, page_info, &generic, &late_profile] {
        random.extend_from_slice(&entry[11..]);
    }
    assert!(decode_file(&random, DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("profile forbids generic coding"));

    let mut arithmetic_region = region[..17].to_vec();
    arithmetic_region.extend_from_slice(&[6, 0xff, 0xff, 0xff, 0xac]);
    let mut arithmetic_page = blank_page(1, 1);
    let arithmetic_end = arithmetic_page.split_off(arithmetic_page.len() - 11);
    arithmetic_page.extend(segment(2, 38, 1, &arithmetic_region));
    arithmetic_page.extend_from_slice(&arithmetic_end);
    for permitted in [1, 2, 3] {
        assert!(
            decode_embedded(
                &arithmetic_page,
                &profile(0, 0, &[permitted]),
                DecodeLimits::default()
            )
            .is_ok(),
            "profile {permitted} allows a 10-pixel arithmetic template"
        );
    }
    for restricted in [4, 5, 7, 8] {
        let error = decode_embedded(
            &arithmetic_page,
            &profile(0, 0, &[restricted]),
            DecodeLimits::default(),
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("profile forbids generic coding"),
            "profile {restricted}: {error}"
        );
    }

    let mut sixteen_pixel_region = region[..17].to_vec();
    sixteen_pixel_region.push(0); // Arithmetic, 16-pixel template, four AT pixels.
    for _ in 0..4 {
        sixteen_pixel_region.extend_from_slice(&[0xff, 0xff]);
    }
    sixteen_pixel_region.extend_from_slice(&[0xff, 0xac]);
    let mut sixteen_pixel_page = blank_page(1, 1);
    let sixteen_pixel_end = sixteen_pixel_page.split_off(sixteen_pixel_page.len() - 11);
    sixteen_pixel_page.extend(segment(2, 38, 1, &sixteen_pixel_region));
    sixteen_pixel_page.extend_from_slice(&sixteen_pixel_end);
    for permitted in [1, 2] {
        assert!(decode_embedded(
            &sixteen_pixel_page,
            &profile(0, 0, &[permitted]),
            DecodeLimits::default()
        )
        .is_ok());
    }
    for restricted in [3, 6, 8] {
        let error = decode_embedded(
            &sixteen_pixel_page,
            &profile(0, 0, &[restricted]),
            DecodeLimits::default(),
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("profile forbids generic coding"),
            "profile {restricted}: {error}"
        );
    }

    let mut extended_region = region[..17].to_vec();
    extended_region.push(16); // Arithmetic, 16-pixel extended template, twelve AT pixels.
    for _ in 0..12 {
        extended_region.extend_from_slice(&[0xff, 0xff]);
    }
    extended_region.extend_from_slice(&[0xff, 0xac]);
    let mut extended_page = blank_page(1, 1);
    let extended_end = extended_page.split_off(extended_page.len() - 11);
    extended_page.extend(segment(2, 38, 1, &extended_region));
    extended_page.extend_from_slice(&extended_end);
    assert!(decode_embedded(
        &extended_page,
        &profile(0, 0, &[1]),
        DecodeLimits::default()
    )
    .is_ok());
    let error = decode_embedded(
        &extended_page,
        &profile(0, 0, &[2]),
        DecodeLimits::default(),
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("profile forbids generic coding"),
        "profile 2: {error}"
    );
}

#[test]
fn profiles_reject_incompatible_halftone_and_pattern_coding_even_when_late() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, decode_file, DecodeLimits};

    fn profile(number: u32, page: u8, ids: &[u32]) -> Vec<u8> {
        let mut body = (ids.len() as u32).to_be_bytes().to_vec();
        for id in ids {
            body.extend_from_slice(&id.to_be_bytes());
        }
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[52, 0, page]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(&body);
        bytes
    }

    let mut source =
        include_bytes!("fixtures/issue882/arithmetic-halftone-skip-three-patterns-page.jb2")
            .to_vec();
    assert_eq!(source[83], 8); // HSKIP=1 in the halftone header.
    for (offset, number) in [(0, 1u32), (30, 2), (54, 3), (106, 4)] {
        source[offset..offset + 4].copy_from_slice(&number.to_be_bytes());
    }
    source[60] = 2; // Halftone now refers to pattern dictionary 2.
    assert!(decode_embedded(&source, &profile(0, 0, &[1]), DecodeLimits::default()).is_ok());
    for restricted in 2..=8 {
        let expected = if restricted == 8 {
            "profile requires generic-only coding"
        } else {
            "profile forbids generic coding"
        };
        let error = decode_embedded(
            &source,
            &profile(0, 0, &[restricted]),
            DecodeLimits::default(),
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains(expected), "profile {restricted}: {error}");

        let mut late = source[..source.len() - 11].to_vec();
        late.extend(profile(4, 1, &[1, restricted]));
        let mut end = source[source.len() - 11..].to_vec();
        end[..4].copy_from_slice(&5u32.to_be_bytes());
        late.extend(end);
        let error = decode_embedded(&late, &profile(0, 0, &[1]), DecodeLimits::default())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(expected),
            "late profile {restricted}: {error}"
        );
    }

    let global = profile(0, 0, &[1]);
    let late_profile = profile(4, 1, &[1, 3]);
    let mut end = source[106..].to_vec();
    end[..4].copy_from_slice(&5u32.to_be_bytes());
    let eof = [0, 0, 0, 6, 51, 0, 0, 0, 0, 0, 0];
    let mut random = sequential_file()[..13].to_vec();
    random[8] = 0;
    for header in [
        &global[..11],
        &source[..11],
        &source[30..41],
        &source[54..66],
        &late_profile[..11],
        &end[..],
        &eof[..],
    ] {
        random.extend_from_slice(header);
    }
    for body in [
        &global[11..],
        &source[11..30],
        &source[41..54],
        &source[66..106],
        &late_profile[11..],
    ] {
        random.extend_from_slice(body);
    }
    assert!(decode_file(&random, DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("profile forbids generic coding"));
}

#[test]
fn profile_three_rejects_skip_with_compatible_arithmetic_patterns_and_planes() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, decode_file, DecodeLimits};

    fn segment(number: u32, kind: u8, page: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[kind, 0, page]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }
    fn profile(number: u32, page: u8, ids: &[u32]) -> Vec<u8> {
        let mut body = (ids.len() as u32).to_be_bytes().to_vec();
        for id in ids {
            body.extend_from_slice(&id.to_be_bytes());
        }
        segment(number, 52, page, &body)
    }

    let base = include_bytes!("fixtures/issue882/arithmetic-halftone-skip-mixed-page.jb2");
    let mut page_info = base[..30].to_vec();
    page_info[..4].copy_from_slice(&1u32.to_be_bytes());
    let mut pattern = segment(2, 16, 1, &[2, 1, 1, 0, 0, 0, 1, 0xff, 0xac]);
    pattern[5] = 1; // Retain for the referred halftone segment.
    let mut halftone = base[52..104].to_vec();
    halftone[..4].copy_from_slice(&3u32.to_be_bytes());
    halftone[6] = 2;
    halftone[29] = 0x0a; // HSKIP=1, arithmetic 13-pixel template.
    let end = segment(4, 49, 1, &[]);
    let mut page = page_info;
    page.extend(pattern);
    page.extend(halftone);
    page.extend_from_slice(&end);
    let unrestricted = decode_embedded(&page, &profile(0, 0, &[1]), DecodeLimits::default());
    assert!(unrestricted.is_ok(), "{unrestricted:?}");
    let error = decode_embedded(&page, &profile(0, 0, &[3]), DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(error.contains("profile forbids halftone skip"), "{error}");

    let mut late = page[..page.len() - 11].to_vec();
    late.extend(profile(4, 1, &[1, 3]));
    late.extend(segment(5, 49, 1, &[]));
    let error = decode_embedded(&late, &profile(0, 0, &[1]), DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(error.contains("profile forbids halftone skip"), "{error}");

    let global = profile(0, 0, &[1]);
    let page_profile = profile(4, 1, &[1, 3]);
    let final_end = segment(5, 49, 1, &[]);
    let eof = segment(6, 51, 0, &[]);
    let mut random = sequential_file()[..13].to_vec();
    random[8] = 0;
    for header in [
        &global[..11],
        &page[..11],
        &page[30..41],
        &page[50..62],
        &page_profile[..11],
        &final_end[..11],
        &eof[..11],
    ] {
        random.extend_from_slice(header);
    }
    for body in [
        &global[11..],
        &page[11..30],
        &page[41..50],
        &page[62..102],
        &page_profile[11..],
    ] {
        random.extend_from_slice(body);
    }
    let error = decode_file(&random, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(error.contains("profile forbids halftone skip"), "{error}");
}

#[test]
fn profile_eight_rejects_nongeneric_segments_without_halftone_skip() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    fn profile(number: u32, page: u8, ids: &[u32]) -> Vec<u8> {
        let mut body = (ids.len() as u32).to_be_bytes().to_vec();
        for id in ids {
            body.extend_from_slice(&id.to_be_bytes());
        }
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[52, 0, page]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(&body);
        bytes
    }

    let mut source =
        include_bytes!("fixtures/issue882/mmr-halftone-single-pattern-grid-page.jb2").to_vec();
    assert_eq!(source[81] & 8, 0); // No HSKIP in this region.
    for (offset, number) in [(0, 1u32), (30, 2), (52, 3), (102, 4)] {
        source[offset..offset + 4].copy_from_slice(&number.to_be_bytes());
    }
    source[58] = 2; // Halftone refers to pattern dictionary 2.
    assert!(decode_embedded(&source, &profile(0, 0, &[1]), DecodeLimits::default()).is_ok());
    for permitted in [4, 5] {
        assert!(decode_embedded(
            &source,
            &profile(0, 0, &[permitted]),
            DecodeLimits::default()
        )
        .is_ok());
    }
    let error = decode_embedded(&source, &profile(0, 0, &[8]), DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile requires generic-only coding"),
        "{error}"
    );

    let mut late = source[..source.len() - 11].to_vec();
    late.extend(profile(4, 1, &[1, 8]));
    let mut end = source[source.len() - 11..].to_vec();
    end[..4].copy_from_slice(&5u32.to_be_bytes());
    late.extend(end);
    let error = decode_embedded(&late, &profile(0, 0, &[1]), DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile requires generic-only coding"),
        "{error}"
    );
}

#[test]
fn low_memory_profiles_require_two_actual_stripes() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    fn segment(number: u32, kind: u8, page: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[kind, 0, page]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }
    fn profile(number: u32, page: u8, ids: &[u32]) -> Vec<u8> {
        let mut body = (ids.len() as u32).to_be_bytes().to_vec();
        for id in ids {
            body.extend_from_slice(&id.to_be_bytes());
        }
        segment(number, 52, page, &body)
    }

    let mut known = blank_page(1, 2);
    known[28..30].copy_from_slice(&0x8001u16.to_be_bytes());
    let end = known.split_off(known.len() - 11);
    let mut one_boundary = known.clone();
    one_boundary.extend(segment(2, 50, 1, &0u32.to_be_bytes()));
    one_boundary.extend_from_slice(&end);
    let mut one_stripe = known.clone();
    one_stripe.extend_from_slice(&end);
    for restricted in [6, 7, 8] {
        let globals = profile(0, 0, &[restricted]);
        let error = decode_embedded(&one_stripe, &globals, DecodeLimits::default())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("profile requires at least two stripes"),
            "profile {restricted}: {error}"
        );
        assert!(decode_embedded(&one_boundary, &globals, DecodeLimits::default()).is_ok());

        let mut late = known.clone();
        late.extend(profile(2, 1, &[1, restricted]));
        late.extend_from_slice(&end);
        let error = decode_embedded(&late, &profile(0, 0, &[1]), DecodeLimits::default())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("profile requires at least two stripes"),
            "late profile {restricted}: {error}"
        );
    }
    assert!(decode_embedded(&one_stripe, &profile(0, 0, &[1]), DecodeLimits::default()).is_ok());

    let mut final_boundary = known.clone();
    final_boundary.extend(segment(2, 50, 1, &1u32.to_be_bytes()));
    final_boundary.extend_from_slice(&end);
    let error = decode_embedded(
        &final_boundary,
        &profile(0, 0, &[6]),
        DecodeLimits::default(),
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("profile requires at least two stripes"),
        "{error}"
    );

    let mut unknown = known.clone();
    unknown[15..19].copy_from_slice(&u32::MAX.to_be_bytes());
    unknown.extend(segment(2, 50, 1, &1u32.to_be_bytes()));
    unknown.extend_from_slice(&end);
    let error = decode_embedded(&unknown, &profile(0, 0, &[6]), DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile requires at least two stripes"),
        "{error}"
    );
    let mut two_boundaries = known.clone();
    two_boundaries[15..19].copy_from_slice(&u32::MAX.to_be_bytes());
    two_boundaries.extend(segment(2, 50, 1, &0u32.to_be_bytes()));
    two_boundaries.extend(segment(3, 50, 1, &1u32.to_be_bytes()));
    two_boundaries.extend_from_slice(&end);
    assert!(decode_embedded(
        &two_boundaries,
        &profile(0, 0, &[6]),
        DecodeLimits::default()
    )
    .is_ok());
}

#[test]
fn low_memory_profiles_reject_intermediate_regions_before_and_after_declaration() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, decode_file, DecodeLimits};

    fn segment(number: u32, kind: u8, page: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[kind, 0, page]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }
    fn profile(number: u32, page: u8, ids: &[u32]) -> Vec<u8> {
        let mut body = (ids.len() as u32).to_be_bytes().to_vec();
        for id in ids {
            body.extend_from_slice(&id.to_be_bytes());
        }
        segment(number, 52, page, &body)
    }

    let mut source = include_bytes!("fixtures/issue882/jbig2-auxiliary-generic-page.jb2").to_vec();
    for (offset, number) in [(0, 1u32), (30, 2), (60, 3)] {
        source[offset..offset + 4].copy_from_slice(&number.to_be_bytes());
    }
    source[66] = 2; // Refinement now refers to intermediate generic region 2.
    source.extend(segment(4, 49, 1, &[]));
    assert!(decode_embedded(&source, &profile(0, 0, &[1]), DecodeLimits::default()).is_ok());
    for restricted in [6, 7] {
        let error = decode_embedded(
            &source,
            &profile(0, 0, &[restricted]),
            DecodeLimits::default(),
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("profile requires immediate regions"),
            "profile {restricted}: {error}"
        );
    }

    let mut late = source[..source.len() - 11].to_vec();
    late.extend(profile(4, 1, &[1, 6]));
    late.extend(segment(5, 49, 1, &[]));
    let error = decode_embedded(&late, &profile(0, 0, &[1]), DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile requires immediate regions"),
        "{error}"
    );

    let global = profile(0, 0, &[1]);
    let page_profile = profile(4, 1, &[1, 6]);
    let end = segment(5, 49, 1, &[]);
    let eof = segment(6, 51, 0, &[]);
    let mut random = sequential_file()[..13].to_vec();
    random[8] = 0;
    for header in [
        &global[..11],
        &source[..11],
        &source[30..41],
        &source[60..72],
        &page_profile[..11],
        &end[..11],
        &eof[..11],
    ] {
        random.extend_from_slice(header);
    }
    for body in [
        &global[11..],
        &source[11..30],
        &source[41..60],
        &source[72..92],
        &page_profile[11..],
    ] {
        random.extend_from_slice(body);
    }
    let error = decode_file(&random, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile requires immediate regions"),
        "{error}"
    );
}

#[test]
fn low_memory_profile_separates_text_from_generic_regions_by_stripe() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    fn segment(number: u32, kind: u8, page: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[kind, 0, page]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }
    fn profile(id: u32) -> Vec<u8> {
        segment(
            0,
            52,
            0,
            &[
                0,
                0,
                0,
                1,
                (id >> 24) as u8,
                (id >> 16) as u8,
                (id >> 8) as u8,
                id as u8,
            ],
        )
    }

    let base = include_bytes!("fixtures/issue882/custom-text-page.jb2");
    let mut page_info = base[..30].to_vec();
    page_info[15..19].copy_from_slice(&2u32.to_be_bytes());
    page_info[28..30].copy_from_slice(&0x8001u16.to_be_bytes());
    let text = &base[30..89];
    let end = &base[89..];
    let mut generic = Vec::new();
    for value in [1u32, 1, 0, 0] {
        generic.extend_from_slice(&value.to_be_bytes());
    }
    generic.extend_from_slice(&[0, 1, 0x80]); // MMR generic, one white row.
    let mut globals = profile(7);
    globals.extend_from_slice(include_bytes!("fixtures/issue882/custom-text-globals.jb2"));

    let mut mixed = page_info.clone();
    mixed.extend_from_slice(text);
    mixed.extend(segment(7, 38, 1, &generic));
    mixed.extend(segment(8, 50, 1, &0u32.to_be_bytes()));
    mixed.extend_from_slice(end);
    let mut unrestricted_globals = profile(1);
    unrestricted_globals
        .extend_from_slice(include_bytes!("fixtures/issue882/custom-text-globals.jb2"));
    assert!(decode_embedded(&mixed, &unrestricted_globals, DecodeLimits::default()).is_ok());
    let error = decode_embedded(&mixed, &globals, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile forbids text with generic or halftone in one stripe"),
        "{error}"
    );

    let late_profile_body = [0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 7];
    let mut late_mixed = mixed[..mixed.len() - 11].to_vec();
    late_mixed.extend(segment(9, 52, 1, &late_profile_body));
    late_mixed.extend_from_slice(end);
    let error = decode_embedded(&late_mixed, &unrestricted_globals, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile forbids text with generic or halftone in one stripe"),
        "{error}"
    );

    let mut separate = page_info;
    separate.extend_from_slice(text);
    separate.extend(segment(7, 50, 1, &0u32.to_be_bytes()));
    generic[8..12].copy_from_slice(&1u32.to_be_bytes()); // Y = 1, second stripe.
    separate.extend(segment(8, 38, 1, &generic));
    separate.extend_from_slice(end);
    assert!(decode_embedded(&separate, &globals, DecodeLimits::default()).is_ok());
    let mut late_separate = separate[..separate.len() - 11].to_vec();
    late_separate.extend(segment(9, 52, 1, &late_profile_body));
    late_separate.extend_from_slice(end);
    assert!(decode_embedded(
        &late_separate,
        &unrestricted_globals,
        DecodeLimits::default()
    )
    .is_ok());
}

#[test]
fn low_memory_profile_separates_text_from_halftone_regions_by_stripe() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    fn segment(number: u32, kind: u8, page: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[kind, 0, page]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }
    let profile = segment(0, 52, 0, &[0, 0, 0, 1, 0, 0, 0, 7]);
    let mut globals = profile;
    globals.extend_from_slice(include_bytes!("fixtures/issue882/custom-text-globals.jb2"));
    let text_page = include_bytes!("fixtures/issue882/custom-text-page.jb2");
    let mut page_info = text_page[..30].to_vec();
    page_info[11..15].copy_from_slice(&4u32.to_be_bytes());
    page_info[15..19].copy_from_slice(&2u32.to_be_bytes());
    page_info[28..30].copy_from_slice(&0x8001u16.to_be_bytes());
    let text = &text_page[30..89];
    let end = &text_page[89..];
    let halftone_page =
        include_bytes!("fixtures/issue882/mmr-halftone-single-pattern-grid-page.jb2");
    let mut pattern = halftone_page[30..52].to_vec();
    pattern[..4].copy_from_slice(&7u32.to_be_bytes());
    let mut halftone = halftone_page[52..102].to_vec();
    halftone[..4].copy_from_slice(&8u32.to_be_bytes());
    halftone[6] = 7;

    let mut mixed = page_info.clone();
    mixed.extend_from_slice(text);
    mixed.extend_from_slice(&pattern);
    mixed.extend_from_slice(&halftone);
    mixed.extend(segment(9, 50, 1, &0u32.to_be_bytes()));
    mixed.extend_from_slice(end);
    let error = decode_embedded(&mixed, &globals, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile forbids text with generic or halftone in one stripe"),
        "{error}"
    );

    let mut separate = page_info;
    separate.extend_from_slice(text);
    separate.extend(segment(7, 50, 1, &0u32.to_be_bytes()));
    pattern[..4].copy_from_slice(&8u32.to_be_bytes());
    halftone[..4].copy_from_slice(&9u32.to_be_bytes());
    halftone[6] = 8;
    halftone[24..28].copy_from_slice(&1u32.to_be_bytes()); // Region Y = 1.
    separate.extend_from_slice(&pattern);
    separate.extend_from_slice(&halftone);
    separate.extend_from_slice(end);
    let separated = decode_embedded(&separate, &globals, DecodeLimits::default());
    assert!(separated.is_ok(), "{separated:?}");
}

#[test]
fn profiles_enforce_symbol_and_text_numerical_coding() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    fn segment(number: u32, kind: u8, page: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[kind, 0, page]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }
    fn profile(number: u32, page: u8, ids: &[u32]) -> Vec<u8> {
        let mut body = (ids.len() as u32).to_be_bytes().to_vec();
        for id in ids {
            body.extend_from_slice(&id.to_be_bytes());
        }
        segment(number, 52, page, &body)
    }

    let huffman_page = include_bytes!("fixtures/issue882/custom-text-page.jb2");
    let huffman_globals = include_bytes!("fixtures/issue882/custom-text-globals.jb2");
    let mut unrestricted = profile(0, 0, &[1]);
    unrestricted.extend_from_slice(huffman_globals);
    assert!(decode_embedded(huffman_page, &unrestricted, DecodeLimits::default()).is_ok());
    for permitted in [4, 5] {
        let mut huffman_only = profile(0, 0, &[permitted]);
        huffman_only.extend_from_slice(huffman_globals);
        assert!(decode_embedded(huffman_page, &huffman_only, DecodeLimits::default()).is_ok());
    }
    let mut arithmetic_only = profile(0, 0, &[2]);
    arithmetic_only.extend_from_slice(huffman_globals);
    let error = decode_embedded(huffman_page, &arithmetic_only, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile requires arithmetic numerical data"),
        "{error}"
    );

    let mut late_text = huffman_page[..huffman_page.len() - 11].to_vec();
    late_text.extend(profile(7, 1, &[1, 2]));
    late_text.extend_from_slice(&huffman_page[huffman_page.len() - 11..]);
    let error = decode_embedded(&late_text, &unrestricted, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile requires arithmetic numerical data"),
        "{error}"
    );

    let arithmetic_page = include_bytes!("fixtures/issue882/context-reuse-page.jb2");
    let arithmetic_globals = include_bytes!("fixtures/issue882/context-reuse-globals.jb2");
    let mut unrestricted_arithmetic = profile(0, 0, &[1]);
    unrestricted_arithmetic.extend_from_slice(arithmetic_globals);
    assert!(decode_embedded(
        arithmetic_page,
        &unrestricted_arithmetic,
        DecodeLimits::default()
    )
    .is_ok());
    let mut arithmetic_only_globals = profile(0, 0, &[2]);
    arithmetic_only_globals.extend_from_slice(arithmetic_globals);
    let mut blank = blank_page(1, 1);
    blank[..4].copy_from_slice(&3u32.to_be_bytes());
    assert!(decode_embedded(&blank, &arithmetic_only_globals, DecodeLimits::default()).is_ok());
    let mut huffman_only = profile(0, 0, &[4]);
    huffman_only.extend_from_slice(arithmetic_globals);
    let error = decode_embedded(arithmetic_page, &huffman_only, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile requires Huffman numerical data"),
        "{error}"
    );
}

#[test]
fn low_memory_profiles_require_one_instance_per_refined_symbol() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    fn segment(number: u32, kind: u8, page: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[kind, 0, page]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }
    fn profile(number: u32, page: u8, ids: &[u32]) -> Vec<u8> {
        let mut body = (ids.len() as u32).to_be_bytes().to_vec();
        for id in ids {
            body.extend_from_slice(&id.to_be_bytes());
        }
        segment(number, 52, page, &body)
    }
    fn two_stripes(source: &[u8]) -> Vec<u8> {
        let mut page = source.to_vec();
        page[15..19].copy_from_slice(&7u32.to_be_bytes());
        page[28..30].copy_from_slice(&0x8006u16.to_be_bytes());
        let end = page.split_off(page.len() - 11);
        page.extend(segment(19, 50, 3, &5u32.to_be_bytes()));
        page.extend_from_slice(&end);
        page
    }
    fn early_profile(mut page: Vec<u8>) -> Vec<u8> {
        let dict_length = u32::from_be_bytes(page[38..42].try_into().unwrap()) as usize;
        let text_start = 30 + 12 + dict_length;
        let stripe_start = page.len() - 26;
        page[30..34].copy_from_slice(&18u32.to_be_bytes());
        page[text_start..text_start + 4].copy_from_slice(&19u32.to_be_bytes());
        page[text_start + 6] = 18; // Text now refers to page dictionary 18.
        page[stripe_start..stripe_start + 4].copy_from_slice(&20u32.to_be_bytes());
        let mut with_profile = page[..30].to_vec();
        with_profile.extend(profile(17, 3, &[1, 7]));
        with_profile.extend_from_slice(&page[30..]);
        with_profile
    }

    let base_globals = include_bytes!("fixtures/issue882/huffman-aggregate-symbol-globals.jb2");
    let aggregate_page = two_stripes(include_bytes!(
        "fixtures/issue882/huffman-aggregate-symbol-page.jb2"
    ));
    let refined_page = two_stripes(include_bytes!(
        "fixtures/issue882/huffman-refined-symbol-page.jb2"
    ));
    let mut unrestricted = profile(0, 0, &[1]);
    unrestricted.extend_from_slice(base_globals);
    assert!(decode_embedded(&aggregate_page, &unrestricted, DecodeLimits::default()).is_ok());
    let active_aggregate = early_profile(aggregate_page.clone());
    let error = decode_embedded(&active_aggregate, &unrestricted, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile requires one refinement instance"),
        "{error}"
    );
    let active_refined = early_profile(refined_page.clone());
    assert!(decode_embedded(&active_refined, &unrestricted, DecodeLimits::default()).is_ok());
    let mut late = aggregate_page[..aggregate_page.len() - 11].to_vec();
    late.extend(profile(20, 3, &[1, 7]));
    late.extend_from_slice(&aggregate_page[aggregate_page.len() - 11..]);
    let error = decode_embedded(&late, &unrestricted, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile requires one refinement instance"),
        "{error}"
    );
    let mut late_refined = refined_page[..refined_page.len() - 11].to_vec();
    late_refined.extend(profile(20, 3, &[1, 7]));
    late_refined.extend_from_slice(&refined_page[refined_page.len() - 11..]);
    assert!(decode_embedded(&late_refined, &unrestricted, DecodeLimits::default()).is_ok());
}

#[test]
fn annex_h_arithmetic_aggregation_requires_profile_six_refinement_template() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    fn profiles(number: u32, page: u8, ids: &[u32]) -> Vec<u8> {
        let mut body = (ids.len() as u32).to_be_bytes().to_vec();
        for id in ids {
            body.extend_from_slice(&id.to_be_bytes());
        }
        let mut segment = number.to_be_bytes().to_vec();
        segment.extend_from_slice(&[52, 1, page]);
        segment.extend_from_slice(&(body.len() as u32).to_be_bytes());
        segment.extend(body);
        segment
    }

    // T.88 Annex H segment 17 uses arithmetic refinement aggregation: its
    // first new symbol has IAAI=1 and its second has IAAI=2. It uses the
    // 13-pixel refinement template forbidden by profile F.6; profile 1
    // renders the exact same stream.
    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let page = include_bytes!("fixtures/issue882/annex-h-refinement-page.jb2");
    let baseline = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
    let mut unrestricted = profiles(1, 0, &[1]);
    unrestricted.extend_from_slice(globals);
    assert_eq!(
        decode_embedded(page, &unrestricted, DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        baseline.pages[0].pixels
    );

    let mut active = profiles(1, 0, &[6]);
    active.extend_from_slice(globals);
    let error = decode_embedded(page, &active, DecodeLimits::default()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("profile requires 10-pixel refinement template"),
        "{error}"
    );

    let mut late = page[..page.len() - 11].to_vec();
    late.extend(profiles(19, 3, &[1, 6]));
    late.extend_from_slice(&page[page.len() - 11..]);
    let error = decode_embedded(&late, &unrestricted, DecodeLimits::default()).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("profile requires 10-pixel refinement template"),
        "{error}"
    );
}

#[test]
fn arithmetic_multiple_aggregation_with_ten_pixel_template_reaches_profile_six_instance_rule() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    fn profiles(number: u32, page: u8, ids: &[u32]) -> Vec<u8> {
        let mut body = (ids.len() as u32).to_be_bytes().to_vec();
        for id in ids {
            body.extend_from_slice(&id.to_be_bytes());
        }
        let mut segment = number.to_be_bytes().to_vec();
        segment.extend_from_slice(&[52, 1, page]);
        segment.extend_from_slice(&(body.len() as u32).to_be_bytes());
        segment.extend(body);
        segment
    }

    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let page =
        include_bytes!("fixtures/issue882/arithmetic-profile6-multiple-aggregation-page.jb2");
    let expected =
        include_bytes!("fixtures/issue882/arithmetic-profile6-multiple-aggregation-samples.bin");
    let baseline = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
    assert_eq!(baseline.pages.len(), 1);
    assert_eq!((baseline.pages[0].width, baseline.pages[0].height), (12, 6));
    assert_eq!(
        baseline.pages[0].pixels,
        PagePixels::Bilevel {
            data: expected.to_vec()
        }
    );

    let mut unrestricted = profiles(1, 0, &[1]);
    unrestricted.extend_from_slice(globals);
    assert_eq!(
        decode_embedded(page, &unrestricted, DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        baseline.pages[0].pixels
    );

    let mut restricted = profiles(1, 0, &[6]);
    restricted.extend_from_slice(globals);
    let error = decode_embedded(page, &restricted, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile requires one refinement instance"),
        "{error}"
    );

    let mut late = page[..page.len() - 11].to_vec();
    late.extend(profiles(19, 3, &[1, 6]));
    late.extend_from_slice(&page[page.len() - 11..]);
    let error = decode_embedded(&late, &unrestricted, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile requires one refinement instance"),
        "{error}"
    );
}

#[test]
fn profile_six_accepts_arithmetic_template_one_text_in_two_stripes() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    fn segment(number: u32, kind: u8, page: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[kind, 0, page]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }

    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let original = include_bytes!("fixtures/issue882/arithmetic-template1-refined-text-page.jb2");
    let original_pixels = decode_embedded(original, globals, DecodeLimits::default())
        .unwrap()
        .pages[0]
        .pixels
        .clone();
    let PagePixels::Bilevel {
        data: original_pixels,
    } = original_pixels
    else {
        panic!("expected bilevel text raster");
    };
    assert_eq!(original_pixels.len(), 40);

    let mut page_info = original[..30].to_vec();
    page_info[15..19].copy_from_slice(&9u32.to_be_bytes());
    page_info[28..30].copy_from_slice(&0x8008u16.to_be_bytes());
    let mut text = original[75..124].to_vec();
    text[..4].copy_from_slice(&19u32.to_be_bytes());
    text[24..28].copy_from_slice(&1u32.to_be_bytes()); // Region Y in the second stripe.
    let mut page = page_info;
    page.extend_from_slice(&original[30..75]);
    page.extend(segment(18, 50, 3, &0u32.to_be_bytes()));
    page.extend(text);
    page.extend(segment(20, 50, 3, &8u32.to_be_bytes()));
    page.extend_from_slice(&original[124..]);

    let mut expected = vec![0; 5];
    expected.extend(original_pixels);
    let mut profiles = segment(1, 52, 0, &[0, 0, 0, 1, 0, 0, 0, 6]);
    profiles.extend_from_slice(globals);
    let result = decode_embedded(&page, &profiles, DecodeLimits::default()).unwrap();
    assert_eq!((result.pages[0].width, result.pages[0].height), (37, 9));
    assert_eq!(
        result.pages[0].pixels,
        PagePixels::Bilevel { data: expected }
    );
}

#[test]
fn profile_eight_restricts_extended_generic_at_to_preceding_32_lines() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    fn segment(number: u32, kind: u8, page: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[kind, 0, page]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }
    fn profile(number: u32, page: u8, ids: &[u32]) -> Vec<u8> {
        let mut body = (ids.len() as u32).to_be_bytes().to_vec();
        for id in ids {
            body.extend_from_slice(&id.to_be_bytes());
        }
        segment(number, 52, page, &body)
    }

    let mut page = blank_page(1, 2);
    page[28..30].copy_from_slice(&0x8001u16.to_be_bytes());
    let end = page.split_off(page.len() - 11);
    let mut region = Vec::new();
    for value in [1u32, 1, 0, 0] {
        region.extend_from_slice(&value.to_be_bytes());
    }
    region.extend_from_slice(&[0, 16]); // Arithmetic, 16-pixel extended template.
    for _ in 0..12 {
        region.extend_from_slice(&[0xff, 0xff]);
    }
    region[19] = 0xe1; // First AT pixel at Y=-31, inclusive boundary.
    region.extend_from_slice(&[0xff, 0xac]);
    let mut valid = page.clone();
    valid.extend(segment(2, 38, 1, &region));
    valid.extend(segment(3, 50, 1, &0u32.to_be_bytes()));
    valid.extend_from_slice(&end);
    assert!(decode_embedded(&valid, &profile(0, 0, &[8]), DecodeLimits::default()).is_ok());

    region[19] = 0xe0; // First AT pixel at Y=-32, outside profile 8.
    let mut invalid = page;
    invalid.extend(segment(2, 38, 1, &region));
    invalid.extend(segment(3, 50, 1, &0u32.to_be_bytes()));
    invalid.extend_from_slice(&end);
    assert!(decode_embedded(&invalid, &profile(0, 0, &[1]), DecodeLimits::default()).is_ok());
    let error = decode_embedded(&invalid, &profile(0, 0, &[8]), DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile forbids generic AT location"),
        "{error}"
    );

    let mut late = invalid[..invalid.len() - 11].to_vec();
    late.extend(profile(4, 1, &[1, 8]));
    late.extend_from_slice(&end);
    let error = decode_embedded(&late, &profile(0, 0, &[1]), DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("profile forbids generic AT location"),
        "{error}"
    );
}

#[test]
fn profiles_apply_generic_coding_to_patterns_and_halftone_planes() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    fn segment(number: u32, kind: u8, page: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[kind, 0, page]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }
    fn profile(number: u32, page: u8, ids: &[u32]) -> Vec<u8> {
        let mut body = (ids.len() as u32).to_be_bytes().to_vec();
        for id in ids {
            body.extend_from_slice(&id.to_be_bytes());
        }
        segment(number, 52, page, &body)
    }
    fn renumber(source: &[u8], halftone_offset: usize, end_offset: usize) -> Vec<u8> {
        let mut page = source.to_vec();
        for (offset, number) in [(0, 1u32), (30, 2), (halftone_offset, 3), (end_offset, 4)] {
            page[offset..offset + 4].copy_from_slice(&number.to_be_bytes());
        }
        page[halftone_offset + 6] = 2;
        page
    }

    let mmr = renumber(
        include_bytes!("fixtures/issue882/mmr-halftone-single-pattern-grid-page.jb2"),
        52,
        102,
    );
    assert!(decode_embedded(&mmr, &profile(0, 0, &[1]), DecodeLimits::default()).is_ok());
    assert!(decode_embedded(&mmr, &profile(0, 0, &[4]), DecodeLimits::default()).is_ok());
    let error = decode_embedded(&mmr, &profile(0, 0, &[2]), DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(error.contains("profile forbids generic coding"), "{error}");
    let mut late_mmr = mmr[..mmr.len() - 11].to_vec();
    late_mmr.extend(profile(4, 1, &[1, 2]));
    let mut late_mmr_end = mmr[mmr.len() - 11..].to_vec();
    late_mmr_end[..4].copy_from_slice(&5u32.to_be_bytes());
    late_mmr.extend(late_mmr_end);
    let error = decode_embedded(&late_mmr, &profile(0, 0, &[1]), DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(error.contains("profile forbids generic coding"), "{error}");

    let mut arithmetic_source =
        include_bytes!("fixtures/issue882/arithmetic-halftone-skip-mixed-page.jb2").to_vec();
    arithmetic_source[81] = 0; // Decode both grid cells with arithmetic; no HSKIP.
    let arithmetic = renumber(&arithmetic_source, 52, 104);
    assert!(decode_embedded(&arithmetic, &profile(0, 0, &[1]), DecodeLimits::default()).is_ok());
    let error = decode_embedded(&arithmetic, &profile(0, 0, &[4]), DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(error.contains("profile forbids generic coding"), "{error}");

    let end = &arithmetic[arithmetic.len() - 11..];
    let mut late = arithmetic[..arithmetic.len() - 11].to_vec();
    late.extend(profile(4, 1, &[1, 4]));
    let mut final_end = end.to_vec();
    final_end[..4].copy_from_slice(&5u32.to_be_bytes());
    late.extend(final_end);
    let error = decode_embedded(&late, &profile(0, 0, &[1]), DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(error.contains("profile forbids generic coding"), "{error}");
}

#[test]
fn profiles_apply_generic_template_limits_to_direct_symbol_bitmaps() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    fn segment(number: u32, kind: u8, page: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = number.to_be_bytes().to_vec();
        bytes.extend_from_slice(&[kind, 0, page]);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }
    fn profile(number: u32, page: u8, ids: &[u32]) -> Vec<u8> {
        let mut body = (ids.len() as u32).to_be_bytes().to_vec();
        for id in ids {
            body.extend_from_slice(&id.to_be_bytes());
        }
        segment(number, 52, page, &body)
    }

    let source = include_bytes!("fixtures/issue882/arithmetic-new-symbol-pair-0-page.jb2");
    assert_eq!(&source[41..43], &[0, 0]); // Arithmetic, no refinement, template 0.
    let mut page = source[..65].to_vec(); // Page info and arithmetic symbol dictionary.
    page.extend_from_slice(&source[source.len() - 11..]); // End of page.
    let global = profile(0, 0, &[1]);
    assert!(decode_embedded(&page, &global, DecodeLimits::default()).is_ok());
    assert!(decode_embedded(&page, &profile(0, 0, &[2]), DecodeLimits::default()).is_ok());

    let mut early = page[..30].to_vec();
    early.extend(profile(16, 3, &[1, 3]));
    early.extend_from_slice(&page[30..]);
    let error = decode_embedded(&early, &global, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(error.contains("profile forbids generic coding"), "{error}");

    let mut late = page[..page.len() - 11].to_vec();
    late.extend(profile(18, 3, &[1, 3]));
    late.extend_from_slice(&page[page.len() - 11..]);
    let error = decode_embedded(&late, &global, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(error.contains("profile forbids generic coding"), "{error}");

    let original_body = &source[41..65];
    let mut thirteen_pixel = source[..41].to_vec();
    thirteen_pixel[37..41].copy_from_slice(&18u32.to_be_bytes());
    thirteen_pixel.extend_from_slice(&[0x04, 0x00]); // Arithmetic template 1.
    thirteen_pixel.extend_from_slice(&original_body[2..4]); // One AT pixel.
    thirteen_pixel.extend_from_slice(&original_body[10..]); // Counts and MQ data.
    thirteen_pixel.extend_from_slice(&source[source.len() - 11..]);
    let permitted = decode_embedded(
        &thirteen_pixel,
        &profile(0, 0, &[3]),
        DecodeLimits::default(),
    );
    assert!(permitted.is_ok(), "{permitted:?}");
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

    let mut low = 0;
    let mut high = DecodeLimits::default().max_work;
    while low < high {
        let middle = low + (high - low) / 2;
        match decode_file(
            &file,
            DecodeLimits {
                max_work: middle,
                ..DecodeLimits::default()
            },
        ) {
            Ok(_) => high = middle,
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Work,
                ..
            }) => low = middle + 1,
            Err(error) => panic!("unexpected profile work boundary error: {error}"),
        }
    }
    assert!(high > 4_096);
    assert!(decode_file(
        &file,
        DecodeLimits {
            max_work: high,
            ..DecodeLimits::default()
        }
    )
    .is_ok());
    assert!(matches!(
        decode_file(
            &file,
            DecodeLimits {
                max_work: high - 1,
                ..DecodeLimits::default()
            }
        ),
        Err(DecodeError::ResourceLimit {
            resource: LimitKind::Work,
            ..
        })
    ));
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

    for high in [0x60, 0xa0, 0xe0] {
        for (valid, malformed) in [
            (comment_8bit.as_slice(), b"n\0v\0x\0".as_slice()),
            (
                comment_16bit.as_slice(),
                &[0, b'n', 0, 0, 0, b'v', 0, 0, 0, b'x', 0, 0][..],
            ),
        ] {
            let mut valid = valid.to_vec();
            valid[0] = high;
            let mut flagged = segment(1, 62, 0, &[], &valid);
            flagged.extend_from_slice(&page);
            assert_eq!(
                decode_embedded(&flagged, &[], DecodeLimits::default())
                    .unwrap()
                    .pages
                    .len(),
                1
            );

            let malformed = [vec![high, 0, 0, valid[3]], malformed.to_vec()].concat();
            let mut flagged = segment(1, 62, 0, &[], &malformed);
            flagged.extend_from_slice(&page);
            assert!(matches!(
                decode_embedded(&flagged, &[], DecodeLimits::default()),
                Err(DecodeError::InvalidData(_))
            ));
        }
    }

    for malformed in [
        vec![0x20, 0, 0, 0, b'n', 0],
        vec![0x20, 0, 0, 2, 0, b'n', 0],
    ] {
        let mut malformed_stream = segment(1, 62, 0, &[], &malformed);
        malformed_stream.extend_from_slice(&page);
        let error = decode_embedded(&malformed_stream, &[], DecodeLimits::default()).unwrap_err();
        assert!(
            matches!(error, DecodeError::InvalidData(_))
                && error.to_string().contains("comment termination"),
            "{error}"
        );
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
fn optional_extension_payload_has_exact_public_work_boundary() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, LimitKind,
    };

    fn with_extension(payload: &[u8]) -> Vec<u8> {
        let mut page = blank_page(1, 1);
        page[..4].copy_from_slice(&2u32.to_be_bytes());
        let mut extension = 1u32.to_be_bytes().to_vec();
        extension.extend_from_slice(&[62, 0, 0]);
        extension.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        extension.extend_from_slice(payload);
        extension.extend(page);
        extension
    }

    fn minimum_work(stream: &[u8]) -> u64 {
        let mut low = 0;
        let mut high = DecodeLimits::default().max_work;
        while low < high {
            let middle = low + (high - low) / 2;
            let limits = DecodeLimits {
                max_work: middle,
                ..DecodeLimits::default()
            };
            match decode_embedded(stream, &[], limits) {
                Ok(_) => high = middle,
                Err(DecodeError::ResourceLimit {
                    resource: LimitKind::Work,
                    ..
                }) => low = middle + 1,
                Err(error) => panic!("unexpected work-boundary error: {error}"),
            }
        }
        high
    }

    for prefix in 0..4 {
        let stream = with_extension(&[0, 0, 0, 9][..prefix]);
        assert!(matches!(
            decode_embedded(&stream, &[], DecodeLimits::default()),
            Err(DecodeError::InvalidData(message)) if message.contains("truncated extension header")
        ));
    }

    let small = with_extension(&[0x40, 0, 0, 9]);
    let mut large_payload = vec![0x40, 0, 0, 9];
    large_payload.extend(vec![0x55; 2_048]);
    let large = with_extension(&large_payload);
    let baseline = decode_embedded(&small, &[], DecodeLimits::default()).unwrap();
    assert_eq!(
        decode_embedded(&large, &[], DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        baseline.pages[0].pixels
    );
    let small_work = minimum_work(&small);
    let large_work = minimum_work(&large);
    assert!(large_work >= small_work + 2_048);
    for (stream, exact) in [(&small, small_work), (&large, large_work)] {
        let limits = DecodeLimits {
            max_work: exact - 1,
            ..DecodeLimits::default()
        };
        assert!(matches!(
            decode_embedded(stream, &[], limits),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Work,
                ..
            })
        ));
        let limits = DecodeLimits {
            max_work: exact,
            ..DecodeLimits::default()
        };
        assert!(decode_embedded(stream, &[], limits).is_ok());
    }
}

#[test]
fn multi_byte_comment_uses_ucs2_code_units() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    fn with_comment(name: [u8; 2], value: [u8; 2]) -> Vec<u8> {
        let mut page = blank_page(1, 1);
        let end = page.split_off(30);
        // Name "N", one UCS-2 value, then the extra final zero code unit.
        let body = [
            0x20, 0, 0, 2, name[0], name[1], 0, 0, value[0], value[1], 0, 0, 0, 0,
        ];
        page.extend_from_slice(&[0, 0, 0, 2, 62, 0, 1, 0, 0, 0, body.len() as u8]);
        page.extend_from_slice(&body);
        page.extend_from_slice(&end);
        page
    }

    assert_eq!(
        decode_embedded(
            &with_comment([0, b'N'], [0x04, 0x38]),
            &[],
            DecodeLimits::default()
        )
        .unwrap()
        .pages
        .len(),
        1
    );
    for (name, value) in [
        ([0, b'N'], [0xd8, 0x00]),
        ([0, b'N'], [0xdc, 0x00]),
        ([0xd8, 0x00], [0x04, 0x38]),
    ] {
        let error =
            decode_embedded(&with_comment(name, value), &[], DecodeLimits::default()).unwrap_err();
        assert!(error.to_string().contains("UCS-2"), "{error}");
    }
}

#[test]
fn deferred_non_retain_lives_only_through_attached_extensions() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, decode_file, DecodeLimits};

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

    fn random_file(segments: &[Vec<u8>]) -> Vec<u8> {
        let mut file = b"\x97JB2\r\n\x1a\n\x00\x00\x00\x00\x01".to_vec();
        let mut bodies = Vec::new();
        for segment in segments {
            let references = (segment[5] >> 5) as usize;
            assert!(references <= 1);
            let header_len = 11 + references;
            file.extend_from_slice(&segment[..header_len]);
            bodies.extend_from_slice(&segment[header_len..]);
        }
        file.extend_from_slice(&bodies);
        file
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

    let mut stale = globals.clone();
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

    let mut page = blank_page(1, 1);
    page[..4].copy_from_slice(&10u32.to_be_bytes());
    page[30..34].copy_from_slice(&11u32.to_be_bytes());
    let page_info = page[..30].to_vec();
    let end_page = page[30..].to_vec();
    let end_file = segment(12, 51, 0, None, false, &[]);
    let deferred = segment(1, 0x80 | 53, 0, None, false, &table);
    let attached = segment(2, 62, 0, Some((1, true)), false, &[0x40, 0, 0, 9]);
    let last_attached = segment(3, 62, 0, Some((1, false)), false, &[0x40, 0, 0, 10]);
    let valid = random_file(&[
        deferred.clone(),
        attached.clone(),
        last_attached.clone(),
        page_info.clone(),
        end_page.clone(),
        end_file.clone(),
    ]);
    assert!(decode_file(&valid, DecodeLimits::default()).is_ok());

    let late_reference = segment(4, 62, 0, Some((1, false)), false, &[0x40, 0, 0, 11]);
    let stale = random_file(&[
        deferred.clone(),
        attached.clone(),
        last_attached,
        late_reference.clone(),
        page_info.clone(),
        end_page.clone(),
        end_file.clone(),
    ]);
    assert!(decode_file(&stale, DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("missing or forward segment reference"));
    let interrupted = random_file(&[
        deferred,
        attached,
        segment(3, 62, 0, None, false, &[0x40, 0, 0, 10]),
        late_reference,
        page_info,
        end_page,
        end_file,
    ]);
    assert!(decode_file(&interrupted, DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("missing or forward segment reference"));
}

#[test]
fn custom_text_tables_follow_reference_order_and_render_independent_pixel() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};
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
    // DS needs OOB; FS and DT forbid it. Each mismatch must fail through the
    // public segment decoder before any table bits are interpreted.
    for (role, reference, replacement) in [
        ("FS", 36, page[38]),
        ("DS", 38, page[36]),
        ("DT", 39, page[38]),
    ] {
        let mut wrong_oob = page.to_vec();
        wrong_oob[reference] = replacement;
        assert!(
            matches!(
                decode_embedded(&wrong_oob, globals, DecodeLimits::default()),
                Err(DecodeError::InvalidData(message))
                    if message.contains("incompatible OOB capability")
            ),
            "{role}"
        );
    }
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
fn t45_colour_page_matches_independent_composite_raster() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/custom-text-globals.jb2");
    let stream = include_bytes!("fixtures/issue882/colour-composite-page.jb2");
    let expected = include_bytes!("fixtures/issue882/colour-composite-oracle.rgba");
    let document = decode_embedded(stream, globals, DecodeLimits::default()).unwrap();
    let page = &document.pages[0];
    assert_eq!((page.width, page.height), (3, 2));
    let PagePixels::Color {
        palette,
        indices,
        coverage,
    } = &page.pixels
    else {
        panic!("expected a colour page");
    };
    assert_eq!((indices.len(), coverage.len()), (6, 6));
    let mut rgba = Vec::with_capacity(expected.len());
    for (&index, &covered) in indices.iter().zip(coverage) {
        if covered {
            let colour = &palette[index as usize];
            assert_eq!(colour.color_space, ColorSpace::Rgb);
            let ComponentSamples::U8(rgb) = &colour.samples else {
                panic!("expected 8-bit RGB components");
            };
            rgba.extend_from_slice(rgb);
            rgba.push(255);
        } else {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
        }
    }
    assert_eq!(rgba, expected);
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
fn t45_text_palette_ids_follow_referred_palette_order_and_boundaries() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    fn palette(number: u32, rgb: [u8; 3]) -> Vec<u8> {
        let mut segment = number.to_be_bytes().to_vec();
        segment.extend_from_slice(&[54, 1, 0]);
        segment.extend_from_slice(&10u32.to_be_bytes());
        segment.extend_from_slice(&[0, 3, 1, 0, 0, 0, 1]);
        segment.extend_from_slice(&rgb);
        segment
    }

    let mut globals = include_bytes!("fixtures/issue882/custom-text-globals.jb2").to_vec();
    globals.extend(palette(7, [255, 0, 0]));
    globals.extend(palette(8, [0, 0, 255]));
    let mut page = include_bytes!("fixtures/issue882/custom-text-page.jb2").to_vec();
    page[27] = 0xc0;
    page[61] = 0x0c;
    page.splice(89..89, [1, 1, 0, 0, 0, 1, 1, 33, 0, 0, 0, 12]);
    let mut header = 9u32.to_be_bytes().to_vec();
    header.push(7);
    header.extend_from_slice(&0xe000_0006u32.to_be_bytes());
    header.extend_from_slice(&[0x7f, 2, 1, 4, 3, 7, 8, 1]);
    header.extend_from_slice(&56u32.to_be_bytes());
    page.splice(30..45, header);

    for (first, second, expected) in [(7u8, 8u8, [0, 0, 255]), (8u8, 7u8, [255, 0, 0])] {
        page[44] = first;
        page[45] = second;
        let decoded = decode_embedded(&page, &globals, DecodeLimits::default()).unwrap();
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Color {
                palette: vec![PaletteColor {
                    color_space: ColorSpace::Rgb,
                    samples: ComponentSamples::U8(expected),
                }],
                indices: vec![0],
                coverage: vec![true],
            }
        );
    }
    page[96 + 6] = 34; // ID beyond the two one-colour palettes.
    let error = decode_embedded(&page, &globals, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(error.contains("exceeds referred palettes"), "{error}");
}

#[test]
fn t45_wide_palette_and_text_section_have_exact_public_resource_limits() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, LimitKind,
    };

    fn limits(kind: LimitKind, value: u64) -> DecodeLimits {
        let mut limits = DecodeLimits::default();
        match kind {
            LimitKind::Input => limits.max_input_bytes = value,
            LimitKind::Allocation => limits.max_allocation_bytes = value,
            LimitKind::Output => limits.max_output_bytes = value,
            LimitKind::Work => limits.max_work = value,
            _ => unreachable!(),
        }
        limits
    }

    fn minimum_limit(page: &[u8], globals: &[u8], kind: LimitKind) -> u64 {
        let defaults = DecodeLimits::default();
        let mut low = 0;
        let mut high = match kind {
            LimitKind::Input => defaults.max_input_bytes,
            LimitKind::Allocation => defaults.max_allocation_bytes,
            LimitKind::Output => defaults.max_output_bytes,
            LimitKind::Work => defaults.max_work,
            _ => unreachable!(),
        };
        while low < high {
            let middle = low + (high - low) / 2;
            match decode_embedded(page, globals, limits(kind, middle)) {
                Ok(_) => high = middle,
                Err(DecodeError::ResourceLimit { resource, .. }) if resource == kind => {
                    low = middle + 1;
                }
                Err(error) => panic!("unexpected {kind:?} boundary error: {error}"),
            }
        }
        high
    }

    let mut globals = include_bytes!("fixtures/issue882/custom-text-globals.jb2").to_vec();
    let mut palette = 7u32.to_be_bytes().to_vec();
    palette.extend_from_slice(&[54, 1, 0]);
    palette.extend_from_slice(&19u32.to_be_bytes());
    palette.extend_from_slice(&[0, 3, 4, 0, 0, 0, 1]);
    palette.extend_from_slice(&[0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3]);
    globals.extend_from_slice(&palette);

    let mut page = include_bytes!("fixtures/issue882/custom-text-page.jb2").to_vec();
    page[27] = 0xc0;
    page[61] = 0x0c;
    page.splice(89..89, [1, 1, 0, 0, 0, 1, 1, 32, 0, 0, 0, 12]);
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
                samples: ComponentSamples::U32([1, 2, 3]),
            }],
            indices: vec![0],
            coverage: vec![true],
        }
    );
    for kind in [
        LimitKind::Input,
        LimitKind::Allocation,
        LimitKind::Output,
        LimitKind::Work,
    ] {
        let exact = minimum_limit(&page, &globals, kind);
        assert!(exact > 0, "{kind:?}");
        assert!(matches!(
            decode_embedded(&page, &globals, limits(kind, exact - 1)),
            Err(DecodeError::ResourceLimit { resource, .. }) if resource == kind
        ));
        assert!(decode_embedded(&page, &globals, limits(kind, exact)).is_ok());
    }

    let mut empty_globals = include_bytes!("fixtures/issue882/custom-text-globals.jb2").to_vec();
    palette.truncate(11);
    palette[7..11].copy_from_slice(&7u32.to_be_bytes());
    palette.extend_from_slice(&[0, 3, 4, 0, 0, 0, 0]);
    empty_globals.extend_from_slice(&palette);
    let error = decode_embedded(&page, &empty_globals, DecodeLimits::default())
        .unwrap_err()
        .to_string();
    assert!(error.contains("exceeds referred palettes"), "{error}");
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
fn t45_coloured_text_clips_at_page_right_and_bottom() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/annex-h-refinement-globals.jb2");
    let mut page = include_bytes!("fixtures/issue882/annex-h-refinement-page.jb2").to_vec();
    page[27] |= 0xc0;
    page[82..86].copy_from_slice(&55u32.to_be_bytes());
    page[94..98].copy_from_slice(&3u32.to_be_bytes());
    page[98..102].copy_from_slice(&2u32.to_be_bytes());
    page[102] = 0x0c;
    page.splice(
        123..123,
        [1, 1, 0, 0, 0, 4, 1, 4, 1, 6, 1, 5, 1, 9, 0, 0, 0, 18],
    );
    let decoded = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
    let PagePixels::Color {
        palette,
        indices,
        coverage,
    } = &decoded.pages[0].pixels
    else {
        panic!("expected colour output");
    };
    assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (37, 8));
    assert_eq!(
        palette
            .iter()
            .map(|colour| &colour.samples)
            .collect::<Vec<_>>(),
        [
            &ComponentSamples::U8([255, 0, 0]),
            &ComponentSamples::U8([0, 0, 255]),
            &ComponentSamples::U8([0, 255, 0]),
            &ComponentSamples::U8([255, 0, 255]),
        ]
    );
    let source = include_bytes!("fixtures/issue882/annex-h-refinement-samples.bin");
    for y in 0..8usize {
        for x in 0..37usize {
            let expected = if x >= 3 && y >= 2 {
                let source_x = x - 3;
                let source_y = y - 2;
                source[source_y * 5 + source_x / 8] & (0x80 >> (source_x % 8)) == 0
            } else {
                false
            };
            let offset = y * 37 + x;
            assert_eq!(coverage[offset], expected, "coverage at ({x},{y})");
            let source_x = x.saturating_sub(3);
            let colour = match source_x {
                0..=5 => 0,
                8..=13 => 1,
                16..=20 => 2,
                23..=36 => 3,
                _ => 0,
            };
            assert_eq!(indices[offset], if expected { colour } else { 0 });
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
fn huffman_raw_collective_bitmap_splits_two_distinct_symbols() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/huffman-raw-collective-pair-0-globals.jb2");
    let cases: [(&[u8], &[u8]); 2] = [
        (
            include_bytes!("fixtures/issue882/huffman-raw-collective-pair-0-page.jb2"),
            include_bytes!("fixtures/issue882/huffman-raw-collective-pair-0-samples.bin"),
        ),
        (
            include_bytes!("fixtures/issue882/huffman-raw-collective-pair-1-page.jb2"),
            include_bytes!("fixtures/issue882/huffman-raw-collective-pair-1-samples.bin"),
        ),
    ];
    assert_ne!(cases[0].1, cases[1].1);
    for (page, poppler_samples) in cases {
        let decoded = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
        assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (6, 6));
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel {
                data: poppler_samples.iter().map(|sample| !sample).collect(),
            }
        );
    }
}

#[test]
fn huffman_mmr_collective_bitmap_splits_two_distinct_symbols() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/huffman-mmr-collective-pair-0-globals.jb2");
    let cases: [(&[u8], &[u8], &[u8]); 2] = [
        (
            include_bytes!("fixtures/issue882/huffman-mmr-collective-pair-0-page.jb2"),
            include_bytes!("fixtures/issue882/huffman-mmr-collective-pair-0-samples.bin"),
            include_bytes!("fixtures/issue882/huffman-raw-collective-pair-0-samples.bin"),
        ),
        (
            include_bytes!("fixtures/issue882/huffman-mmr-collective-pair-1-page.jb2"),
            include_bytes!("fixtures/issue882/huffman-mmr-collective-pair-1-samples.bin"),
            include_bytes!("fixtures/issue882/huffman-raw-collective-pair-1-samples.bin"),
        ),
    ];
    assert_ne!(cases[0].1, cases[1].1);
    for (page, poppler_samples, raw_samples) in cases {
        assert_eq!(poppler_samples, raw_samples);
        let decoded = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
        assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (6, 6));
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel {
                data: poppler_samples.iter().map(|sample| !sample).collect(),
            }
        );
    }
}

#[test]
fn huffman_raw_dictionary_advances_height_classes() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/huffman-raw-height-classes-0-globals.jb2");
    let cases: [(&[u8], &[u8]); 2] = [
        (
            include_bytes!("fixtures/issue882/huffman-raw-height-classes-0-page.jb2"),
            include_bytes!("fixtures/issue882/huffman-raw-height-classes-0-samples.bin"),
        ),
        (
            include_bytes!("fixtures/issue882/huffman-raw-height-classes-1-page.jb2"),
            include_bytes!("fixtures/issue882/huffman-raw-height-classes-1-samples.bin"),
        ),
    ];
    assert_ne!(cases[0].1, cases[1].1);
    for (page, poppler_samples) in cases {
        let decoded = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
        assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (6, 6));
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel {
                data: poppler_samples.iter().map(|sample| !sample).collect(),
            }
        );
    }
}

#[test]
fn huffman_dictionary_rejects_invalid_collective_geometry_and_sizes() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let raw_page = include_bytes!("fixtures/issue882/huffman-raw-collective-pair-0-page.jb2");
    let raw_globals = include_bytes!("fixtures/issue882/huffman-raw-collective-pair-0-globals.jb2");
    let mmr_page = include_bytes!("fixtures/issue882/huffman-mmr-collective-pair-0-page.jb2");
    let mmr_globals = include_bytes!("fixtures/issue882/huffman-mmr-collective-pair-0-globals.jb2");

    // The custom DH and DW tables encode a constant height/width delta.
    // Only their bounds change, leaving the valid entropy stream intact.
    for (name, low_range, high_range, low, high, expected) in [
        (
            "height zero",
            12..16,
            16..20,
            -1i32,
            0i32,
            "invalid symbol height",
        ),
        (
            "height too large",
            12..16,
            16..20,
            65_535,
            65_536,
            "invalid symbol height",
        ),
        ("width zero", 54..58, 58..62, 0, 1, "invalid symbol width"),
        (
            "width too large",
            54..58,
            58..62,
            65_536,
            65_537,
            "invalid symbol width",
        ),
    ] {
        let mut globals = raw_globals.to_vec();
        globals[low_range].copy_from_slice(&low.to_be_bytes());
        globals[high_range].copy_from_slice(&high.to_be_bytes());
        let error = decode_embedded(raw_page, &globals, DecodeLimits::default()).unwrap_err();
        assert!(
            matches!(error, DecodeError::InvalidData(_)),
            "{name}: {error}"
        );
        assert!(error.to_string().contains(expected), "{name}: {error}");
    }

    // The custom BMSIZE table selects the compressed collective bitmap size.
    for (name, low, high, expected) in [
        ("negative size", -1i32, 0i32, "negative bitmap size"),
        ("truncated size", 100, 101, "truncated collective bitmap"),
    ] {
        let mut globals = mmr_globals.to_vec();
        globals[33..37].copy_from_slice(&low.to_be_bytes());
        globals[37..41].copy_from_slice(&high.to_be_bytes());
        let error = decode_embedded(mmr_page, &globals, DecodeLimits::default()).unwrap_err();
        assert!(
            matches!(error, DecodeError::InvalidData(_)),
            "{name}: {error}"
        );
        assert!(error.to_string().contains(expected), "{name}: {error}");
    }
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
fn custom_text_refinement_tables_affect_each_selected_role() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};
    use sha2::{Digest, Sha256};

    let page = include_bytes!("fixtures/issue882/custom-refinement-0-page.jb2");
    let globals = include_bytes!("fixtures/issue882/custom-refinement-0-globals.jb2");
    assert_eq!(&page[40..46], &[20, 16, 21, 22, 23, 24]);
    assert_eq!(&page[70..72], &[0x7f, 0xc0]); // RDW/RDH/RDX/RDY/RSIZE custom.
                                              // Each global table encodes one integer. Poppler 24.02.0 rendered the
                                              // PDF after changing only that table's low/high bounds to [value,value+1).
    for (role, offset, value, digest) in [
        (
            "RDW",
            45usize,
            7i32,
            "bd879ed646b67f1f2fb6407274273bd5e5ff3b5057ac5b6492b1fc65c07f2f86",
        ),
        (
            "RDH",
            66,
            8,
            "6a7b8101e8ad1bd625046441261035925b9c991cb17bc62f66fdce623bedf7a9",
        ),
        (
            "RDX",
            87,
            0,
            "3565651db8537916d20a759c2451139bb5226223880e5daa899c6ec6c07cedce",
        ),
        (
            "RDY",
            108,
            2,
            "6a7b8101e8ad1bd625046441261035925b9c991cb17bc62f66fdce623bedf7a9",
        ),
    ] {
        let mut changed = globals.to_vec();
        changed[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
        changed[offset + 4..offset + 8].copy_from_slice(&(value + 1).to_be_bytes());
        let decoded = decode_embedded(page, &changed, DecodeLimits::default()).unwrap();
        let PagePixels::Bilevel { data } = &decoded.pages[0].pixels else {
            panic!("expected bilevel page")
        };
        assert_eq!(data.len(), 24, "{role}");
        assert_eq!(format!("{:x}", Sha256::digest(data)), digest, "{role}");
    }

    let mut zero_size = globals.to_vec();
    zero_size[129..133].copy_from_slice(&0i32.to_be_bytes());
    zero_size[133..137].copy_from_slice(&1i32.to_be_bytes());
    assert!(matches!(
        decode_embedded(page, &zero_size, DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
}

#[test]
fn custom_dictionary_bitmap_size_decodes_independent_mmr() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};
    let page = include_bytes!("fixtures/issue882/custom-dictionary-mmr-page.jb2");
    let mut raw = include_bytes!("fixtures/issue882/custom-dictionary-mmr-globals.jb2").to_vec();
    // Select standard table B.1 (BMSIZE=0) and store the 2x1 collective
    // bitmap as a single raw byte. T.88 6.5.9 requires zero row-fill bits.
    raw[68] = 0x47;
    raw.remove(71);
    raw[77] = 0x3d;
    raw[72..76].copy_from_slice(&18u32.to_be_bytes());
    raw[91] = 0x80;
    raw.drain(92..96);
    assert_eq!(
        decode_embedded(page, &raw, DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        PagePixels::Bilevel { data: vec![0x80] }
    );
    raw[91] = 0x81;
    assert!(matches!(
        decode_embedded(page, &raw, DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
    let mut two_rows = raw.clone();
    two_rows[91] = 0x80;
    two_rows[15] = 1;
    two_rows[19] = 2;
    two_rows[72..76].copy_from_slice(&19u32.to_be_bytes());
    two_rows.insert(92, 0);
    assert_eq!(
        decode_embedded(page, &two_rows, DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        PagePixels::Bilevel { data: vec![0x80] }
    );
    two_rows[92] = 1;
    assert!(matches!(
        decode_embedded(page, &two_rows, DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
    let mut tall_page = page.to_vec();
    tall_page[15..19].copy_from_slice(&2u32.to_be_bytes());
    tall_page[46..50].copy_from_slice(&2u32.to_be_bytes());
    two_rows[92] = 0x80;
    assert_eq!(
        decode_embedded(&tall_page, &two_rows, DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        PagePixels::Bilevel {
            data: vec![0x80, 0x80]
        }
    );
    two_rows[92] = 0x81;
    assert!(matches!(
        decode_embedded(&tall_page, &two_rows, DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
    let mut aligned = raw.clone();
    aligned[91] = 0xff;
    aligned[57] = 8;
    aligned[61] = 9;
    assert_eq!(
        decode_embedded(page, &aligned, DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        PagePixels::Bilevel { data: vec![0xc0] }
    );
    let decoded = decode_embedded(
        page,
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
fn huffman_symbol_mmr_bmsize_distinguishes_eofb_from_trailing_bytes() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let page = include_bytes!("fixtures/issue882/custom-dictionary-mmr-page.jb2");
    let globals = include_bytes!("fixtures/issue882/custom-dictionary-mmr-globals.jb2");
    assert_eq!(&globals[33..41], &[0, 0, 0, 5, 0, 0, 0, 6]);
    assert_eq!(&globals[92..97], &[0x26, 0xaa, 0x00, 0x20, 0x02]);
    let expected = decode_embedded(page, globals, DecodeLimits::default())
        .unwrap()
        .pages[0]
        .pixels
        .clone();

    // Shift the custom BMSIZE table from 5 to 2 and retain only the
    // fifteen row bits plus one skipped bit of the second byte.
    let mut markerless = globals.to_vec();
    markerless[36] = 2;
    markerless[40] = 3;
    markerless[73..77].copy_from_slice(&19u32.to_be_bytes());
    markerless.drain(94..97);
    assert_eq!(
        decode_embedded(page, &markerless, DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        expected
    );

    let mut after_eofb = globals.to_vec();
    after_eofb[36] = 6;
    after_eofb[40] = 7;
    after_eofb[73..77].copy_from_slice(&23u32.to_be_bytes());
    after_eofb.insert(97, 0x5a);
    assert_eq!(
        decode_embedded(page, &after_eofb, DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        expected
    );

    markerless[36] = 3;
    markerless[40] = 4;
    markerless[73..77].copy_from_slice(&20u32.to_be_bytes());
    markerless.insert(94, 0x5a);
    assert!(matches!(
        decode_embedded(page, &markerless, DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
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
fn huffman_refined_dictionary_rejects_zero_instances_and_forward_symbol_id() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/huffman-refined-symbol-globals.jb2");
    let original = include_bytes!("fixtures/issue882/huffman-refined-symbol-page.jb2");
    // The dictionary starts at byte 30. Its 12-byte segment header and
    // 10-byte dictionary header put the Huffman entropy at byte 52.
    assert_eq!(&original[52..55], &[0xe5, 0xcc, 0x21]);
    for (name, third_byte, expected_error) in [
        (
            "zero aggregation instances",
            0x01,
            "invalid aggregation count",
        ),
        (
            "reference to a symbol not yet decoded",
            0x31,
            "refinement refers to an unavailable symbol",
        ),
    ] {
        let mut page = original.to_vec();
        page[54] = third_byte;
        let error = decode_embedded(&page, globals, DecodeLimits::default()).unwrap_err();
        assert!(
            matches!(error, DecodeError::InvalidData(_)),
            "{name}: {error}"
        );
        assert!(
            error.to_string().contains(expected_error),
            "{name}: {error}"
        );
    }
}

#[test]
fn huffman_dictionary_refinement_offsets_match_poppler() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/huffman-refined-symbol-globals.jb2");
    let cases: [(&[u8], &[u8]); 2] = [
        (
            include_bytes!("fixtures/issue882/huffman-refined-symbol-page.jb2"),
            include_bytes!("fixtures/issue882/huffman-refined-symbol-samples.bin"),
        ),
        (
            include_bytes!("fixtures/issue882/huffman-refined-symbol-offset-page.jb2"),
            include_bytes!("fixtures/issue882/huffman-refined-symbol-offset-samples.bin"),
        ),
    ];
    assert_ne!(cases[0].1, cases[1].1);
    for (page, poppler_samples) in cases {
        let decoded = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
        assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (6, 6));
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel {
                data: poppler_samples.iter().map(|sample| !sample).collect(),
            }
        );
    }
}

#[test]
fn huffman_refinement_can_use_second_referred_dictionary() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let page = include_bytes!("fixtures/issue882/huffman-refined-second-dictionary-page.jb2");
    let globals = include_bytes!("fixtures/issue882/huffman-refined-second-dictionary-globals.jb2");
    let samples = include_bytes!("fixtures/issue882/huffman-refined-second-dictionary-samples.bin");
    assert_eq!(
        samples,
        include_bytes!("fixtures/issue882/huffman-refined-symbol-samples.bin")
    );
    let decoded = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
    assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (6, 6));
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel {
            data: samples.iter().map(|sample| !sample).collect(),
        }
    );
}

#[test]
fn huffman_mixed_referred_and_new_exports_match_poppler() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/huffman-mixed-export-pair-0-globals.jb2");
    let cases: [(&[u8], &[u8]); 2] = [
        (
            include_bytes!("fixtures/issue882/huffman-mixed-export-pair-0-page.jb2"),
            include_bytes!("fixtures/issue882/huffman-mixed-export-pair-0-samples.bin"),
        ),
        (
            include_bytes!("fixtures/issue882/huffman-mixed-export-pair-1-page.jb2"),
            include_bytes!("fixtures/issue882/huffman-mixed-export-pair-1-samples.bin"),
        ),
    ];
    assert_ne!(cases[0].1, cases[1].1);
    for (page, poppler_samples) in cases {
        let decoded = decode_embedded(page, globals, DecodeLimits::default()).unwrap();
        assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (6, 6));
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel {
                data: poppler_samples.iter().map(|sample| !sample).collect(),
            }
        );
    }
}

#[test]
fn huffman_export_run_cannot_skip_past_available_symbols() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/huffman-mixed-export-pair-0-globals.jb2");
    let mut page =
        include_bytes!("fixtures/issue882/huffman-mixed-export-pair-0-page.jb2").to_vec();
    assert_eq!(&page[65..67], &[0xfc, 0x42]); // B.1 export runs 2,2.
    page[66] = 0xa2; // First run becomes 5, but only four symbols exist.
    let error = decode_embedded(&page, globals, DecodeLimits::default()).unwrap_err();
    assert!(matches!(error, DecodeError::InvalidData(_)), "{error}");
    assert!(error.to_string().contains("invalid export run"), "{error}");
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
fn itu_extended_generic_with_twelve_adaptive_pixels_matches_source_bmp() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_file, DecodeLimits};
    use sha2::{Digest, Sha256};

    // ITU T.88 2018 sample encoder, generic-only configuration derived from
    // jbig2_Param7.ini; the 64x56 codeStreamTest1.bmp source is lossless.
    let mut stream = include_bytes!("fixtures/issue882/itu-generic-extended-at.jb2").to_vec();
    stream[8] |= 4; // Declare Amendment 2's EXTTEMPLATE capability.
    stream[40] |= 0x40; // Permit the region's combination operator override.
    stream.extend_from_slice(&[0, 0, 0, 3, 0x33, 0, 0, 0, 0, 0, 0]); // EOF.
    let decoded = decode_file(&stream, DecodeLimits::default()).unwrap();
    assert_eq!(decoded.pages.len(), 1);
    let page = &decoded.pages[0];
    assert_eq!((page.width, page.height), (64, 56));
    let PagePixels::Bilevel { data } = &page.pixels else {
        panic!("extended generic region must remain bilevel");
    };
    assert_eq!(data.len(), 448);
    assert_eq!(
        format!("{:x}", Sha256::digest(data)),
        "975e63be32f6dd9c4367dd25ae268cd5701b888717656236c98c31ee8bb35db4"
    );
}

#[test]
fn power_jbig2_generic_modes_match_source_bitmap() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_file, DecodeLimits};
    use sha2::{Digest, Sha256};

    // Power JBIG-2 encoder's 1999 conformance set: all seven streams encode
    // the same 042.bmp. SHA-256 is over its bottom-up BMP rows reordered to
    // top-down, without the BMP header or four-byte row padding.
    const SOURCE_SHA256: &str = "8a84537ddb942c80525f17222b91a64810e61285fab298979284ba283979edd6";
    for (name, stream) in [
        (
            "template-0",
            include_bytes!("fixtures/issue882/042_1.jb2").as_slice(),
        ),
        (
            "mmr",
            include_bytes!("fixtures/issue882/042_3.jb2").as_slice(),
        ),
        (
            "template-1",
            include_bytes!("fixtures/issue882/042_4.jb2").as_slice(),
        ),
        (
            "template-2",
            include_bytes!("fixtures/issue882/042_5.jb2").as_slice(),
        ),
        (
            "template-3",
            include_bytes!("fixtures/issue882/042_6.jb2").as_slice(),
        ),
        (
            "nonstandard-at",
            include_bytes!("fixtures/issue882/042_7.jb2").as_slice(),
        ),
        (
            "typical-prediction",
            include_bytes!("fixtures/issue882/042_8.jb2").as_slice(),
        ),
    ] {
        // This 1999 encoder associates its leading comment extension with
        // page 1 before page information and EOF segment 4 with page 1.
        let mut normalized = stream.to_vec();
        normalized[19] = 0;
        normalized[63] = 0;
        let decoded = decode_file(&normalized, DecodeLimits::default())
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(decoded.pages.len(), 1, "{name}");
        let page = &decoded.pages[0];
        assert_eq!((page.width, page.height), (1728, 2339), "{name}");
        let PagePixels::Bilevel { data } = &page.pixels else {
            panic!("{name}: expected bilevel output");
        };
        assert_eq!(data.len(), 505_224, "{name}");
        assert_eq!(
            format!("{:x}", Sha256::digest(data)),
            SOURCE_SHA256,
            "{name}"
        );
    }
}

#[test]
fn power_jbig2_typical_refinement_matches_original_source_bitmap() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_file, DecodeLimits};
    use sha2::{Digest, Sha256};

    // Power JBIG-2's 042_24 stream uses type-42 generic refinement with
    // TPGRON=1. Its 042.bmp is the independently supplied source bitmap.
    let mut stream = include_bytes!("fixtures/issue882/042_24.jb2").to_vec();
    stream[19] = 0; // Normalize the comment extension's page association.
    stream[87] = 0; // End-of-file must have page association zero.
    let decoded = decode_file(&stream, DecodeLimits::default()).unwrap();
    assert_eq!(decoded.pages.len(), 1);
    let page = &decoded.pages[0];
    assert_eq!((page.width, page.height), (1728, 2339));
    let PagePixels::Bilevel { data } = &page.pixels else {
        panic!("expected bilevel output");
    };
    assert_eq!(
        format!("{:x}", Sha256::digest(data)),
        "8a84537ddb942c80525f17222b91a64810e61285fab298979284ba283979edd6"
    );
}

#[test]
fn power_jbig2_template_one_typical_refinement_matches_jbig2dec() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_file, DecodeLimits};
    use sha2::{Digest, Sha256};

    let stream = include_bytes!("fixtures/issue882/power-refinement-template1-tpgron.jb2");
    let decoded = decode_file(stream, DecodeLimits::default()).unwrap();
    let page = &decoded.pages[0];
    assert_eq!((page.width, page.height), (1728, 2339));
    let PagePixels::Bilevel { data } = &page.pixels else {
        panic!("expected bilevel output");
    };
    assert_eq!(
        format!("{:x}", Sha256::digest(data)),
        "2c4ef327aefc65a9f60f1a12f6d4f5053a6dbcdbd5f12623f89f82950be4c75c"
    );
    let mut no_prediction = stream.to_vec();
    no_prediction[14581] = 1; // Keep template 1, clear TPGRON.
    let other = decode_file(&no_prediction, DecodeLimits::default()).unwrap();
    assert_ne!(other.pages[0].pixels, page.pixels);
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

    let cases: [(&[u8], &[u8], &[u8]); 3] = [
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
        (
            include_bytes!("fixtures/issue882/huffman-export-third-page.jb2"),
            include_bytes!("fixtures/issue882/huffman-export-third-globals.jb2"),
            include_bytes!("fixtures/issue882/huffman-export-third-samples.bin"),
        ),
    ];
    assert_ne!(cases[0].2, cases[1].2, "selected symbols must differ");
    assert_ne!(cases[1].2, cases[2].2, "selected symbols must differ");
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
fn huffman_symbol_dictionary_rejects_trailing_segment_bytes() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/huffman-export-first-globals.jb2");
    let mut page = include_bytes!("fixtures/issue882/huffman-export-first-page.jb2").to_vec();
    // Segment 17 is a Huffman dictionary with a 12-byte body at [43, 55).
    assert_eq!(&page[39..43], &12u32.to_be_bytes());
    page[39..43].copy_from_slice(&13u32.to_be_bytes());
    page.insert(55, 0x5a);
    assert!(matches!(
        decode_embedded(&page, globals, DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
}

#[test]
fn huffman_text_region_rejects_trailing_segment_bytes() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/huffman-export-first-globals.jb2");
    let mut page = include_bytes!("fixtures/issue882/huffman-export-first-page.jb2").to_vec();
    // Segment 18 is a Huffman text region with a 45-byte body at [67, 112).
    assert_eq!(&page[63..67], &45u32.to_be_bytes());
    page[63..67].copy_from_slice(&46u32.to_be_bytes());
    page.insert(112, 0x5a);
    assert!(matches!(
        decode_embedded(&page, globals, DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("trailing Huffman region data")
    ));

    // The 20-byte entropy payload starts after the 25-byte text header. Every
    // shorter prefix loses data needed to finish the declared single instance.
    let source = include_bytes!("fixtures/issue882/huffman-export-first-page.jb2");
    for keep in 0..20 {
        let mut truncated = source.to_vec();
        truncated[63..67].copy_from_slice(&(25u32 + keep).to_be_bytes());
        truncated.drain(92 + keep as usize..112);
        assert!(
            matches!(
                decode_embedded(&truncated, globals, DecodeLimits::default()),
                Err(DecodeError::InvalidData(_))
            ),
            "entropy prefix of {keep} bytes"
        );
    }
}

#[test]
fn huffman_text_public_header_rejects_invalid_selector_reference_and_count() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, LimitKind,
    };

    let globals = include_bytes!("fixtures/issue882/huffman-export-first-globals.jb2");
    let source = include_bytes!("fixtures/issue882/huffman-export-first-page.jb2");
    assert!(decode_embedded(source, globals, DecodeLimits::default()).is_ok());

    let mut reserved_selector = source.to_vec();
    reserved_selector[86] |= 0x80; // Reserved bit 15 in SBHUFF selectors.
    assert!(matches!(
        decode_embedded(&reserved_selector, globals, DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("reserved text Huffman selector bit")
    ));

    for (label, selectors, message) in [
        ("FS reserved", 0x0002u16, "reserved Huffman selector"),
        (
            "FS custom without table",
            0x0003,
            "missing custom Huffman table reference",
        ),
        (
            "DS custom without table",
            0x000c,
            "missing custom Huffman table reference",
        ),
        (
            "DT custom without table",
            0x0030,
            "missing custom Huffman table reference",
        ),
        (
            "RDW without refinement",
            0x0040,
            "refinement selectors require refinement coding",
        ),
        (
            "RDH without refinement",
            0x0100,
            "refinement selectors require refinement coding",
        ),
        (
            "RDX without refinement",
            0x0400,
            "refinement selectors require refinement coding",
        ),
        (
            "RDY without refinement",
            0x1000,
            "refinement selectors require refinement coding",
        ),
        (
            "RSIZE without refinement",
            0x4000,
            "refinement selectors require refinement coding",
        ),
    ] {
        let mut invalid = source.to_vec();
        invalid[86..88].copy_from_slice(&selectors.to_be_bytes());
        assert!(
            matches!(
                decode_embedded(&invalid, globals, DecodeLimits::default()),
                Err(DecodeError::InvalidData(error)) if error.contains(message)
            ),
            "{label}"
        );
    }

    let mut wrong_reference_type = source.to_vec();
    wrong_reference_type[61] = 15; // The page-information segment is not a symbol dictionary.
    assert!(matches!(
        decode_embedded(&wrong_reference_type, globals, DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
    let mut no_symbols = source.to_vec();
    no_symbols[60] = 0;
    no_symbols.remove(61);
    assert!(matches!(
        decode_embedded(&no_symbols, globals, DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("text instances require available symbols")
    ));

    let mut too_many_instances = source.to_vec();
    too_many_instances[88..92].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(matches!(
        decode_embedded(&too_many_instances, globals, DecodeLimits::default()),
        Err(DecodeError::ResourceLimit {
            resource: LimitKind::Work,
            ..
        })
    ));

    for count in [0u32, 2] {
        let mut wrong_count = source.to_vec();
        wrong_count[88..92].copy_from_slice(&count.to_be_bytes());
        assert!(
            matches!(
                decode_embedded(&wrong_count, globals, DecodeLimits::default()),
                Err(DecodeError::InvalidData(_))
            ),
            "declared instance count {count}"
        );
    }

    for len in 0..4 {
        let mut truncated_header = source.to_vec();
        truncated_header[63..67].copy_from_slice(&(21u32 + len).to_be_bytes());
        truncated_header.drain(88 + len as usize..112);
        assert!(
            matches!(
                decode_embedded(&truncated_header, globals, DecodeLimits::default()),
                Err(DecodeError::InvalidData(_))
            ),
            "instance count prefix {len}"
        );
    }
}

#[test]
fn huffman_text_region_types_parse_the_same_entropy_payload() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/huffman-export-first-globals.jb2");
    let source = include_bytes!("fixtures/issue882/huffman-export-first-page.jb2");
    let expected = decode_embedded(source, globals, DecodeLimits::default())
        .unwrap()
        .pages[0]
        .pixels
        .clone();
    for kind in [6u8, 7] {
        let mut stream = source.to_vec();
        stream[59] = kind;
        let decoded = decode_embedded(&stream, globals, DecodeLimits::default()).unwrap();
        assert_eq!(decoded.pages[0].pixels, expected, "text region type {kind}");
    }

    let mut intermediate = source[..112].to_vec();
    intermediate[27] |= 0x22; // Page permits refinements and auxiliary buffers.
    intermediate[59] = 4;
    intermediate[60] = 0x23; // Retain the intermediate bitmap until segment 19.
    let mut refinement_body = source[67..84].to_vec(); // Match width/height/position/operator.
    refinement_body.push(1); // Template 1, no AT bytes.
    refinement_body.extend_from_slice(&[1, 2, 3, 4, 5, 6, 0xff, 0xac]);
    intermediate.extend_from_slice(&19u32.to_be_bytes());
    intermediate.extend_from_slice(&[42, 0x23, 18, 3]);
    intermediate.extend_from_slice(&(refinement_body.len() as u32).to_be_bytes());
    intermediate.extend_from_slice(&refinement_body);
    intermediate.extend_from_slice(&source[112..]);
    let decoded = decode_embedded(&intermediate, globals, DecodeLimits::default()).unwrap();
    assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (6, 6));
    assert_ne!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0; 6] }
    );
    intermediate[88..92].copy_from_slice(&2u32.to_be_bytes());
    assert!(
        decode_embedded(&intermediate, globals, DecodeLimits::default()).is_err(),
        "intermediate text entropy must still be decoded"
    );
}

#[test]
fn known_length_generic_mmr_rejects_trailing_non_eofb_data() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let source = include_bytes!("fixtures/issue882/jbig2-auxiliary-generic-page.jb2");
    let mut page = source.to_vec();
    page.extend_from_slice(&[0, 0, 0, 3, 49, 0, 1, 0, 0, 0, 0]); // End of page.
    let original = decode_embedded(&page, &[], DecodeLimits::default()).unwrap();
    // Segment 1 contains a one-byte MMR bitmap at [59, 60).
    assert_eq!(&page[37..41], &19u32.to_be_bytes());
    let mut nonzero_pad = page.clone();
    nonzero_pad[59] = 0xff;
    assert_eq!(
        decode_embedded(&nonzero_pad, &[], DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        original.pages[0].pixels
    );
    page[37..41].copy_from_slice(&20u32.to_be_bytes());
    page.insert(60, 0x5a);
    assert!(matches!(
        decode_embedded(&page, &[], DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
    assert_eq!(
        original.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0x80] }
    );
}

#[test]
fn known_length_generic_mmr_accepts_optional_eofb() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let source = include_bytes!("fixtures/issue882/jbig2-auxiliary-generic-page.jb2");
    let mut page = source.to_vec();
    page.extend_from_slice(&[0, 0, 0, 3, 49, 0, 1, 0, 0, 0, 0]);
    let expected = decode_embedded(&page, &[], DecodeLimits::default())
        .unwrap()
        .pages[0]
        .pixels
        .clone();
    // The one-bit V(0) row is followed by the 24-bit T.6 EOFB and byte fill.
    assert_eq!(page[59], 0x80);
    assert_eq!(&page[37..41], &19u32.to_be_bytes());
    page[37..41].copy_from_slice(&22u32.to_be_bytes());
    page.splice(59..60, [0x80, 0x08, 0x00, 0x80]);
    let decoded = decode_embedded(&page, &[], DecodeLimits::default()).unwrap();
    assert_eq!(decoded.pages[0].pixels, expected);
    let mut nonzero_pad = page.clone();
    nonzero_pad[62] = 0xff;
    assert_eq!(
        decode_embedded(&nonzero_pad, &[], DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        expected
    );
    // T.88 6.2.6 permits skipping remaining bytes in a known-length MMR
    // block once EOFB has terminated the bitmap.
    page[37..41].copy_from_slice(&23u32.to_be_bytes());
    page.insert(63, 0x5a);
    assert_eq!(
        decode_embedded(&page, &[], DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        expected
    );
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
fn huffman_import_dictionary_rejects_inconsistent_export_counts() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/huffman-export-pair-0-globals.jb2");
    let original = include_bytes!("fixtures/issue882/huffman-export-pair-0-page.jb2");
    // Segment 17 imports three symbols, exports two via B.1 runs 0,2,1,
    // and defines no new symbols. Only the declared count changes here.
    assert_eq!(&original[43..53], &[0, 1, 0, 0, 0, 2, 0, 0, 0, 0]);
    for (declared, expected_error) in [
        (1u32, "excess exported symbols"),
        (3, "export count mismatch"),
        (4, "invalid symbol counts"),
    ] {
        let mut page = original.to_vec();
        page[45..49].copy_from_slice(&declared.to_be_bytes());
        let error = decode_embedded(&page, globals, DecodeLimits::default()).unwrap_err();
        assert!(
            matches!(error, DecodeError::InvalidData(_)),
            "declared={declared}: {error}"
        );
        assert!(
            error.to_string().contains(expected_error),
            "declared={declared}: {error}"
        );
    }
}

#[test]
fn arithmetic_import_dictionary_rejects_inconsistent_export_counts() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/arithmetic-export-pair-0-globals.jb2");
    let original = include_bytes!("fixtures/issue882/arithmetic-export-pair-0-page.jb2");
    // Segment 17 imports three symbols; the ITU MQ stream encodes IAEX 0,2,1.
    assert_eq!(&original[53..61], &[0, 0, 0, 2, 0, 0, 0, 0]);
    for (declared, expected_error) in [
        (1u32, "excess exported symbols"),
        (3, "export count mismatch"),
        (4, "invalid symbol count"),
    ] {
        let mut page = original.to_vec();
        page[53..57].copy_from_slice(&declared.to_be_bytes());
        let error = decode_embedded(&page, globals, DecodeLimits::default()).unwrap_err();
        assert!(
            matches!(error, DecodeError::InvalidData(_)),
            "declared={declared}: {error}"
        );
        assert!(
            error.to_string().contains(expected_error),
            "declared={declared}: {error}"
        );
    }
}

#[test]
fn arithmetic_generic_typical_prediction_matches_independent_encoder_pixels() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_file, DecodeLimits, PagePixels};

    // jbig2enc 0.29 -d on ITU sample Sym000.bmp (5x8); the source BMP has
    // top-down black-pixel bytes F0 88 88 88 F0 80 80 80.
    let mut file = include_bytes!("fixtures/issue882/arithmetic-tpgd-jbig2enc.jb2").to_vec();
    assert!(decode_file(&file, DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("invalid segment page association"));
    file[103] = 0; // jbig2enc incorrectly associates EOF with page 1.
    let decoded = decode_file(&file, DecodeLimits::default()).unwrap();
    assert_eq!(decoded.pages.len(), 1);
    assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (5, 8));
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0xf0, 0x88, 0x88, 0x88, 0xf0, 0x80, 0x80, 0x80]
        }
    );

    let mut without_prediction = file.clone();
    without_prediction[71] &= !8;
    assert_ne!(
        decode_file(&without_prediction, DecodeLimits::default())
            .map(|document| document.pages[0].pixels.clone())
            .ok(),
        Some(decoded.pages[0].pixels.clone())
    );

    // The six-byte MQ block ends FF AC. Every earlier cut loses termination.
    for cut in 0..5 {
        let mut truncated = file[..80 + cut].to_vec();
        truncated[50..54].copy_from_slice(&(26 + cut as u32).to_be_bytes());
        truncated.extend_from_slice(&file[86..]);
        assert!(
            decode_file(&truncated, DecodeLimits::default()).is_err(),
            "MQ cut {cut}"
        );
    }
    // The final FF also provides the finite termination form without AC.
    let mut finite = file[..85].to_vec();
    finite[50..54].copy_from_slice(&31u32.to_be_bytes());
    finite.extend_from_slice(&file[86..]);
    assert_eq!(
        decode_file(&finite, DecodeLimits::default()).unwrap().pages[0].pixels,
        decoded.pages[0].pixels
    );

    // A known-length arithmetic region must end exactly at its MQ marker.
    let mut trailing = file.clone();
    trailing[50..54].copy_from_slice(&33u32.to_be_bytes());
    trailing.insert(86, 0x5a);
    assert!(decode_file(&trailing, DecodeLimits::default()).is_err());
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
fn annex_h_arithmetic_template_two_symbols_render_independently() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/arithmetic-annex-h-symbol-0-globals.jb2");
    let cases: [(&[u8], &[u8]); 2] = [
        (
            include_bytes!("fixtures/issue882/arithmetic-annex-h-symbol-0-page.jb2"),
            include_bytes!("fixtures/issue882/arithmetic-annex-h-symbol-0-samples.bin"),
        ),
        (
            include_bytes!("fixtures/issue882/arithmetic-annex-h-symbol-1-page.jb2"),
            include_bytes!("fixtures/issue882/arithmetic-annex-h-symbol-1-samples.bin"),
        ),
    ];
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
fn arithmetic_template_three_symbols_render_independently() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let cases: [(&[u8], &[u8]); 2] = [
        (
            include_bytes!("fixtures/issue882/arithmetic-template3-symbol-pair-0-page.jb2"),
            include_bytes!("fixtures/issue882/arithmetic-template3-symbol-pair-0-samples.bin"),
        ),
        (
            include_bytes!("fixtures/issue882/arithmetic-template3-symbol-pair-1-page.jb2"),
            include_bytes!("fixtures/issue882/arithmetic-template3-symbol-pair-1-samples.bin"),
        ),
    ];
    assert_ne!(cases[0].1, cases[1].1);
    for (page, poppler_samples) in cases {
        let document = decode_embedded(page, &[], DecodeLimits::default()).unwrap();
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

    // T.88 §7.3.1 allows only one non-extension user of an intermediate
    // region, even when both refinement segments retain that reference.
    let mut reused = segment(0, 48, 1, &auxiliary_page_info);
    let mut generic = segment(1, 36, 1, &generic_region);
    generic[5] = 1;
    reused.extend(generic);
    reused.extend(referenced_segment(2, 40, 1, 1, &supported_refinement));
    reused.extend(referenced_segment(3, 40, 1, 1, &supported_refinement));
    reused.extend(segment(4, 49, 1, &[]));
    assert!(decode_embedded(&reused, &[], DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("intermediate region has multiple non-extension users"));

    let mut attached_extensions = segment(0, 48, 1, &auxiliary_page_info);
    let mut generic = segment(1, 36, 1, &generic_region);
    generic[5] = 1;
    attached_extensions.extend(generic);
    for number in [2, 3] {
        attached_extensions.extend(referenced_segment(number, 62, 1, 1, &[0x40, 0, 0, 9]));
    }
    attached_extensions.extend(referenced_segment(4, 40, 1, 1, &supported_refinement));
    attached_extensions.extend(referenced_segment(5, 42, 1, 4, &supported_refinement));
    attached_extensions.extend(segment(6, 49, 1, &[]));
    assert_eq!(
        decode_embedded(&attached_extensions, &[], DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        PagePixels::Bilevel { data: vec![0x80] }
    );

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

    // T.88 §7.4.7.5 requires an intermediate reference to have the same
    // dimensions, location and external combination operator. The internal
    // GRREFERENCEDX/Y values are zero for these segment types (Table 35).
    for (field, byte) in [
        ("width", 3usize),
        ("height", 7),
        ("x", 11),
        ("y", 15),
        ("operator", 16),
    ] {
        let mut mismatched_reference = segment(0, 48, 1, &auxiliary_page_info);
        let mut generic = segment(1, 36, 1, &generic_region);
        generic[5] = 1;
        mismatched_reference.extend(generic);
        mismatched_reference.extend(referenced_segment(2, 40, 1, 1, &supported_refinement));
        let mut moved = supported_refinement.clone();
        moved[byte] = if field == "operator" { 0 } else { 2 };
        mismatched_reference.extend(referenced_segment(3, 42, 1, 2, &moved));
        mismatched_reference.extend(segment(4, 49, 1, &[]));
        let error =
            decode_embedded(&mismatched_reference, &[], DecodeLimits::default()).expect_err(field);
        assert!(
            error.to_string().contains("differs from its reference"),
            "{field}: {error}"
        );
    }

    for (label, reference, expected) in [
        ("missing", 9, "missing or forward segment reference"),
        ("wrong type", 1, "invalid segment reference type or count"),
    ] {
        let mut stream = segment(0, 48, 1, &auxiliary_page_info);
        if label == "wrong type" {
            let mut extension = segment(1, 62, 1, &[0x40, 0, 0, 9]);
            extension[5] = 1;
            stream.extend(extension);
        }
        stream.extend(referenced_segment(
            2,
            42,
            1,
            reference,
            &supported_refinement,
        ));
        stream.extend(segment(3, 49, 1, &[]));
        let error = decode_embedded(&stream, &[], DecodeLimits::default()).expect_err(label);
        assert!(error.to_string().contains(expected), "{label}: {error}");
    }
}

#[test]
fn generic_refinement_templates_match_poppler_twelve_by_twelve_pixels() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use oxidize_pdf::parser::{
        filters::decode_stream_with_limit,
        objects::{PdfDictionary, PdfName, PdfObject},
        ParseOptions,
    };

    let cases: [(&str, &[u8], &[u8], u8); 7] = [
        (
            "page template 0",
            include_bytes!("fixtures/issue882/generic-refinement-page-template-0-page.jb2"),
            include_bytes!("fixtures/issue882/generic-refinement-page-template-0-samples.bin"),
            2,
        ),
        (
            "page template 1",
            include_bytes!("fixtures/issue882/generic-refinement-page-template-1-page.jb2"),
            include_bytes!("fixtures/issue882/generic-refinement-page-template-1-samples.bin"),
            2,
        ),
        (
            "chain template 0",
            include_bytes!("fixtures/issue882/generic-refinement-chain-template-0-page.jb2"),
            include_bytes!("fixtures/issue882/generic-refinement-chain-template-0-samples.bin"),
            4,
        ),
        (
            "chain template 1",
            include_bytes!("fixtures/issue882/generic-refinement-chain-template-1-page.jb2"),
            include_bytes!("fixtures/issue882/generic-refinement-chain-template-1-samples.bin"),
            4,
        ),
        (
            "lossless template 0",
            include_bytes!("fixtures/issue882/generic-refinement-lossless-template-0-page.jb2"),
            include_bytes!("fixtures/issue882/generic-refinement-lossless-template-0-samples.bin"),
            3,
        ),
        (
            "lossless template 1",
            include_bytes!("fixtures/issue882/generic-refinement-lossless-template-1-page.jb2"),
            include_bytes!("fixtures/issue882/generic-refinement-lossless-template-1-samples.bin"),
            3,
        ),
        (
            "adaptive template 0",
            include_bytes!("fixtures/issue882/generic-refinement-adaptive-template-0-page.jb2"),
            include_bytes!("fixtures/issue882/generic-refinement-adaptive-template-0-samples.bin"),
            4,
        ),
    ];
    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JBIG2Decode".into())),
    );
    for (label, stream, expected, end_number) in cases {
        let mut complete = stream.to_vec();
        complete.extend_from_slice(&[0, 0, 0, end_number, 49, 0, 1, 0, 0, 0, 0]);
        let document = decode_embedded(&complete, &[], DecodeLimits::default()).unwrap();
        assert_eq!(
            (document.pages[0].width, document.pages[0].height),
            (12, 12),
            "{label}"
        );
        assert_eq!(
            document.pages[0].pixels,
            PagePixels::Bilevel {
                data: expected.to_vec()
            },
            "{label}"
        );
        assert_eq!(
            decode_stream_with_limit(stream, &dict, &ParseOptions::default(), 24).unwrap(),
            expected.iter().map(|value| !value).collect::<Vec<_>>(),
            "PDF samples for {label}"
        );
    }
}

#[test]
fn generic_refinement_shifted_and_clipped_regions_match_oracles() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let cases: [(&str, &[u8], &[u8]); 8] = [
        (
            "origin template 0",
            include_bytes!("fixtures/issue882/generic-refinement-origin-template-0-page.jb2"),
            include_bytes!("fixtures/issue882/generic-refinement-origin-template-0-samples.bin"),
        ),
        (
            "origin template 1",
            include_bytes!("fixtures/issue882/generic-refinement-origin-template-1-page.jb2"),
            include_bytes!("fixtures/issue882/generic-refinement-origin-template-1-samples.bin"),
        ),
        (
            "interior template 0",
            include_bytes!("fixtures/issue882/generic-refinement-interior-template-0-page.jb2"),
            include_bytes!("fixtures/issue882/generic-refinement-interior-template-0-samples.bin"),
        ),
        (
            "interior template 1",
            include_bytes!("fixtures/issue882/generic-refinement-interior-template-1-page.jb2"),
            include_bytes!("fixtures/issue882/generic-refinement-interior-template-1-samples.bin"),
        ),
        (
            "edge template 0",
            include_bytes!("fixtures/issue882/generic-refinement-edge-template-0-page.jb2"),
            include_bytes!("fixtures/issue882/generic-refinement-edge-template-0-samples.bin"),
        ),
        (
            "edge template 1",
            include_bytes!("fixtures/issue882/generic-refinement-edge-template-1-page.jb2"),
            include_bytes!("fixtures/issue882/generic-refinement-edge-template-1-samples.bin"),
        ),
        (
            "edge double template 0",
            include_bytes!("fixtures/issue882/generic-refinement-edge-double-template-0-page.jb2"),
            include_bytes!(
                "fixtures/issue882/generic-refinement-edge-double-template-0-samples.bin"
            ),
        ),
        (
            "edge double template 1",
            include_bytes!("fixtures/issue882/generic-refinement-edge-double-template-1-page.jb2"),
            include_bytes!(
                "fixtures/issue882/generic-refinement-edge-double-template-1-samples.bin"
            ),
        ),
    ];
    for (label, stream, expected) in cases {
        let mut complete = stream.to_vec();
        complete.extend_from_slice(&[0, 0, 0, 3, 49, 0, 1, 0, 0, 0, 0]);
        let decoded = decode_embedded(&complete, &[], DecodeLimits::default()).unwrap();
        let page = &decoded.pages[0];
        assert_eq!((page.width, page.height), (24, 24), "{label}");
        assert_eq!(expected.len(), 72, "{label}");
        assert_eq!(
            page.pixels,
            PagePixels::Bilevel {
                data: expected.to_vec()
            },
            "{label}"
        );
    }
}

#[test]
fn generic_refinement_two_stripes_match_poppler_pixels() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, LimitKind,
    };

    let cases: [(&str, &[u8], &[u8]); 2] = [
        (
            "template 0",
            include_bytes!("fixtures/issue882/generic-refinement-stripes-template-0-page.jb2"),
            include_bytes!("fixtures/issue882/generic-refinement-stripes-template-0-samples.bin"),
        ),
        (
            "template 1",
            include_bytes!("fixtures/issue882/generic-refinement-stripes-template-1-page.jb2"),
            include_bytes!("fixtures/issue882/generic-refinement-stripes-template-1-samples.bin"),
        ),
    ];
    for (label, stream, expected) in cases {
        let mut complete = stream.to_vec();
        complete.extend_from_slice(&[0, 0, 0, 5, 49, 0, 1, 0, 0, 0, 0]);
        let decoded = decode_embedded(&complete, &[], DecodeLimits::default()).unwrap();
        let page = &decoded.pages[0];
        assert_eq!((page.width, page.height), (12, 24), "{label}");
        assert_eq!(expected.len(), 48, "{label}");
        assert_eq!(
            page.pixels,
            PagePixels::Bilevel {
                data: expected.to_vec()
            },
            "{label}"
        );
        assert_eq!(&expected[..24], &expected[24..], "{label}");
        let exact = DecodeLimits {
            max_output_bytes: 48,
            ..DecodeLimits::default()
        };
        for known_height in [false, true] {
            let mut page = complete.clone();
            if known_height {
                page[15..19].copy_from_slice(&24u32.to_be_bytes());
            }
            assert_eq!(
                decode_embedded(&page, &[], exact).unwrap().pages[0].pixels,
                decoded.pages[0].pixels,
                "{label}, known_height={known_height}"
            );
            assert!(matches!(
                decode_embedded(
                    &page,
                    &[],
                    DecodeLimits {
                        max_output_bytes: 47,
                        ..exact
                    }
                ),
                Err(DecodeError::ResourceLimit {
                    resource: LimitKind::Output,
                    ..
                })
            ));
        }
    }
}

#[test]
fn striped_refinement_rejects_region_crossing_or_revisiting_closed_stripes() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let source = include_bytes!("fixtures/issue882/generic-refinement-stripes-template-0-page.jb2");
    assert_eq!(&source[82..86], &11u32.to_be_bytes());
    assert_eq!(&source[109..113], &12u32.to_be_bytes());
    assert_eq!(&source[138..142], &23u32.to_be_bytes());
    let end = [0, 0, 0, 5, 49, 0, 1, 0, 0, 0, 0];
    let complete = |stream: &[u8]| {
        let mut page = stream.to_vec();
        page.extend_from_slice(&end);
        page
    };
    assert!(decode_embedded(&complete(source), &[], DecodeLimits::default()).is_ok());
    let mut early_first_end = source.to_vec();
    early_first_end[82..86].copy_from_slice(&10u32.to_be_bytes());
    let mut revisited_row = source.to_vec();
    revisited_row[109..113].copy_from_slice(&11u32.to_be_bytes());
    let mut early_last_end = source.to_vec();
    early_last_end[138..142].copy_from_slice(&22u32.to_be_bytes());
    for (label, stream, message) in [
        (
            "first EOS before region bottom",
            early_first_end,
            "closes before region bottom",
        ),
        (
            "region revisits closed stripe",
            revisited_row,
            "modifies a closed stripe",
        ),
        (
            "last EOS before region bottom",
            early_last_end,
            "closes before region bottom",
        ),
    ] {
        assert!(
            matches!(
                decode_embedded(&complete(&stream), &[], DecodeLimits::default()),
                Err(DecodeError::InvalidData(actual)) if actual.contains(message)
            ),
            "{label}"
        );
    }
}

#[test]
fn striped_unknown_height_charges_exact_public_resource_limits() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, LimitKind,
    };

    let source = include_bytes!("fixtures/issue882/generic-refinement-stripes-template-0-page.jb2");
    let mut page = source.to_vec();
    page.extend_from_slice(&[0, 0, 0, 5, 49, 0, 1, 0, 0, 0, 0]);
    let exact = DecodeLimits {
        max_input_bytes: page.len() as u64,
        max_output_bytes: 48, // 12x24 native bilevel rows.
        max_segments: 6,
        max_pages: 1,
        ..DecodeLimits::default()
    };
    assert!(decode_embedded(&page, &[], exact).is_ok());
    for (kind, limits) in [
        (
            LimitKind::Input,
            DecodeLimits {
                max_input_bytes: exact.max_input_bytes - 1,
                ..exact
            },
        ),
        (
            LimitKind::Output,
            DecodeLimits {
                max_output_bytes: 47,
                ..exact
            },
        ),
        (
            LimitKind::Segments,
            DecodeLimits {
                max_segments: 5,
                ..exact
            },
        ),
        (
            LimitKind::Pages,
            DecodeLimits {
                max_pages: 0,
                ..exact
            },
        ),
    ] {
        assert!(
            matches!(
                decode_embedded(&page, &[], limits),
                Err(DecodeError::ResourceLimit { resource, .. }) if resource == kind
            ),
            "{kind:?}"
        );
    }
    for kind in [LimitKind::Allocation, LimitKind::Work] {
        let mut low = 0;
        let mut high = match kind {
            LimitKind::Allocation => exact.max_allocation_bytes,
            LimitKind::Work => exact.max_work,
            _ => unreachable!(),
        };
        while low < high {
            let middle = low + (high - low) / 2;
            let limits = match kind {
                LimitKind::Allocation => DecodeLimits {
                    max_allocation_bytes: middle,
                    ..exact
                },
                LimitKind::Work => DecodeLimits {
                    max_work: middle,
                    ..exact
                },
                _ => unreachable!(),
            };
            match decode_embedded(&page, &[], limits) {
                Ok(_) => high = middle,
                Err(DecodeError::ResourceLimit { resource, .. }) if resource == kind => {
                    low = middle + 1
                }
                Err(error) => panic!("{kind:?}={middle}: {error}"),
            }
        }
        assert!(high > 0);
        let below = match kind {
            LimitKind::Allocation => DecodeLimits {
                max_allocation_bytes: high - 1,
                ..exact
            },
            LimitKind::Work => DecodeLimits {
                max_work: high - 1,
                ..exact
            },
            _ => unreachable!(),
        };
        assert!(matches!(
            decode_embedded(&page, &[], below),
            Err(DecodeError::ResourceLimit { resource, .. }) if resource == kind
        ));
        let passing = match kind {
            LimitKind::Allocation => DecodeLimits {
                max_allocation_bytes: high,
                ..exact
            },
            LimitKind::Work => DecodeLimits {
                max_work: high,
                ..exact
            },
            _ => unreachable!(),
        };
        assert!(decode_embedded(&page, &[], passing).is_ok());
    }
}

#[test]
fn end_of_stripe_body_and_final_region_order_are_enforced() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let source = include_bytes!("fixtures/issue882/generic-refinement-stripes-template-0-page.jb2");
    let eop = [0, 0, 0, 5, 49, 0, 1, 0, 0, 0, 0];
    for (length, edit) in [(3u32, false), (5, true)] {
        let mut page = source.to_vec();
        page[78..82].copy_from_slice(&length.to_be_bytes());
        if edit {
            page.insert(86, 0);
        } else {
            page.remove(85);
        }
        page.extend_from_slice(&eop);
        assert!(matches!(
            decode_embedded(&page, &[], DecodeLimits::default()),
            Err(DecodeError::InvalidData(message)) if message.contains("end-of-stripe segment must contain one row number")
        ));
    }
    let mut after_final = source[..86].to_vec();
    let mut final_eos = source[127..142].to_vec();
    final_eos[..4].copy_from_slice(&3u32.to_be_bytes());
    after_final.extend_from_slice(&final_eos);
    let mut late_region = source[86..127].to_vec();
    late_region[..4].copy_from_slice(&4u32.to_be_bytes());
    after_final.extend_from_slice(&late_region);
    after_final.extend_from_slice(&eop);
    assert!(matches!(
        decode_embedded(&after_final, &[], DecodeLimits::default()),
        Err(DecodeError::InvalidData(message)) if message.contains("region modifies a closed stripe")
    ));
}

#[test]
fn lossless_refinement_obeys_reference_and_page_metadata_rules() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    for (label, fixture) in [
        (
            "template 0",
            include_bytes!("fixtures/issue882/generic-refinement-lossless-template-0-page.jb2")
                .as_slice(),
        ),
        (
            "template 1",
            include_bytes!("fixtures/issue882/generic-refinement-lossless-template-1-page.jb2")
                .as_slice(),
        ),
    ] {
        let mut invalid_operator = fixture.to_vec();
        invalid_operator[89] = 0; // Type 43 must match its referred region's REPLACE operator.
        invalid_operator.extend_from_slice(&[0, 0, 0, 3, 49, 0, 1, 0, 0, 0, 0]);
        assert!(
            decode_embedded(&invalid_operator, &[], DecodeLimits::default())
                .unwrap_err()
                .to_string()
                .contains("refinement region differs from its reference region"),
            "{label}"
        );

        let mut missing_reference = fixture.to_vec();
        missing_reference[67] = 9; // Type 43 names a nonexistent intermediate region.
        missing_reference.extend_from_slice(&[0, 0, 0, 3, 49, 0, 1, 0, 0, 0, 0]);
        assert!(
            decode_embedded(&missing_reference, &[], DecodeLimits::default()).is_err(),
            "{label}"
        );

        let mut forbidden_refinement = fixture.to_vec();
        forbidden_refinement[27] &= !2; // Page says that no refinement may be associated.
        forbidden_refinement.extend_from_slice(&[0, 0, 0, 3, 49, 0, 1, 0, 0, 0, 0]);
        assert!(
            decode_embedded(&forbidden_refinement, &[], DecodeLimits::default()).is_err(),
            "{label}"
        );
    }
}

#[test]
fn generic_refinement_public_decoder_rejects_invalid_flags_geometry_and_entropy() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    fn with_page_end(mut stream: Vec<u8>) -> Vec<u8> {
        stream.extend_from_slice(&[0, 0, 0, 2, 49, 0, 1, 0, 0, 0, 0]);
        stream
    }

    for (template, fixture, entropy_start) in [
        (
            0,
            include_bytes!("fixtures/issue882/generic-refinement-page-template-0-page.jb2")
                .as_slice(),
            63,
        ),
        (
            1,
            include_bytes!("fixtures/issue882/generic-refinement-page-template-1-page.jb2")
                .as_slice(),
            59,
        ),
    ] {
        for label in ["reserved flag", "zero width", "zero height"] {
            let mut stream = fixture.to_vec();
            match label {
                "reserved flag" => stream[58] = 0x04,
                "zero width" => stream[41..45].fill(0),
                "zero height" => stream[45..49].fill(0),
                _ => unreachable!(),
            }
            assert!(
                matches!(
                    decode_embedded(&with_page_end(stream), &[], DecodeLimits::default()),
                    Err(DecodeError::InvalidData(_))
                ),
                "template {template}: {label}"
            );
        }
        if template == 0 {
            for (label, dx, dy) in [("current pixel", 0, 0), ("future row", 0, 1)] {
                let mut stream = fixture.to_vec();
                stream[59] = dx;
                stream[60] = dy;
                assert!(
                    matches!(
                        decode_embedded(&with_page_end(stream), &[], DecodeLimits::default()),
                        Err(DecodeError::InvalidData(_))
                    ),
                    "template {template}: AT1 {label}"
                );
            }
            let mut missing_at = fixture[..61].to_vec();
            missing_at[37..41].copy_from_slice(&20u32.to_be_bytes());
            assert!(matches!(
                decode_embedded(&with_page_end(missing_at), &[], DecodeLimits::default()),
                Err(DecodeError::InvalidData(_))
            ));
        }
        for prefix in 0..7 {
            let mut truncated = fixture[..entropy_start + prefix].to_vec();
            truncated[37..41]
                .copy_from_slice(&((entropy_start - 41 + prefix) as u32).to_be_bytes());
            assert!(
                matches!(
                    decode_embedded(&with_page_end(truncated), &[], DecodeLimits::default()),
                    Err(DecodeError::InvalidData(_))
                ),
                "template {template}: arithmetic prefix {prefix}"
            );
        }
        let mut ff_flush = fixture[..entropy_start + 7].to_vec();
        ff_flush[37..41].copy_from_slice(&((entropy_start - 41 + 7) as u32).to_be_bytes());
        let flushed =
            decode_embedded(&with_page_end(ff_flush), &[], DecodeLimits::default()).unwrap();
        let marked = decode_embedded(
            &with_page_end(fixture.to_vec()),
            &[],
            DecodeLimits::default(),
        )
        .unwrap();
        assert_eq!(
            flushed.pages[0].pixels, marked.pages[0].pixels,
            "template {template}"
        );
        let mut invalid_marker = fixture.to_vec();
        *invalid_marker.last_mut().unwrap() = 0xab;
        assert!(matches!(
            decode_embedded(&with_page_end(invalid_marker), &[], DecodeLimits::default()),
            Err(DecodeError::InvalidData(_))
        ));
        let mut trailing = fixture.to_vec();
        let extended_length = (trailing.len() - 41 + 1) as u32;
        trailing[37..41].copy_from_slice(&extended_length.to_be_bytes());
        trailing.push(0);
        assert!(matches!(
            decode_embedded(&with_page_end(trailing), &[], DecodeLimits::default()),
            Err(DecodeError::InvalidData(_))
        ));
        assert!(matches!(
            decode_embedded(fixture, &[], DecodeLimits::default()),
            Err(DecodeError::InvalidData(_))
        ));
    }
}

#[test]
fn generic_refinement_public_budget_boundaries_are_enforced() {
    use oxidize_pdf::parser::filter_impls::jbig2::{
        decode_embedded, DecodeError, DecodeLimits, LimitKind,
    };

    for (template, fixture) in [
        (
            0,
            include_bytes!("fixtures/issue882/generic-refinement-page-template-0-page.jb2")
                .as_slice(),
        ),
        (
            1,
            include_bytes!("fixtures/issue882/generic-refinement-page-template-1-page.jb2")
                .as_slice(),
        ),
    ] {
        let mut stream = fixture.to_vec();
        stream.extend_from_slice(&[0, 0, 0, 2, 49, 0, 1, 0, 0, 0, 0]);
        let mut limits = DecodeLimits {
            max_output_bytes: 24,
            ..DecodeLimits::default()
        };
        assert!(
            decode_embedded(&stream, &[], limits).is_ok(),
            "template {template}"
        );
        limits.max_output_bytes = 23;
        assert!(
            matches!(
                decode_embedded(&stream, &[], limits),
                Err(DecodeError::ResourceLimit {
                    resource: LimitKind::Output,
                    limit: 23
                })
            ),
            "template {template}"
        );

        let mut smallest_fitting_work = DecodeLimits::default().max_work;
        let mut failing_work = 0;
        while smallest_fitting_work - failing_work > 1 {
            let middle = failing_work + (smallest_fitting_work - failing_work) / 2;
            let policy = DecodeLimits {
                max_work: middle,
                ..DecodeLimits::default()
            };
            if decode_embedded(&stream, &[], policy).is_ok() {
                smallest_fitting_work = middle;
            } else {
                failing_work = middle;
            }
        }
        let mut policy = DecodeLimits {
            max_work: smallest_fitting_work,
            ..DecodeLimits::default()
        };
        assert!(
            decode_embedded(&stream, &[], policy).is_ok(),
            "template {template}"
        );
        policy.max_work -= 1;
        assert!(
            matches!(
                decode_embedded(&stream, &[], policy),
                Err(DecodeError::ResourceLimit {
                    resource: LimitKind::Work,
                    limit
                }) if limit == policy.max_work
            ),
            "template {template}"
        );

        let mut huge_region = stream.clone();
        huge_region[41..45].copy_from_slice(&65_536u32.to_be_bytes());
        let policy = DecodeLimits {
            max_work: 100,
            ..DecodeLimits::default()
        };
        assert!(
            matches!(
                decode_embedded(&huge_region, &[], policy),
                Err(DecodeError::ResourceLimit {
                    resource: LimitKind::Work,
                    limit: 100
                })
            ),
            "template {template}"
        );
    }
}

#[test]
fn generic_refinement_clipped_page_reference_matches_jbig2dec_oracle() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    type ReferenceCase<'a> = (&'a str, &'a [u8], &'a [u8], &'a [u8], &'a [u8]);
    let cases: [ReferenceCase<'_>; 2] = [
        (
            "template 0",
            include_bytes!(
                "fixtures/issue882/generic-refinement-edge-reference-template-0-page.jb2"
            ),
            include_bytes!(
                "fixtures/issue882/generic-refinement-edge-reference-template-0-reference.bin"
            ),
            include_bytes!(
                "fixtures/issue882/generic-refinement-edge-reference-template-0-samples.bin"
            ),
            include_bytes!("fixtures/issue882/generic-refinement-edge-template-0-samples.bin"),
        ),
        (
            "template 1",
            include_bytes!(
                "fixtures/issue882/generic-refinement-edge-reference-template-1-page.jb2"
            ),
            include_bytes!(
                "fixtures/issue882/generic-refinement-edge-reference-template-1-reference.bin"
            ),
            include_bytes!(
                "fixtures/issue882/generic-refinement-edge-reference-template-1-samples.bin"
            ),
            include_bytes!("fixtures/issue882/generic-refinement-edge-template-1-samples.bin"),
        ),
    ];
    for (label, stream, reference, expected, first_pass) in cases {
        assert_eq!(reference.len(), 24, "{label}");
        assert_eq!(expected.len(), 24, "{label}");
        for row in 0..12 {
            for col in 0..12 {
                let actual = reference[row * 2 + col / 8] >> (7 - col % 8) & 1;
                let source = if row < 5 && col < 6 {
                    first_pass[(row + 19) * 3 + (col + 18) / 8] >> (7 - (col + 18) % 8) & 1
                } else {
                    0
                };
                assert_eq!(actual, source, "{label}: reference ({col},{row})");
            }
        }
        let mut complete = stream.to_vec();
        complete.extend_from_slice(&[0, 0, 0, 3, 49, 0, 1, 0, 0, 0, 0]);
        let decoded = decode_embedded(&complete, &[], DecodeLimits::default()).unwrap();
        let page = &decoded.pages[0];
        assert_eq!((page.width, page.height), (12, 12), "{label}");
        assert_eq!(
            page.pixels,
            PagePixels::Bilevel {
                data: expected.to_vec()
            },
            "{label}"
        );
    }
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

fn mixed_composition_variant(
    before_halftone: bool,
    operator: u8,
    initial: u8,
    x: u32,
    y: u32,
) -> Vec<u8> {
    let source = include_bytes!("fixtures/issue882/mixed-composition-page.jb2");
    assert_eq!(source.len(), 281);
    let mut page = source[..163].to_vec();
    page[27] |= 0x40 | (initial << 2); // Permit the region's operator override.
    let mut halftone = source[163..237].to_vec();
    let mut generic = source[237..270].to_vec();
    generic[19..23].copy_from_slice(&x.to_be_bytes());
    generic[23..27].copy_from_slice(&y.to_be_bytes());
    generic[27] = operator;
    if before_halftone {
        generic[..4].copy_from_slice(&20u32.to_be_bytes());
        halftone[..4].copy_from_slice(&21u32.to_be_bytes());
        page.extend(generic);
        page.extend(halftone);
    } else {
        page.extend(halftone);
        page.extend(generic);
    }
    page.extend_from_slice(&source[270..]);
    page
}

#[test]
fn mixed_text_halftone_generic_operators_order_and_clipping_match_external_pixels() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    // The generator combines the arithmetic text, Annex H halftone and MMR
    // generic regions on one page. Poppler 24.02.0 `pdfimages` and jbig2dec
    // 0.20 agree on the initial-zero rasters except AND-after at x=22: Poppler
    // retains a black bit where T.88's AND truth table requires white. With
    // initial one, both external decoders ignore the required OR background;
    // the two initial-one cases below follow T.88's operator truth table.
    for (label, before, operator, initial, x, y, digest) in [
        (
            "OR",
            false,
            0,
            0,
            22,
            0,
            "8bbe36602ccaccb27a2f7575facca1ca6bd26b9a6009ee79c16133a4f46e72cf",
        ),
        (
            "initial black",
            false,
            0,
            1,
            22,
            0,
            "cc4e43973c2a13b358753abb94c290d9ad958db9fd28d34b77abd0c04c5a1919",
        ),
        (
            "AND",
            false,
            1,
            0,
            22,
            0,
            "e95a1ddf47c865e137f7bd6f74658fc1c3a3ffe7b421d51187b7d9aa3da64353",
        ),
        (
            "XOR",
            false,
            2,
            0,
            22,
            0,
            "8bbe36602ccaccb27a2f7575facca1ca6bd26b9a6009ee79c16133a4f46e72cf",
        ),
        (
            "XNOR",
            false,
            3,
            1,
            22,
            0,
            "7016c7416c97deb9130063c596f755042000e5d5f917d90c365bb3adeafa5eb0",
        ),
        (
            "REPLACE after",
            false,
            4,
            0,
            22,
            0,
            "71c082b0062c1badc62b2214f02962acbfe887d01d4ebbacbd196cec96dc7753",
        ),
        (
            "AND before",
            true,
            1,
            0,
            22,
            0,
            "df6b81f670c5726b49073dbd7f90940c7bef7fabb7fd556999a8ddb5b0f4ae94",
        ),
        (
            "REPLACE before",
            true,
            4,
            0,
            22,
            0,
            "8bbe36602ccaccb27a2f7575facca1ca6bd26b9a6009ee79c16133a4f46e72cf",
        ),
        (
            "right edge clipping",
            false,
            4,
            0,
            36,
            7,
            "df6b81f670c5726b49073dbd7f90940c7bef7fabb7fd556999a8ddb5b0f4ae94",
        ),
    ] {
        let page = mixed_composition_variant(before, operator, initial, x, y);
        let document = decode_embedded(&page, &[], DecodeLimits::default()).unwrap();
        assert_eq!(
            (document.pages[0].width, document.pages[0].height),
            (37, 8),
            "{label}"
        );
        let PagePixels::Bilevel { data } = &document.pages[0].pixels else {
            panic!("{label}: expected bilevel page");
        };
        assert_eq!(data.len(), 40, "{label}");
        assert!(data.chunks_exact(5).all(|row| row[4] & 7 == 0), "{label}");
        assert_eq!(format!("{:x}", Sha256::digest(data)), digest, "{label}");
    }
}

#[test]
fn mixed_page_enforces_operator_override_and_colour_composition() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let mut page = mixed_composition_variant(false, 4, 0, 22, 0);
    page[27] &= !0x40; // Region REPLACE disagrees with page default OR.
    assert!(decode_embedded(&page, &[], DecodeLimits::default()).is_err());

    page[27] |= 0xc0; // Colour-capable page requires REPLACE for each region.
    assert!(decode_embedded(&page, &[], DecodeLimits::default())
        .unwrap_err()
        .to_string()
        .contains("colour page region composition"));
    page[103] = 4; // Text external operator.
    page[191] = 4; // Halftone external operator.
    let document = decode_embedded(&page, &[], DecodeLimits::default()).unwrap();
    let PagePixels::Color { coverage, .. } = &document.pages[0].pixels else {
        panic!("expected colour page");
    };
    assert_eq!(coverage.len(), 37 * 8);
    assert!(coverage.iter().any(|&pixel| pixel));
    assert!(coverage.iter().any(|&pixel| !pixel));
}

#[test]
fn halftone_region_rejects_non_pattern_and_missing_references() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};

    let source = include_bytes!("fixtures/issue882/annex-h-halftone-page.jb2");
    let mut isolated = source[..30].to_vec();
    isolated.extend_from_slice(&source[120..]);
    assert_eq!(&isolated[69..77], &[0, 0, 0, 13, 23, 0x20, 12, 2]);
    decode_embedded(&isolated, &[], DecodeLimits::default()).unwrap();

    isolated[5] |= 1; // Keep page information available as an invalid reference type.
    isolated[75] = 8; // Page information is prior and retained, but cannot serve as a pattern.
    let wrong_type = decode_embedded(&isolated, &[], DecodeLimits::default()).unwrap_err();
    assert!(
        matches!(&wrong_type, DecodeError::InvalidData(message)
            if message.contains("invalid segment reference type or count")),
        "{wrong_type}"
    );

    isolated[75] = 11; // No such prior segment exists in this isolated stream.
    assert!(matches!(
        decode_embedded(&isolated, &[], DecodeLimits::default()),
        Err(DecodeError::InvalidData(message))
            if message.contains("missing or forward segment reference")
    ));
}

#[test]
fn overlapping_halftone_operators_match_poppler_pixels() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let source = include_bytes!("fixtures/issue882/halftone-overlap-base.jb2");
    assert_eq!((source.len(), source[81]), (117, 1));
    // Poppler 24.02.0 decodes the ten PDFs produced by the adjacent oracle
    // generator to P4 1x1 rasters. jbig2dec 0.20 agrees in eight cases; it
    // returns black for XOR/XNOR with initial 1, contrary to the truth table.
    for (operator, from_zero, from_one) in [
        (0u8, 0x80, 0x80), // OR
        (1, 0, 0),         // AND
        (2, 0x80, 0),      // XOR
        (3, 0x80, 0),      // XNOR
        (4, 0x80, 0x80),   // REPLACE
    ] {
        for (initial, expected) in [(0u8, from_zero), (1, from_one)] {
            let mut stream = source.to_vec();
            stream[81] = 1 | operator << 4 | initial << 7;
            let decoded = decode_embedded(&stream, &[], DecodeLimits::default()).unwrap();
            assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (1, 1));
            assert_eq!(
                decoded.pages[0].pixels,
                PagePixels::Bilevel {
                    data: vec![expected]
                },
                "operator={operator}, initial={initial}"
            );
        }
    }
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
fn annex_h_halftone_arithmetic_templates_match_jbig2dec_pixels() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use sha2::{Digest, Sha256};

    let source = include_bytes!("fixtures/issue882/annex-h-halftone-page.jb2");
    let mut isolated = source[..30].to_vec();
    isolated.extend_from_slice(&source[120..]);
    // The arithmetic template selector changes; skip cases also shift the grid.
    // jbig2dec 0.20 `-e` decoded each generated stream to P4/64x56.
    for (flags, black_bits, digest) in [
        (
            0x00,
            422,
            "ebb9c3172b4ae788e2f4fd88fbefbcd8e6126ca3555ae73ec71800bd18b3fd63",
        ),
        (
            0x04,
            433,
            "7c29eb8f1e719ad996d6a93532ffd7033f082a8a68c16bcef3df338736c97f3d",
        ),
        (
            0x06,
            428,
            "f6d260aaaa5e19eb67254d4a2a23c29305ea232db8fa6a78502f8a01471d110e",
        ),
        (
            0x0c,
            303,
            "71b0a053dcbc90e1be22d3c999051b7d9ea48d6d43b1aaf684602cd7dedaf7a9",
        ),
        (
            0x0e,
            329,
            "efe59556f3deb580646850abcebf68fb1913632bda3f5d5992b7d45f8b950d4e",
        ),
    ] {
        isolated[98] = flags;
        let grid_origin = if flags & 0x08 != 0 { -1024i32 } else { 0 };
        isolated[107..111].copy_from_slice(&grid_origin.to_be_bytes());
        isolated[111..115].copy_from_slice(&grid_origin.to_be_bytes());
        let document = decode_embedded(&isolated, &[], DecodeLimits::default())
            .unwrap_or_else(|error| panic!("halftone flags {flags:#04x}: {error}"));
        let PagePixels::Bilevel { data } = &document.pages[0].pixels else {
            panic!("halftone flags {flags:#04x}: expected bilevel page");
        };
        assert_eq!(data.len(), 448);
        assert_eq!(
            data.iter().map(|byte| byte.count_ones()).sum::<u32>(),
            black_bits
        );
        assert_eq!(format!("{:x}", Sha256::digest(data)), digest);
    }
}

#[test]
fn annex_h_halftone_template0_skip_reuse_rejects_trailing_entropy() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let source = include_bytes!("fixtures/issue882/annex-h-halftone-page.jb2");
    let mut isolated = source[..30].to_vec();
    isolated.extend_from_slice(&source[120..]);
    isolated[107..111].copy_from_slice(&(-1024i32).to_be_bytes());
    isolated[111..115].copy_from_slice(&(-1024i32).to_be_bytes());
    // Template 0 with this shifted skip mask leaves surplus entropy bytes.
    isolated[98] = 0x08;
    let error = match decode_embedded(&isolated, &[], DecodeLimits::default()) {
        Ok(_) => panic!("expected trailing entropy"),
        Err(error) => error,
    };
    assert!(
        error
            .to_string()
            .contains("arithmetic block has unconsumed bytes"),
        "{error}"
    );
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
fn four_mmr_halftone_planes_render_all_sixteen_arithmetic_patterns() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let streams: [&[u8]; 4] = [
        include_bytes!("fixtures/issue882/pattern-matrix-template-0.jb2"),
        include_bytes!("fixtures/issue882/pattern-matrix-template-1.jb2"),
        include_bytes!("fixtures/issue882/pattern-matrix-template-2.jb2"),
        include_bytes!("fixtures/issue882/pattern-matrix-template-3.jb2"),
    ];
    let oracles: [&[u8]; 4] = [
        include_bytes!("fixtures/issue882/pattern-matrix-template-0.pbm"),
        include_bytes!("fixtures/issue882/pattern-matrix-template-1.pbm"),
        include_bytes!("fixtures/issue882/pattern-matrix-template-2.pbm"),
        include_bytes!("fixtures/issue882/pattern-matrix-template-3.pbm"),
    ];
    for (template, (stream, oracle)) in streams.into_iter().zip(oracles).enumerate() {
        assert_eq!(&oracle[..8], b"P4\n64 4\n");
        let page = &decode_embedded(stream, &[], DecodeLimits::default())
            .unwrap_or_else(|error| panic!("template {template}: {error}"))
            .pages[0];
        assert_eq!((page.width, page.height), (64, 4));
        assert_eq!(
            page.pixels,
            PagePixels::Bilevel {
                data: oracle[8..].to_vec()
            },
            "template {template}"
        );
    }
}

#[test]
fn libtiff_mmr_pattern_dictionary_matches_two_decoders() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};
    use sha2::{Digest, Sha256};

    let source = include_bytes!("fixtures/issue882/annex-h-halftone-page.jb2");
    let mmr = include_bytes!("fixtures/issue882/pattern-mmr-4x4x16.mmr");
    assert_eq!(mmr.len(), 70);
    assert_eq!(
        format!("{:x}", Sha256::digest(mmr)),
        "0940561c52e8117de23a5247d36ed69041537ad5df739d75ff38bbec321956e5"
    );
    let isolate = |encoded: &[u8]| {
        let mut pattern_header = source[120..131].to_vec();
        let mut pattern_payload = vec![1, 4, 4, 0, 0, 0, 15];
        pattern_payload.extend_from_slice(encoded);
        pattern_header[7..11].copy_from_slice(&(pattern_payload.len() as u32).to_be_bytes());
        let mut stream = source[..30].to_vec();
        stream.extend_from_slice(&pattern_header);
        stream.extend_from_slice(&pattern_payload);
        stream.extend_from_slice(&source[159..]);
        stream
    };
    let isolated = isolate(mmr);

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

    // T.88 6.2.6 permits EOFB omission when the pattern dictionary's MMR
    // byte count is known. Here the marker begins at bit 530; retain the
    // first two coded bits of the last byte and its zero byte fill.
    assert_eq!(&mmr[67..], &[0x04, 0x00, 0x40]);
    let without_eofb = isolate(&mmr[..67]);
    assert_eq!(
        decode_embedded(&without_eofb, &[], DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        document.pages[0].pixels
    );

    let mut with_trailer = mmr.to_vec();
    with_trailer.push(0x5a);
    assert_eq!(
        decode_embedded(&isolate(&with_trailer), &[], DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        document.pages[0].pixels
    );
    let mut markerless_trailer = mmr[..67].to_vec();
    markerless_trailer.push(0x5a);
    assert!(matches!(
        decode_embedded(&isolate(&markerless_trailer), &[], DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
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
    let mut nonzero_plane_pad = stream.to_vec();
    let plane_start = nonzero_plane_pad
        .windows(mmr.len())
        .rposition(|window| window == mmr)
        .unwrap();
    nonzero_plane_pad[plane_start + 3] |= 0x0f;
    assert_eq!(
        decode_embedded(&nonzero_plane_pad, &[], DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        document.pages[0].pixels
    );
    // Pattern dictionaries have a known MMR byte count, so EOFB is
    // optional. Poppler 24.02.0 renders the markerless PDF as P4 2x1,
    // raster 0x40.
    assert_eq!(&stream[48..52], mmr);
    let mut markerless_pattern = stream.to_vec();
    markerless_pattern[37..41].copy_from_slice(&8u32.to_be_bytes());
    markerless_pattern.drain(49..52);
    assert_eq!(
        decode_embedded(&markerless_pattern, &[], DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        document.pages[0].pixels
    );
    let mut trailing_pattern = stream.to_vec();
    trailing_pattern[37..41].copy_from_slice(&12u32.to_be_bytes());
    trailing_pattern.insert(52, 0x5a);
    assert_eq!(
        decode_embedded(&trailing_pattern, &[], DecodeLimits::default())
            .unwrap()
            .pages[0]
            .pixels,
        document.pages[0].pixels
    );
    let mut markerless_trailer = markerless_pattern;
    markerless_trailer[37..41].copy_from_slice(&9u32.to_be_bytes());
    markerless_trailer.insert(49, 0x5a);
    assert!(matches!(
        decode_embedded(&markerless_trailer, &[], DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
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

    // T.88 6.2.6 requires EOFB for a gray-scale (halftone) plane because
    // its byte count is not known until the marker is reached.
    let mut missing_eofb = stream.to_vec();
    let plane_start = missing_eofb
        .windows(mmr.len())
        .rposition(|window| window == mmr)
        .unwrap();
    missing_eofb[plane_start + 2] = 0xff;
    assert!(matches!(
        decode_embedded(&missing_eofb, &[], DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
    ));
}

#[test]
fn single_pattern_halftone_grid_matches_poppler_without_bitplanes() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use oxidize_pdf::parser::filters::decode_stream_with_limit;
    use oxidize_pdf::parser::objects::{PdfDictionary, PdfName, PdfObject};
    use oxidize_pdf::parser::ParseOptions;

    let stream = include_bytes!("fixtures/issue882/mmr-halftone-single-pattern-grid-page.jb2");
    let document = decode_embedded(stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!((document.pages[0].width, document.pages[0].height), (4, 1));
    assert_eq!(
        document.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0x50] }
    );
    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JBIG2Decode".into())),
    );
    let embedded = &stream[..stream.len() - 11];
    assert_eq!(
        decode_stream_with_limit(embedded, &dict, &ParseOptions::default(), 1).unwrap(),
        [0xaf]
    );
    assert!(decode_stream_with_limit(embedded, &dict, &ParseOptions::default(), 0).is_err());
}

#[test]
fn empty_halftone_grid_returns_default_pixels_for_mmr_and_arithmetic() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use oxidize_pdf::parser::filters::decode_stream_with_limit;
    use oxidize_pdf::parser::objects::{PdfDictionary, PdfName, PdfObject};
    use oxidize_pdf::parser::ParseOptions;

    let mmr = include_bytes!("fixtures/issue882/mmr-halftone-zero-grid-page.jb2");
    let arithmetic = include_bytes!("fixtures/issue882/arithmetic-halftone-zero-grid-page.jb2");
    let mut dict = PdfDictionary::new();
    dict.insert(
        "Filter".into(),
        PdfObject::Name(PdfName("JBIG2Decode".into())),
    );
    for (mode, stream) in [
        ("MMR", mmr.as_slice()),
        ("arithmetic", arithmetic.as_slice()),
    ] {
        let decoded = decode_embedded(stream, &[], DecodeLimits::default()).unwrap();
        assert_eq!(
            (decoded.pages[0].width, decoded.pages[0].height),
            (2, 1),
            "{mode}"
        );
        assert_eq!(
            decoded.pages[0].pixels,
            PagePixels::Bilevel { data: vec![0] },
            "{mode}"
        );
        let embedded = &stream[..stream.len() - 11];
        assert_eq!(
            decode_stream_with_limit(embedded, &dict, &ParseOptions::default(), 1).unwrap(),
            [0xff],
            "{mode}"
        );
        assert!(
            decode_stream_with_limit(embedded, &dict, &ParseOptions::default(), 0).is_err(),
            "{mode}"
        );
    }

    let mut missing_eofb = mmr.to_vec();
    missing_eofb[60..64].copy_from_slice(&38u32.to_be_bytes());
    missing_eofb.drain(102..105);
    assert!(decode_embedded(&missing_eofb, &[], DecodeLimits::default()).is_err());

    let mut invalid_eofb = mmr.to_vec();
    invalid_eofb[104] = 2;
    assert!(decode_embedded(&invalid_eofb, &[], DecodeLimits::default()).is_err());

    let mut unterminated = arithmetic.to_vec();
    unterminated[103] = 0;
    assert!(decode_embedded(&unterminated, &[], DecodeLimits::default()).is_err());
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
fn coloured_intermediate_generic_refines_to_black_at_region_position() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let mut page = include_bytes!("fixtures/issue882/jbig2-auxiliary-generic-page.jb2").to_vec();
    page[11..15].copy_from_slice(&2u32.to_be_bytes());
    page[27] |= 0x80;
    page[49..53].copy_from_slice(&1u32.to_be_bytes());
    page[57] |= 0x08;
    page[37..41].copy_from_slice(&23u32.to_be_bytes());
    page.splice(60..60, 4u32.to_be_bytes());
    page[84..88].copy_from_slice(&1u32.to_be_bytes());
    page.extend_from_slice(&[0, 0, 0, 3, 49, 0, 1, 0, 0, 0, 0]);

    let decoded = decode_embedded(&page, &[], DecodeLimits::default()).unwrap();
    assert_eq!((decoded.pages[0].width, decoded.pages[0].height), (2, 1));
    assert_eq!(
        decoded.pages[0].pixels,
        PagePixels::Color {
            palette: vec![PaletteColor {
                color_space: ColorSpace::Rgb,
                samples: ComponentSamples::U8([0, 0, 0]),
            }],
            indices: vec![0, 0],
            coverage: vec![false, true],
        }
    );
}

#[test]
fn coloured_intermediate_text_feeds_bilevel_refinement() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};

    let globals = include_bytes!("fixtures/issue882/custom-text-globals.jb2");
    let mut page = include_bytes!("fixtures/issue882/custom-text-page.jb2").to_vec();
    page[27] |= 0xe2; // Colour, override, auxiliary buffers and refinements.
    page[34] = 4; // Intermediate text.
    page[41..45].copy_from_slice(&56u32.to_be_bytes());
    page[61] = 0x0c; // Colour and external REPLACE.
    page.splice(89..89, [1, 1, 0, 0, 0, 1, 1, 4, 0, 0, 0, 12]);
    let refinement = [
        0, 0, 0, 1, 0, 0, 0, 1, // Region dimensions.
        0, 0, 0, 0, 0, 0, 0, 0, // Origin.
        4, 1, 0xff, 0xac, // REPLACE, template 1 and arithmetic bitmap.
    ];
    let mut segment = vec![0, 0, 0, 7, 42, 0x23, 6, 1];
    segment.extend_from_slice(&(refinement.len() as u32).to_be_bytes());
    segment.extend_from_slice(&refinement);
    page.splice(101..101, segment);

    let decoded = decode_embedded(&page, globals, DecodeLimits::default()).unwrap();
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
}

#[test]
fn libtiff_mmr_halftone_two_planes_reconstruct_gray_indices() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeError, DecodeLimits};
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
    let mut missing_second_eofb = stream.to_vec();
    let second_plane = missing_second_eofb
        .windows(zero_plane.len())
        .position(|window| window == zero_plane)
        .unwrap();
    missing_second_eofb[second_plane + 2] = 0xff;
    assert!(matches!(
        decode_embedded(&missing_second_eofb, &[], DecodeLimits::default()),
        Err(DecodeError::InvalidData(_))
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
fn arithmetic_halftone_skip_mixed_grid_matches_jbig2dec_and_t88() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use oxidize_pdf::parser::{
        filters::decode_stream_with_limit,
        objects::{PdfDictionary, PdfName, PdfObject},
        ParseOptions,
    };
    use sha2::{Digest, Sha256};

    let stream = include_bytes!("fixtures/issue882/arithmetic-halftone-skip-mixed-page.jb2");
    assert_eq!(
        format!("{:x}", Sha256::digest(stream)),
        "c6d694679d0cc2a0c21fb4008a84bbefa92511fe4c4500fe28752cb4eeccda91"
    );
    let document = decode_embedded(stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!((document.pages[0].width, document.pages[0].height), (1, 1));
    assert_eq!(
        document.pages[0].pixels,
        PagePixels::Bilevel { data: vec![0x80] }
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
        [0x7f]
    );
    assert!(decode_stream_with_limit(
        &stream[..stream.len() - 11],
        &dict,
        &ParseOptions::default(),
        0
    )
    .is_err());
}

#[test]
fn arithmetic_halftone_skip_two_planes_selects_third_pattern() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use oxidize_pdf::parser::{
        filters::decode_stream_with_limit,
        objects::{PdfDictionary, PdfName, PdfObject},
        ParseOptions,
    };
    use sha2::{Digest, Sha256};

    let stream =
        include_bytes!("fixtures/issue882/arithmetic-halftone-skip-three-patterns-page.jb2");
    assert_eq!(
        format!("{:x}", Sha256::digest(stream)),
        "025bfc7701f2ee2f39c869163c35f06f7df656156b1a7787a265927f97adb9ad"
    );
    let document = decode_embedded(stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!((document.pages[0].width, document.pages[0].height), (2, 3));
    assert_eq!(
        document.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0x80, 0x40, 0x80]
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
            3
        )
        .unwrap(),
        [0x7f, 0xbf, 0x7f]
    );
    assert!(decode_stream_with_limit(
        &stream[..stream.len() - 11],
        &dict,
        &ParseOptions::default(),
        2
    )
    .is_err());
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
fn mmr_halftone_shifted_grid_matches_poppler_and_jbig2dec() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use oxidize_pdf::parser::{
        filters::decode_stream_with_limit,
        objects::{PdfDictionary, PdfName, PdfObject},
        ParseOptions,
    };
    use sha2::{Digest, Sha256};

    let stream = include_bytes!("fixtures/issue882/mmr-halftone-shifted-grid-3x2-page.jb2");
    assert_eq!(
        format!("{:x}", Sha256::digest(stream)),
        "d86f90141f94703a672086553aa957b8577b930758b424df240f11747c873473"
    );
    // The 3x2 grid rows 101/010 are shifted by one pixel on a 4x3 page.
    // jbig2dec extracts native rows 00, 50, 20; Poppler's PDF samples
    // contain their complemented visible bits.
    let document = decode_embedded(stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!((document.pages[0].width, document.pages[0].height), (4, 3));
    assert_eq!(
        document.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0x00, 0x50, 0x20]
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
            3
        )
        .unwrap(),
        [0xff, 0xaf, 0xdf]
    );
    assert!(decode_stream_with_limit(
        &stream[..stream.len() - 11],
        &dict,
        &ParseOptions::default(),
        2
    )
    .is_err());
}

#[test]
fn mmr_halftone_rotated_grid_matches_poppler_and_jbig2dec() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use oxidize_pdf::parser::{
        filters::decode_stream_with_limit,
        objects::{PdfDictionary, PdfName, PdfObject},
        ParseOptions,
    };
    use sha2::{Digest, Sha256};

    let stream = include_bytes!("fixtures/issue882/mmr-halftone-rotated-grid-3x2-page.jb2");
    assert_eq!(
        format!("{:x}", Sha256::digest(stream)),
        "e8a2565e1ea28fb980967cf30f7ce02222134f65e5861edead66ba574c070026"
    );
    // Origin (2,2), grid vectors (0,1) and (1,0): the 3x2 index grid
    // rotates onto native rows 20,10,20 in a 4x3 page.
    let document = decode_embedded(stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!((document.pages[0].width, document.pages[0].height), (4, 3));
    assert_eq!(
        document.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0x20, 0x10, 0x20]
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
            3
        )
        .unwrap(),
        [0xdf, 0xef, 0xdf]
    );
    assert!(decode_stream_with_limit(
        &stream[..stream.len() - 11],
        &dict,
        &ParseOptions::default(),
        2
    )
    .is_err());
}

#[test]
fn mmr_halftone_fractional_grid_matches_poppler_and_jbig2dec() {
    use oxidize_pdf::parser::filter_impls::jbig2::{decode_embedded, DecodeLimits};
    use oxidize_pdf::parser::{
        filters::decode_stream_with_limit,
        objects::{PdfDictionary, PdfName, PdfObject},
        ParseOptions,
    };
    use sha2::{Digest, Sha256};

    let stream = include_bytes!("fixtures/issue882/mmr-halftone-fractional-grid-3x2-page.jb2");
    assert_eq!(
        format!("{:x}", Sha256::digest(stream)),
        "8e5afe558e6f86e1a7184429e3797110d08dd07c5326cbfaf355a022f626d50c"
    );
    // Fixed point grid vectors (384,128) place the three black cells
    // at (4,0), (1,1), and (3,2) on a 5x4 page.
    let document = decode_embedded(stream, &[], DecodeLimits::default()).unwrap();
    assert_eq!((document.pages[0].width, document.pages[0].height), (5, 4));
    assert_eq!(
        document.pages[0].pixels,
        PagePixels::Bilevel {
            data: vec![0x08, 0x40, 0x10, 0x00]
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
            4
        )
        .unwrap(),
        [0xf7, 0xbf, 0xef, 0xff]
    );
    assert!(decode_stream_with_limit(
        &stream[..stream.len() - 11],
        &dict,
        &ParseOptions::default(),
        3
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
