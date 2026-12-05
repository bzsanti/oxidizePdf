use super::TextRegionParams;
use crate::parser::filter_impls::jbig2::contracts::{DecodeError, DecodeResult, LimitKind};
use crate::parser::filter_impls::{
    bitstream::BitstreamReader,
    decode_budget::{invalid, DecodeBudget},
    huffman_bounded::{self, Line, Selected},
    mq_coder::{decode_integer_arith_checked, MQContext, MQDecoder},
};
use crate::parser::filter_impls::{
    generic_region::Bitmap,
    refinement_bounded::{Geometry, Refinement},
};

#[derive(Clone, Copy, Debug)]
#[repr(usize)]
pub(crate) enum Integer {
    StripT,
    FirstS,
    DeltaS,
    WithinStrip,
    RefineWidth,
    RefineHeight,
    RefineX,
    RefineY,
    RefineFlag,
    AggregateCount,
    SymbolHeight,
    SymbolWidth,
    ExportRun,
}

pub(crate) struct Entropy<'a> {
    coding: Coding<'a>,
    refinement: Option<Refinement>,
}

enum Coding<'a> {
    Arithmetic {
        decoder: MQDecoder<'a>,
        contexts: [Vec<MQContext>; 13],
        ids: Vec<MQContext>,
        codewidth: u8,
    },
    Huffman {
        reader: BitstreamReader<'a>,
        tables: [Selected<'a>; 8],
        data: &'a [u8],
        dictionary_tables: Option<[Selected<'a>; 3]>,
        ids: Vec<Line>,
        log_strip: u8,
    },
}

impl<'a> Entropy<'a> {
    pub(in crate::parser::filter_impls) fn new(
        data: &'a [u8],
        params: &TextRegionParams,
        custom: &[&'a [Line]],
        budget: &mut DecodeBudget,
    ) -> DecodeResult<Self> {
        let refinement = if params.flags.uses_refinement {
            Some(Refinement::new(
                params.flags.refinement_template,
                &params.at_pixels,
                budget,
            )?)
        } else {
            None
        };
        if !params.flags.uses_huffman {
            if !custom.is_empty() {
                return Err(invalid("arithmetic text cannot select Huffman tables"));
            }
            return Self::arithmetic(data, params.symbol_id_codewidth, refinement, budget);
        }
        let tables = huffman_bounded::text_tables(params, custom, budget)?;
        let count = params.available_symbols.len();
        budget.charge(count * 96 + 16_384)?;
        let mut reader = BitstreamReader::new(data);
        let mut run_lengths = [0; 35];
        for length in &mut run_lengths {
            *length = reader.read_bits(4)? as u8;
        }
        let run_table = huffman_bounded::from_lengths(&run_lengths, budget)?;
        let mut lengths = budget.vector(count)?;
        while lengths.len() < count {
            let code = huffman_bounded::decode(&mut reader, &run_table)?
                .ok_or_else(|| invalid("OOB symbol code length"))?;
            let (length, repeat) = match code {
                0..=31 => (code as u8, 1),
                32 => (
                    *lengths
                        .last()
                        .ok_or_else(|| invalid("missing repeated code length"))?,
                    reader.read_bits(2)? as usize + 3,
                ),
                33 => (0, reader.read_bits(3)? as usize + 3),
                34 => (0, reader.read_bits(7)? as usize + 11),
                _ => return Err(invalid("invalid symbol code length")),
            };
            if repeat > count - lengths.len() {
                return Err(invalid("symbol code length run exceeds count"));
            }
            lengths.resize(lengths.len() + repeat, length);
        }
        reader.align_to_byte();
        Ok(Self {
            refinement,
            coding: Coding::Huffman {
                reader,
                data,
                dictionary_tables: None,
                tables,
                ids: huffman_bounded::from_lengths(&lengths, budget)?,
                log_strip: params.flags.log_strip_size,
            },
        })
    }

    pub fn arithmetic(
        data: &'a [u8],
        codewidth: u8,
        refinement: Option<Refinement>,
        budget: &mut DecodeBudget,
    ) -> DecodeResult<Self> {
        if codewidth > 32 {
            return Err(invalid("symbol ID width exceeds u32 domain"));
        }
        let count = 1usize
            .checked_shl(u32::from(codewidth))
            .ok_or(DecodeError::AllocationFailed)?;
        let mut contexts = std::array::from_fn(|_| Vec::new());
        for context in &mut contexts {
            *context = budget.repeat(512, MQContext::new())?;
        }
        Ok(Self {
            refinement,
            coding: Coding::Arithmetic {
                decoder: MQDecoder::new_strict(data)?,
                contexts,
                ids: budget.repeat(count, MQContext::new())?,
                codewidth,
            },
        })
    }

    pub(in crate::parser::filter_impls) fn huffman_symbols(
        data: &'a [u8],
        count: usize,
        dictionary_tables: [Selected<'a>; 3],
        refinement: Refinement,
        budget: &mut DecodeBudget,
    ) -> DecodeResult<Self> {
        let codewidth = TextRegionParams::compute_symbol_id_codewidth(count).max(1);
        budget.reserve(&[(
            LimitKind::Allocation,
            u64::try_from(count)
                .map_err(|_| DecodeError::AllocationFailed)?
                .checked_mul(96)
                .and_then(|value| value.checked_add(16_384))
                .ok_or(DecodeError::AllocationFailed)?,
        )])?;
        let lengths = budget.repeat(count, codewidth)?;
        let ids = huffman_bounded::from_lengths(&lengths, budget)?;
        Ok(Self {
            refinement: Some(refinement),
            coding: Coding::Huffman {
                reader: BitstreamReader::new(data),
                data,
                tables: [11, 6, 8, 15, 15, 15, 15, 1].map(Selected::Standard),
                ids,
                log_strip: 0,
                dictionary_tables: Some(dictionary_tables),
            },
        })
    }

    pub fn arithmetic_decoder(&mut self) -> DecodeResult<&mut MQDecoder<'a>> {
        match &mut self.coding {
            Coding::Arithmetic { decoder, .. } => Ok(decoder),
            _ => Err(invalid("expected arithmetic entropy")),
        }
    }

    pub fn ensure_terminated(&self) -> DecodeResult<()> {
        match &self.coding {
            Coding::Arithmetic { decoder, .. } => decoder.ensure_terminated().map_err(Into::into),
            Coding::Huffman { reader, data, .. } => {
                let used = reader.byte_position() + usize::from(reader.bit_offset() != 0);
                if used != data.len() {
                    return Err(invalid("trailing Huffman region data"));
                }
                Ok(())
            }
        }
    }

    pub(in crate::parser::filter_impls) fn take_refinement_contexts(
        &mut self,
    ) -> Option<Vec<MQContext>> {
        self.refinement.take().map(Refinement::into_contexts)
    }

    pub fn optional(
        &mut self,
        kind: Integer,
        budget: &mut DecodeBudget,
    ) -> DecodeResult<Option<i64>> {
        let value = match &mut self.coding {
            Coding::Arithmetic {
                decoder, contexts, ..
            } => decode_integer_arith_checked(decoder, &mut contexts[kind as usize])?,
            Coding::Huffman {
                reader,
                tables,
                log_strip,
                dictionary_tables,
                ..
            } => {
                let table = match kind {
                    Integer::WithinStrip => {
                        return Ok(Some(if *log_strip == 0 {
                            0
                        } else {
                            i64::from(reader.read_bits(*log_strip)?)
                        }))
                    }
                    Integer::RefineFlag => return Ok(Some(i64::from(reader.read_bit()?))),
                    Integer::StripT => tables[0],
                    Integer::FirstS => tables[1],
                    Integer::DeltaS => tables[2],
                    Integer::RefineWidth => tables[3],
                    Integer::RefineHeight => tables[4],
                    Integer::RefineX => tables[5],
                    Integer::RefineY => tables[6],
                    Integer::SymbolHeight
                    | Integer::SymbolWidth
                    | Integer::AggregateCount
                    | Integer::ExportRun => {
                        let dictionary = dictionary_tables
                            .ok_or_else(|| invalid("dictionary integer in text coding"))?;
                        match kind {
                            Integer::SymbolHeight => dictionary[0],
                            Integer::SymbolWidth => dictionary[1],
                            Integer::AggregateCount => dictionary[2],
                            _ => Selected::Standard(1),
                        }
                    }
                };
                table.decode(reader, budget)?
            }
        };
        // Tables 11 and 15 distinguish signed deltas from unsigned counts.
        if let Some(number) = value {
            let valid = match kind {
                Integer::AggregateCount | Integer::ExportRun => u32::try_from(number).is_ok(),
                Integer::WithinStrip => (0..=7).contains(&number),
                Integer::RefineFlag => (0..=1).contains(&number),
                _ => i32::try_from(number).is_ok(),
            };
            if !valid {
                return Err(invalid(&format!(
                    "{kind:?} integer {number} exceeds its declared field range"
                )));
            }
        }
        Ok(value)
    }

    pub fn integer(&mut self, kind: Integer, budget: &mut DecodeBudget) -> DecodeResult<i64> {
        self.optional(kind, budget)?
            .ok_or_else(|| invalid("unexpected OOB integer"))
    }

    pub fn symbol(&mut self) -> DecodeResult<usize> {
        match &mut self.coding {
            Coding::Arithmetic {
                decoder,
                ids,
                codewidth,
                ..
            } => Ok(decoder.decode_iaid(ids, *codewidth)? as usize),
            Coding::Huffman { reader, ids, .. } => huffman_bounded::decode(reader, ids)?
                .map(|id| id as usize)
                .ok_or_else(|| invalid("OOB symbol ID")),
        }
    }

    pub fn refine(
        &mut self,
        reference: &Bitmap,
        geometry: Geometry,
        budget: &mut DecodeBudget,
    ) -> DecodeResult<Bitmap> {
        let refinement = self
            .refinement
            .as_mut()
            .ok_or_else(|| invalid("missing refinement contexts"))?;
        match &mut self.coding {
            Coding::Arithmetic { decoder, .. } => {
                refinement.decode(decoder, reference, geometry, budget)
            }
            Coding::Huffman {
                reader,
                data,
                tables,
                ..
            } => {
                let size = tables[7]
                    .decode(reader, budget)?
                    .and_then(|size| u32::try_from(size).ok())
                    .and_then(|size| usize::try_from(size).ok())
                    .ok_or_else(|| invalid("invalid refinement data size"))?;
                reader.align_to_byte();
                let start = reader.byte_position();
                let end = start
                    .checked_add(size)
                    .filter(|end| *end <= data.len())
                    .ok_or_else(|| invalid("truncated refinement data"))?;
                let mut decoder = MQDecoder::new_strict(&data[start..end])?;
                let bitmap = refinement.decode(&mut decoder, reference, geometry, budget)?;
                decoder.ensure_terminated()?;
                reader.skip_bits(size * 8)?;
                Ok(bitmap)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::filter_impls::jbig2::{DecodeError, DecodeLimits, LimitKind};

    #[test]
    fn huffman_unsigned_fields_respect_table_signed32_domain() {
        // Annex B.1: prefix111 followed by VAL-65808 in32 bits.
        for kind in [Integer::AggregateCount, Integer::ExportRun] {
            for value in [
                2_147_483_647u64,
                2_147_483_648,
                4_294_967_295,
                4_294_967_296,
            ] {
                let word = (7u64 << 32) | (value - 65_808);
                let data = (word << 5).to_be_bytes();
                let mut budget = DecodeBudget::configured(DecodeLimits::default(), 5).unwrap();
                let refinement = Refinement::new(1, &[], &mut budget).unwrap();
                let mut entropy = Entropy::huffman_symbols(
                    &data[3..],
                    1,
                    [4, 2, 1].map(Selected::Standard),
                    refinement,
                    &mut budget,
                )
                .unwrap();
                let decoded = entropy.optional(kind, &mut budget);
                if value <= 2_147_483_647 {
                    assert_eq!(decoded.unwrap(), Some(value as i64));
                } else {
                    assert!(matches!(decoded, Err(DecodeError::InvalidData(_))));
                }
            }
        }
    }

    #[test]
    fn arithmetic_integer_fields_preserve_unsigned_counts_and_signed_ranges() {
        let data = include_bytes!("../../../../tests/fixtures/issue882/annex-a-integers.bin");
        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tests/fixtures/issue882/annex-a-integers.json"
        ))
        .unwrap();
        for kind in [Integer::AggregateCount, Integer::ExportRun, Integer::FirstS] {
            let mut budget = DecodeBudget::configured(DecodeLimits::default(), data.len()).unwrap();
            let mut entropy = Entropy::arithmetic(data, 0, None, &mut budget).unwrap();
            for item in manifest["expected"].as_array().unwrap() {
                let expected = item.as_i64();
                let result = entropy.optional(kind, &mut budget);
                let valid = expected.map_or(true, |v| match kind {
                    Integer::AggregateCount | Integer::ExportRun => {
                        (0..=4_294_967_295).contains(&v)
                    }
                    _ => (-2_147_483_648..=2_147_483_647).contains(&v),
                });
                if valid {
                    assert_eq!(result.unwrap(), expected);
                } else {
                    assert!(matches!(result, Err(DecodeError::InvalidData(_))));
                }
            }
        }
    }

    #[test]
    fn iaid_wide_contexts_use_allocation_budget() {
        let data = include_bytes!("../../../../tests/fixtures/issue882/annex-a-iaid-25.bin");
        let limits = DecodeLimits {
            max_allocation_bytes: 32_768,
            ..DecodeLimits::default()
        };
        let mut budget = DecodeBudget::configured(limits, data.len()).unwrap();
        assert!(matches!(
            Entropy::arithmetic(data, 25, None, &mut budget),
            Err(DecodeError::ResourceLimit {
                resource: LimitKind::Allocation,
                ..
            })
        ));
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), data.len()).unwrap();
        let mut entropy = Entropy::arithmetic(data, 25, None, &mut budget).unwrap();
        for expected in [0, 33_554_431, 1, 33_554_430, 11_184_810, 0, 33_554_431, 1] {
            assert_eq!(entropy.symbol().unwrap(), expected);
        }
    }

    #[test]
    fn iaid_single_symbol_has_no_coded_decisions() {
        assert_eq!(TextRegionParams::compute_symbol_id_codewidth(1), 0);
        let data = include_bytes!("../../../../tests/fixtures/issue882/annex-a-iaid-3.bin");
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), data.len()).unwrap();
        let mut entropy = Entropy::arithmetic(data, 0, None, &mut budget).unwrap();
        let before = entropy.arithmetic_decoder().unwrap().position();
        for _ in 0..100 {
            assert_eq!(entropy.symbol().unwrap(), 0);
        }
        assert_eq!(entropy.arithmetic_decoder().unwrap().position(), before);
    }

    #[test]
    fn annex_h_text_trace_matches_normative_iaid_ri_and_refinement_values() {
        let page =
            include_bytes!("../../../../tests/fixtures/issue882/annex-h-refinement-page.jb2");
        let data = &page[109..123]; // T.88 H.1 segment 18, encoded text region data.
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), data.len()).unwrap();
        let refinement = Refinement::new(1, &[], &mut budget).unwrap();
        let mut entropy = Entropy::arithmetic(data, 2, Some(refinement), &mut budget).unwrap();
        assert_eq!(entropy.integer(Integer::StripT, &mut budget).unwrap(), 0);
        assert_eq!(entropy.integer(Integer::StripT, &mut budget).unwrap(), 0);
        assert_eq!(entropy.integer(Integer::FirstS, &mut budget).unwrap(), 0);
        assert_eq!(entropy.symbol().unwrap(), 1);
        assert_eq!(
            entropy.integer(Integer::RefineFlag, &mut budget).unwrap(),
            0
        );
        assert_eq!(
            entropy.optional(Integer::DeltaS, &mut budget).unwrap(),
            Some(0)
        );
        assert_eq!(entropy.symbol().unwrap(), 0);
        assert_eq!(
            entropy.integer(Integer::RefineFlag, &mut budget).unwrap(),
            0
        );
        assert_eq!(
            entropy.optional(Integer::DeltaS, &mut budget).unwrap(),
            Some(0)
        );
        assert_eq!(entropy.symbol().unwrap(), 1);
        assert_eq!(
            entropy.integer(Integer::RefineFlag, &mut budget).unwrap(),
            1
        );
        assert_eq!(
            entropy.integer(Integer::RefineWidth, &mut budget).unwrap(),
            -1
        );
        assert_eq!(
            entropy.integer(Integer::RefineHeight, &mut budget).unwrap(),
            2
        );
        assert_eq!(entropy.integer(Integer::RefineX, &mut budget).unwrap(), 1);
        assert_eq!(entropy.integer(Integer::RefineY, &mut budget).unwrap(), -2);

        // Figure H.12 b) is the 6x6 reference; H.1 specifies a 5x8 refined
        // instance with GRREFERENCEDX=0 and GRREFERENCEDY=-1.
        let mut reference = Bitmap::new(6, 6).unwrap();
        for (y, row) in ["011110", "100001", "100000", "100000", "100001", "011110"]
            .into_iter()
            .enumerate()
        {
            for (x, pixel) in row.bytes().enumerate() {
                reference.set_pixel(x as u32, y as u32, u8::from(pixel == b'1'));
            }
        }
        let refined = entropy
            .refine(
                &reference,
                Geometry {
                    width: 5,
                    height: 8,
                    reference_dx: 0,
                    reference_dy: -1,
                },
                &mut budget,
            )
            .unwrap();
        for (y, row) in [
            "11110", "10001", "10001", "10001", "11110", "10000", "10000", "10000",
        ]
        .into_iter()
        .enumerate()
        {
            for (x, pixel) in row.bytes().enumerate() {
                assert_eq!(
                    refined.get_pixel(x as u32, y as u32),
                    u8::from(pixel == b'1')
                );
            }
        }
        assert_eq!(
            entropy.optional(Integer::DeltaS, &mut budget).unwrap(),
            Some(0)
        );
        assert_eq!(entropy.symbol().unwrap(), 2);
        assert_eq!(
            entropy.integer(Integer::RefineFlag, &mut budget).unwrap(),
            0
        );
        assert_eq!(
            entropy.optional(Integer::DeltaS, &mut budget).unwrap(),
            None
        );
        entropy.ensure_terminated().unwrap();
    }

    #[test]
    fn sample_mq_encoder_text_trace_crosses_strips_with_two_bit_iaid() {
        // Produced by the official T.88 sample MQ_EncInteger and
        // MQ_EncIntegerIAID routines using independent contexts per role.
        let data = [0xa9, 0x71, 0x31, 0x89, 0x3c, 0xff, 0xac];
        let mut budget = DecodeBudget::configured(DecodeLimits::default(), data.len()).unwrap();
        let mut entropy = Entropy::arithmetic(&data, 2, None, &mut budget).unwrap();
        assert_eq!(entropy.integer(Integer::StripT, &mut budget).unwrap(), 0);
        assert_eq!(entropy.integer(Integer::StripT, &mut budget).unwrap(), 0);
        assert_eq!(entropy.integer(Integer::FirstS, &mut budget).unwrap(), 0);
        assert_eq!(entropy.symbol().unwrap(), 0);
        assert_eq!(
            entropy.optional(Integer::DeltaS, &mut budget).unwrap(),
            Some(0)
        );
        assert_eq!(entropy.symbol().unwrap(), 1);
        assert_eq!(
            entropy.optional(Integer::DeltaS, &mut budget).unwrap(),
            None
        );
        assert_eq!(entropy.integer(Integer::StripT, &mut budget).unwrap(), 2);
        assert_eq!(entropy.integer(Integer::FirstS, &mut budget).unwrap(), 2);
        assert_eq!(entropy.symbol().unwrap(), 2);
        assert_eq!(
            entropy.optional(Integer::DeltaS, &mut budget).unwrap(),
            Some(0)
        );
        assert_eq!(entropy.symbol().unwrap(), 1);
        assert_eq!(
            entropy.optional(Integer::DeltaS, &mut budget).unwrap(),
            None
        );
        entropy.ensure_terminated().unwrap();
    }
}
