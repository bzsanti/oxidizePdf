//! Inverse DWT, reversible 5/3 (P1) and irreversible 9/7 (P2).
//!
//! Reconstruction lifting per Rec. ITU-T T.800 | ISO/IEC 15444-1 F.3.6 and
//! F.3.8.1: Equations (F-5)/(F-6) with the F.3.7 periodic-symmetric
//! extension, applied to the absolute-parity bands (F.3.1: absolute-even
//! positions carry LL/LH, absolute-odd carry HL/HH). This is exactly the
//! reference two-pass form of OpenJPEG 2.5.0 (`opj_idwt53_h_cas0/cas1`,
//! transcribed): `cas` records which band group occupies the first relative
//! position, i.e. `cas = rx0 & 1`.
//!
//! Degenerate lines (F.3.6): length one is passed through when the origin
//! is even, halved (truncating, like the oracle's integer division) when
//! odd. The irreversible 9/7 lifting below is transcribed from OpenJPEG
//! 2.5.0 `dwt.c` (`opj_v8dwt_decode`), including its `two_invK` convention,
//! f32 operation order and reflected-edge `c + c` tail.

/// Reconstruct one parent line from its two band groups.
///
/// `even_first` = the absolute coordinate of position 0 belongs to the
/// first group (LL/LH side, the standard's even indices). `even_group`
/// holds the samples of the first group (positions 0,2,4,... of the parent
/// line, len = ceil(len/2)), `odd_group` the rest. `out.len() =
/// even_group.len() + odd_group.len()`; the left parity follows from the
/// length relation: a same-sized pair means an odd left edge.
pub(crate) fn idwt53_line(
    even_first: bool,
    even_group: &[i32],
    odd_group: &[i32],
    out: &mut [i32],
) {
    let len = out.len();
    let (ie, io) = (even_group, odd_group);
    if len == 0 {
        return;
    }
    if len == 1 {
        // F.3.6: even origin passes through, odd origin halves (truncating
        // division matches the oracle's `/ 2`).
        out[0] = if even_first { ie[0] } else { ie[0] / 2 };
        return;
    }
    let mut tmp = vec![0i32; len];
    let e = |i: usize| ie.get(i).copied().unwrap_or(0);
    let o = |i: usize| io.get(i).copied().unwrap_or(0);
    if even_first {
        // (F-5) absolute-even positions first (openjpeg cas0 "Even" block).
        tmp[0] = e(0) - ((o(0) + 1) >> 1);
        let mut i = 2usize;
        let mut j = 0usize;
        while i <= len - 2 {
            tmp[i] = e(j + 1) - ((o(j) + o(j + 1) + 2) >> 2);
            i += 2;
            j += 1;
        }
        if len & 1 == 1 {
            tmp[len - 1] = e(len / 2) - ((o(len / 2 - 1) + 1) >> 1);
        }
        // (F-6) odd positions from reconstructed evens.
        let mut i = 1usize;
        let mut j = 0usize;
        while i < len - 1 {
            tmp[i] = o(j) + ((tmp[i - 1] + tmp[i + 1]) >> 1);
            i += 2;
            j += 1;
        }
        if len & 1 == 0 {
            tmp[len - 1] = o(len / 2 - 1) + tmp[len - 2];
        }
    } else {
        // Odd left edge: relative-even positions are the high-pass group,
        // relative-odd positions the low-pass group (openjpeg cas1).
        let mut i = 1usize;
        let mut j = 0usize;
        while i < len - 1 {
            tmp[i] = o(j) - ((e(j) + e(j + 1) + 2) >> 2);
            i += 2;
            j += 1;
        }
        if len & 1 == 0 {
            tmp[len - 1] = o(len / 2 - 1) - ((e(len / 2 - 1) + 1) >> 1);
        }
        tmp[0] = e(0) + tmp[1];
        let mut i = 2usize;
        let mut j = 1usize;
        while i < len - 1 {
            tmp[i] = e(j) + ((tmp[i - 1] + tmp[i + 1]) >> 1);
            i += 2;
            j += 1;
        }
        if len & 1 == 1 {
            tmp[len - 1] = e(len / 2) + tmp[len - 2];
        }
    }
    out.copy_from_slice(&tmp);
}

/// 9/7 lifting constants from T.800 Table F.4, as f32 in OpenJPEG `dwt.c`.
const K: f32 = 1.230174105;
const TWO_INV_K: f32 = 1.625732422;
const ALPHA: f32 = -1.586134342;
const BETA: f32 = -0.052980118;
const GAMMA: f32 = 0.882911075;
const DELTA: f32 = 0.443506852;

/// Reconstruct one parent line through the irreversible 9/7 lifting
/// (F.3.8.2, vertical/horizontal identical in 1-D). `w` holds the two
/// dequantized band groups interleaved: low at `cas + 2*i` for `i < sn`,
/// high at `1 - cas + 2*j` for `j < dn`, with `cas = !even_first`.
/// `sn + dn == w.len()`; lines of length <= 1 are passed through, matching
/// the oracle's early return.
pub(crate) fn idwt97_line(w: &mut [f32], even_first: bool, sn: usize, dn: usize) {
    debug_assert_eq!(w.len(), sn + dn);
    if w.len() <= 1 {
        return;
    }
    let (low0, high0) = if even_first { (0, 1) } else { (1, 0) };
    for i in 0..sn {
        if let Some(v) = w.get_mut(low0 + 2 * i) {
            *v *= K;
        }
    }
    for j in 0..dn {
        if let Some(v) = w.get_mut(high0 + 2 * j) {
            *v *= TWO_INV_K;
        }
    }
    // OpenJPEG's four `opj_v8dwt_decode_step2` calls, in reverse lifting
    // order with negated forward coefficients.
    update_97(w, even_first, sn, dn, true, -DELTA);
    update_97(w, even_first, sn, dn, false, -GAMMA);
    update_97(w, even_first, sn, dn, true, -BETA);
    update_97(w, even_first, sn, dn, false, -ALPHA);
}

/// One symmetric-extension update step on the low (`update_low`) or high
/// (`update_high`) interleaved group. Reflected edges use `c + c` on the
/// single repeated neighbour, matching `opj_v8dwt_decode_step2`'s tail.
fn update_97(w: &mut [f32], even_first: bool, sn: usize, dn: usize, update_low: bool, c: f32) {
    let (target0, neighbour0, count, last_neighbour) = if update_low {
        (
            usize::from(!even_first),
            usize::from(even_first),
            sn,
            dn.saturating_sub(1),
        )
    } else {
        (
            usize::from(even_first),
            usize::from(!even_first),
            dn,
            sn.saturating_sub(1),
        )
    };
    if count == 0 {
        return;
    }
    for i in 0..count {
        let left = if update_low == even_first {
            i.saturating_sub(1)
        } else {
            i.min(last_neighbour)
        };
        let right = (i + usize::from(update_low != even_first)).min(last_neighbour);
        let pos = target0 + 2 * i;
        let (Some(a), Some(b)) = (w.get(neighbour0 + 2 * left), w.get(neighbour0 + 2 * right))
        else {
            continue;
        };
        let delta = if left == right {
            *a * (c + c)
        } else {
            (*a + *b) * c
        };
        if let Some(t) = w.get_mut(pos) {
            *t += delta;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn degenerate_len_one() {
        let mut out = [0i32; 1];
        idwt53_line(true, &[7], &[], &mut out);
        assert_eq!(out[0], 7);
        // F.3.6 odd origin halves with truncation toward zero (oracle /2).
        idwt53_line(false, &[-3], &[], &mut out);
        assert_eq!(out[0], -1);
        idwt53_line(false, &[8i32][..], &[], &mut out);
        assert_eq!(out[0], 4);
    }

    #[test]
    fn f5_f6_hand_computed_even_left() {
        // len 4, even left: LL = ie = [ie0, ie1], HL = io = [io0, io1].
        // F-5 n=0:  X0 = ie0 - (io0 + io0 + 2 >> 2)  (reflected left)
        // F-5 n=1:  X2 = ie1 - (io0 + io1 + 2 >> 2)
        // F-5 n=2 (i=4 > il-1: only up to ceil(il/2)): len even -> stop
        // F-6 n=0:  X1 = io0 + (X0 + X2 >> 1)
        // F-6 n=1:  X3 = io1 + (X2 + X2 >> 1)  (reflected right)
        let (ie, io) = ([10i32, 3], [7i32, -2]);
        let mut out = [0i32; 4];
        idwt53_line(true, &ie, &io, &mut out);
        let x0 = ie[0] - ((io[0] + io[0] + 2) >> 2);
        let x2 = ie[1] - ((io[0] + io[1] + 2) >> 2);
        let x1 = io[0] + ((x0 + x2) >> 1);
        let x3 = io[1] + ((x2 + x2) >> 1);
        assert_eq!(out, [x0, x1, x2, x3]);
    }

    #[test]
    fn f5_f6_hand_computed_odd_left() {
        // len 5, odd left: relative even group = HL side, relative odd = LL.
        // Absolute-even positions 1,3,5?? - indices: parent coords i0..i0+5,
        // i0 odd: absolute even at relative 1 and 3, absolute odd at 0,2,4.
        // F-5 runs over absolute-even (relative odd) positions first.
        let ie = [1i32, 2, 3]; // relative even (absolute odd)
        let io = [40i32, 50]; // relative odd (absolute even)
        let mut out = [0i32; 5];
        idwt53_line(false, &ie, &io, &mut out);
        // X(rel1) = io0 - (ie0 + ie1 + 2 >> 2)
        let x1 = io[0] - ((ie[0] + ie[1] + 2) >> 2);
        // X(rel3) = io1 - (ie1 + ie2 + 2 >> 2)
        let x3 = io[1] - ((ie[1] + ie[2] + 2) >> 2);
        // F-6 absolute odd (relative even): reflection at rel -1 => X(1)
        let x0 = ie[0] + (x1 + x1 >> 1);
        let x2 = ie[1] + ((x1 + x3) >> 1);
        // right end rel4: neighbours X3 and X5 := reflected X3
        let x4 = ie[2] + (x3 + x3 >> 1);
        assert_eq!(out, [x0, x1, x2, x3, x4]);
    }
}
