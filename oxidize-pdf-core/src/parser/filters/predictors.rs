//! PNG predictor reconstruction in the existing owned stream buffer.
use super::{
    paeth_predictor, predictor_dimension, predictor_integer, ParseError, ParseResult, PdfDictionary,
};
use crate::parser::filter_impls::decode_budget::DecodeBudget;
use crate::parser::filter_impls::jbig2::{contracts::DecodeResult, LimitKind};

pub(super) fn apply(data: Vec<u8>, predictor: i64, params: &PdfDictionary) -> ParseResult<Vec<u8>> {
    match predictor {
        1 => Ok(data),
        10..=15 => png(data, params),
        _ => Err(ParseError::StreamDecodeError(format!(
            "unsupported predictor {predictor}"
        ))),
    }
}

pub(crate) fn apply_budgeted(
    data: Vec<u8>,
    params: Option<&PdfDictionary>,
    budget: &mut DecodeBudget,
) -> DecodeResult<Vec<u8>> {
    let Some(params) = params else {
        return Ok(data);
    };
    let predictor = predictor_integer(params, "Predictor", 1)?;
    if matches!(predictor, 10..=15) {
        budget.reserve(&[(LimitKind::Work, data.len() as u64)])?;
    }
    apply(data, predictor, params).map_err(Into::into)
}

fn png(mut data: Vec<u8>, params: &PdfDictionary) -> ParseResult<Vec<u8>> {
    // Validate signed values and types before converting or allocating rows.
    let columns = predictor_dimension(params, "Columns")?;
    let colors = predictor_dimension(params, "Colors")?;
    let bpc = predictor_integer(params, "BitsPerComponent", 8)?;
    if !matches!(bpc, 1 | 2 | 4 | 8 | 16) {
        return Err(ParseError::StreamDecodeError(format!(
            "PNG predictor: unsupported BitsPerComponent {bpc}"
        )));
    }
    let bpc = bpc as usize;
    let bytes_per_pixel = colors
        .checked_mul(bpc)
        .and_then(|bits| bits.checked_add(7))
        .map(|bits| bits / 8)
        .ok_or_else(|| ParseError::StreamDecodeError("PNG predictor pixel size overflow".into()))?;

    // Each PNG row contains the full sample payload plus one filter byte.
    // `/Columns` counts pixels, not bytes, for multi-component images.
    let row_bytes = columns
        .checked_mul(colors)
        .and_then(|samples| samples.checked_mul(bpc))
        .and_then(|bits| bits.checked_add(7))
        .map(|bits| bits / 8)
        .ok_or_else(|| ParseError::StreamDecodeError("PNG predictor row size overflow".into()))?;
    let row_size = row_bytes
        .checked_add(1)
        .ok_or_else(|| ParseError::StreamDecodeError("PNG predictor row size overflow".into()))?;

    if data.len() % row_size != 0 {
        return Err(ParseError::StreamDecodeError(
            "PNG predictor: data length not multiple of row size".to_string(),
        ));
    }

    let rows = data.len() / row_size;
    for row in 0..rows {
        let source = row * row_size;
        let destination = row * row_bytes;
        let filter = data[source];
        if filter > 4 {
            return Err(ParseError::StreamDecodeError(format!(
                "PNG predictor: unknown filter type {filter}"
            )));
        }
        for column in 0..row_bytes {
            let left = if column >= bytes_per_pixel {
                data[destination + column - bytes_per_pixel]
            } else {
                0
            };
            let up = if row != 0 {
                data[destination + column - row_bytes]
            } else {
                0
            };
            let upper_left = if row != 0 && column >= bytes_per_pixel {
                data[destination + column - row_bytes - bytes_per_pixel]
            } else {
                0
            };
            let prediction = match filter {
                0 => 0,
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                4 => paeth_predictor(left, up, upper_left),
                _ => unreachable!(),
            };
            // Destination precedes source, so compaction cannot overwrite an unread sample.
            data[destination + column] = data[source + 1 + column].wrapping_add(prediction);
        }
    }
    data.truncate(rows * row_bytes);
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::filter_impls::jbig2::{DecodeError, DecodeLimits};
    use crate::parser::objects::PdfObject;

    fn params(columns: i64, colors: i64, bits: i64) -> PdfDictionary {
        let mut result = PdfDictionary::new();
        for (key, value) in [
            ("Predictor", 15),
            ("Columns", columns),
            ("Colors", colors),
            ("BitsPerComponent", bits),
        ] {
            result.insert(key.into(), PdfObject::Integer(value));
        }
        result
    }

    #[test]
    fn all_png_filters_reconstruct_known_rows_without_extra_storage() {
        let cases = [
            [0, 10, 20, 30, 0, 11, 22, 33],
            [1, 10, 10, 10, 1, 11, 11, 11],
            [2, 10, 20, 30, 2, 1, 2, 3],
            [3, 10, 15, 20, 3, 6, 7, 7],
            [4, 10, 10, 10, 4, 1, 2, 3],
        ];
        for bytes in cases {
            for work in [7, 8] {
                let data = bytes.to_vec();
                let pointer = data.as_ptr();
                let mut budget = DecodeBudget::configured(
                    DecodeLimits {
                        max_work: work,
                        max_allocation_bytes: 0,
                        ..DecodeLimits::default()
                    },
                    0,
                )
                .unwrap();
                let decoded = apply_budgeted(data, Some(&params(3, 1, 8)), &mut budget);
                if work == 7 {
                    assert!(matches!(
                        decoded,
                        Err(DecodeError::ResourceLimit {
                            resource: LimitKind::Work,
                            ..
                        })
                    ));
                } else {
                    let decoded = decoded.unwrap();
                    assert_eq!(decoded, [10, 20, 30, 11, 22, 33]);
                    assert_eq!(decoded.as_ptr(), pointer);
                }
            }
        }
    }

    #[test]
    fn packed_rows_and_six_byte_pixels_use_the_correct_stride() {
        assert_eq!(
            apply(vec![1, 0xa8, 2, 0x08], 15, &params(5, 1, 1)).unwrap(),
            [0xa8, 0xb0]
        );
        let data = vec![1, 1, 2, 3, 4, 5, 6, 1, 2, 3, 4, 5, 6];
        assert_eq!(
            apply(data, 15, &params(2, 3, 16)).unwrap(),
            [1, 2, 3, 4, 5, 6, 2, 4, 6, 8, 10, 12]
        );
    }
}
