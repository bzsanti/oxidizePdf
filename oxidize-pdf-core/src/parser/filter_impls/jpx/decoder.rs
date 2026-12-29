//! Tile assembly: packets -> code-blocks -> planes -> IDWT -> MCT -> DC shift.
//!
//! Glues the pipeline layers: the packet walk (packet.rs) feeds each
//! code-block's ordered codeword segments to the Tier-1 decoder
//! (ebcot.rs); coefficients land in the band planes of every resolution
//! level, reconstructed bottom-up through the F.3 reversible 5/3 (P1) or
//! F.3.8.2 irreversible 9/7 (P2) lifting (dwt.rs). Then, per the forward
//! order (G.2.1: shift then MCT), the inverse applies G.2.2 first and
//! undoes the G.1 DC level shift last. Geometry reuses the exact codestream
//! primitives the packet layer iterated, so code-block rectangles align
//! with the planes by construction.
//!
//! Input assumptions enforced upstream: single tile, (1,1) sampling,
//! Rsiz 0/1. Code-blocks absent from the walk contribute zero
//! coefficients, matching the committee references for empty code-blocks.

use std::collections::{HashMap, HashSet};

use super::codestream::{
    self, band_rect, codeblock_span, precinct_count, resolution_rect, Band, Codestream,
    ComponentQuant, JpxError, QuantStyle, Rect,
};
use super::dwt::{idwt53_line, idwt97_line};
use super::ebcot::decode_codeblock;
use super::packet::{parse_tile_packets, Segment};

/// One decoded tile component over its tile-component rectangle.
pub(crate) struct TileComponent {
    pub width: u64,
    pub height: u64,
    /// Row-major samples, DC level shifted for the component's sign
    /// (precision/sign live in `cs.size.components`, never duplicated).
    pub samples: Vec<i32>,
}

/// A rectangular sample plane (band or reconstruction buffer), integer for
/// 5/3 and f32 for 9/7.
pub(crate) struct Plane<T: Copy> {
    x0: i64,
    y0: i64,
    w: usize,
    h: usize,
    samples: Vec<T>,
}

impl<T: Copy + Default> Plane<T> {
    fn new(rect: &Rect) -> Result<Plane<T>, JpxError> {
        let w = (rect.x1 - rect.x0).max(0) as usize;
        let h = (rect.y1 - rect.y0).max(0) as usize;
        let size = w.checked_mul(h).ok_or(JpxError::InvalidField {
            at: 0,
            field: "plane size",
            value: 0,
            what: "decoder",
            reason: "plane extent overflows",
        })?;
        Ok(Plane {
            x0: rect.x0,
            y0: rect.y0,
            w,
            h,
            samples: vec![T::default(); size],
        })
    }

    /// Row slice by absolute row coordinate (empty when outside).
    fn row_at(&self, y_abs: i64) -> &[T] {
        if y_abs < self.y0 || y_abs >= self.y0 + self.h as i64 {
            return &[];
        }
        let start = ((y_abs - self.y0) as usize) * self.w;
        &self.samples[start..start + self.w]
    }

    fn set_row(&mut self, y_abs: i64, row: &[T]) {
        let start = ((y_abs - self.y0) as usize) * self.w;
        self.samples[start..start + row.len()].copy_from_slice(row);
    }

    /// Blend decoded coefficients into the plane at absolute (x, y).
    fn blend(&mut self, x: i64, y: i64, cw: usize, ch: usize, coeffs: &[T]) {
        for r in 0..ch {
            let yy = y + r as i64;
            if yy < self.y0 || yy >= self.y0 + self.h as i64 {
                continue;
            }
            let xx = (x - self.x0) as usize;
            if xx + cw > self.w {
                continue; // clipped tail of the last code-block column
            }
            let dst = ((yy - self.y0) as usize) * self.w + xx;
            self.samples[dst..dst + cw].copy_from_slice(&coeffs[r * cw..r * cw + cw]);
        }
    }
}

/// (tile, component, resolution, band, precinct, code-block raster).
type BlockKey = (u32, usize, u32, usize, u64, u64);

/// Accumulate code-block codeword segments across tile-parts and packets,
/// in walk order (which is pass order for every code-block).
fn collect_segments<'a>(
    cs: &Codestream,
    full: &'a [u8],
) -> Result<(HashMap<BlockKey, Vec<Segment<'a>>>, HashMap<BlockKey, u32>), JpxError> {
    let mut accum: HashMap<BlockKey, Vec<Segment<'a>>> = HashMap::new();
    let mut zplanes: HashMap<BlockKey, u32> = HashMap::new();
    let mut by_tile: Vec<Vec<&super::codestream::TilePart>> =
        vec![
            Vec::new();
            usize::try_from(codestream::tile_count(&cs.size).unwrap_or(0)).unwrap_or(0)
        ];
    for tp in &cs.tile_parts {
        by_tile[tp.tile as usize].push(tp);
    }
    let mut hcursor = 0usize;
    for (tile, parts) in by_tile.iter().enumerate() {
        if parts.is_empty() {
            continue;
        }
        for packet in parse_tile_packets(cs, parts, full, &mut hcursor)? {
            let key0 = (
                tile as u32,
                packet.component,
                packet.resolution,
                packet.precinct,
            );
            for c in packet.contributions {
                let key = (key0.0, key0.1, key0.2, c.band, key0.3, c.codeblock);
                if let Some(i) = c.zero_planes {
                    zplanes.insert(key, i);
                }
                accum.entry(key).or_default().extend(c.segments);
            }
        }
    }
    Ok((accum, zplanes))
}

/// E.1 inverse quantization factor for irreversible 9/7, including
/// OpenJPEG's `0.5f * band->stepsize` (`tcd.c` / `t1.c`, two_invK convention).
fn band_dequant_factor(q: &ComponentQuant, prec: u32, r: u32, b: Band) -> f32 {
    let idx = band_index(r, b);
    let (mant, expn) = match q.style {
        QuantStyle::Derived => {
            let v = q.derived_step.unwrap_or(0);
            let e0 = i32::from(v >> 11);
            (
                i32::from(v & 0x7FF),
                if idx == 0 {
                    e0
                } else {
                    (e0 - (idx as i32 - 1) / 3).max(0)
                },
            )
        }
        QuantStyle::Expounded => {
            let (m, e) = q.steps.get(idx).copied().unwrap_or((0, 0));
            (i32::from(m), i32::from(e))
        }
        QuantStyle::Reversible => (0, 0), // never called for reversible 5/3
    };
    let stepsize = ((1.0f64 + f64::from(mant) / 2048.0) * 2f64.powi(prec as i32 - expn)) as f32;
    0.5f32 * stepsize
}

/// Allocate band planes and decode every accumulated code-block for the
/// components whose transform matches `irreversible`. Visited keys are
/// recorded in `done` so the caller can verify the full block inventory.
fn decode_bands<T: Copy + Default>(
    cs: &Codestream,
    params: &super::codestream::TileParams,
    tile_index: u32,
    tile: &Rect,
    accum: &HashMap<BlockKey, Vec<Segment<'_>>>,
    zplanes: &HashMap<BlockKey, u32>,
    done: &mut HashSet<BlockKey>,
    irreversible: bool,
    convert: impl Fn(&mut Vec<i32>, f32) -> Vec<T>,
) -> Result<Vec<Vec<[Option<Plane<T>>; 4]>>, JpxError> {
    let nc = cs.size.components.len();
    let nmax = params.coding.iter().map(|c| c.nl).max().unwrap_or(0);

    // Band planes per (component, resolution, band slot).
    let mut planes: Vec<Vec<[Option<Plane<T>>; 4]>> = Vec::with_capacity(nc);
    for i in 0..nc {
        let sp = &params.coding[i];
        let tc = cs.tile_component_rect(tile, i).expect("checked at parse");
        let mut per_res: Vec<[Option<Plane<T>>; 4]> = Vec::with_capacity(nmax as usize + 1);
        for r in 0..=nmax {
            let mut slots: [Option<Plane<T>>; 4] = [None, None, None, None];
            if r <= sp.nl && (sp.qmfbid == 0) == irreversible {
                for band in bands_of(r) {
                    // Allocate even empty bands: degenerate domains must
                    // still exist for the lifting reads (row_at gives []).
                    if let Some(br) = band_rect(&tc, sp.nl, r, band) {
                        slots[band_slot(band)] = Some(Plane::new(&br)?);
                    }
                }
            }
            per_res.push(slots);
        }
        planes.push(per_res);
    }

    // Decode every accumulated code-block into its band plane.
    for i in 0..nc {
        let sp = &params.coding[i];
        if (sp.qmfbid == 0) != irreversible {
            continue;
        }
        let tc = cs.tile_component_rect(tile, i).expect("checked at parse");
        for r in 0..=sp.nl {
            let tr = resolution_rect(&tc, sp.nl, r).expect("r <= nl");
            let (ppx, ppy) = sp.precincts[r as usize];
            let (pw, ph) = precinct_count(&tr, ppx, ppy);
            let pw = pw.max(0) as u64;
            let ph = ph.max(0) as u64;
            let cbits_w = sp.cb_bits(r, true);
            let cbits_h = sp.cb_bits(r, false);
            if pw == 0 || ph == 0 {
                continue;
            }
            for (bi, band) in bands_of(r).iter().enumerate() {
                let slot = band_slot(*band);
                let orient = band_orient(*band);
                let numbps = band_numbps(&params.quant[i], r, *band);
                let factor = if irreversible {
                    band_dequant_factor(&params.quant[i], cs.size.components[i].precision, r, *band)
                } else {
                    0.0
                };
                let br = match band_rect(&tc, sp.nl, r, *band) {
                    Some(b) if !b.is_empty() => b,
                    _ => continue,
                };
                for k in 0..pw * ph {
                    let prc = codestream::precinct_rect(r, &tr, ppx, ppy, k, pw);
                    let lo_x = prc.x0.max(br.x0);
                    let hi_x = prc.x1.min(br.x1);
                    let lo_y = prc.y0.max(br.y0);
                    let hi_y = prc.y1.min(br.y1);
                    let (fx, wc) = codeblock_span(lo_x, hi_x, cbits_w);
                    let (fy, hc) = codeblock_span(lo_y, hi_y, cbits_h);
                    if wc == 0 || hc == 0 {
                        continue;
                    }
                    for cy in 0..hc {
                        for cx in 0..wc {
                            let raster = cx + cy * wc;
                            let key = (tile_index, i, r, bi, k, raster);
                            if !accum.contains_key(&key) {
                                continue; // never included: plane stays zero
                            }
                            done.insert(key);
                            let x0 = (fx + cx as i64) << cbits_w;
                            let y0 = (fy + cy as i64) << cbits_h;
                            let gx0 = x0.max(lo_x);
                            let gy0 = y0.max(lo_y);
                            let gx1 = (x0 + (1i64 << cbits_w)).min(hi_x);
                            let gy1 = (y0 + (1i64 << cbits_h)).min(hi_y);
                            let gw = (gx1 - gx0).max(0) as usize;
                            let gh = (gy1 - gy0).max(0) as usize;
                            if gw == 0 || gh == 0 {
                                continue;
                            }
                            let segs = accum.get(&key).expect("checked above");
                            // B.10.5: per code-block bit-plane ceiling.
                            let roi_shift = params.roishift[i];
                            let nmbps = numbps + 1
                                - i32::try_from(*zplanes.get(&key).unwrap_or(&0))
                                    .unwrap_or(i32::MAX)
                                + i32::try_from(roi_shift).unwrap_or(i32::MAX);
                            let mut coeffs = decode_codeblock(
                                segs, sp.cblksty, gw as u32, gh as u32, orient, nmbps,
                            )?;
                            undo_roi(&mut coeffs, roi_shift);
                            let vals = convert(&mut coeffs, factor);
                            planes[i][r as usize][slot]
                                .as_mut()
                                .expect("plane for non-empty band")
                                .blend(gx0, gy0, gw, gh, &vals);
                        }
                    }
                }
            }
        }
    }
    Ok(planes)
}

/// Reconstructed component samples before the final DC shift and rounding.
enum FinalSamples {
    Int(Vec<i32>),
    Float(Vec<f32>),
}

/// Decode every tile of a codestream into `(tile_index, components)` pairs.
pub(crate) fn decode_tiles(
    cs: &Codestream,
    full: &[u8],
) -> Result<Vec<(u32, Vec<TileComponent>)>, JpxError> {
    let (accum, zplanes) = collect_segments(cs, full)?;
    let mut done = HashSet::new();
    let nt = usize::try_from(codestream::tile_count(&cs.size).unwrap_or(0)).unwrap_or(0);
    let mut tiles = Vec::with_capacity(nt);
    for tile_index in 0..nt {
        // OpenJPEG reads every tile-part header of a tile before decoding
        // its coefficients: the last COD/QCD/QCC in the tile supplies the
        // effective parameters (e.g. p1_04's mid-tile QCD refinements).
        let Some(last_part) = cs
            .tile_parts
            .iter()
            .rev()
            .find(|p| p.tile as usize == tile_index)
        else {
            continue; // codestream::parse requires full tile coverage
        };
        tiles.push((
            tile_index as u32,
            decode_one_tile(
                cs,
                last_part,
                tile_index as u32,
                &accum,
                &zplanes,
                &mut done,
            )?,
        ));
    }
    if accum.len() != done.len() {
        return Err(JpxError::InvalidField {
            at: cs.tile_parts[0].data_start,
            field: "code-block inventory",
            value: (accum.len() - done.len()) as u64,
            what: "decoder",
            reason: "packet contributions referenced code-blocks outside the grid",
        });
    }
    Ok(tiles)
}

/// Decode one tile using the accumulated segments and shared `done` inventory.
fn decode_one_tile(
    cs: &Codestream,
    first_part: &super::codestream::TilePart,
    tile_index: u32,
    accum: &HashMap<BlockKey, Vec<Segment<'_>>>,
    zplanes: &HashMap<BlockKey, u32>,
    done: &mut HashSet<BlockKey>,
) -> Result<Vec<TileComponent>, JpxError> {
    let params = &first_part.params;
    let tile = cs
        .tile_rect(u64::from(tile_index))
        .ok_or(JpxError::InvalidField {
            at: first_part.data_start,
            field: "Isot",
            value: u64::from(tile_index),
            what: "SOT",
            reason: "outside the tile grid",
        })?;
    let nc = cs.size.components.len();
    let mut planes53 = decode_bands::<i32>(
        cs,
        params,
        tile_index,
        &tile,
        accum,
        zplanes,
        done,
        false,
        |coeffs, _| {
            // F.3.1 "two_invK" convention (opj_t1_decode_cblk): the 5/3
            // forward scales LL by 2 per axis, so halve with C integer
            // truncation toward zero.
            for v in coeffs.iter_mut() {
                *v /= 2;
            }
            std::mem::take(coeffs)
        },
    )?;
    let mut planes97 = decode_bands::<f32>(
        cs,
        params,
        tile_index,
        &tile,
        accum,
        zplanes,
        done,
        true,
        |coeffs, factor| coeffs.iter().map(|&v| (v as f32) * factor).collect(),
    )?;

    // 4. Inverse DWT bottom-up (F.3.3: horizontal then vertical per level).
    let mut final_planes: Vec<FinalSamples> = Vec::with_capacity(nc);
    for i in 0..nc {
        let sp = &params.coding[i];
        let tc = cs.tile_component_rect(&tile, i).expect("checked at parse");
        if sp.qmfbid == 1 {
            let mut cur: Plane<i32> = planes53[i][0][0].take().expect("level-0 LL exists");
            for r in 1..=sp.nl {
                let tr = resolution_rect(&tc, sp.nl, r).expect("r <= nl");
                let mut parent = Plane::<i32>::new(&tr)?;
                let [_, Some(hl), Some(lh), Some(hh)] =
                    std::array::from_fn(|s| planes53[i][r as usize][s].take())
                else {
                    return Err(JpxError::InvalidField {
                        at: 0,
                        field: "band planes",
                        value: r as u64,
                        what: "decoder",
                        reason: "missing detail plane below NL",
                    });
                };
                // Horizontal reconstruction of each parent row (F.3.1: even
                // absolute Y rows draw LL|HL, odd rows LH|HH; HL shares the
                // LL row grid, HH the LH one).
                for y in tr.y0..tr.y1 {
                    let (low, det) = if y & 1 == 0 {
                        (cur.row_at(y / 2), hl.row_at(y / 2))
                    } else {
                        (lh.row_at((y - 1) / 2), hh.row_at((y - 1) / 2))
                    };
                    let len = (tr.x1 - tr.x0).max(0) as usize;
                    let mut line = vec![0i32; len];
                    if len > 0 {
                        let (n0, n1) = group_counts(len);
                        let even_first = tr.x0 & 1 == 0;
                        // a = low group (LL on even rows, LH on odd rows),
                        // b = high group. For an odd origin, `idwt53_line`
                        // takes relative-even (high) first, so swap them.
                        let (sn, dn) = if even_first { (n0, n1) } else { (n1, n0) };
                        let a: Vec<i32> =
                            (0..sn).map(|j| low.get(j).copied().unwrap_or(0)).collect();
                        let b: Vec<i32> =
                            (0..dn).map(|j| det.get(j).copied().unwrap_or(0)).collect();
                        if even_first {
                            idwt53_line(true, &a, &b, &mut line);
                        } else {
                            idwt53_line(false, &b, &a, &mut line);
                        }
                    }
                    parent.set_row(y, &line);
                }
                // Vertical reconstruction per column.
                let w = (tr.x1 - tr.x0).max(0) as usize;
                let h = (tr.y1 - tr.y0).max(0) as usize;
                let (n0, n1) = group_counts(h);
                let even_first = tr.y0 & 1 == 0;
                let (sn, dn) = if even_first { (n0, n1) } else { (n1, n0) };
                for x in 0..w {
                    let a: Vec<i32> = (0..sn)
                        .map(|j| {
                            let y = if even_first {
                                tr.y0 + 2 * j as i64
                            } else {
                                tr.y0 + 2 * j as i64 + 1
                            };
                            parent.row_at(y).get(x).copied().unwrap_or(0)
                        })
                        .collect();
                    let b: Vec<i32> = (0..dn)
                        .map(|j| {
                            let y = if even_first {
                                tr.y0 + 2 * j as i64 + 1
                            } else {
                                tr.y0 + 2 * j as i64
                            };
                            parent.row_at(y).get(x).copied().unwrap_or(0)
                        })
                        .collect();
                    let mut col = vec![0i32; h];
                    if even_first {
                        idwt53_line(true, &a, &b, &mut col);
                    } else {
                        idwt53_line(false, &b, &a, &mut col);
                    }
                    for (j, v) in col.into_iter().enumerate() {
                        let y = tr.y0 + j as i64;
                        let p = ((y - parent.y0) as usize) * parent.w + x;
                        parent.samples[p] = v;
                    }
                }
                cur = parent;
            }
            final_planes.push(FinalSamples::Int(cur.samples));
        } else {
            let mut cur: Plane<f32> = planes97[i][0][0].take().expect("level-0 LL exists");
            for r in 1..=sp.nl {
                let tr = resolution_rect(&tc, sp.nl, r).expect("r <= nl");
                let mut parent = Plane::<f32>::new(&tr)?;
                let [_, Some(hl), Some(lh), Some(hh)] =
                    std::array::from_fn(|s| planes97[i][r as usize][s].take())
                else {
                    return Err(JpxError::InvalidField {
                        at: 0,
                        field: "band planes",
                        value: r as u64,
                        what: "decoder",
                        reason: "missing detail plane below NL",
                    });
                };
                for y in tr.y0..tr.y1 {
                    let (low, det) = if y & 1 == 0 {
                        (cur.row_at(y / 2), hl.row_at(y / 2))
                    } else {
                        (lh.row_at((y - 1) / 2), hh.row_at((y - 1) / 2))
                    };
                    let len = (tr.x1 - tr.x0).max(0) as usize;
                    let mut line = vec![0f32; len];
                    if len > 0 {
                        let (n0, n1) = group_counts(len);
                        let even_first = tr.x0 & 1 == 0;
                        let (sn, dn) = if even_first { (n0, n1) } else { (n1, n0) };
                        let a: Vec<f32> = (0..sn)
                            .map(|j| low.get(j).copied().unwrap_or(0.0))
                            .collect();
                        let b: Vec<f32> = (0..dn)
                            .map(|j| det.get(j).copied().unwrap_or(0.0))
                            .collect();
                        line = interleave_97(even_first, &a, &b, len);
                        idwt97_line(&mut line, even_first, sn, dn);
                    }
                    parent.set_row(y, &line);
                }
                let w = (tr.x1 - tr.x0).max(0) as usize;
                let h = (tr.y1 - tr.y0).max(0) as usize;
                let (n0, n1) = group_counts(h);
                let even_first = tr.y0 & 1 == 0;
                let (sn, dn) = if even_first { (n0, n1) } else { (n1, n0) };
                for x in 0..w {
                    let a: Vec<f32> = (0..sn)
                        .map(|j| {
                            let y = if even_first {
                                tr.y0 + 2 * j as i64
                            } else {
                                tr.y0 + 2 * j as i64 + 1
                            };
                            parent.row_at(y).get(x).copied().unwrap_or(0.0)
                        })
                        .collect();
                    let b: Vec<f32> = (0..dn)
                        .map(|j| {
                            let y = if even_first {
                                tr.y0 + 2 * j as i64 + 1
                            } else {
                                tr.y0 + 2 * j as i64
                            };
                            parent.row_at(y).get(x).copied().unwrap_or(0.0)
                        })
                        .collect();
                    let mut col = interleave_97(even_first, &a, &b, h);
                    idwt97_line(&mut col, even_first, sn, dn);
                    for (j, v) in col.into_iter().enumerate() {
                        let y = tr.y0 + j as i64;
                        let p = ((y - parent.y0) as usize) * parent.w + x;
                        parent.samples[p] = v;
                    }
                }
                cur = parent;
            }
            final_planes.push(FinalSamples::Float(cur.samples));
        }
    }

    // 5. Inverse MCT (on coefficients), then G.1 DC level shift.
    if params.mct == 1 {
        inverse_mct(&mut final_planes)?;
    }
    let mut out: Vec<TileComponent> = Vec::with_capacity(nc);
    for (i, samples) in final_planes.into_iter().enumerate() {
        let c = &cs.size.components[i];
        let tc = cs.tile_component_rect(&tile, i).expect("checked at parse");
        let samples = match samples {
            FinalSamples::Int(mut s) => {
                if !c.signed {
                    let shift = 1i32 << (c.precision - 1);
                    for v in &mut s {
                        *v += shift;
                    }
                }
                s
            }
            FinalSamples::Float(s) => {
                // G.1 DC shift in f32, then C99 lrintf (ties-to-even) and
                // component-range clamp, matching opj_tcd_dc_level_shift_decode.
                let shift = if c.signed {
                    0i64
                } else {
                    1i64 << (c.precision - 1)
                };
                let (lo, hi) = sample_range(c.signed, c.precision);
                s.iter()
                    .map(|&v| {
                        let r = (f64::from(v).round_ties_even() as i64).saturating_add(shift);
                        r.clamp(lo, hi) as i32
                    })
                    .collect()
            }
        };
        out.push(TileComponent {
            width: (tc.x1 - tc.x0).max(0) as u64,
            height: (tc.y1 - tc.y0).max(0) as u64,
            samples,
        });
    }
    Ok(out)
}

/// T.800 C.4.4 / OpenJPEG `t1.c`: reverse the ROI bit-plane shift on
/// coefficients whose magnitude reached `1 << roishift`.
fn undo_roi(coeffs: &mut [i32], shift: u32) {
    if shift == 0 {
        return;
    }
    if shift >= 31 {
        coeffs.fill(0);
        return;
    }
    let thresh = 1u32 << shift;
    for v in coeffs.iter_mut() {
        let mag = v.unsigned_abs();
        if mag >= thresh {
            let restored = (mag >> shift) as i32;
            *v = if *v < 0 { -restored } else { restored };
        }
    }
}

/// Interleave low (`a`, even absolute positions when `even_first`) and high
/// (`b`) band groups into an interleaved 9/7 lifting line.
fn interleave_97(even_first: bool, a: &[f32], b: &[f32], len: usize) -> Vec<f32> {
    let mut w = vec![0f32; len];
    let (low0, high0) = if even_first { (0, 1) } else { (1, 0) };
    for (i, &v) in a.iter().enumerate() {
        if let Some(slot) = w.get_mut(low0 + 2 * i) {
            *slot = v;
        }
    }
    for (j, &v) in b.iter().enumerate() {
        if let Some(slot) = w.get_mut(high0 + 2 * j) {
            *slot = v;
        }
    }
    w
}

/// Inclusive sample range of a component (G.1 / opj_tcd_dc_level_shift_decode).
fn sample_range(signed: bool, prec: u32) -> (i64, i64) {
    if signed {
        let half = 1i64 << (prec - 1);
        (-half, half - 1)
    } else {
        (0, (1i64 << prec) - 1)
    }
}

/// Group sizes by position parity for a line of `len` samples: the first
/// (relative-even) group always has ceil(len/2) members.
fn group_counts(len: usize) -> (usize, usize) {
    (len.div_ceil(2), len / 2)
}

/// Resource pre-plan of one P1 codestream (M5 dispatch): what a decode
/// of this stream will produce and how much it may allocate, derivable
/// from the headers alone so bounded callers can charge budgets BEFORE
/// any pixel allocation (the #882 bounded-decode precedent).
pub(crate) struct JpxPlan {
    pub(crate) cs: Codestream,
    /// Shared decoded width (single tile, (1,1) sampling).
    pub(crate) width: u64,
    pub(crate) height: u64,
    /// Uniform per-component sample byte width.
    pub(crate) sample_bytes: usize,
    pub(crate) components: usize,
    /// Row-major, component-interleaved raster bytes the decode returns.
    pub(crate) raster_bytes: usize,
    /// Conservative ceiling of internal i32 sample allocations.
    pub(crate) alloc_bytes: u64,
}

/// Hard raster ceiling for a single JPX stream, mirroring the bounded
/// decode default output limit; the bounded PDF path charges the shared
/// budget on top of this.
const JPX_MAX_RASTER_BYTES: usize = 256 * 1024 * 1024;

/// PDF `/JPXDecode` streams are JPEG 2000 "wrapped or not" (PDF 32000-1
/// 7.4.5): peel a JP2 (T.800 Annex I / ISO 15444-6) box container down to
/// its `jp2c` codestream payload. Strict: a JP2 signature must be present,
/// every box must declare a consistent length, and a `jp2c` box must exist.
fn codestream_bytes(data: &[u8]) -> Result<&[u8], JpxError> {
    // Box: 4-byte length (including header), 4-byte type, payload; a
    // length of 1 continues with an 8-byte largesize, 0 runs to EOF.
    if data.len() < 12 || data[..12] != [0, 0, 0, 12, b'j', b'P', b' ', b' ', 13, 10, 0x87, 10] {
        return Ok(data);
    }
    let mut pos = 12usize;
    while pos + 8 <= data.len() {
        let declared = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
        let mut head = 8usize;
        let mut len = declared as usize;
        if declared == 1 {
            if pos + 16 > data.len() {
                return Err(JpxError::Truncated {
                    at: pos,
                    what: "JP2 largesize",
                });
            }
            let big = u64::from_be_bytes(data[pos + 8..pos + 16].try_into().expect("8 bytes"));
            head = 16;
            len = usize::try_from(big).map_err(|_| JpxError::InvalidField {
                at: pos,
                field: "JP2 box length",
                value: big,
                what: "JP2",
                reason: "box length is not addressable",
            })?;
            if len < head {
                return Err(JpxError::InvalidField {
                    at: pos,
                    field: "JP2 box length",
                    value: len as u64,
                    what: "JP2",
                    reason: "I.5.2: the length includes the box header",
                });
            }
        }
        if declared == 0 {
            len = data.len() - pos;
        }
        if len.checked_add(pos).ok_or(JpxError::InvalidField {
            at: pos,
            field: "JP2 box length",
            value: len as u64,
            what: "JP2",
            reason: "box length overflows the file",
        })? > data.len()
        {
            return Err(JpxError::SegmentPastEnd {
                at: pos,
                len,
                what: "JP2 box",
            });
        }
        if data[pos + 4..pos + 8] == *b"jp2c" {
            return Ok(&data[pos + head..pos + len]);
        }
        pos += len;
    }
    Err(JpxError::Missing("jp2c"))
}

/// Parse the headers fully (no pixel allocation) and pin the raster
/// contract. The supported boundaries ((1,1) sampling, Part-1 profiles,
/// full tile coverage) are enforced upstream at `codestream::parse`; what
/// is checked here is the PDF interleaved-raster contract: one shared
/// component raster and one uniform sample byte width.
pub(crate) fn plan(data: &[u8]) -> Result<JpxPlan, JpxError> {
    let cs = codestream::parse(codestream_bytes(data)?)?;
    let size = &cs.size;
    let mut sample_bytes: Option<usize> = None;
    for c in &size.components {
        let sb = ((c.precision + 7) / 8) as usize;
        match sample_bytes {
            None => sample_bytes = Some(sb),
            Some(b) if b == sb => {}
            Some(_) => {
                return Err(JpxError::Unsupported(
                    "mixed sample byte widths across components",
                ))
            }
        }
    }
    let w = size.xsiz - size.xosiz;
    let h = size.ysiz - size.yosiz;
    let sb = sample_bytes.unwrap_or(0);
    let nc = size.components.len();
    let pixels = w
        .checked_mul(h)
        .ok_or(JpxError::Unsupported("image area overflows"))?;
    let raster = pixels
        .checked_mul(nc as u64)
        .and_then(|n| n.checked_mul(sb as u64))
        .ok_or(JpxError::Unsupported("image area overflows"))?;
    let raster_bytes = usize::try_from(raster)
        .map_err(|_| JpxError::Unsupported("image area exceeds addressable memory"))?;
    if raster_bytes > JPX_MAX_RASTER_BYTES {
        return Err(JpxError::Unsupported(
            "image area exceeds the 256 MiB raster limit",
        ));
    }
    // Only one tile's band planes, reconstruction plane and code-block
    // scratch are alive at a time (the stitched raster lives for the whole
    // decode): 16 B/tile-pixel/component bounds their F.3 pyramid plus
    // scratch, and is a much tighter ceiling than 16 B per image pixel for
    // multi-tile streams.
    let max_tile_pixels = cs
        .tile_parts
        .iter()
        .filter_map(|tp| cs.tile_rect(u64::from(tp.tile)))
        .map(|t| (t.x1 - t.x0).saturating_mul(t.y1 - t.y0) as u64)
        .max()
        .unwrap_or(0);
    let alloc_bytes = max_tile_pixels
        .saturating_mul(nc as u64)
        .saturating_mul(16)
        .saturating_add(raster);
    Ok(JpxPlan {
        cs,
        width: w,
        height: h,
        sample_bytes: sb,
        components: nc,
        raster_bytes,
        alloc_bytes,
    })
}

/// Decode a codestream into PDF raster bytes: row-major pixels, components
/// in SIZ order interleaved per pixel, each sample `ceil(precision/8)` bytes
/// big-endian (two's complement for signed components). Strict: any header
/// or codestream violation returns an explicit `JpxError`; there is no
/// partial raster.
pub(crate) fn decode_raster(data: &[u8]) -> Result<Vec<u8>, JpxError> {
    decode_planned(&plan(data)?, data)
}

/// Raster decode of a pre-planned stream (see [`plan`]).
pub(crate) fn decode_planned(plan: &JpxPlan, data: &[u8]) -> Result<Vec<u8>, JpxError> {
    let cs = &plan.cs;
    let full = codestream_bytes(data)?;
    let tiles = decode_tiles(cs, full)?;
    if tiles.len() as u64 != codestream::tile_count(&cs.size).unwrap_or(u64::MAX) {
        return Err(JpxError::Unsupported("incomplete tile grid"));
    }
    let w = plan.width as usize;
    let h = plan.height as usize;
    let nc = plan.components;
    let sb = plan.sample_bytes;
    let xosiz = i64::try_from(cs.size.xosiz).unwrap_or(i64::MAX);
    let yosiz = i64::try_from(cs.size.yosiz).unwrap_or(i64::MAX);
    let mut out = vec![0u8; plan.raster_bytes];
    for (tile_index, comps) in tiles {
        if comps.len() != nc {
            return Err(JpxError::Unsupported("component count disagrees with SIZ"));
        }
        let tile = cs
            .tile_rect(u64::from(tile_index))
            .ok_or(JpxError::Unsupported(
                "tile does not intersect the image area",
            ))?;
        for (i, comp) in comps.iter().enumerate() {
            let tc = cs
                .tile_component_rect(&tile, i)
                .ok_or(JpxError::Unsupported("component outside the tile"))?;
            if comp.width != (tc.x1 - tc.x0).max(0) as u64
                || comp.height != (tc.y1 - tc.y0).max(0) as u64
            {
                return Err(JpxError::Unsupported(
                    "component decoded size disagrees with the tile rect",
                ));
            }
            let x0 = usize::try_from(tc.x0 - xosiz).unwrap_or(usize::MAX);
            let y0 = usize::try_from(tc.y0 - yosiz).unwrap_or(usize::MAX);
            let cw = comp.width as usize;
            let ch = comp.height as usize;
            let c = &cs.size.components[i];
            let (xr, yr) = (c.xrsiz as usize, c.yrsiz as usize);
            // Replicate sub-sampled components across their reference-grid
            // footprint so the PDF interleaved raster has uniform dimensions.
            for y in 0..ch {
                for x in 0..cw {
                    let v = comp.samples[y * cw + x];
                    for dy in 0..yr {
                        let py = y0 + y * yr + dy;
                        if py >= h {
                            continue;
                        }
                        for dx in 0..xr {
                            let px = x0 + x * xr + dx;
                            if px >= w {
                                continue;
                            }
                            let base = (py * w + px) * nc * sb + i * sb;
                            for (k, byte) in out[base..base + sb].iter_mut().enumerate() {
                                *byte = (v >> (8 * (sb - 1 - k))) as u8;
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(out)
}

fn bands_of(r: u32) -> Vec<Band> {
    if r == 0 {
        vec![Band::Ll]
    } else {
        vec![Band::Hl, Band::Lh, Band::Hh]
    }
}

/// Sub-band orientation as the EBCOT ZC table indexes it (t1.c `orient`):
/// LL=0, HL=1, LH=2, HH=3, matching the plane slot numbering.
fn band_orient(b: Band) -> u32 {
    band_slot(b) as u32
}

/// Linear index of a sub-band in the QCD/QCC step-size list (A.6.4: band 0
/// is the LL of resolution 0, then three bands per resolution level).
fn band_index(r: u32, b: Band) -> usize {
    match b {
        Band::Ll => 0,
        _ => 1 + 3 * (r as usize - 1) + (band_slot(b) - 1),
    }
}

/// Number of significant bit-planes `numbps` of a sub-band (B.10.3, as
/// computed by opj_tcd.c: `band_expn + numgbits - 1`). May be <= 0 for
/// degenerate quantizations, which leaves the block all-zero.
fn band_numbps(q: &ComponentQuant, r: u32, b: Band) -> i32 {
    let expn = match q.style {
        QuantStyle::Reversible => q
            .exponents
            .get(band_index(r, b))
            .copied()
            .map_or(0, i32::from),
        QuantStyle::Derived => {
            let e0 = q.derived_step.map_or(0, |s| (s >> 11) as i32);
            if r == 0 {
                e0
            } else {
                (e0 - (band_index(r, b) - 1) as i32 / 3).max(0)
            }
        }
        QuantStyle::Expounded => q
            .steps
            .get(band_index(r, b))
            .map_or(0, |&(_, e)| i32::from(e)),
    };
    expn + q.guard as i32 - 1
}

/// Slot for a band in the [LL, HL, LH, HH] plane array (F.3.1 order).
fn band_slot(b: Band) -> usize {
    match b {
        Band::Ll => 0,
        Band::Hl => 1,
        Band::Lh => 2,
        Band::Hh => 3,
    }
}

/// Inverse MCT (G.2.2): RCT for 5/3, ICT for 9/7, in f32 before rounding.
fn inverse_mct(comps: &mut [FinalSamples]) -> Result<(), JpxError> {
    if comps.len() < 3 {
        return Err(JpxError::InvalidField {
            at: 0,
            field: "mct",
            value: 1,
            what: "COD",
            reason: "MCT requires three components",
        });
    }
    match &mut comps[..3] {
        [FinalSamples::Int(c0), FinalSamples::Int(c1), FinalSamples::Int(c2)] => {
            let len = c0.len();
            if c1.len() != len || c2.len() != len {
                return Err(mct_size_error());
            }
            // Inverse RCT: I1 = Y0 + floor((-Y1-Y2)/4); I0 = I1+Y2; I2 = I1+Y1.
            for n in 0..len {
                let y0 = c0[n];
                let y1 = c1[n];
                let y2 = c2[n];
                let i1 = y0 - ((y1 + y2) >> 2);
                c0[n] = i1 + y2;
                c1[n] = i1;
                c2[n] = i1 + y1;
            }
        }
        [FinalSamples::Float(c0), FinalSamples::Float(c1), FinalSamples::Float(c2)] => {
            let len = c0.len();
            if c1.len() != len || c2.len() != len {
                return Err(mct_size_error());
            }
            // opj_mct_decode_real (mct.c), f32 operation order.
            for n in 0..len {
                let y = c0[n];
                let u = c1[n];
                let v = c2[n];
                c0[n] = y + (v * 1.402f32);
                c1[n] = y - (u * 0.34413f32) - (v * 0.71414f32);
                c2[n] = y + (u * 1.772f32);
            }
        }
        _ => {
            return Err(JpxError::Unsupported(
                "mixed reversible/irreversible transforms with MCT",
            ))
        }
    }
    Ok(())
}

fn mct_size_error() -> JpxError {
    JpxError::InvalidField {
        at: 0,
        field: "mct",
        value: 1,
        what: "COD",
        reason: "MCT components differ in size",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::filter_impls::jpx::codestream;

    fn gate(profile: &str, name: &str) -> Option<Vec<u8>> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("dev-tools/jpx/data/input")
            .join(format!("p{profile}_{name}.j2k"));
        std::fs::read(&path).ok()
    }

    fn pgx_reference(
        profile: &str,
        name: &str,
        comp: usize,
    ) -> Option<(u64, u64, bool, u32, Vec<i32>)> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("dev-tools/jpx/data/baseline")
            .join(format!("c1p{profile}_{name}_{comp}.pgx"));
        let raw = std::fs::read(&path).ok()?;
        let nl = raw.iter().position(|&b| b == b'\n')?;
        let header = String::from_utf8_lossy(&raw[..nl]);
        let f: Vec<&str> = header.split_whitespace().collect();
        assert_eq!(f[0], "PG");
        let signed = f[2].starts_with('-');
        let prec: u32 = f[2]
            .trim_start_matches(['+', '-', ' '])
            .parse()
            .expect("pgx precision");
        let w: u64 = f[3].parse().expect("pgx width");
        let h: u64 = f[4].parse().expect("pgx height");
        let bytes = ((prec + 7) / 8).max(1) as usize;
        let mut vals = Vec::with_capacity((w * h) as usize);
        let data = &raw[nl + 1..];
        for chunk in data.chunks_exact(bytes) {
            let mut v = 0u32;
            for b in chunk {
                v = (v << 8) | u32::from(*b);
            }
            let sample = if signed && bytes * 8 > prec as usize {
                let shift = 32 - bytes * 8;
                ((v << shift) as i32) >> shift
            } else {
                v as i32
            };
            vals.push(sample);
        }
        Some((w, h, signed, prec, vals))
    }

    fn assert_component(profile: &str, name: &str, comp: usize, max_peak: i64, max_mse: f64) {
        let Some(bytes) = gate(profile, name) else {
            eprintln!("jpx gate: corpus absent, skipping p{profile}_{name}");
            return;
        };
        let Some((w, h, signed, prec, ref_vals)) = pgx_reference(profile, name, comp) else {
            eprintln!("jpx gate: baseline c1p{profile}_{name}_{comp} absent, skipping");
            return;
        };
        let cs = codestream::parse(&bytes).expect("gate stream must parse");
        let tiles = decode_tiles(&cs, &bytes).expect("gate tiles must decode");
        let comps = &tiles[0].1;
        let c = &comps[comp];
        assert_eq!(
            (c.width, c.height),
            (w, h),
            "p{profile}_{name} comp {comp} size"
        );
        let meta = &cs.size.components[comp];
        assert_eq!(
            (meta.signed, meta.precision),
            (signed, prec),
            "p{profile}_{name} meta (SIZ vs PGX header)"
        );
        assert_eq!(
            c.samples.len(),
            ref_vals.len(),
            "p{profile}_{name} comp {comp} sample count"
        );
        let mut peak = 0i64;
        let mut mse = 0f64;
        for (r, g) in ref_vals.iter().zip(c.samples.iter()) {
            let d = i64::from(*r) - i64::from(*g);
            peak = peak.max(d.abs());
            mse += (d as f64) * (d as f64);
        }
        mse /= ref_vals.len() as f64;
        assert!(
            peak <= max_peak && mse <= max_mse,
            "p{profile}_{name} comp {comp}: peak {peak} (max {max_peak}), MSE {mse:.6} (max {max_mse})"
        );
    }

    fn assert_p0(name: &str, comp: usize) {
        assert_component("0", name, comp, 0, 0.0);
    }

    /// Decode the full stitched raster and compare one component against PGX,
    /// used for multi-tile streams where `decode_tiles` yields tile pieces.
    fn assert_raster_component(
        profile: &str,
        name: &str,
        comp: usize,
        max_peak: i64,
        max_mse: f64,
    ) {
        let Some(bytes) = gate(profile, name) else {
            eprintln!("jpx gate: corpus absent, skipping p{profile}_{name}");
            return;
        };
        let Some((w, h, signed, prec, ref_vals)) = pgx_reference(profile, name, comp) else {
            eprintln!("jpx gate: baseline c1p{profile}_{name}_{comp} absent, skipping");
            return;
        };
        let cs = codestream::parse(&bytes).expect("gate stream must parse");
        let raster = decode_raster(&bytes).expect("gate raster must decode");
        let nc = cs.size.components.len();
        let sb = ((prec + 7) / 8) as usize;
        assert_eq!(
            raster.len(),
            (w * h) as usize * nc * sb,
            "p{profile}_{name} raster length"
        );
        let mut peak = 0i64;
        let mut mse = 0f64;
        for (n, &r) in ref_vals.iter().enumerate() {
            let base = (n * nc + comp) * sb;
            let mut v = 0i32;
            for &b in &raster[base..base + sb] {
                v = (v << 8) | i32::from(b);
            }
            if signed && sb * 8 > prec as usize {
                v = (v << (32 - sb * 8)) >> (32 - sb * 8);
            }
            let d = i64::from(r) - i64::from(v);
            peak = peak.max(d.abs());
            mse += (d as f64) * (d as f64);
        }
        mse /= ref_vals.len() as f64;
        assert!(
            peak <= max_peak && mse <= max_mse,
            "p{profile}_{name} comp {comp}: peak {peak} (max {max_peak}), MSE {mse:.6} (max {max_mse})"
        );
    }

    /// Stitch decoded tile components in their native (sub-sampled) domain
    /// and compare against the committee PGX references.
    fn assert_component_planes(profile: &str, name: &str) {
        let Some(bytes) = gate(profile, name) else {
            eprintln!("jpx gate: corpus absent, skipping p{profile}_{name}");
            return;
        };
        let cs = codestream::parse(&bytes).expect("gate stream must parse");
        let tiles = decode_tiles(&cs, &bytes).expect("gate tiles must decode");
        let xosiz = i64::try_from(cs.size.xosiz).unwrap_or(i64::MAX);
        let yosiz = i64::try_from(cs.size.yosiz).unwrap_or(i64::MAX);
        for comp in 0..cs.size.components.len() {
            let Some((w, h, _, _, ref_vals)) = pgx_reference(profile, name, comp) else {
                eprintln!("jpx gate: baseline c1p{profile}_{name}_{comp} absent, skipping");
                return;
            };
            let mut got = vec![0i32; (w * h) as usize];
            for (ti, comps) in &tiles {
                let tile = cs.tile_rect(u64::from(*ti)).expect("tile rect");
                let tc = cs.tile_component_rect(&tile, comp).expect("component rect");
                let x0 = (tc.x0 - xosiz) as usize;
                let y0 = (tc.y0 - yosiz) as usize;
                let cw = comps[comp].width as usize;
                let ch = comps[comp].height as usize;
                for y in 0..ch {
                    let dst = ((y0 + y) * w as usize + x0)..((y0 + y) * w as usize + x0 + cw);
                    got[dst].copy_from_slice(&comps[comp].samples[y * cw..(y + 1) * cw]);
                }
            }
            let bad = ref_vals
                .iter()
                .zip(got.iter())
                .filter(|(r, g)| r != g)
                .count();
            assert_eq!(
                bad,
                0,
                "p{profile}_{name} comp {comp}: {bad}/{} mismatched samples",
                ref_vals.len()
            );
        }
    }

    #[test]
    fn p0_11_decodes_bit_exact() {
        // NL=0, SEGSYM, explicit precinct, EPH: no DWT - the strongest
        // early probe of the M2+M3+EBCOT chain.
        assert_p0("11", 0);
    }

    #[test]
    fn p0_01_decodes_bit_exact() {
        assert_p0("01", 0);
    }

    #[test]
    fn p0_12_decodes_bit_exact() {
        // SOP + TERM + 32x32 blocks, 3x5 image (degenerate bands).
        assert_p0("12", 0);
    }

    #[test]
    fn p0_14_decodes_bit_exact() {
        // RCT over three components.
        for comp in 0..3 {
            assert_p0("14", comp);
        }
    }

    #[test]
    fn p0_16_decodes_bit_exact() {
        // RLCP, three layers.
        assert_p0("16", 0);
    }

    #[test]
    fn p0_09_decodes_bit_exact() {
        // P2 core: irreversible 9-7 + expounded quantization (T.803 C.6).
        assert_p0("09", 0);
    }

    #[test]
    fn p0_07_decodes_bit_exact() {
        // 16x16 tiles (256), RLCP, 8 layers, per-tile POC (T.803 C.6).
        for comp in 0..3 {
            assert_raster_component("0", "07", comp, 0, 0.0);
        }
    }

    #[test]
    fn p0_06_matches_openjpeg_rgn_adjudicator() {
        // 12-bit, sub-sampled, RGN in main and tile-part headers. OpenJPEG
        // 2.5.0 (dev-side adjudicator) differs from the C.6 committee PGX on
        // this RGN stream (peak 367 / MSE 2645.8 on comp 0), so the pin is
        // its byte-exact upsampled interleaved raster.
        use sha2::{Digest, Sha256};
        let Some(bytes) = gate("0", "06") else {
            eprintln!("jpx gate: corpus absent, skipping p0_06");
            return;
        };
        let raster = decode_raster(&bytes).expect("p0_06 raster");
        let hex: String = Sha256::digest(&raster)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            hex,
            "57e8c60fd5eaae6a888b68da8977e1436e69980af15e7fedfd778e3d67f1cb29"
        );
    }

    /// Committed T.803 conformance subset. Digests are pinned from the
    /// committee PGX baselines for bit-exact streams (p0_06 from OpenJPEG
    /// 2.5.0) and from the validated C.7-tolerance rasters for p1_02/04/06.
    /// Unlike the optional `dev-tools/jpx/data` gate corpus, these streams
    /// always run in CI without gitignored external data.
    #[test]
    fn committed_t803_fixtures_decode_bit_exact() {
        use sha2::{Digest, Sha256};
        let cases = [
            (
                "p0_01",
                "2a9d28a0124ef23b59db4e9073dbe8e1e66c5341b26aa827d4abb3d3cb4c4fca",
            ),
            (
                "p0_03",
                "bb2a18459c36b1364f6a8d549c208a1651792063e9d5101b049731d41c4b3eb5",
            ),
            (
                "p0_06",
                "57e8c60fd5eaae6a888b68da8977e1436e69980af15e7fedfd778e3d67f1cb29",
            ),
            (
                "p0_09",
                "f4f367d009f19150bc565b115d9ccd4a078c8ed7f85976164777a7a1a66bd13a",
            ),
            (
                "p0_10",
                "9d3126e9e861c42619c56d3ac43c6f7981ce196c59a496b918ce8369576c8cbb",
            ),
            (
                "p0_11",
                "7999582c7f3e5dabb488b287f57fc302c8e01607f107aefc4fd3f4b1eb34cb80",
            ),
            (
                "p0_12",
                "8733cd1e9feb04cf36c3af4d57124ec0be0a150c75beacfdcc9cf84b31e6caad",
            ),
            (
                "p0_14",
                "f9a1067610b81bcd14df7b3d24b2470d6859d6ec89e47ed48bdef63252fed5fc",
            ),
            (
                "p0_16",
                "2a9d28a0124ef23b59db4e9073dbe8e1e66c5341b26aa827d4abb3d3cb4c4fca",
            ),
            (
                "p1_02",
                "b2dbd22b5640fa96f0cb7e71677b6b91f0e2cf5dc4f5148d17a3f3561945a364",
            ),
            (
                "p1_04",
                "cf8ae146952399f6ca922c2c9df3a3c2cd99ecc0a38c4a24116d711e74c64fa5",
            ),
            (
                "p1_06",
                "1de7a7046ff5b89e11ebe52ce23ded0f57bbc1103f5f0eee5927e33200c69448",
            ),
        ];
        for (name, expected) in cases {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/issue950/t803")
                .join(format!("{name}.j2k"));
            let bytes =
                std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            let raster = decode_raster(&bytes).unwrap_or_else(|error| panic!("{name}: {error}"));
            let hex: String = Sha256::digest(&raster)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            assert_eq!(hex, expected, "{name} raster digest");
        }
    }

    /// Synthetic P2 fixtures (OpenJPEG 2.5.0 byte-exact adjudication):
    /// POC + tile-parts + RESET, CPRL + ROI + sub-sampling + precincts,
    /// PCRL + TLM/PLT/SOP/EPH + RESET/SEGTERM/SEGMARK.
    #[test]
    fn committed_synthetic_p2_fixtures_decode_bit_exact() {
        use sha2::{Digest, Sha256};
        let cases = [
            (
                "f8-poc-tileparts.j2k",
                "cf1c9cc499696f5de84ee3ad7d505f902f511190073a1b0ee7f98c0cf01955e2",
            ),
            (
                "f9-cprl-roi-sub.j2k",
                "72000e9cfe054e7dfe9d39258f965694f80e00a7ab82c7e3666caf5a2be2703c",
            ),
            (
                "f10-pcrl-tlm-plt.j2k",
                "7981b4bd3511d3ea4999908881a29e303a9bf937d57d7cf8f6ed893752f4bca8",
            ),
        ];
        for (file, expected) in cases {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/issue950")
                .join(file);
            let bytes =
                std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            let raster = decode_raster(&bytes).unwrap_or_else(|error| panic!("{file}: {error}"));
            let hex: String = Sha256::digest(&raster)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            assert_eq!(hex, expected, "{file} raster digest");
        }
    }

    fn committed_fixture(name: &str) -> Vec<u8> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/issue950")
            .join(name);
        std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    fn marker_at(data: &[u8], code: u8) -> Option<usize> {
        let mut i = 0;
        while i + 1 < data.len() {
            if data[i] == 0xFF && !matches!(data[i + 1], 0x00 | 0xFF) {
                if data[i + 1] == code {
                    return Some(i);
                }
                if data[i + 1] == 0xD9 {
                    break;
                }
                if matches!(data[i + 1], 0x4F | 0xD8 | 0x01 | 0x90 | 0x93 | 0xD0..=0xD7) {
                    i += 2;
                    continue;
                }
                if i + 4 <= data.len() {
                    let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
                    if len >= 2 {
                        i += 2 + len;
                        continue;
                    }
                }
            }
            i += 1;
        }
        None
    }

    #[test]
    fn committed_fixture_malformed_inputs_are_rejected() {
        let f8 = committed_fixture("f8-poc-tileparts.j2k");
        for cut in [0, 1, 2, 4, 6, 8, 12, f8.len() - 10] {
            assert!(decode_raster(&f8[..cut]).is_err(), "truncation at {cut}");
        }
        let siz = marker_at(&f8, 0x51).unwrap();
        let cod = marker_at(&f8, 0x52).unwrap();
        let poc = marker_at(&f8, 0x5F).unwrap();
        assert_eq!(&f8[siz..siz + 2], b"\xff\x51");
        assert_eq!(&f8[cod..cod + 2], b"\xff\x52");
        assert_eq!(&f8[poc..poc + 2], b"\xff\x5f");
        let mut m = f8.clone();
        m[siz + 4..siz + 6].copy_from_slice(&0x8000u16.to_be_bytes());
        assert!(decode_raster(&m).is_err(), "Part-2 Rsiz");
        m[siz + 4..siz + 6].copy_from_slice(&7u16.to_be_bytes());
        assert!(decode_raster(&m).is_err(), "non-Part-1 Rsiz");
        m[siz + 4..siz + 6].copy_from_slice(&0u16.to_be_bytes());
        m[siz + 40..siz + 42].copy_from_slice(&0u16.to_be_bytes());
        assert!(decode_raster(&m).is_err(), "Csiz=0");
        let mut m = f8.clone();
        m[cod + 7] = 5;
        assert!(decode_raster(&m).is_err(), "progression order 5");
        m[cod + 7] = 0;
        m[cod + 8..cod + 10].copy_from_slice(&0u16.to_be_bytes());
        assert!(decode_raster(&m).is_err(), "layers=0");
        m[cod + 8..cod + 10].copy_from_slice(&1u16.to_be_bytes());
        m[cod + 10] = 2;
        assert!(decode_raster(&m).is_err(), "mct=2");
        m[cod + 10] = 0;
        m[cod + 11] = 33;
        assert!(decode_raster(&m).is_err(), "NLsyz=33");
        m[cod + 11] = 2;
        m[cod + 12] = 9;
        assert!(decode_raster(&m).is_err(), "xcb=9");
        m[cod + 12] = 4;
        m[cod + 14] |= 0x01;
        assert!(decode_raster(&m).is_err(), "LAZY cblksty");
        m[cod + 14] = 0xC0;
        assert!(decode_raster(&m).is_err(), "Part-15 cblksty");
        m[cod + 14] = 0;
        m[cod + 15] = 2;
        assert!(decode_raster(&m).is_err(), "qmfbid=2");
        let mut m = f8.clone();
        let len = u16::from_be_bytes([m[poc + 2], m[poc + 3]]) as usize;
        let segment = m[poc..poc + 2 + len].to_vec();
        m.splice(poc + 2 + len..poc + 2 + len, segment);
        assert!(decode_raster(&m).is_err(), "duplicate POC");
        let mut m = f8.clone();
        let com = marker_at(&m, 0x64).unwrap();
        m[com + 1] = 0x01;
        assert!(decode_raster(&m).is_err(), "unknown marker");
        let p03 = committed_fixture("t803/p0_03.j2k");
        let rgn = marker_at(&p03, 0x5E).unwrap();
        let mut m = p03.clone();
        m[rgn + 9] = 1;
        assert!(decode_raster(&m).is_err(), "non-implied ROI style");
    }

    #[test]
    fn p0_03_decodes_bit_exact() {
        // PCRL + POC + sub-sampling + RGN + signed + TLM/CRG (T.803 C.6).
        assert_raster_component("0", "03", 0, 0, 0.0);
    }

    #[test]
    fn p0_15_decodes_bit_exact() {
        // RPCL + POC + RGN + signed + QCC + COM (T.803 C.6).
        assert_raster_component("0", "15", 0, 0, 0.0);
    }

    #[test]
    fn p1_04_within_t803_tolerances() {
        // 8x8 tiles, irreversible 9-7, 12-bit, TLM (T.803 C.7).
        assert_raster_component("1", "04", 0, 624, 3080.0);
    }

    #[test]
    fn p0_10_decodes_bit_exact() {
        // 2x2 tiles + RCT, LRCP, 2 layers, 4x4 sub-sampling (T.803 C.6).
        assert_component_planes("0", "10");
    }

    #[test]
    fn p1_02_within_t803_tolerances() {
        // LRCP, 19 layers, irreversible 9-7 + ICT + PPT (T.803 C.7).
        for (comp, peak, mse) in [(0, 5, 0.765), (1, 4, 0.616), (2, 6, 1.051)] {
            assert_raster_component("1", "02", comp, peak, mse);
        }
    }

    #[test]
    #[ignore = "pending LAZY selective arithmetic bypass (T.800 D.6)"]
    fn p1_03_within_t803_tolerances() {
        // RPCL, 10 layers, PPM + QCC + 4 components (T.803 C.7).
        for (comp, peak, mse) in [(0, 2, 0.311), (1, 2, 0.280), (2, 1, 0.267), (3, 0, 0.0)] {
            assert_raster_component("1", "03", comp, peak, mse);
        }
    }

    #[test]
    #[ignore = "pending LAZY selective arithmetic bypass (T.800 D.6)"]
    fn p1_05_within_t803_tolerances() {
        // RPCL, 15x15 tiles, PPM + ICT (T.803 C.7).
        for (comp, peak, mse) in [(0, 40, 8.458), (1, 40, 9.716), (2, 40, 10.154)] {
            assert_raster_component("1", "05", comp, peak, mse);
        }
    }

    #[test]
    fn p1_06_within_t803_tolerances() {
        // RPCL, 4x4 tiles, irreversible 9-7 + ICT + PPT (T.803 C.7).
        for comp in 0..3 {
            assert_raster_component("1", "06", comp, 2, 0.600);
        }
    }

    #[test]
    fn fixture_lossy_97_ict_matches_openjpeg() {
        // Always-run CI coverage of the P2 lossy path: irreversible 9-7,
        // expounded scalar quantization and inverse ICT, verified byte-exact
        // against OpenJPEG 2.5.0 opj_decompress (f6 in the fixture manifest).
        let comps = decode_fixture(include_bytes!(
            "../../../../tests/fixtures/issue950/f6-97-ict.j2k"
        ));
        let expected = include_bytes!("../../../../tests/fixtures/issue950/f6-97-ict.expected");
        let n = 32 * 32;
        assert_eq!(comps.len(), 3);
        for (c, comp) in comps.iter().enumerate() {
            assert_eq!((comp.width, comp.height), (32, 32));
            assert_eq!(comp.samples.len(), n);
            for (i, &v) in comp.samples.iter().enumerate() {
                assert_eq!(v, i32::from(expected[c * n + i]), "f6 comp {c} pixel {i}");
            }
        }
    }

    // --- always-run self-contained round-trips (CI coverage) --------------
    //
    // 32x32 synthetic sources compressed losslessly with OpenJPEG 2.5.0
    // `opj_compress` (provenance/sha256: tests/fixtures/issue950/
    // manifest.json). The dev-tools gate corpus is gitignored and CI
    // skips those tests, so these fixtures guarantee the decode path -
    // codestream, packets, EBCOT, IDWT, RCT - runs under the coverage
    // job. Expected rasters are the source pixels, lossless by
    // construction.

    fn self_gray() -> Vec<i32> {
        (0..32u32)
            .flat_map(|y| (0..32u32).map(move |x| ((x * 8 + y * 5) % 256) as i32))
            .collect()
    }

    fn self_rgb_bytes() -> Vec<u8> {
        (0..32u32)
            .flat_map(|y| {
                (0..32u32).flat_map(move |x| {
                    [
                        (x * 11 + y) % 256,
                        (x * y) % 256,
                        (128 + x * 3 - y * 2) % 256,
                    ]
                })
            })
            .map(|v| v as u8)
            .collect()
    }

    fn decode_fixture(bytes: &[u8]) -> Vec<TileComponent> {
        let cs = codestream::parse(bytes).expect("fixture parses");
        decode_tiles(&cs, bytes)
            .expect("fixture decodes")
            .remove(0)
            .1
    }

    #[test]
    fn p0_11_raster_bytes_match_reference() {
        // Single-component stream: the raster filter contract is the
        // reference PGX payload byte for byte (8-bit samples).
        let Some(bytes) = gate("0", "11") else { return };
        let Some((w, h, _, _, vals)) = pgx_reference("0", "11", 0) else {
            return;
        };
        let raster = decode_raster(&bytes).expect("raster decode");
        assert_eq!(raster.len(), (w * h) as usize, "raster length");
        let bad = raster
            .iter()
            .zip(&vals)
            .filter(|(b, v)| i32::from(**b) != **v)
            .count();
        assert_eq!(bad, 0, "raster bytes vs PGX payload");
    }

    #[test]
    fn p0_14_raster_interleaves_three_components() {
        // The RCT stream must serialize RGB interleaved per pixel.
        let Some(bytes) = gate("0", "14") else { return };
        let (r0, r1, r2) = match (
            pgx_reference("0", "14", 0),
            pgx_reference("0", "14", 1),
            pgx_reference("0", "14", 2),
        ) {
            (Some(a), Some(b), Some(c)) => (a, b, c),
            _ => return,
        };
        let raster = decode_raster(&bytes).expect("raster decode");
        let (w, h) = (r0.0, r0.1);
        assert_eq!(raster.len(), (w * h * 3) as usize, "interleaved length");
        for n in 0..(w * h) as usize {
            assert_eq!(raster[n * 3] as i32, r0.4[n], "pixel {n} comp 0");
            assert_eq!(raster[n * 3 + 1] as i32, r1.4[n], "pixel {n} comp 1");
            assert_eq!(raster[n * 3 + 2] as i32, r2.4[n], "pixel {n} comp 2");
        }
    }

    #[test]
    fn plan_agrees_with_the_decode() {
        // The pre-plan must exactly predict the raster contract.
        for name in ["11", "14", "16"] {
            let Some(bytes) = gate("0", name) else { return };
            let p = plan(&bytes).expect("plan");
            let raster = decode_planned(&p, &bytes).expect("planned decode");
            assert_eq!(raster.len(), p.raster_bytes, "p0_{name} raster size");
            assert!(
                p.alloc_bytes >= p.raster_bytes as u64,
                "p0_{name} alloc ceiling"
            );
        }
    }

    #[test]
    fn fixture_gray_plain_round_trip() {
        let comps = decode_fixture(include_bytes!(
            "../../../../tests/fixtures/issue950/f1-plain.j2k"
        ));
        assert_eq!((comps[0].width, comps[0].height), (32, 32));
        assert_eq!(comps[0].samples, self_gray());
    }

    #[test]
    fn fixture_segsym_sop_eph_round_trip() {
        let comps = decode_fixture(include_bytes!(
            "../../../../tests/fixtures/issue950/f2-segsym.j2k"
        ));
        assert_eq!(comps[0].samples, self_gray());
    }

    #[test]
    fn fixture_term_segmented_round_trip() {
        let comps = decode_fixture(include_bytes!(
            "../../../../tests/fixtures/issue950/f3-term.j2k"
        ));
        assert_eq!(comps[0].samples, self_gray());
    }

    #[test]
    fn fixture_rlcp_layers_round_trip() {
        // RLCP with three quality layers: one code-block MQ codeword
        // continues across layer packets (the p0_16 fix, always-run).
        let comps = decode_fixture(include_bytes!(
            "../../../../tests/fixtures/issue950/f4-rlcp3.j2k"
        ));
        assert_eq!(comps[0].samples, self_gray());
    }

    #[test]
    fn fixture_rct_round_trip() {
        // Three components through the inverse RCT (the p0_14 fix,
        // always-run without the gate corpus).
        let comps = decode_fixture(include_bytes!(
            "../../../../tests/fixtures/issue950/f5-rct.j2k"
        ));
        let channels = (0..3).map(|c| {
            (0..32u32)
                .flat_map(|y| {
                    (0..32u32).map(move |x| match c {
                        0 => (x * 11 + y) % 256,
                        1 => (x * y) % 256,
                        _ => (128 + x * 3 - y * 2) % 256,
                    } as i32)
                })
                .collect::<Vec<i32>>()
        });
        for (comp, expected) in channels.enumerate() {
            assert_eq!(comps[comp].samples, expected, "component {comp}");
        }
    }

    #[test]
    fn fixture_open_ended_tile_part_matches_explicit_psot() {
        // A.4.2: Psot = 0 on the last tile-part means "until the next SOT
        // or EOC"; the raster must be identical to the explicit-length form.
        let explicit = decode_raster(include_bytes!(
            "../../../../tests/fixtures/issue950/f7-97-tiles.j2k"
        ))
        .expect("explicit Psot decode");
        let open = decode_raster(include_bytes!(
            "../../../../tests/fixtures/issue950/f7-97-tiles-psot0.j2k"
        ))
        .expect("open-ended Psot decode");
        assert_eq!(open, explicit);
    }

    #[test]
    fn fixture_jp2_rct_round_trip() {
        // JP2 container peel + interleaved RGB raster serialization
        // through decode_raster (the M5 entry contract).
        let raster = decode_raster(include_bytes!(
            "../../../../tests/fixtures/issue950/f5-rct.jp2"
        ))
        .expect("fixture decode");
        assert_eq!(raster, self_rgb_bytes());
    }
}
