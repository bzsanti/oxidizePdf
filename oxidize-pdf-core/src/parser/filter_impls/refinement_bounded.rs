//! T.88 6.3 refinement using already decoded pixels and a reference bitmap.
use super::{
    decode_budget::{invalid, DecodeBudget},
    generic_region::{AtPixel, Bitmap},
    mq_coder::{MQContext, MQDecoder},
};
use crate::parser::filter_impls::jbig2::contracts::DecodeResult;

pub(super) struct Refinement {
    template: u8,
    at: Vec<AtPixel>,
    contexts: Vec<MQContext>,
}

pub(super) struct Geometry {
    pub width: u32,
    pub height: u32,
    pub reference_dx: i64,
    pub reference_dy: i64,
}

fn pixel(bitmap: &Bitmap, x: i64, y: i64) -> u8 {
    if x < 0 || y < 0 || x >= i64::from(bitmap.width()) || y >= i64::from(bitmap.height()) {
        0
    } else {
        bitmap.get_pixel(x as u32, y as u32)
    }
}

impl Refinement {
    pub fn new(template: u8, at: &[AtPixel], budget: &mut DecodeBudget) -> DecodeResult<Self> {
        if template > 1
            || (template == 0
                && (at.len() != 2 || at[0].dy > 0 || (at[0].dy == 0 && at[0].dx >= 0)))
            || (template == 1 && !at.is_empty())
        {
            return Err(invalid("invalid refinement template or adaptive pixels"));
        }
        let count = if template == 0 { 8192 } else { 1024 };
        Ok(Self {
            template,
            at: budget.copy(at)?,
            contexts: budget.repeat(count, MQContext::new())?,
        })
    }

    pub fn with_contexts(
        template: u8,
        at: &[AtPixel],
        contexts: Vec<MQContext>,
        budget: &mut DecodeBudget,
    ) -> DecodeResult<Self> {
        let expected = if template == 0 { 8192 } else { 1024 };
        if template > 1
            || (template == 0
                && (at.len() != 2 || at[0].dy > 0 || (at[0].dy == 0 && at[0].dx >= 0)))
            || (template == 1 && !at.is_empty())
            || contexts.len() != expected
        {
            return Err(invalid(
                "invalid retained refinement template, adaptive pixels, or context count",
            ));
        }
        Ok(Self {
            template,
            at: budget.copy(at)?,
            contexts,
        })
    }

    pub fn into_contexts(self) -> Vec<MQContext> {
        self.contexts
    }

    pub fn decode(
        &mut self,
        decoder: &mut MQDecoder<'_>,
        reference: &Bitmap,
        geometry: Geometry,
        budget: &mut DecodeBudget,
    ) -> DecodeResult<Bitmap> {
        self.decode_with_prediction(decoder, reference, geometry, false, budget)
    }

    pub fn decode_with_prediction(
        &mut self,
        decoder: &mut MQDecoder<'_>,
        reference: &Bitmap,
        geometry: Geometry,
        typical_prediction: bool,
        budget: &mut DecodeBudget,
    ) -> DecodeResult<Bitmap> {
        let mut output = budget.allocate_bitmap(geometry.width, geometry.height, 0)?;
        let mut ltp = 0u8;
        let ltp_context = if self.template == 0 { 0x100 } else { 0x40 };
        let current = if self.template == 0 {
            [
                (i64::from(self.at[0].dx), i64::from(self.at[0].dy)),
                (0, -1),
                (1, -1),
                (-1, 0),
            ]
        } else {
            [(-1, -1), (0, -1), (1, -1), (-1, 0)]
        };
        let reference_zero = if self.template == 0 {
            [
                (i64::from(self.at[1].dx), i64::from(self.at[1].dy)),
                (0, -1),
                (1, -1),
                (-1, 0),
                (0, 0),
                (1, 0),
                (-1, 1),
                (0, 1),
                (1, 1),
            ]
        } else {
            [(0, 0); 9]
        };
        let reference_one = [(0, -1), (-1, 0), (0, 0), (1, 0), (0, 1), (1, 1)];
        let offsets: &[(i64, i64)] = if self.template == 0 {
            &reference_zero
        } else {
            &reference_one
        };
        for y in 0..geometry.height {
            if typical_prediction {
                ltp ^= decoder.decode(&mut self.contexts[ltp_context]);
            }
            for x in 0..geometry.width {
                let x = i64::from(x);
                let y = i64::from(y);
                let rx = x - geometry.reference_dx;
                let ry = y - geometry.reference_dy;
                if typical_prediction && ltp != 0 {
                    let predicted = pixel(reference, rx, ry);
                    if (-1..=1).all(|dy| {
                        (-1..=1).all(|dx| pixel(reference, rx + dx, ry + dy) == predicted)
                    }) {
                        output.set_pixel(x as u32, y as u32, predicted);
                        continue;
                    }
                }
                let mut context = 0usize;
                // The encoded context layout places reference pixels above
                // the four already decoded output pixels. The row-prediction
                // context (0x100 or 0x40) shares this same MQ context array.
                for (dx, dy) in offsets {
                    context = (context << 1) | usize::from(pixel(reference, rx + dx, ry + dy));
                }
                for (dx, dy) in current {
                    context = (context << 1) | usize::from(pixel(&output, x + dx, y + dy));
                }
                let value = decoder.decode(&mut self.contexts[context]);
                output.set_pixel(x as u32, y as u32, value);
            }
        }
        Ok(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refinement_dimensions_are_checked_before_allocating_pixels() {
        let mut budget = DecodeBudget::with_work_limit(8, 4);
        let mut refinement = Refinement::new(1, &[], &mut budget).unwrap();
        let reference = Bitmap::new(1, 1).unwrap();
        let mut decoder = MQDecoder::new_strict(&[0xff, 0xac]).unwrap();
        for width in [0, 65_536, u32::MAX] {
            let error = refinement
                .decode(
                    &mut decoder,
                    &reference,
                    Geometry {
                        width,
                        height: 1,
                        reference_dx: 0,
                        reference_dy: 0,
                    },
                    &mut budget,
                )
                .unwrap_err();
            use crate::parser::filter_impls::jbig2::{DecodeError, LimitKind};
            if width == 0 {
                assert!(matches!(error, DecodeError::InvalidData(_)), "{error}");
            } else {
                assert!(
                    matches!(
                        error,
                        DecodeError::ResourceLimit {
                            resource: LimitKind::Work,
                            limit: 4
                        }
                    ),
                    "{error}"
                );
            }
        }
    }
}
