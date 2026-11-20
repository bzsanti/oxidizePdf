use super::*;
use crate::parser::filter_impls::jbig2::contracts::DecodeResult;
use crate::parser::filter_impls::{
    decode_budget::{invalid, DecodeBudget},
    generic_bounded::{arithmetic_pixels, context_bits},
    mq_coder::{MQContext, MQDecoder},
};

pub(crate) fn decode_patterns(
    data: &[u8],
    flags: &PatternDictFlags,
    budget: &mut DecodeBudget,
) -> DecodeResult<PatternDictionary> {
    let count = flags
        .gray_max
        .checked_add(1)
        .filter(|count| *count <= 65_535)
        .ok_or_else(|| invalid("pattern count exceeds limit"))?;
    let pw = u32::from(flags.pattern_width);
    let ph = u32::from(flags.pattern_height);
    let width = pw
        .checked_mul(count)
        .ok_or_else(|| invalid("collective pattern width overflow"))?;
    let collective = if flags.uses_mmr {
        let params = GenericRegionParams {
            width,
            height: ph,
            is_mmr: true,
            ..Default::default()
        };
        super::super::generic_bounded::decode(data, &params, budget)?
    } else {
        let count = 1 << context_bits(flags.template);
        let mut contexts = budget.repeat(count, MQContext::new())?;
        let mut decoder = MQDecoder::new_strict(data)?;
        let at = [(-(pw as i32), 0), (-3, -1), (2, -2), (-2, -2)];
        let n = if flags.template == Template::Template0 {
            4
        } else {
            1
        };
        let collective = arithmetic_pixels(
            &mut decoder,
            &mut contexts,
            width,
            ph,
            flags.template,
            &at[..n],
            false,
            false,
            None,
            budget,
        )?;
        decoder.ensure_terminated()?;
        collective
    };
    let mut dict = PatternDictionary::new(flags.pattern_width, flags.pattern_height);
    dict.patterns = budget.vector(count as usize)?;
    for i in 0..count {
        let mut bitmap = budget.allocate_bitmap(pw, ph, 0)?;
        for y in 0..ph {
            for x in 0..pw {
                bitmap.set_pixel(x, y, collective.get_pixel(i * pw + x, y));
            }
        }
        dict.patterns.push(bitmap);
    }
    Ok(dict)
}

pub(crate) fn decode_halftone(
    data: &[u8],
    width: u32,
    height: u32,
    f: &HalftoneRegionFlags,
    patterns: &PatternDictionary,
    budget: &mut DecodeBudget,
) -> DecodeResult<Bitmap> {
    let gw = f.grid_width;
    let gh = f.grid_height;
    let count = patterns.pattern_count();
    if count == 0 {
        return Err(invalid("missing pattern dictionary"));
    }
    if f.uses_mmr && (f.enable_skip || f.template != Template::Template0) {
        return Err(invalid("invalid MMR halftone flags"));
    }
    let mut previous = budget.allocate_bitmap(gw, gh, 0)?;
    let size = gw as usize * gh as usize;
    let position = |x: u32, y: u32| {
        let rx = i64::from(f.grid_vector_x);
        let ry = i64::from(f.grid_vector_y);
        (
            (i64::from(f.grid_offset_x) + i64::from(y) * ry + i64::from(x) * rx) >> 8,
            (i64::from(f.grid_offset_y) + i64::from(y) * rx - i64::from(x) * ry) >> 8,
        )
    };
    let first = patterns.get_pattern(0).unwrap();
    let mut skip = budget.repeat(size, false)?;
    if f.enable_skip {
        for y in 0..gh {
            for x in 0..gw {
                let (px, py) = position(x, y);
                skip[y as usize * gw as usize + x as usize] = px + i64::from(first.width()) <= 0
                    || py + i64::from(first.height()) <= 0
                    || px >= i64::from(width)
                    || py >= i64::from(height);
            }
        }
    }
    let planes = usize::BITS - (count - 1).leading_zeros();
    let mut values = budget.repeat(size, 0u32)?;
    let mut offset = 0;
    let context_count = 1 << context_bits(f.template);
    let mut contexts = budget.repeat(context_count, MQContext::new())?;
    let mut arithmetic = if !f.uses_mmr && planes > 0 {
        Some(MQDecoder::new_strict(data)?)
    } else {
        None
    };
    let at = [
        (
            if matches!(f.template, Template::Template0 | Template::Template1) {
                3
            } else {
                2
            },
            -1,
        ),
        (-3, -1),
        (2, -2),
        (-2, -2),
    ];
    for bit in (0..planes).rev() {
        let mut plane = if let Some(decoder) = arithmetic.as_mut() {
            let n = if f.template == Template::Template0 {
                4
            } else {
                1
            };
            arithmetic_pixels(
                decoder,
                &mut contexts,
                gw,
                gh,
                f.template,
                &at[..n],
                false,
                false,
                if f.enable_skip { Some(&skip) } else { None },
                budget,
            )?
        } else {
            use crate::parser::objects::{PdfDictionary, PdfObject};
            let mut dict = PdfDictionary::new();
            for (key, value) in [("K", -1), ("Columns", i64::from(gw)), ("Rows", 0)] {
                dict.insert(key.into(), PdfObject::Integer(value));
            }
            dict.insert("BlackIs1".into(), PdfObject::Boolean(true));
            let packed_size = budget.bitmap(gw, gh)?;
            budget.charge(gw as usize * 4 + 4)?;
            let (bytes, consumed) = super::super::ccitt_bounded::decode_with_consumed(
                &data[offset..],
                Some(&dict),
                packed_size,
            )?;
            if bytes.len() != packed_size {
                return Err(invalid("halftone plane height mismatch"));
            }
            offset += consumed;
            Bitmap::from_budgeted_data(gw, gh, bytes)
        };
        for (byte, previous) in plane.data_mut().iter_mut().zip(previous.data()) {
            *byte ^= *previous;
        }
        for y in 0..gh {
            for x in 0..gw {
                values[y as usize * gw as usize + x as usize] |=
                    u32::from(plane.get_pixel(x, y)) << bit;
            }
        }
        previous = plane;
    }
    if let Some(decoder) = arithmetic.as_ref() {
        decoder.ensure_terminated()?;
    }
    let mut bitmap = budget.allocate_bitmap(width, height, f.default_pixel)?;
    for y in 0..gh {
        for x in 0..gw {
            let index = y as usize * gw as usize + x as usize;
            if skip[index] {
                continue;
            }
            let pattern = patterns
                .get_pattern(values[index] as usize)
                .ok_or_else(|| invalid("halftone pattern index out of range"))?;
            budget.pixels(pattern.width(), pattern.height())?;
            let (px, py) = position(x, y);
            let px = i32::try_from(px).map_err(|_| invalid("halftone coordinate overflow"))?;
            let py = i32::try_from(py).map_err(|_| invalid("halftone coordinate overflow"))?;
            bitmap.combine(pattern, f.combination_operator, px, py);
        }
    }
    Ok(bitmap)
}
