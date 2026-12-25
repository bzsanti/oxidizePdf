//! Tile assembly: packets -> code-blocks -> planes -> IDWT -> RCT (M4).
//!
//! Glues the P1 pipeline layers: the packet walk (packet.rs) feeds each
//! code-block's ordered codeword segments to the Tier-1 decoder
//! (ebcot.rs); coefficients land in the band planes of every resolution
//! level, reconstructed bottom-up through the F.3 reversible 5/3 lifting
//! (dwt.rs). Then, per the forward order (G.2.1: shift then RCT), the
//! inverse applies G.2.2 first and undoes the G.1 DC level shift last.
//! Geometry reuses the exact codestream primitives the packet layer
//! iterated, so code-block rectangles align with the planes by construction.
//!
//! P1 input assumptions enforced upstream: single tile, (1,1) sampling,
//! lossless reversible steps, Rsiz 0/1. Code-blocks absent from the walk
//! contribute zero coefficients, matching the committee references for
//! empty code-blocks.

use std::collections::HashMap;

use super::codestream::{
    self, band_rect, codeblock_span, precinct_count, resolution_rect, Band, Codestream,
    ComponentQuant, JpxError, QuantStyle, Rect,
};
use super::dwt::idwt53_line;
use super::ebcot::decode_codeblock;
use super::packet::{parse_packets, Segment};

/// One decoded tile component over its tile-component rectangle.
pub(crate) struct TileComponent {
    pub width: u64,
    pub height: u64,
    /// Row-major samples, DC level shifted for the component's sign
    /// (precision/sign live in `cs.size.components`, never duplicated).
    pub samples: Vec<i32>,
}

/// A rectangular sample plane (band or reconstruction buffer).
pub(crate) struct Plane {
    x0: i64,
    y0: i64,
    w: usize,
    h: usize,
    samples: Vec<i32>,
}

impl Plane {
    fn new(rect: &Rect) -> Result<Plane, JpxError> {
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
            samples: vec![0i32; size],
        })
    }

    /// Row slice by absolute row coordinate (empty when outside).
    fn row_at(&self, y_abs: i64) -> &[i32] {
        if y_abs < self.y0 || y_abs >= self.y0 + self.h as i64 {
            return &[];
        }
        let start = ((y_abs - self.y0) as usize) * self.w;
        &self.samples[start..start + self.w]
    }

    fn set_row(&mut self, y_abs: i64, row: &[i32]) {
        let start = ((y_abs - self.y0) as usize) * self.w;
        self.samples[start..start + row.len()].copy_from_slice(row);
    }

    /// Blend decoded coefficients into the plane at absolute (x, y).
    fn blend(&mut self, x: i64, y: i64, cw: usize, ch: usize, coeffs: &[i32]) {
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

/// Decode the (single) tile of a P1 codestream into component sample planes.
pub(crate) fn decode_tile(cs: &Codestream, full: &[u8]) -> Result<Vec<TileComponent>, JpxError> {
    let params = &cs.tile_parts[0].params;
    let tile = cs
        .tile_rect(u64::from(cs.tile_parts[0].tile))
        .ok_or(JpxError::InvalidField {
            at: cs.tile_parts[0].data_start,
            field: "Isot",
            value: u64::from(cs.tile_parts[0].tile),
            what: "SOT",
            reason: "outside the tile grid",
        })?;
    let nc = cs.size.components.len();
    let nmax = params.coding.iter().map(|c| c.nl).max().unwrap_or(0);

    // 1. Accumulate segments per code-block across tile-parts and packets,
    // in walk order (which is pass order for every code-block).
    let mut accum: HashMap<(usize, u32, usize, u64, u64), Vec<Segment<'_>>> = HashMap::new();
    let mut zplanes: HashMap<(usize, u32, usize, u64, u64), u32> = HashMap::new();
    for tp in &cs.tile_parts {
        for packet in parse_packets(cs, tp, full)? {
            let key0 = (packet.component, packet.resolution, packet.precinct);
            for c in packet.contributions {
                let key = (key0.0, key0.1, c.band, key0.2, c.codeblock);
                if let Some(i) = c.zero_planes {
                    zplanes.insert(key, i);
                }
                accum.entry(key).or_default().extend(c.segments);
            }
        }
    }

    // 2. Band planes per (component, resolution, band slot).
    let mut planes: Vec<Vec<[Option<Plane>; 4]>> = Vec::with_capacity(nc);
    for i in 0..nc {
        let sp = &params.coding[i];
        let tc = cs.tile_component_rect(&tile, i).expect("checked at parse");
        let mut per_res: Vec<[Option<Plane>; 4]> = Vec::with_capacity(nmax as usize + 1);
        for r in 0..=nmax {
            let mut slots: [Option<Plane>; 4] = [None, None, None, None];
            if r <= sp.nl {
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

    // 3. Decode every accumulated code-block into its band plane.
    let mut done: Vec<(usize, u32, usize, u64, u64)> = Vec::new();
    for i in 0..nc {
        let sp = &params.coding[i];
        let tc = cs.tile_component_rect(&tile, i).expect("checked at parse");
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
                let br = match band_rect(&tc, sp.nl, r, *band) {
                    Some(b) if !b.is_empty() => b,
                    _ => continue,
                };
                for k in 0..pw * ph {
                    let prc = precinct_rect_of(&tr, ppx, ppy, k, pw);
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
                            let key = (i, r, bi, k, raster);
                            if !accum.contains_key(&key) {
                                continue; // never included: plane stays zero
                            }
                            done.push(key);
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
                            let nmbps = numbps + 1
                                - i32::try_from(*zplanes.get(&key).unwrap_or(&0))
                                    .unwrap_or(i32::MAX);
                            let mut coeffs = decode_codeblock(
                                segs, sp.cblksty, gw as u32, gh as u32, orient, nmbps,
                            )?;
                            // F.3.1 "two_invK" convention (opj_t1_decode_cblk):
                            // the 5/3 forward scales LL by 2 per axis, so the
                            // decoder halves every coefficient with C integer
                            // truncation toward zero. P1 only ever reaches
                            // here with qmfbid == 1 (9-7 is Unsupported).
                            for v in coeffs.iter_mut() {
                                *v /= 2;
                            }
                            planes[i][r as usize][slot]
                                .as_mut()
                                .expect("plane for non-empty band")
                                .blend(gx0, gy0, gw, gh, &coeffs);
                        }
                    }
                }
            }
        }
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

    // 4. Inverse DWT bottom-up (F.3.3: horizontal then vertical per level).
    let mut final_planes: Vec<Plane> = Vec::with_capacity(nc);
    for i in 0..nc {
        let sp = &params.coding[i];
        let tc = cs.tile_component_rect(&tile, i).expect("checked at parse");
        let mut cur: Plane = planes[i][0][0].take().expect("level-0 LL exists");
        for r in 1..=sp.nl {
            let tr = resolution_rect(&tc, sp.nl, r).expect("r <= nl");
            let mut parent = Plane::new(&tr)?;
            let [_, Some(hl), Some(lh), Some(hh)] =
                std::array::from_fn(|s| planes[i][r as usize][s].take())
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
                    // a = values at even absolute X (LL on even rows, LH on
                    // odd rows); b = odd absolute X. The plane mapping is
                    // parity-exact, but rows may be short at degenerate
                    // band edges, so read through .get().
                    let a: Vec<i32> = (0..n0).map(|j| low.get(j).copied().unwrap_or(0)).collect();
                    let b: Vec<i32> = (0..n1).map(|j| det.get(j).copied().unwrap_or(0)).collect();
                    idwt53_line(tr.x0 & 1 == 0, &a, &b, &mut line);
                }
                parent.set_row(y, &line);
            }
            // Vertical reconstruction per column.
            let w = (tr.x1 - tr.x0).max(0) as usize;
            let h = (tr.y1 - tr.y0).max(0) as usize;
            let (n0, n1) = group_counts(h);
            for x in 0..w {
                let a: Vec<i32> = (0..n0)
                    .map(|j| {
                        let y = if tr.y0 & 1 == 0 {
                            tr.y0 + 2 * j as i64
                        } else {
                            tr.y0 + 2 * j as i64 + 1
                        };
                        parent.row_at(y).get(x).copied().unwrap_or(0)
                    })
                    .collect();
                let b: Vec<i32> = (0..n1)
                    .map(|j| {
                        let y = if tr.y0 & 1 == 0 {
                            tr.y0 + 2 * j as i64 + 1
                        } else {
                            tr.y0 + 2 * j as i64
                        };
                        parent.row_at(y).get(x).copied().unwrap_or(0)
                    })
                    .collect();
                let mut col = vec![0i32; h];
                idwt53_line(tr.y0 & 1 == 0, &a, &b, &mut col);
                for (j, v) in col.into_iter().enumerate() {
                    let y = tr.y0 + j as i64;
                    let p = ((y - parent.y0) as usize) * parent.w + x;
                    parent.samples[p] = v;
                }
            }
            cur = parent;
        }
        final_planes.push(cur);
    }

    // 5. Inverse RCT (on coefficients), then G.1 DC level shift.
    let ncomp = final_planes.len();
    let mut out: Vec<TileComponent> = Vec::with_capacity(ncomp);
    for plane in final_planes {
        out.push(TileComponent {
            width: plane.w as u64,
            height: plane.h as u64,
            samples: plane.samples,
        });
    }
    if params.mct == 1 {
        inverse_rct(&mut out)?;
    }
    for (i, comp) in out.iter_mut().enumerate() {
        let c = &cs.size.components[i];
        if !c.signed {
            let shift = 1i32 << (c.precision - 1);
            for s in &mut comp.samples {
                *s += shift;
            }
        }
    }
    Ok(out)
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
/// contract. The P1 boundaries (single tile, (1,1) sampling, lossless)
/// are enforced upstream at `codestream::parse`; what is checked here is
/// the PDF interleaved-raster contract: one shared component raster and
/// one uniform sample byte width.
pub(crate) fn plan(data: &[u8]) -> Result<JpxPlan, JpxError> {
    let cs = codestream::parse(codestream_bytes(data)?)?;
    let size = &cs.size;
    let tile = cs
        .tile_rect(u64::from(cs.tile_parts[0].tile))
        .ok_or(JpxError::Unsupported(
            "tile does not intersect the image area",
        ))?;
    let mut dims: Option<(u64, u64)> = None;
    let mut sample_bytes: Option<usize> = None;
    for (i, c) in size.components.iter().enumerate() {
        let tc = cs
            .tile_component_rect(&tile, i)
            .ok_or(JpxError::InvalidField {
                at: 0,
                field: "component index",
                value: i as u64,
                what: "SIZ",
                reason: "outside Csiz",
            })?;
        let w = (tc.x1 - tc.x0).max(0) as u64;
        let h = (tc.y1 - tc.y0).max(0) as u64;
        match dims {
            None => dims = Some((w, h)),
            Some(d) if d == (w, h) => {}
            Some(_) => return Err(JpxError::Unsupported("components differ in decoded size")),
        }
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
    let (w, h) = dims.unwrap_or((0, 0));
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
    // Band planes bound a 4/3·pixels pyramid (F.3 geometry), the
    // reconstruction plane and the code-block scratch add one more
    // pixels-sized i32 set each; 16 B/pixel/component is a safe ceiling.
    let alloc_bytes = pixels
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

/// Decode a P1 codestream into PDF raster bytes: row-major pixels,
/// components in SIZ order interleaved per pixel, each sample
/// `ceil(precision/8)` bytes big-endian (two's complement for signed
/// components). Strict: any header or codestream violation returns an
/// explicit `JpxError`; there is no partial raster.
pub(crate) fn decode_raster(data: &[u8]) -> Result<Vec<u8>, JpxError> {
    decode_planned(&plan(data)?, data)
}

/// Raster decode of a pre-planned stream (see [`plan`]).
pub(crate) fn decode_planned(plan: &JpxPlan, data: &[u8]) -> Result<Vec<u8>, JpxError> {
    let comps = decode_tile(&plan.cs, codestream_bytes(data)?)?;
    let w = plan.width as usize;
    let h = plan.height as usize;
    let nc = plan.components;
    let sb = plan.sample_bytes;
    for c in &comps {
        if c.width != plan.width || c.height != plan.height {
            return Err(JpxError::Unsupported("components differ in decoded size"));
        }
    }
    let mut out = vec![0u8; plan.raster_bytes];
    for y in 0..h {
        for x in 0..w {
            let px = y * w + x;
            for (i, comp) in comps.iter().enumerate() {
                let v = comp.samples[px];
                let base = (px * nc + i) * sb;
                for (k, byte) in out[base..base + sb].iter_mut().enumerate() {
                    *byte = (v >> (8 * (sb - 1 - k))) as u8;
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

/// The `k`-th precinct rectangle (B.6 grid anchored at 0, raster order).
fn precinct_rect_of(_tr: &Rect, ppx: u32, ppy: u32, k: u64, pw: u64) -> Rect {
    let kx = (k % pw.max(1)) as i64;
    let ky = (k / pw.max(1)) as i64;
    let sx = 1i64.checked_shl(ppx).unwrap_or(i64::MAX);
    let sy = 1i64.checked_shl(ppy).unwrap_or(i64::MAX);
    Rect {
        x0: kx.saturating_mul(sx),
        y0: ky.saturating_mul(sy),
        x1: (kx + 1).saturating_mul(sx),
        y1: (ky + 1).saturating_mul(sy),
    }
}

/// Inverse RCT (G.2.2): I1 = Y0 + floor((-Y1-Y2)/4); I0 = I1+Y2; I2 = I1+Y1.
fn inverse_rct(comps: &mut [TileComponent]) -> Result<(), JpxError> {
    if comps.len() < 3 {
        return Err(JpxError::InvalidField {
            at: 0,
            field: "mct",
            value: 1,
            what: "COD",
            reason: "RCT requires three components",
        });
    }
    let (w, h) = (comps[0].width, comps[0].height);
    if comps[1].width != w || comps[2].width != w || comps[1].height != h || comps[2].height != h {
        return Err(JpxError::InvalidField {
            at: 0,
            field: "mct",
            value: 1,
            what: "COD",
            reason: "RCT components differ in size",
        });
    }
    let len = (w * h) as usize;
    let (c0, rest) = comps.split_at_mut(1);
    let (c1, c2) = rest.split_at_mut(1);
    for n in 0..len {
        let y0 = c0[0].samples[n];
        let y1 = c1[0].samples[n];
        let y2 = c2[0].samples[n];
        let i1 = y0 - ((y1 + y2) >> 2);
        c0[0].samples[n] = i1 + y2;
        c1[0].samples[n] = i1;
        c2[0].samples[n] = i1 + y1;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::filter_impls::jpx::codestream;

    fn gate(name: &str) -> Option<Vec<u8>> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("dev-tools/jpx/data/input")
            .join(format!("p0_{name}.j2k"));
        std::fs::read(&path).ok()
    }

    fn pgx_reference(name: &str, comp: usize) -> Option<(u64, u64, bool, u32, Vec<i32>)> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("dev-tools/jpx/data/baseline")
            .join(format!("c1p0_{name}_{comp}.pgx"));
        let raw = std::fs::read(&path).ok()?;
        let nl = raw.iter().position(|&b| b == b'\n')?;
        let header = String::from_utf8_lossy(&raw[..nl]);
        let f: Vec<&str> = header.split_whitespace().collect();
        assert_eq!(f[0], "PG");
        let signed = f[2].starts_with('-');
        let prec: u32 = f[2]
            .trim_start_matches(['+', ' '])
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
            vals.push(v as i32);
        }
        Some((w, h, signed, prec, vals))
    }

    fn assert_component(name: &str, comp: usize) {
        let Some(bytes) = gate(name) else {
            eprintln!("jpx M4: corpus absent, skipping p0_{name}");
            return;
        };
        let Some((w, h, signed, prec, ref_vals)) = pgx_reference(name, comp) else {
            eprintln!("jpx M4: baseline c1p0_{name}_{comp} absent, skipping");
            return;
        };
        let cs = codestream::parse(&bytes).expect("gate stream must parse");
        let comps = decode_tile(&cs, &bytes).expect("gate tile must decode");
        let c = &comps[comp];
        assert_eq!((c.width, c.height), (w, h), "p0_{name} comp {comp} size");
        let meta = &cs.size.components[comp];
        assert_eq!(
            (meta.signed, meta.precision),
            (signed, prec),
            "p0_{name} meta (SIZ vs PGX header)"
        );
        let bad = ref_vals
            .iter()
            .zip(c.samples.iter())
            .filter(|(r, g)| r != g)
            .count();
        assert_eq!(
            bad,
            0,
            "p0_{name} comp {comp}: {bad}/{} mismatched samples",
            ref_vals.len()
        );
    }

    #[test]
    fn p0_11_decodes_bit_exact() {
        // NL=0, SEGSYM, explicit precinct, EPH: no DWT - the strongest
        // early probe of the M2+M3+EBCOT chain.
        assert_component("11", 0);
    }

    #[test]
    fn p0_01_decodes_bit_exact() {
        assert_component("01", 0);
    }

    #[test]
    fn p0_12_decodes_bit_exact() {
        // SOP + TERM + 32x32 blocks, 3x5 image (degenerate bands).
        assert_component("12", 0);
    }

    #[test]
    fn p0_14_decodes_bit_exact() {
        // RCT over three components.
        for comp in 0..3 {
            assert_component("14", comp);
        }
    }

    #[test]
    fn p0_16_decodes_bit_exact() {
        // RLCP, three layers.
        assert_component("16", 0);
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
        decode_tile(&cs, bytes).expect("fixture decodes")
    }

    #[test]
    fn p0_11_raster_bytes_match_reference() {
        // Single-component stream: the raster filter contract is the
        // reference PGX payload byte for byte (8-bit samples).
        let Some(bytes) = gate("11") else { return };
        let Some((w, h, _, _, vals)) = pgx_reference("11", 0) else {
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
        let Some(bytes) = gate("14") else { return };
        let (r0, r1, r2) = match (
            pgx_reference("14", 0),
            pgx_reference("14", 1),
            pgx_reference("14", 2),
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
            let Some(bytes) = gate(name) else { return };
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
