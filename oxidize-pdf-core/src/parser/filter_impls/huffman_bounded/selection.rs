use super::{
    invalid, numerical, standard, BitstreamReader, DecodeBudget, DecodeResult, LimitKind, Line,
};
use crate::parser::filter_impls::text_region::TextRegionParams;

#[derive(Clone, Copy)]
pub(in crate::parser::filter_impls) enum Selected<'a> {
    Standard(u8),
    Custom(&'a [Line], u64),
}

impl Selected<'_> {
    pub fn decode(
        &self,
        reader: &mut BitstreamReader<'_>,
        budget: &mut DecodeBudget,
    ) -> DecodeResult<Option<i64>> {
        match self {
            Self::Standard(number) => standard(reader, *number),
            Self::Custom(lines, work) => {
                budget.reserve(&[(LimitKind::Work, *work)])?;
                numerical(reader, lines)
            }
        }
    }
}

struct References<'a, 'b> {
    tables: &'b [&'a [Line]],
    index: usize,
}
impl<'a> References<'a, '_> {
    fn choose(
        &mut self,
        selector: u8,
        standards: &[u8],
        custom_value: u8,
        oob: bool,
        budget: &mut DecodeBudget,
    ) -> DecodeResult<Selected<'a>> {
        if let Some(number) = standards.get(selector as usize) {
            return Ok(Selected::Standard(*number));
        }
        if selector != custom_value {
            return Err(invalid("reserved Huffman selector"));
        }
        let lines = *self
            .tables
            .get(self.index)
            .ok_or_else(|| invalid("missing custom Huffman table reference"))?;
        self.index += 1;
        budget.reserve(&[(LimitKind::Work, lines.len() as u64)])?;
        let (has_oob, suffix) = lines.iter().fold((false, 0u64), |(oob, extra), line| {
            (oob || line.oob, extra.max(u64::from(line.extra)))
        });
        if has_oob != oob {
            return Err(invalid(
                "custom Huffman table has incompatible OOB capability",
            ));
        }
        let depth = lines.last().map_or(0, |line| u64::from(line.bits));
        let comparisons = u64::from(usize::BITS - lines.len().leading_zeros());
        let work = depth * 32 * (comparisons + 1) + suffix;
        Ok(Selected::Custom(lines, work))
    }
    fn finish(&self) -> DecodeResult<()> {
        if self.index != self.tables.len() {
            return Err(invalid("extra custom Huffman table references"));
        }
        Ok(())
    }
}

pub(in crate::parser::filter_impls) fn text<'a>(
    params: &TextRegionParams,
    custom: &[&'a [Line]],
    budget: &mut DecodeBudget,
) -> DecodeResult<[Selected<'a>; 8]> {
    let flags = params
        .huffman_tables
        .as_ref()
        .ok_or_else(|| invalid("missing Huffman selectors"))?;
    let refinement = [
        flags.sb_huff_rdw,
        flags.sb_huff_rdh,
        flags.sb_huff_rdx,
        flags.sb_huff_rdy,
    ];
    if !params.flags.uses_refinement && (refinement != [0; 4] || flags.sb_huff_rsize != 0) {
        return Err(invalid("refinement selectors require refinement coding"));
    }
    let mut references = References {
        tables: custom,
        index: 0,
    };
    // 7.4.3.1.6 reference order is FS, DS, DT, RDW, RDH, RDX, RDY, RSIZE.
    let fs = references.choose(flags.sb_huff_fs, &[6, 7], 3, false, budget)?;
    let ds = references.choose(flags.sb_huff_ds, &[8, 9, 10], 3, true, budget)?;
    let dt = references.choose(flags.sb_huff_dt, &[11, 12, 13], 3, false, budget)?;
    let mut tables = [
        dt,
        fs,
        ds,
        Selected::Standard(14),
        Selected::Standard(14),
        Selected::Standard(14),
        Selected::Standard(14),
        Selected::Standard(1),
    ];
    for (slot, selector) in tables[3..7].iter_mut().zip(refinement) {
        *slot = references.choose(selector, &[14, 15], 3, false, budget)?;
    }
    tables[7] = references.choose(flags.sb_huff_rsize, &[1], 1, false, budget)?;
    references.finish()?;
    Ok(tables)
}

pub(in crate::parser::filter_impls) fn dictionary<'a>(
    flags: &crate::parser::filter_impls::symbol_dict::SymbolDictFlags,
    custom: &[&'a [Line]],
    budget: &mut DecodeBudget,
) -> DecodeResult<[Selected<'a>; 4]> {
    if !flags.uses_huffman
        && (!custom.is_empty()
            || flags.huffman_dh_table != 0
            || flags.huffman_dw_table != 0
            || flags.huffman_bmsize_table != 0
            || flags.huffman_aggrinst_table != 0)
    {
        return Err(invalid(
            "arithmetic dictionary cannot select Huffman tables",
        ));
    }
    if !flags.uses_refinement && flags.huffman_aggrinst_table != 0 {
        return Err(invalid(
            "aggregation table requires refinement/aggregation coding",
        ));
    }
    let mut references = References {
        tables: custom,
        index: 0,
    };
    // 7.4.2.1.6: DH,DW,BMSIZE,AGGINST, independently of other referenced segments.
    let tables = [
        references.choose(flags.huffman_dh_table, &[4, 5], 3, false, budget)?,
        references.choose(flags.huffman_dw_table, &[2, 3], 3, true, budget)?,
        references.choose(flags.huffman_bmsize_table, &[1], 1, false, budget)?,
        references.choose(flags.huffman_aggrinst_table, &[1], 1, false, budget)?,
    ];
    references.finish()?;
    Ok(tables)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::filter_impls::{
        huffman_bounded::parse_custom,
        jbig2::{DecodeError, DecodeLimits},
        text_region::{TextRegionFlags, TextRegionHuffmanTables},
    };

    fn budget() -> DecodeBudget {
        DecodeBudget::configured(DecodeLimits::default(), 0).unwrap()
    }
    fn fixtures() -> (TextRegionParams, Vec<Vec<Line>>) {
        let params = TextRegionParams {
            flags: TextRegionFlags {
                uses_huffman: true,
                uses_refinement: true,
                ..Default::default()
            },
            huffman_tables: Some(TextRegionHuffmanTables {
                sb_huff_fs: 3,
                sb_huff_ds: 3,
                sb_huff_dt: 3,
                sb_huff_rdw: 3,
                sb_huff_rdh: 3,
                sb_huff_rdx: 3,
                sb_huff_rdy: 3,
                sb_huff_rsize: 1,
            }),
            ..Default::default()
        };
        let mut tables = Vec::new();
        for base in 0..8i32 {
            let oob = base == 1;
            let mut bytes = vec![u8::from(oob)];
            bytes.extend_from_slice(&base.to_be_bytes());
            bytes.extend_from_slice(&(base + 1).to_be_bytes());
            bytes.push(if oob { 8 } else { 128 });
            tables.push(parse_custom(&bytes, &mut budget()).unwrap());
        }
        (params, tables)
    }

    #[test]
    fn dictionary_roles_and_constraints_follow_clause_74216() {
        use crate::parser::filter_impls::symbol_dict::SymbolDictFlags;
        let (_, tables) = fixtures();
        let refs: Vec<_> = tables[..4].iter().map(Vec::as_slice).collect();
        let mut flags = SymbolDictFlags::from_u16(0x10ff);
        let selected = dictionary(&flags, &refs, &mut budget()).unwrap();
        for (table, expected) in selected.iter().zip([Some(0), None, Some(2), Some(3)]) {
            assert_eq!(
                table
                    .decode(&mut BitstreamReader::new(&[0]), &mut budget())
                    .unwrap(),
                expected
            );
        }
        assert!(dictionary(&flags, &refs[..3], &mut budget()).is_err());
        let mut extra = refs.clone();
        extra.push(refs[0]);
        assert!(dictionary(&flags, &extra, &mut budget()).is_err());
        let mut wrong = refs.clone();
        wrong.swap(0, 1);
        assert!(dictionary(&flags, &wrong, &mut budget()).is_err());
        flags.huffman_dh_table = 2;
        assert!(dictionary(&flags, &refs, &mut budget()).is_err());
        flags.huffman_dh_table = 3;
        flags.uses_huffman = false;
        assert!(dictionary(&flags, &refs, &mut budget()).is_err());
        flags.uses_huffman = true;
        flags.uses_refinement = false;
        assert!(dictionary(&flags, &refs, &mut budget()).is_err());
    }

    #[test]
    fn all_eight_text_roles_follow_normative_reference_order() {
        let (params, tables) = fixtures();
        let references: Vec<_> = tables.iter().map(Vec::as_slice).collect();
        let selected = text(&params, &references, &mut budget()).unwrap();
        for (table, expected) in selected.iter().zip([
            Some(2),
            Some(0),
            None,
            Some(3),
            Some(4),
            Some(5),
            Some(6),
            Some(7),
        ]) {
            assert_eq!(
                table
                    .decode(&mut BitstreamReader::new(&[0]), &mut budget())
                    .unwrap(),
                expected
            );
        }
    }

    #[test]
    fn invalid_reference_count_oob_and_reserved_selectors_fail() {
        let (mut params, tables) = fixtures();
        let mut refs: Vec<_> = tables.iter().map(Vec::as_slice).collect();
        assert!(text(&params, &refs[..7], &mut budget()).is_err());
        refs.push(&tables[0]);
        assert!(text(&params, &refs, &mut budget()).is_err());
        refs.pop();
        refs.swap(0, 1);
        assert!(text(&params, &refs, &mut budget()).is_err());
        refs.swap(0, 1);
        params.huffman_tables.as_mut().unwrap().sb_huff_fs = 2;
        assert!(text(&params, &refs, &mut budget()).is_err());
        params.huffman_tables.as_mut().unwrap().sb_huff_fs = 3;
        params.flags.uses_refinement = false;
        assert!(text(&params, &refs, &mut budget()).is_err());
    }

    #[test]
    fn custom_decode_reserves_work_before_consuming_bits() {
        let (params, tables) = fixtures();
        let refs: Vec<_> = tables.iter().map(Vec::as_slice).collect();
        let selected = text(&params, &refs, &mut budget()).unwrap();
        // One-bit prefix, one comparison and shift over32bytes, no suffix:64.
        for limit in [63, 64] {
            let mut budget = DecodeBudget::configured(
                DecodeLimits {
                    max_work: limit,
                    ..DecodeLimits::default()
                },
                0,
            )
            .unwrap();
            let mut reader = BitstreamReader::new(&[0]);
            let decoded = selected[1].decode(&mut reader, &mut budget);
            if limit == 63 {
                assert!(matches!(
                    decoded,
                    Err(DecodeError::ResourceLimit {
                        resource: LimitKind::Work,
                        ..
                    })
                ));
                assert_eq!(reader.bits_remaining(), 8);
            } else {
                assert_eq!(decoded.unwrap(), Some(0));
                assert_eq!(reader.bits_remaining(), 7);
            }
        }
    }
}
