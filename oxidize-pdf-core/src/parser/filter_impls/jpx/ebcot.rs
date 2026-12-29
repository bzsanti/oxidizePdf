//! EBCOT Tier-1 decoder for P1 (#950, M4).
//!
//! Bit-model per Rec. ITU-T T.800 | ISO/IEC 15444-1 Annex D, structured as
//! a literal port of OpenJPEG 2.5.0 `t1.c` (the Tier-1 oracle used for the
//! bit-exact gate): the packed 32-bit flag words (four vertically stacked
//! rows, 3-bit significance windows per row, shared neighbour bits), the
//! three context lookup tables and the scan order of the
//! significance-propagation, magnitude-refinement and cleanup passes.
//!
//! Two details where naive readings of Annex D diverge from the normative
//! behaviour encoded in the committee streams and in OpenJPEG:
//! - the significance context LUT is **indexed by sub-band orientation**
//!   (`lut_ctxno_zc + (orient << 9)` in t1.c); Table D.1's context labels
//!   5-8 swap roles between horizontal and vertical neighbour pairs per
//!   orientation.
//! - bit-plane sequencing uses `bpno_plus_one`, which starts at the
//!   quantization-derived plane count `numbps = band_expn + numgbits - 1`
//!   and stops while it is >= 1. Declared packet passes may exceed the
//!   available planes (empty header passes are legal); the decoder ignores
//!   the surplus rather than consuming MQ decisions for them.
//!
//! Scope notes (checked against the P1 gate set, 2026-12-24):
//! - TERM and SEGSYM are implemented and exercised (p0_12, p0_11).
//! - RESET mirrors the oracle: contexts re-initialize after every MQ pass
//!   when cblksty bit 1 is set; no gate stream uses it, so its validation
//!   rides the planned T6/Tier-3 work.
//! - VSC guards only the north-significance propagation, exactly like
//!   `opj_t1_update_flags_macro`; no gate stream sets cblksty bit 3.
//! - LAZY (selective bypass, D.6) is rejected as `Unsupported`: none of
//!   the five gate streams uses it, so shipping it would ship untested.
//! - ROIs are out of P1 (no SGG), so the `roishift` term of
//!   `bpno_plus_one` is always zero and does not appear below.

use super::codestream::JpxError;
use super::mq::MqCodeword;
use super::packet::Segment;

/// D.7: the 19 MQ contexts, encoded as QE-table indices (state * 2 + MPS).
/// The indices follow the OpenJPEG numbering: ZC 0..=8, sign 9..=13,
/// magnitude 14..=16, run 17, uniform 18.
const CTX_ZC: usize = 0;
const CTX_MAG: usize = 14;
const CTX_RUN: usize = 17;
const CTX_UNI: usize = 18;

fn initial_contexts() -> [u8; 19] {
    let mut c = [0u8; 19];
    c[CTX_ZC] = 4 * 2; // state 4, MPS 0
    c[CTX_RUN] = 3 * 2;
    c[CTX_UNI] = 46 * 2;
    c
}

// Packed flag word layout (t1.h): one u32 covers four vertically stacked
// rows, each owning a 9-bit significance window at shift 3*ci (bits
// NW,N,NE,W,THIS,E,SW,S,SE), plus MU/PI/CHI bits at absolute positions.
const SIGMA_THIS: u32 = 1 << 4;
const SIGMA_NEIGHBOURS: u32 = 0x1FF & !SIGMA_THIS;
const CHI_THIS_I: u32 = 19; // sign of row ci at absolute bit 19 + 3*ci
const CHI_0_I: u32 = 18; // sign of the row above (ci = 0 north)
const CHI_1_I: u32 = 19;
const CHI_2_I: u32 = 22; // sign of the row below (S of ci < 3)
const CHI_5_I: u32 = 31; // sign of the row below the whole word (ci = 3)
const MU_BIT: u32 = 1 << 20; // refinement-visited of row ci at 20 + 3*ci
const PI_BIT: u32 = 1 << 21; // pass-visited of row ci at 21 + 3*ci
const PI_ALL: u32 = (1 << 21) | (1 << 24) | (1 << 27) | (1 << 30);

// Context tables (T.800 D.3, transcribed verbatim from OpenJPEG t1_luts.h).
include!("ebcot_luts.rs");

/// Decode one code-block. `segs` are the codeword segments in pass order
/// (from the packet layer), `orient` is the sub-band orientation
/// (LL=0, HL=1, LH=2, HH=3) and `numbps` the quantization-derived number
/// of bit-planes (`band_expn + numgbits - 1`, possibly <= 0).
/// Returns `w*h` row-major i32 coefficients.
pub(crate) fn decode_codeblock(
    segs: &[Segment<'_>],
    cblksty: u8,
    w: u32,
    h: u32,
    orient: u32,
    numbps: i32,
) -> Result<Vec<i32>, JpxError> {
    if cblksty & 0x01 != 0 {
        return Err(JpxError::Unsupported(
            "selective arithmetic coding bypass (LAZY)",
        ));
    }
    let stride = (w + 2) as usize;
    let groups = (h as usize + 3) / 4;
    let mut dec = Decode {
        w,
        h,
        stride,
        groups,
        flags: vec![0u32; (groups + 2) * stride],
        data: vec![0i32; (w * h) as usize],
    };
    // T.800 D.3/B.10.6: unless TERM makes every segment an independently
    // terminated codeword, one code-block carries a single MQ codeword whose
    // arithmetic state (A, C, CT) continues across packet boundaries; the
    // packet layer only sliced it per visit (multi-layer progressions). The
    // oracle mirrors this with one opj_mqc_t over the contiguous
    // cblk->data. Concatenate so continuations decode as one stream.
    let term = cblksty & 0x04 != 0;
    let joined: Vec<u8> = if term {
        Vec::new()
    } else {
        segs.iter().flat_map(|s| s.data.iter().copied()).collect()
    };
    let mut cont = (!term).then(|| MqCodeword::new(&joined));
    let mut ctx = initial_contexts();
    // D.4/opj_t1_decode_cblk: the first pass of a code-block is the
    // cleanup of the most significant bit-plane.
    let mut bp1 = numbps;
    let mut passtype: u32 = 2;

    'segments: for seg in segs.iter() {
        let vsc = cblksty & 0x08 != 0;
        let mut fresh: Option<MqCodeword<'_>> = None;
        let mq = match cont.as_mut() {
            Some(m) => m,
            None => fresh.insert(MqCodeword::new(seg.data)),
        };
        for _ in 0..seg.passes {
            if bp1 < 1 {
                // Declared passes beyond the quantization planes: stop
                // like the oracle, leaving the segment bytes unconsumed.
                break 'segments;
            }
            let plane = bp1 as u32;
            match passtype {
                0 => dec.sigpass(plane, orient, mq, &mut ctx, vsc),
                1 => dec.refpass(plane, mq, &mut ctx),
                _ => {
                    dec.clnpass(plane, orient, mq, &mut ctx, vsc);
                    if cblksty & 0x20 != 0 {
                        // D.5 segmentation symbol: 4 UNIFORM bits,
                        // expected 1010, read before any RESET re-init.
                        let mut v = 0u32;
                        for _ in 0..4 {
                            v = (v << 1) | mq.decode_bit(&mut ctx[CTX_UNI]);
                        }
                        if v != 0xA {
                            return Err(JpxError::InvalidField {
                                at: 0,
                                field: "segmentation symbol",
                                value: u64::from(v),
                                what: "packet body",
                                reason: "D.5: expected 1010 at each bit-plane end",
                            });
                        }
                    }
                }
            }
            if cblksty & 0x02 != 0 {
                // RESET: contexts restart after every coding pass (D.4).
                ctx = initial_contexts();
            }

            passtype += 1;
            if passtype == 3 {
                passtype = 0;
                bp1 -= 1;
            }
        }
    }
    Ok(dec.data)
}

struct Decode {
    w: u32,
    h: u32,
    stride: usize,
    groups: usize,
    flags: Vec<u32>,
    data: Vec<i32>,
}

impl Decode {
    #[inline]
    fn fidx(&self, x: u32, g: usize) -> usize {
        (x as usize + 1) + (g + 1) * self.stride
    }

    /// D.3 significance-propagation pass: every insignificant sample with at
    /// least one significant neighbour, in D.1 order.
    fn sigpass(
        &mut self,
        plane: u32,
        orient: u32,
        mq: &mut MqCodeword,
        ctx: &mut [u8; 19],
        vsc: bool,
    ) {
        let one = 1i32 << plane;
        let oneplushalf = one | (one >> 1);
        let w = self.w as usize;
        for g in 0..self.groups {
            for x in 0..w {
                let fidx = self.fidx(x as u32, g);
                let mut flags = self.flags[fidx];
                if flags == 0 {
                    continue;
                }
                for ci in 0..4u32 {
                    let row = 4 * g + ci as usize;
                    if row >= self.h as usize {
                        break;
                    }
                    let shift = ci * 3;
                    let win = SIGMA_THIS | PI_BIT;
                    if flags & (win << shift) != 0 {
                        continue; // significant or already visited
                    }
                    if flags & (SIGMA_NEIGHBOURS << shift) == 0 {
                        continue; // no significant neighbour
                    }
                    let idx =
                        ((flags >> shift) & SIGMA_NEIGHBOURS) as usize + (orient as usize) * 512;
                    let c1 = usize::from(LUT_CTXNO_ZC[idx]);
                    let mut v = mq.decode_bit(&mut ctx[c1]);
                    if v != 0 {
                        let lu = self.sc_index(flags, fidx, ci);
                        let c2 = usize::from(LUT_CTXNO_SC[lu]);
                        // Second decision: the sign, XORed with SPB (D.3.2).
                        let raw = mq.decode_bit(&mut ctx[c2]);
                        v = raw ^ u32::from(LUT_SPB[lu]);
                        self.data[row * self.w as usize + x] =
                            if v != 0 { -oneplushalf } else { oneplushalf };
                        flags |= self.update(fidx, ci, v, ci == 0 && vsc);
                    }
                    flags |= PI_BIT << shift;
                }
                self.flags[fidx] = flags;
            }
        }
    }

    /// D.3 magnitude-refinement pass: every sample significant before this
    /// bit-plane, skipped if the significance pass just visited it.
    /// Contexts per Table D.4, with the OpenJPEG labelling 14/15/16.
    fn refpass(&mut self, plane: u32, mq: &mut MqCodeword, ctx: &mut [u8; 19]) {
        let one = 1i32 << plane;
        let poshalf = one >> 1;
        let w = self.w as usize;
        for g in 0..self.groups {
            for x in 0..w {
                let fidx = self.fidx(x as u32, g);
                let mut flags = self.flags[fidx];
                if flags == 0 {
                    continue;
                }
                for ci in 0..4u32 {
                    let row = 4 * g + ci as usize;
                    if row >= self.h as usize {
                        break;
                    }
                    let shift = ci * 3;
                    if flags & ((SIGMA_THIS | PI_BIT) << shift) != SIGMA_THIS << shift {
                        continue; // not significant, or sigpass just visited it
                    }
                    let f = flags >> shift;
                    let c = if f & (1 << 20) != 0 {
                        CTX_MAG + 2 // refined in an earlier plane (opj MU branch)
                    } else if f & SIGMA_NEIGHBOURS != 0 {
                        CTX_MAG + 1
                    } else {
                        CTX_MAG
                    };
                    let v = mq.decode_bit(&mut ctx[c]);
                    let d = &mut self.data[row * self.w as usize + x];
                    let neg = *d < 0;
                    *d += if (v ^ u32::from(neg)) != 0 {
                        poshalf
                    } else {
                        -poshalf
                    };
                    flags |= MU_BIT << shift;
                }
                self.flags[fidx] = flags;
            }
        }
    }

    /// D.3 cleanup pass with the D.3.4 run mode (AGG/UNIFORM contexts).
    fn clnpass(
        &mut self,
        plane: u32,
        orient: u32,
        mq: &mut MqCodeword,
        ctx: &mut [u8; 19],
        vsc: bool,
    ) {
        let one = 1i32 << plane;
        let oneplushalf = one | (one >> 1);
        let w = self.w as usize;
        for g in 0..self.groups {
            for x in 0..w {
                let fidx = self.fidx(x as u32, g);
                let mut flags = self.flags[fidx];
                // D.1/opj_t1_dec_clnpass_internal: run mode applies only to
                // full 4-row stripes; the tail rows decode per-sample.
                let full = 4 * g + 4 <= self.h as usize;
                if full && flags == 0 {
                    let first = mq.decode_bit(&mut ctx[CTX_RUN]);
                    if first == 0 {
                        continue;
                    }
                    let b1 = mq.decode_bit(&mut ctx[CTX_UNI]);
                    let b2 = mq.decode_bit(&mut ctx[CTX_UNI]);
                    let runlen = (b1 << 1) | b2;
                    for j in runlen..4u32 {
                        let row = 4 * g + j as usize;
                        if row >= self.h as usize {
                            break;
                        }
                        if j != runlen {
                            // partial == false in the oracle: decode the
                            // significance bit before the sign bit.
                            let idx = ((flags >> (j * 3)) & SIGMA_NEIGHBOURS) as usize
                                + (orient as usize) * 512;
                            let c1 = usize::from(LUT_CTXNO_ZC[idx]);
                            let v = mq.decode_bit(&mut ctx[c1]);
                            if v == 0 {
                                continue;
                            }
                        }
                        let lu = self.sc_index(flags, fidx, j);
                        let c2 = usize::from(LUT_CTXNO_SC[lu]);
                        let raw = mq.decode_bit(&mut ctx[c2]);
                        let v = raw ^ u32::from(LUT_SPB[lu]);
                        self.data[row * self.w as usize + x] =
                            if v != 0 { -oneplushalf } else { oneplushalf };
                        flags |= self.update(fidx, j, v, j == 0 && vsc);
                    }
                } else {
                    for ci in 0..4u32 {
                        let row = 4 * g + ci as usize;
                        if row >= self.h as usize {
                            break;
                        }
                        let shift = ci * 3;
                        if flags & ((SIGMA_THIS | PI_BIT) << shift) != 0 {
                            continue;
                        }
                        let idx = ((flags >> shift) & SIGMA_NEIGHBOURS) as usize
                            + (orient as usize) * 512;
                        let c1 = usize::from(LUT_CTXNO_ZC[idx]);
                        let v = mq.decode_bit(&mut ctx[c1]);
                        if v == 0 {
                            continue;
                        }
                        let lu = self.sc_index(flags, fidx, ci);
                        let c2 = usize::from(LUT_CTXNO_SC[lu]);
                        let raw = mq.decode_bit(&mut ctx[c2]);
                        let v = raw ^ u32::from(LUT_SPB[lu]);
                        self.data[row * self.w as usize + x] =
                            if v != 0 { -oneplushalf } else { oneplushalf };
                        flags |= self.update(fidx, ci, v, ci == 0 && vsc);
                    }
                }
                self.flags[fidx] = flags & !PI_ALL;
            }
        }
    }

    /// `opj_t1_getctxtno_sc_or_spb_index`: 8-bit LUT index from the
    /// horizontal/vertical neighbour significance and signs. `fx` is the
    /// caller's current (local) copy of this column's word, matching the
    /// oracle macro which passes the in-register `flags`, while the west
    /// and east words are read from the (already committed) buffer.
    fn sc_index(&self, fx: u32, fidx: usize, ci: u32) -> usize {
        let pf = self.flags[fidx - 1];
        let nf = self.flags[fidx + 1];
        // Orthogonal significance bits N,W,E,S stay at lu positions 1,3,5,7.
        let mut lu = (fx >> (ci * 3)) & 0xAA;
        lu |= (pf >> (CHI_THIS_I + ci * 3)) & 1;
        lu |= (nf >> (CHI_THIS_I - 2 + ci * 3)) & (1 << 2);
        if ci == 0 {
            lu |= (fx >> (CHI_0_I - 4)) & (1 << 4);
        } else {
            lu |= (fx >> (CHI_1_I - 4 + (ci - 1) * 3)) & (1 << 4);
        }
        lu |= (fx >> (CHI_2_I - 6 + ci * 3)) & (1 << 6);
        lu as usize
    }

    /// `opj_t1_update_flags_macro`: record the new significant sample and
    /// propagate to the neighbouring words. Returns the bits to OR into the
    /// caller's local copy of this word (keeping it fresh for later rows).
    fn update(&mut self, fidx: usize, ci: u32, s: u32, vsc_top: bool) -> u32 {
        let shift = ci * 3;
        self.flags[fidx - 1] |= 1u32 << (5 + shift); // target is E of the west column
        self.flags[fidx + 1] |= 1u32 << (3 + shift); // target is W of the east column
        if ci == 0 && !vsc_top {
            let n = fidx - self.stride;
            self.flags[n] |= (if s != 0 { 1u32 << CHI_5_I } else { 0 }) | (1u32 << 16);
            self.flags[n - 1] |= 1u32 << 17;
            self.flags[n + 1] |= 1u32 << 15;
        }
        if ci == 3 {
            let so = fidx + self.stride;
            self.flags[so] |= (if s != 0 { 1u32 << CHI_0_I } else { 0 }) | (1u32 << 1);
            self.flags[so - 1] |= 1u32 << 2;
            self.flags[so + 1] |= 1u32 << 0;
        }
        (if s != 0 {
            1u32 << (CHI_THIS_I + shift)
        } else {
            0
        }) | (SIGMA_THIS << shift)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn d7_initial_states_match_the_standard() {
        let c = initial_contexts();
        assert_eq!(c[CTX_ZC], 8); // state 4, MPS 0
        assert_eq!(c[CTX_RUN], 6); // state 3, MPS 0
        assert_eq!(c[CTX_UNI], 92); // state 46, MPS 0
        for (i, v) in c.iter().enumerate() {
            if i != CTX_ZC && i != CTX_RUN && i != CTX_UNI {
                assert_eq!(*v, 0, "context {i}");
            }
        }
    }

    #[test]
    fn zc_table_matches_d1_spot_values() {
        // Table D.1: all-zero neighbourhood -> 0; the monotonic corners.
        assert_eq!(LUT_CTXNO_ZC[0], 0);
        assert_eq!(LUT_CTXNO_ZC[0x1FF], 8);
    }

    #[test]
    fn zc_table_orientation_blocks_differ() {
        // The oracle selects lut_ctxno_zc + (orient << 9); the LL block
        // (orientation 0) is the plain Table D.1, HL differs from it.
        assert_ne!(&LUT_CTXNO_ZC[..512], &LUT_CTXNO_ZC[512..1024]);
    }

    #[test]
    fn sc_index_bits_follow_the_documented_layout() {
        // flags word with E and S significant (window bits 5 and 7), the
        // row below (sample ci+1) carrying a negative sign (chi bit 22),
        // and the west word carrying the ci-0 sign (chi bit 19 of pf).
        let mut d = Decode {
            w: 3,
            h: 1,
            stride: 5,
            groups: 1,
            flags: vec![0u32; 15],
            data: vec![0i32; 3],
        };
        let fidx = d.fidx(1, 0);
        let fx = (1u32 << 5) | (1u32 << 7) | (1u32 << CHI_2_I);
        d.flags[fidx] = fx;
        d.flags[fidx - 1] = 1u32 << CHI_THIS_I;
        // lu bit 0 (SGN_W) from pf chi, bits 5 and 7 (SIG_E, SIG_S from the
        // 0xAA mask positions), bit 6 (SGN_S) from the ci+1 chi.
        assert_eq!(
            d.sc_index(fx, fidx, 0),
            (1 << 0) | (1 << 5) | (1 << 6) | (1 << 7)
        );
    }

    #[test]
    fn declared_passes_beyond_the_planes_are_ignored() {
        // opj_t1_decode_cblk stops when bpno_plus_one reaches zero; the
        // surplus declared passes consume no decisions.
        let segs = [Segment {
            passes: 10,
            data: &[],
        }];
        let out = decode_codeblock(&segs, 0, 4, 4, 0, 2).expect("valid header");
        assert_eq!(out.len(), 16);
        assert!(out.iter().all(|&v| v == 0));
    }

    #[test]
    fn non_positive_numbps_decodes_zeros() {
        let segs = [Segment {
            passes: 1,
            data: &[],
        }];
        let out = decode_codeblock(&segs, 0, 4, 4, 0, 0).expect("valid header");
        assert!(out.iter().all(|&v| v == 0));
    }

    #[test]
    fn lazy_is_rejected_as_out_of_p1_scope() {
        let segs = [Segment {
            passes: 1,
            data: &[0u8; 1],
        }];
        assert_eq!(
            decode_codeblock(&segs, 0x01, 4, 4, 0, 2).err(),
            Some(JpxError::Unsupported(
                "selective arithmetic coding bypass (LAZY)"
            ))
        );
    }

    #[test]
    fn segsym_mismatch_is_rejected() {
        // SEGSYM cblksty with an all-MPS (empty) codeword: the symbol comes
        // out 1111 != 1010.
        let segs = [Segment {
            passes: 1,
            data: &[],
        }];
        assert!(matches!(
            decode_codeblock(&segs, 0x20, 4, 4, 0, 1),
            Err(JpxError::InvalidField {
                field: "segmentation symbol",
                ..
            })
        ));
    }
}
