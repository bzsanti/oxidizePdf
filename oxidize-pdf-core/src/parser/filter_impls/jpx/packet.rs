//! JPEG 2000 packet layer (#950 P1, M3).
//!
//! Splits a tile-part's packet data into per-code-block codeword segments by
//! parsing packet headers per Rec. ITU-T T.800 | ISO/IEC 15444-1 B.9 (packet
//! formation: band order LL, HL, LH, HH; raster code-blocks confined to the
//! precinct), B.10 (header coding: B.10.1 bit-stuffing, B.10.2 tag trees,
//! B.10.3 zero-length flag, B.10.4 inclusion, B.10.5 zero bit-planes,
//! B.10.6 pass-count codewords, B.10.7/B-19 lengths) and B.12.1.1/B.12.1.2
//! (the LRCP and RLCP loops - the only P1 progressions). Precinct grids cover
//! the full `pw*ph` of the resolution level; precincts with no code-blocks
//! still appear as (empty-flagged) packets exactly where the standard demands
//! (B.6, B.9 NOTE). Segment boundaries follow Table D.8 (TERM terminates
//! every pass) and D.6 (LAZY groups), mirroring
//! `opj_t2_read_packet_header` / `opj_t2_init_seg`.
//!
//! Output: one [`Packet`] per visited (layer, resolution, component,
//! precinct), each carrying per-code-block ordered codeword slices; M4
//! (EBCOT) feeds those to `mq::MqCodeword`. Nothing here decodes
//! coefficients. Strict semantics per #637/#638: malformed headers are
//! terminal errors, never partial packets; the tile-part's packet data must
//! be consumed exactly ([`JpxError::PacketBytesRemain`] otherwise), which is
//! the structural self-check of the whole split.

use std::collections::HashSet;

use super::codestream::{
    band_rect, codeblock_span, precinct_count, precinct_rect, resolution_rect, Band, Codestream,
    JpxError, PocChange, Progression, Rect, TileParams, TilePart,
};

/// One codeword segment: its byte slice and the coding passes it covers
/// (D.8/D.9 boundaries - a segment ends at an arithmetic-coder termination).
#[derive(Debug, Clone)]
pub(crate) struct Segment<'a> {
    pub passes: u32,
    pub data: &'a [u8],
}

/// A code-block's contribution to one packet.
#[derive(Debug, Clone)]
pub(crate) struct Contribution<'a> {
    /// Index into the resolution's band enumeration: `r = 0` -> `[LL]`,
    /// `r > 0` -> `[HL, LH, HH]` (B.9 order).
    pub band: usize,
    /// Code-block raster index within the (band, precinct) grid.
    pub codeblock: u64,
    /// B.10.5 zero bit-plane tag-tree value, present only in the packet
    /// that first includes the code-block (opj: `numbps = Mb + 1 - i`).
    pub zero_planes: Option<u32>,
    /// Codeword segments in order: one unless TERM/LAZY split them.
    pub segments: Vec<Segment<'a>>,
}

/// One packet of the progression walk.
#[derive(Debug, Clone)]
pub(crate) struct Packet<'a> {
    // layer/empty are asserted by the walk-contract tests below (exact
    // progression order per B.12.1); the decoder consumes packets purely
    // in walk order.
    #[allow(dead_code)]
    pub layer: u32,
    pub resolution: u32,
    pub component: usize,
    /// Precinct index in raster order over the resolution level grid (B.6).
    pub precinct: u64,
    /// true when the header's first bit marked the packet empty (B.10.3).
    #[allow(dead_code)]
    pub empty: bool,
    pub contributions: Vec<Contribution<'a>>,
}

/// Per code-block continuity state (B.10.7.2 segment filling).
struct CblkState {
    /// (numpasses, maxpasses) of each segment started for this code-block;
    /// an empty vec means "never included" (tag trees apply).
    segs: Vec<(u32, u32)>,
    numlenbits: u32,
    /// B.10.5 zero bit-planes tag-tree value, set in the packet that first
    /// includes the code-block (opj: `numbps = Mb + 1 - zero_planes`).
    zero_planes: Option<u32>,
}

/// Per (band, precinct) state: the two tag trees plus code-block states.
struct PrcState {
    incl: TagTree,
    imsb: TagTree,
    cblks: Vec<CblkState>,
}

/// Per (component, resolution) cached geometry.
struct ResGeom {
    nprc: u64,
    bands: Vec<BandGeom>,
}

struct BandGeom {
    /// Per precinct: (cw, ch) leaves; (0, 0) when the precinct holds none.
    grid: Vec<(u64, u64)>,
}

/// Tag tree over a cw*ch leaf grid (B.10.2; `opj_tgt_*` layout).
struct TagTree {
    nodes: Vec<TgtNode>,
}

struct TgtNode {
    value: i32,
    low: i32,
    parent: Option<usize>,
}

const TGT_UNKNOWN: i32 = i32::MAX;

impl TagTree {
    fn new(w: u64, h: u64) -> Option<TagTree> {
        if w == 0 || h == 0 {
            return None;
        }
        let mut dims: Vec<(u64, u64)> = Vec::new();
        let mut cur = (w, h);
        loop {
            dims.push(cur);
            if cur == (1, 1) {
                break;
            }
            cur = ((cur.0 + 1) / 2, (cur.1 + 1) / 2);
        }
        let total = dims.iter().try_fold(0usize, |acc, &(a, b)| {
            let prod = a.checked_mul(b)?;
            acc.checked_add(usize::try_from(prod).ok()?)
        })?;
        let mut offsets = Vec::with_capacity(dims.len());
        let mut off = 0usize;
        for &(a, b) in &dims {
            offsets.push(off);
            off += (a * b) as usize;
        }
        let mut nodes: Vec<TgtNode> = (0..total)
            .map(|_| TgtNode {
                value: TGT_UNKNOWN,
                low: 0,
                parent: None,
            })
            .collect();
        for lvl in 0..dims.len() - 1 {
            let (w0, h0) = dims[lvl];
            let (w1, _) = dims[lvl + 1];
            for y in 0..h0 {
                for x in 0..w0 {
                    let idx = offsets[lvl] + (y * w0 + x) as usize;
                    nodes[idx].parent = Some(offsets[lvl + 1] + ((y / 2) * w1 + x / 2) as usize);
                }
            }
        }
        Some(TagTree { nodes })
    }

    fn reset(&mut self) {
        for n in &mut self.nodes {
            n.value = TGT_UNKNOWN;
            n.low = 0;
        }
    }

    /// `opj_tgt_decode` mirror: returns true when the leaf value is below
    /// `threshold` (inclusion tree: the code-block contributes no later
    /// than `threshold - 1`).
    fn decode(&mut self, bio: &mut Bio, leaf: usize, threshold: i32) -> Result<bool, JpxError> {
        let mut path = Vec::with_capacity(16);
        let mut idx = leaf;
        loop {
            path.push(idx);
            match self.nodes[idx].parent {
                Some(p) => idx = p,
                None => break,
            }
        }
        let mut low = 0i32;
        for node in path.iter().rev() {
            let node = &mut self.nodes[*node];
            low = low.max(node.low);
            while low < threshold && low < node.value {
                if bio.bit()? == 1 {
                    node.value = low;
                    break;
                }
                low += 1;
            }
            node.low = low;
        }
        Ok(self.nodes[leaf].value < threshold)
    }
}

/// Bit input over the packet-header byte stream with the B.10.1 stuffing
/// rule: after an 0xFF header byte, the next byte's MSB is a stuffed 0 and
/// does not belong to the header.
struct Bio<'a> {
    data: &'a [u8],
    bp: usize,
    buf: u16,
    ct: u32,
}

impl<'a> Bio<'a> {
    fn new(data: &'a [u8]) -> Self {
        Bio {
            data,
            bp: 0,
            buf: 0,
            ct: 0,
        }
    }

    fn bytein(&mut self) -> Result<(), JpxError> {
        self.buf = (self.buf << 8) & 0xffff;
        let stuffed = self.buf == 0xff00;
        self.ct = if stuffed { 7 } else { 8 };
        let at = self.bp;
        let b = *self.data.get(at).ok_or(JpxError::Truncated {
            at,
            what: "packet header",
        })?;
        if stuffed && b & 0x80 != 0 {
            return Err(JpxError::InvalidField {
                at,
                field: "header stuffing bit",
                value: u64::from(b),
                what: "packet header",
                reason: "B.10.1: the bit after an 0xFF header byte must be the stuffed 0",
            });
        }
        self.buf |= u16::from(b);
        self.bp += 1;
        Ok(())
    }

    fn bit(&mut self) -> Result<u32, JpxError> {
        if self.ct == 0 {
            self.bytein()?;
        }
        self.ct -= 1;
        Ok(u32::from((self.buf >> self.ct) & 1))
    }

    fn read(&mut self, n: u32) -> Result<u32, JpxError> {
        let mut v = 0u32;
        for _ in 0..n {
            v = (v << 1) | self.bit()?;
        }
        Ok(v)
    }

    /// Flush the header to a byte boundary; when the last byte was 0xFF the
    /// stuffed-zero byte is consumed as part of the header.
    fn in_align(&mut self) -> Result<(), JpxError> {
        if (self.buf & 0xff) == 0xff {
            self.bytein()?;
        }
        self.ct = 0;
        Ok(())
    }

    fn bytes_used(&self) -> usize {
        self.bp
    }
}

/// Parse every packet of one tile-part's data range from `full` (test helper).
#[cfg(test)]
pub(crate) fn parse_packets<'a>(
    cs: &Codestream,
    tp: &TilePart,
    full: &'a [u8],
) -> Result<Vec<Packet<'a>>, JpxError> {
    parse_tile_packets(cs, &[tp], full, &mut 0)
}

/// Parse the complete packet sequence of one tile across its tile-parts
/// (in TPsot order). Tag-tree and SOP state carries across tile-part
/// boundaries; a tile-part boundary always falls on a packet boundary and
/// all data bytes of every part must be consumed exactly.
pub(crate) fn parse_tile_packets<'a>(
    cs: &Codestream,
    parts: &[&TilePart],
    full: &'a [u8],
    hcursor: &mut usize,
) -> Result<Vec<Packet<'a>>, JpxError> {
    // Tile-part headers accumulate overrides; the last part carries the
    // effective parameters for the whole tile (including all POC changes).
    let tp = parts.last().ok_or(JpxError::Missing("SOT"))?;
    let first = parts.first().ok_or(JpxError::Missing("SOT"))?;
    let params = &tp.params;
    let nc = cs.size.components.len();
    let nmax = params.coding.iter().map(|c| c.nl).max().unwrap_or(0);
    let tile = cs
        .tile_rect(u64::from(tp.tile))
        .ok_or(JpxError::InvalidField {
            at: tp.data_start,
            field: "Isot",
            value: u64::from(tp.tile),
            what: "SOT",
            reason: "tile index outside the tile grid",
        })?;

    // Geometry cache [component][resolution] and parse state
    // [component][resolution][band][precinct].
    let mut geoms: Vec<Vec<ResGeom>> = Vec::with_capacity(nc);
    for i in 0..nc {
        let mut per_res = Vec::with_capacity(nmax as usize + 1);
        for r in 0..=nmax {
            per_res.push(res_geometry(cs, params, &tile, i, r)?);
        }
        geoms.push(per_res);
    }
    let mut states: Vec<Vec<Vec<Vec<Option<PrcState>>>>> = Vec::with_capacity(nc);
    for i in 0..nc {
        let mut per_res = Vec::with_capacity(nmax as usize + 1);
        for r in 0..=nmax {
            let bands = geoms[i][r as usize]
                .bands
                .iter()
                .map(|bg| (0..bg.grid.len()).map(|_| None).collect())
                .collect();
            per_res.push(bands);
        }
        states.push(per_res);
    }

    // B.12.1.1..B.12.1.5 progression walks.
    let visits = packet_visits(cs, params, &tile, &geoms)?;

    let mut packets: Vec<Packet> = Vec::new();
    let mut cursor = first.data_start;
    let mut part_end = first.end;
    let packed = params.packed_headers.as_deref();
    if !cs.ppm {
        *hcursor = 0; // PPT headers are per tile; PPM is global across tiles
    }
    let mut pi = 0usize;
    let mut sop_count: u32 = 0;
    for (layer, res, i, k) in visits {
        let geom = &geoms[i][res as usize];
        let packet = read_packet(
            full,
            &mut cursor,
            part_end,
            packed,
            hcursor,
            &mut sop_count,
            params,
            i,
            layer,
            res,
            k,
            geom,
            &mut states[i][res as usize],
        )?;
        packets.push(packet);
        // Advance across tile-part boundaries, including header-only parts.
        while cursor == part_end && pi + 1 < parts.len() {
            pi += 1;
            cursor = parts[pi].data_start;
            part_end = parts[pi].end;
        }
    }

    if let (Some(hdrs), false) = (packed, cs.ppm) {
        if *hcursor != hdrs.len() {
            return Err(JpxError::PacketBytesRemain {
                at: *hcursor,
                left: hdrs.len() - *hcursor,
            });
        }
    }
    if pi + 1 != parts.len() || cursor != part_end {
        return Err(JpxError::PacketBytesRemain {
            at: cursor,
            left: part_end.saturating_sub(cursor)
                + parts[pi + 1..]
                    .iter()
                    .map(|p| p.end - p.data_start)
                    .sum::<usize>(),
        });
    }
    Ok(packets)
}

/// Ordered `(layer, resolution, component, precinct)` packet visits per
/// B.12.1.1..B.12.1.5 and POC changes (A.6.5), mirroring OpenJPEG `pi.c`.
fn packet_visits(
    cs: &Codestream,
    params: &TileParams,
    tile: &Rect,
    geoms: &[Vec<ResGeom>],
) -> Result<Vec<(u32, u32, usize, u64)>, JpxError> {
    let nc = params.coding.len();
    let nmax = params.coding.iter().map(|c| c.nl).max().unwrap_or(0);
    let mut visits = Vec::new();
    let mut seen = HashSet::new();
    let mut walk = PrecinctWalk::new(cs, params)?;
    walk.prepare(tile);

    let mut push = |v: (u32, u32, usize, u64)| {
        if seen.insert(v) {
            visits.push(v);
        }
    };
    let mut add = |poc: &PocChange| {
        let c0 = poc.compno0 as usize;
        let c1 = (poc.compno1 as usize).min(nc);
        let r0 = poc.resno0;
        let r1 = (poc.resno1 as usize).min(nmax as usize + 1) as u32;
        let l1 = poc.layno1.min(params.layers);
        match poc.progression {
            Progression::Lrcp => {
                for l in 0..l1 {
                    for r in r0..r1 {
                        for i in c0..c1 {
                            if r <= params.coding[i].nl {
                                for k in 0..geoms[i][r as usize].nprc {
                                    push((l, r, i, k));
                                }
                            }
                        }
                    }
                }
            }
            Progression::Rlcp => {
                for r in r0..r1 {
                    for l in 0..l1 {
                        for i in c0..c1 {
                            if r <= params.coding[i].nl {
                                for k in 0..geoms[i][r as usize].nprc {
                                    push((l, r, i, k));
                                }
                            }
                        }
                    }
                }
            }
            Progression::Rpcl => {
                for r in r0..r1 {
                    for &y in &walk.ys {
                        for &x in &walk.xs {
                            for i in c0..c1 {
                                if let Some(k) = walk.precinct_of(cs, tile, params, i, r, x, y) {
                                    for l in 0..l1 {
                                        push((l, r, i, k));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Progression::Pcrl => {
                for &y in &walk.ys {
                    for &x in &walk.xs {
                        for i in c0..c1 {
                            for r in r0..=(params.coding[i].nl.min(r1.saturating_sub(1))) {
                                if let Some(k) = walk.precinct_of(cs, tile, params, i, r, x, y) {
                                    for l in 0..l1 {
                                        push((l, r, i, k));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Progression::Cprl => {
                for i in c0..c1 {
                    for &y in &walk.ys {
                        for &x in &walk.xs {
                            for r in r0..=(params.coding[i].nl.min(r1.saturating_sub(1))) {
                                if let Some(k) = walk.precinct_of(cs, tile, params, i, r, x, y) {
                                    for l in 0..l1 {
                                        push((l, r, i, k));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    };

    if params.pocs.is_empty() {
        add(&PocChange {
            resno0: 0,
            compno0: 0,
            layno1: params.layers,
            resno1: nmax + 1,
            compno1: nc as u32,
            progression: params.progression,
        });
    } else {
        for poc in &params.pocs {
            add(poc);
        }
    }
    Ok(visits)
}

/// Reference-grid position walk for RPCL/PCRL/CPRL (B.12.1.3..B.12.1.5).
struct PrecinctWalk {
    dx: i64,
    dy: i64,
    xs: Vec<i64>,
    ys: Vec<i64>,
}

impl PrecinctWalk {
    fn new(cs: &Codestream, params: &TileParams) -> Result<Self, JpxError> {
        let mut dx = 0i64;
        let mut dy = 0i64;
        for (i, sp) in params.coding.iter().enumerate() {
            let (xrsiz, yrsiz) = (
                i64::from(cs.size.components[i].xrsiz),
                i64::from(cs.size.components[i].yrsiz),
            );
            for r in 0..=sp.nl {
                let shift = sp.nl - r;
                let sx = 1i64
                    .checked_shl(sp.precincts[r as usize].0 + shift)
                    .and_then(|n| n.checked_mul(xrsiz))
                    .ok_or(JpxError::InvalidField {
                        at: 0,
                        field: "precinct size",
                        value: u64::from(sp.precincts[r as usize].0 + shift),
                        what: "COD",
                        reason: "precinct extent overflows",
                    })?;
                let sy = 1i64
                    .checked_shl(sp.precincts[r as usize].1 + shift)
                    .and_then(|n| n.checked_mul(yrsiz))
                    .ok_or(JpxError::InvalidField {
                        at: 0,
                        field: "precinct size",
                        value: u64::from(sp.precincts[r as usize].1 + shift),
                        what: "COD",
                        reason: "precinct extent overflows",
                    })?;
                dx = if dx == 0 { sx } else { dx.min(sx) };
                dy = if dy == 0 { sy } else { dy.min(sy) };
            }
        }
        if dx == 0 || dy == 0 {
            return Err(JpxError::InvalidField {
                at: 0,
                field: "precinct size",
                value: 0,
                what: "COD",
                reason: "precinct grid step is zero",
            });
        }
        Ok(PrecinctWalk {
            dx,
            dy,
            xs: Vec::new(),
            ys: Vec::new(),
        })
    }

    fn prepare(&mut self, tile: &Rect) {
        self.xs = stepped_positions(tile.x0, tile.x1, self.dx);
        self.ys = stepped_positions(tile.y0, tile.y1, self.dy);
    }

    /// Precinct index of `(x, y)` in component `comp` at resolution `res`,
    /// following OpenJPEG `pi.c`'s alignment and relative-index equations.
    fn precinct_of(
        &self,
        cs: &Codestream,
        tile: &Rect,
        params: &TileParams,
        comp: usize,
        res: u32,
        x: i64,
        y: i64,
    ) -> Option<u64> {
        let sp = &params.coding[comp];
        if res > sp.nl {
            return None;
        }
        let levelno = sp.nl - res;
        let (ppx, ppy) = sp.precincts[res as usize];
        let (rpx, rpy) = (ppx + levelno, ppy + levelno);
        let (dx, dy) = (
            i64::from(cs.size.components[comp].xrsiz),
            i64::from(cs.size.components[comp].yrsiz),
        );
        let rx = dx.checked_mul(1i64.checked_shl(rpx)?)?;
        let ry = dy.checked_mul(1i64.checked_shl(rpy)?)?;
        let sx = dx.checked_mul(1i64.checked_shl(levelno)?)?;
        let sy = dy.checked_mul(1i64.checked_shl(levelno)?)?;
        let trx0 = ceil_div_scaled(tile.x0, sx);
        let try0 = ceil_div_scaled(tile.y0, sy);
        let trx1 = ceil_div_scaled(tile.x1, sx);
        let try1 = ceil_div_scaled(tile.y1, sy);
        if trx0 == trx1 || try0 == try1 {
            return None;
        }
        let (px, py) = (1i64.checked_shl(ppx)?, 1i64.checked_shl(ppy)?);
        if !((x.rem_euclid(rx) == 0) || (x == tile.x0 && trx0.checked_mul(sx)?.rem_euclid(rx) != 0))
        {
            return None;
        }
        if !((y.rem_euclid(ry) == 0) || (y == tile.y0 && try0.checked_mul(sy)?.rem_euclid(ry) != 0))
        {
            return None;
        }
        let prci = div_floor(ceil_div_scaled(x, sx), px) - div_floor(trx0, px);
        let prcj = div_floor(ceil_div_scaled(y, sy), py) - div_floor(try0, py);
        let pw = div_ceil(trx1, px) - div_floor(trx0, px);
        let ph = div_ceil(try1, py) - div_floor(try0, py);
        if pw <= 0 || ph <= 0 || prci < 0 || prci >= pw || prcj < 0 || prcj >= ph {
            return None;
        }
        Some((prci + prcj * pw) as u64)
    }
}

fn div_floor(a: i64, d: i64) -> i64 {
    a.div_euclid(d)
}

fn div_ceil(a: i64, d: i64) -> i64 {
    a.div_euclid(d) + i64::from(a.rem_euclid(d) != 0)
}

fn ceil_div_scaled(a: i64, d: i64) -> i64 {
    div_ceil(a, d)
}

fn stepped_positions(start: i64, end: i64, step: i64) -> Vec<i64> {
    let mut out = Vec::new();
    let mut v = start;
    while v < end {
        out.push(v);
        match v.checked_add(step - v.rem_euclid(step)) {
            Some(next) if next > v => v = next,
            _ => break,
        }
    }
    out
}

/// Precinct grid and per-band, per-precinct code-block counts of one
/// (component, resolution) (B.5..B.7; matches `opj_tcd_init_tile`).
fn res_geometry(
    cs: &Codestream,
    params: &TileParams,
    tile: &Rect,
    comp: usize,
    res: u32,
) -> Result<ResGeom, JpxError> {
    let sp = &params.coding[comp];
    if res > sp.nl {
        return Ok(ResGeom {
            nprc: 0,
            bands: Vec::new(),
        });
    }
    let tc = cs
        .tile_component_rect(tile, comp)
        .ok_or(JpxError::InvalidField {
            at: 0,
            field: "component index",
            value: comp as u64,
            what: "packet layer",
            reason: "outside Csiz",
        })?;
    let tr = resolution_rect(&tc, sp.nl, res).expect("res <= nl checked");
    let (ppx, ppy) = sp.precincts[res as usize];
    let (pw, ph) = precinct_count(&tr, ppx, ppy);
    let pw = pw.max(0) as u64;
    let ph = ph.max(0) as u64;
    let nprc = pw.checked_mul(ph).ok_or(JpxError::InvalidField {
        at: 0,
        field: "precinct grid",
        value: pw.max(ph),
        what: "packet layer",
        reason: "precinct count overflows",
    })?;
    if nprc == 0 {
        return Ok(ResGeom {
            nprc: 0,
            bands: Vec::new(),
        });
    }
    // Hard budget guards on adversarial headers (P1 scope): a precinct grid
    // beyond this cannot be part of any conformance or scan-corpus stream.
    if nprc > 1 << 20 {
        return Err(JpxError::InvalidField {
            at: 0,
            field: "precinct grid",
            value: nprc,
            what: "packet layer",
            reason: "exceeds the P1 working set budget",
        });
    }
    let band_list = bands_of(res);
    let cbits_w = sp.cb_bits(res, true);
    let cbits_h = sp.cb_bits(res, false);
    let mut bands = Vec::with_capacity(band_list.len());
    for band in &band_list {
        let br = band_rect(&tc, sp.nl, res, *band).expect("band of valid res");
        let mut grid = Vec::with_capacity(nprc as usize);
        for k in 0..nprc {
            let prc = precinct_rect(res, &tr, ppx, ppy, k, pw);
            let (fx, wcount) = codeblock_span(prc.x0.max(br.x0), prc.x1.min(br.x1), cbits_w);
            let (fy, hcount) = codeblock_span(prc.y0.max(br.y0), prc.y1.min(br.y1), cbits_h);
            let _ = (fx, fy);
            grid.push((wcount, hcount));
        }
        bands.push(BandGeom { grid });
    }
    Ok(ResGeom { nprc, bands })
}

/// Band enumeration of a resolution level in B.9 order.
fn bands_of(res: u32) -> Vec<Band> {
    if res == 0 {
        vec![Band::Ll]
    } else {
        vec![Band::Hl, Band::Lh, Band::Hh]
    }
}

/// `opj_t2_init_seg` mirror: maxpasses of a new segment.
fn seg_max(cblksty: u8, first: bool, prev_max: u32) -> u32 {
    if cblksty & 0x04 != 0 {
        1
    } else if cblksty & 0x01 != 0 {
        if first {
            10
        } else if prev_max == 1 || prev_max == 10 {
            2
        } else {
            1
        }
    } else {
        109
    }
}

/// Table B.4 pass-count codewords (`opj_t2_getnumpasses`).
fn read_passes(bio: &mut Bio) -> Result<u32, JpxError> {
    if bio.bit()? == 0 {
        return Ok(1);
    }
    if bio.bit()? == 0 {
        return Ok(2);
    }
    let n = bio.read(2)?;
    if n != 3 {
        return Ok(3 + n);
    }
    let n = bio.read(5)?;
    if n != 31 {
        return Ok(6 + n);
    }
    Ok(37 + bio.read(7)?)
}

/// B.10.7.1 Lblock increment (`opj_t2_getcommacode`).
fn read_increment(bio: &mut Bio) -> Result<u32, JpxError> {
    let mut n = 0u32;
    while bio.bit()? == 1 {
        n += 1;
        if n > 32 {
            return Err(JpxError::InvalidField {
                at: 0,
                field: "Lblock increment",
                value: n as u64,
                what: "packet header",
                reason: "exceeds any valid length domain",
            });
        }
    }
    Ok(n)
}

fn floor_log2(v: u32) -> u32 {
    31 - v.leading_zeros()
}

#[allow(clippy::too_many_arguments)]
fn read_packet<'a>(
    full: &'a [u8],
    cursor: &mut usize,
    part_end: usize,
    packed: Option<&[u8]>,
    hcursor: &mut usize,
    sop_count: &mut u32,
    params: &TileParams,
    component: usize,
    layer: u32,
    res: u32,
    precinct: u64,
    geom: &ResGeom,
    states: &mut [Vec<Option<PrcState>>],
) -> Result<Packet<'a>, JpxError> {
    let at = *cursor;
    let window = full
        .get(*cursor..part_end)
        .ok_or(JpxError::Truncated { at, what: "packet" })?;

    if params.sop {
        // SOP marker segment (A.7.2, Figure A.22): ff91 | Lsop=4 | Nsop.
        // Optional per packet ("may or may not"), but when present Nsop must
        // follow the per-tile packet counter (starts at 0, +1 per packet,
        // rolling over at 16 bits - regardless of marker presence).
        if window.len() >= 2 && window[..2] == [0xFF, 0x91] {
            let hdr = window.get(..6).ok_or(JpxError::Truncated {
                at,
                what: "SOP marker",
            })?;
            if hdr[2..4] != [0x00, 0x04] {
                return Err(JpxError::InvalidField {
                    at,
                    field: "Lsop",
                    value: u64::from(u16::from_be_bytes([hdr[2], hdr[3]])),
                    what: "SOP",
                    reason: "A.7.2 fixes Lsop to 4",
                });
            }
            let nsop = u32::from(u16::from_be_bytes([hdr[4], hdr[5]]));
            if nsop != *sop_count % 65536 {
                return Err(JpxError::InvalidField {
                    at,
                    field: "Nsop",
                    value: u64::from(nsop),
                    what: "SOP",
                    reason: "packet-group sequence must increment from 0 per tile",
                });
            }
            *cursor += 6;
        }
        *sop_count += 1;
    }

    let (header_buf, header_cursor, header_end) = match packed {
        Some(data) => (data, hcursor, data.len()),
        None => (full, &mut *cursor, part_end),
    };
    let bio_start = *header_cursor;
    let window = header_buf
        .get(bio_start..header_end)
        .ok_or(JpxError::Truncated {
            at,
            what: "packet header",
        })?;
    let mut bio = Bio::new(window);
    let present = bio.bit()?;

    if present == 0 {
        bio.in_align()?;
        *header_cursor = bio_start + bio.bytes_used();
        expect_eph(header_buf, header_cursor, header_end, at, params.eph)?;
        return Ok(Packet {
            layer,
            resolution: res,
            component,
            precinct,
            empty: true,
            contributions: Vec::new(),
        });
    }

    let cblksty = params.coding[component].cblksty;
    // (band, codeblock, [segment (passes, len)]s, zero planes) in B.9 order.
    let mut recorded: Vec<(usize, u64, Vec<(u32, u32)>, Option<u32>)> = Vec::new();

    for bi in 0..geom.bands.len() {
        let grid = &geom.bands[bi].grid;
        let k = precinct as usize;
        let dims = *grid.get(k).ok_or(JpxError::InvalidField {
            at,
            field: "precinct index",
            value: k as u64,
            what: "packet",
            reason: "outside the resolution precinct grid",
        })?;
        if dims.0 == 0 || dims.1 == 0 {
            continue; // no code-blocks here: no header bits (opj cw*ch == 0)
        }
        ensure_state(&mut states[bi][k], dims, layer, at)?;
        let ncbs = states[bi][k].as_ref().expect("ensure_state").cblks.len();
        for cblkno in 0..ncbs {
            let included = if states[bi][k].as_ref().expect("ensure_state").cblks[cblkno]
                .segs
                .is_empty()
            {
                let st = states[bi][k].as_mut().expect("ensure_state");
                st.incl.decode(
                    &mut bio,
                    cblkno,
                    i32::try_from(layer + 1).unwrap_or(i32::MAX),
                )?
            } else {
                bio.bit()? == 1
            };
            if !included {
                continue;
            }
            let first = states[bi][k].as_ref().expect("ensure_state").cblks[cblkno]
                .segs
                .is_empty();
            if first {
                // B.10.5 zero bit-planes tag tree.
                let mut i = 0i32;
                loop {
                    if states[bi][k]
                        .as_mut()
                        .expect("ensure_state")
                        .imsb
                        .decode(&mut bio, cblkno, i)?
                    {
                        break;
                    }
                    i += 1;
                    if i > 64 {
                        return Err(JpxError::InvalidField {
                            at,
                            field: "missing bit-planes",
                            value: i as u64,
                            what: "packet header",
                            reason: "exceeds any code-block bit-plane range",
                        });
                    }
                }
                let st = states[bi][k].as_mut().expect("ensure_state");
                st.cblks[cblkno].numlenbits = 3;
                st.cblks[cblkno].zero_planes = Some(i.unsigned_abs());
            }
            let passes = read_passes(&mut bio)?;
            let inc = read_increment(&mut bio)?;
            let st = states[bi][k].as_mut().expect("ensure_state");
            let cb = &mut st.cblks[cblkno];
            cb.numlenbits = cb.numlenbits.saturating_add(inc);
            if cb.numlenbits > 32 {
                return Err(JpxError::InvalidField {
                    at,
                    field: "Lblock",
                    value: u64::from(cb.numlenbits),
                    what: "packet header",
                    reason: "B-19 exceeds the 32-bit length domain",
                });
            }
            let mut n = passes;
            let mut lens: Vec<(u32, u32)> = Vec::new();
            while n > 0 {
                // Copy the last-segment state before mutating (B.10.7.2
                // filling: continue the open segment or start a new one).
                let last = cb.segs.last().copied();
                let take = match last {
                    None => {
                        cb.segs.push((0, seg_max(cblksty, true, 0)));
                        let m = cb.segs.last().expect("pushed").1;
                        n.min(m)
                    }
                    Some((num, max)) if num == max => {
                        cb.segs.push((0, seg_max(cblksty, false, max)));
                        let m = cb.segs.last().expect("pushed").1;
                        n.min(m)
                    }
                    Some((num, max)) => n.min(max - num),
                };
                let bits = cb.numlenbits + floor_log2(take);
                if bits > 32 {
                    return Err(JpxError::InvalidField {
                        at,
                        field: "codeword length bits",
                        value: u64::from(bits),
                        what: "packet header",
                        reason: "B-19 exceeds the 32-bit length domain",
                    });
                }
                let len = bio.read(bits)?;
                cb.segs.last_mut().expect("non-empty").0 += take;
                lens.push((take, len));
                n -= take;
            }
            recorded.push((bi, cblkno as u64, lens, cb.zero_planes));
        }
    }

    bio.in_align()?;
    *header_cursor = bio_start + bio.bytes_used();
    expect_eph(header_buf, header_cursor, header_end, at, params.eph)?;

    // Slice the packet body: segments follow the header contiguously in the
    // recorded order (B.9).
    let mut contributions = Vec::with_capacity(recorded.len());
    for (bi, cblkno, lens, zero_planes) in recorded {
        let mut segments = Vec::with_capacity(lens.len());
        for (take, len) in lens {
            let len = usize::try_from(len).unwrap_or(usize::MAX);
            let stop = cursor.checked_add(len).ok_or(JpxError::Truncated {
                at: *cursor,
                what: "packet body",
            })?;
            let slice = full
                .get(*cursor..stop.min(part_end))
                .ok_or(JpxError::Truncated {
                    at: *cursor,
                    what: "packet body",
                })?;
            if slice.len() != len {
                return Err(JpxError::Truncated {
                    at: *cursor,
                    what: "packet body",
                });
            }
            segments.push(Segment {
                passes: take,
                data: slice,
            });
            *cursor = stop;
        }
        contributions.push(Contribution {
            band: bi,
            codeblock: cblkno,
            zero_planes,
            segments,
        });
    }
    Ok(Packet {
        layer,
        resolution: res,
        component,
        precinct,
        empty: false,
        contributions,
    })
}

/// EPH marker between header and body when Scod bit 2 is set.
fn expect_eph(
    data: &[u8],
    cursor: &mut usize,
    part_end: usize,
    at: usize,
    eph: bool,
) -> Result<(), JpxError> {
    if !eph {
        return Ok(());
    }
    let marker = data
        .get(*cursor..(*cursor + 2).min(part_end))
        .ok_or(JpxError::Truncated {
            at,
            what: "EPH marker",
        })?;
    if marker.len() != 2 {
        return Err(JpxError::Truncated {
            at,
            what: "EPH marker",
        });
    }
    if marker != [0xFF, 0x92] {
        let found = (u16::from(marker[0]) << 8) | u16::from(marker[1]);
        return Err(JpxError::InvalidField {
            at,
            field: "EPH marker",
            value: u64::from(found),
            what: "packet",
            reason: "Scod requires EPH between every packet header and body",
        });
    }
    *cursor += 2;
    Ok(())
}

/// Lazily build (and on layer 0, reset) one precinct's tree state.
fn ensure_state(
    slot: &mut Option<PrcState>,
    dims: (u64, u64),
    layer: u32,
    at: usize,
) -> Result<(), JpxError> {
    if slot.is_none() {
        let (cw, ch) = dims;
        let n = cw.checked_mul(ch).ok_or(JpxError::InvalidField {
            at,
            field: "precinct code-blocks",
            value: cw.max(ch),
            what: "packet layer",
            reason: "code-block count overflows",
        })?;
        let n = usize::try_from(n).map_err(|_| JpxError::InvalidField {
            at,
            field: "precinct code-blocks",
            value: n,
            what: "packet layer",
            reason: "beyond addressable budget",
        })?;
        *slot = Some(PrcState {
            incl: TagTree::new(cw, ch).ok_or(JpxError::InvalidField {
                at,
                field: "tag tree",
                value: cw,
                what: "packet layer",
                reason: "degenerate grid",
            })?,
            imsb: TagTree::new(cw, ch).ok_or(JpxError::InvalidField {
                at,
                field: "tag tree",
                value: cw,
                what: "packet layer",
                reason: "degenerate grid",
            })?,
            cblks: (0..n)
                .map(|_| CblkState {
                    segs: Vec::new(),
                    numlenbits: 3,
                    zero_planes: None,
                })
                .collect(),
        });
    }
    let st = slot.as_mut().expect("just built");
    if layer == 0 {
        // B.10.4: inclusion state restarts at the start of every layer run
        // (the walk visits layer 0 before any higher layer of the same
        // resolution).
        st.incl.reset();
        st.imsb.reset();
        for c in &mut st.cblks {
            c.segs.clear();
            c.numlenbits = 3;
            c.zero_planes = None;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::filter_impls::jpx::codestream;

    /// Single-tile lossless stream with a hand-assembled two-pass packet:
    /// NL=0, one code-block, no TERM, no SOP/EPH. Header bits
    /// (B.10 order): present 1, inclusion 1, zero-planes stop(i=1) 1,
    /// passes=2 "10", Lblock increment 0, length 7 in 3+floor(log2 2)=4
    /// bits "0111" -> 1111 0001 11 -> bytes F1 C0. Body: 7 bytes.
    fn one_packet_stream(cblksty: u8, header: &[u8], body: &[u8]) -> Vec<u8> {
        let mut b: Vec<u8> = Vec::new();
        b.extend([0xFF, 0x4F]); // SOC
        b.extend([0xFF, 0x51, 0x00, 0x29]); // SIZ L=41
        b.extend([0x00, 0x00]); // Rsiz
        b.extend(8u32.to_be_bytes()); // Xsiz
        b.extend(8u32.to_be_bytes()); // Ysiz
        b.extend([0; 8]); // XOsiz, YOsiz
        b.extend(8u32.to_be_bytes()); // XTsiz
        b.extend(8u32.to_be_bytes()); // YTsiz
        b.extend([0; 8]); // XTOsiz, YTOsiz
        b.extend([0x00, 0x01]); // Csiz
        b.extend([0x07, 0x01, 0x01]); // Ssiz, XRsiz, YRsiz
        b.extend([0xFF, 0x5C, 0x00, 0x04, 0x40, 0x40]); // QCD
        b.extend([0xFF, 0x52, 0x00, 0x0C, 0x00, 0x00, 0x00, 0x01, 0x00]); // COD
        b.extend([0x00, 0x04, 0x04, cblksty, 0x01]); // SPcod (nl=0, 64x64)
        let psot: u32 = (12 + 2 + header.len() + body.len()) as u32;
        b.extend([0xFF, 0x90, 0x00, 0x0A, 0x00, 0x00]);
        b.extend(psot.to_be_bytes());
        b.extend([0x00, 0x01]); // TPsot, TNsot
        b.extend([0xFF, 0x93]); // SOD
        b.extend(header);
        b.extend(body);
        b.extend([0xFF, 0xD9]); // EOC
        b
    }

    fn parse_ok<'a>(b: &'a [u8]) -> Vec<Packet<'a>> {
        let cs = codestream::parse(b).expect("stream must parse");
        let tp = &cs.tile_parts[0];
        parse_packets(&cs, tp, b).expect("packets must parse")
    }

    #[test]
    fn single_codeblock_two_pass_packet_plain() {
        // Header F1 C0, one segment of 7 bytes.
        let body: Vec<u8> = (0..7u8).collect();
        let b = one_packet_stream(0x00, &[0xF1, 0xC0], &body);
        let packets = parse_ok(&b);
        assert_eq!(packets.len(), 1);
        let p = &packets[0];
        assert!(!p.empty);
        assert_eq!(
            (p.layer, p.resolution, p.component, p.precinct),
            (0, 0, 0, 0)
        );
        assert_eq!(p.contributions.len(), 1);
        let c = &p.contributions[0];
        assert_eq!(
            (
                c.band,
                c.codeblock,
                c.segments.iter().map(|s| s.passes).sum::<u32>(),
                c.segments.len()
            ),
            (0, 0, 2, 1),
        );
        assert_eq!(c.segments.len(), 1);
        assert_eq!(c.segments[0].data, &body[..]);
    }

    #[test]
    fn term_mode_splits_segments() {
        // Bit sequence: present 1, inclusion 1, zero-plane stop 1, passes=2
        // "10", increment 0, then two 3-bit lengths ("011"=3, "100"=4). The
        // second length starts at bit 9, so the packed bytes are F1 C0.
        let body: Vec<u8> = (0..7u8).collect();
        let b = one_packet_stream(0x04, &[0xF1, 0xC0], &body);
        let packets = parse_ok(&b);
        let c = &packets[0].contributions[0];
        assert_eq!(c.segments.iter().map(|s| s.passes).sum::<u32>(), 2);
        assert_eq!(c.segments.len(), 2, "TERM terminates every pass");
        assert_eq!(c.segments[0].data, &body[..3]);
        assert_eq!(c.segments[1].data, &body[3..]);
    }

    #[test]
    fn empty_packet_is_flagged_and_consumes_only_header_bits() {
        // present bit 0 -> header "1000_0000"? bits: single 0 -> byte 0x00?
        // Bio stuffing note: header = 1 bit 0 padded -> byte 0x00.
        let b = one_packet_stream(0x00, &[0x00], &[]);
        let packets = parse_ok(&b);
        assert_eq!(packets.len(), 1);
        assert!(packets[0].empty);
        assert!(packets[0].contributions.is_empty());
    }

    #[test]
    fn accepts_optional_sop_marker_segment() {
        // Scod SOP: ff91|Lsop=4|Nsop=0 prefix is legal and consumed (A.7.2).
        let body: Vec<u8> = (0..7u8).collect();
        let mut header: Vec<u8> = vec![0xFF, 0x91, 0x00, 0x04, 0x00, 0x00];
        header.extend([0xF1, 0xC0]);
        let mut b = one_packet_stream(0x00, &header, &body);
        let cod = b.windows(2).position(|w| w == [0xFF, 0x52]).unwrap();
        b[cod + 4] |= 0x02; // Scod SOP
        let cs = codestream::parse(&b).expect("header must parse");
        let packets = parse_packets(&cs, &cs.tile_parts[0], &b).expect("SOP packet must parse");
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].contributions[0].segments[0].data, &body[..]);
    }

    #[test]
    fn rejects_bad_nsop_sequence() {
        let body: Vec<u8> = (0..7u8).collect();
        let mut header: Vec<u8> = vec![0xFF, 0x91, 0x00, 0x04, 0x00, 0x07];
        header.extend([0xF1, 0xC0]);
        let mut b = one_packet_stream(0x00, &header, &body);
        let cod = b.windows(2).position(|w| w == [0xFF, 0x52]).unwrap();
        b[cod + 4] |= 0x02; // Scod SOP
        let cs = codestream::parse(&b).expect("header must parse");
        let err = parse_packets(&cs, &cs.tile_parts[0], &b).unwrap_err();
        assert!(matches!(err, JpxError::InvalidField { field: "Nsop", .. }));
    }

    #[test]
    fn rejects_eph_violation() {
        let body: Vec<u8> = (0..7u8).collect();
        let mut b = one_packet_stream(0x00, &[0xF1, 0xC0], &body);
        let cod = b.windows(2).position(|w| w == [0xFF, 0x52]).unwrap();
        b[cod + 4] |= 0x04; // Scod EPH
        let cs = codestream::parse(&b).expect("header must parse");
        let err = parse_packets(&cs, &cs.tile_parts[0], &b).unwrap_err();
        assert!(matches!(
            err,
            JpxError::InvalidField {
                field: "EPH marker",
                ..
            }
        ));
    }

    #[test]
    fn rejects_length_overruns() {
        // Header claims a 300-byte segment inside a 200-byte body window:
        // present 1, incl 1, imsb 1, passes "0" (1), inc 0, then 3 bits len
        // -> 0b110 = 6? craft len = 6 bits... use passes code 1 and length
        // field: numlenbits 3, floorlog2(1)=0 -> 3 bits; choose 7 -> the
        // body is shorter than 7 -> Truncated.
        let b = one_packet_stream(0x00, &[0xF1, 0xC0], &[1, 2, 3]);
        let cs = codestream::parse(&b).expect("header must parse");
        let err = parse_packets(&cs, &cs.tile_parts[0], &b).unwrap_err();
        assert!(matches!(err, JpxError::Truncated { .. }));
    }

    // ---- gate corpus ----------------------------------------------------

    fn gate(name: &str) -> Option<Vec<u8>> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("dev-tools/jpx/data/input")
            .join(format!("{name}.j2k"));
        std::fs::read(&path).ok()
    }

    #[test]
    fn gate_packets_cover_tile_part_data_exactly() {
        // Expectations from the verified P1 gate table: packets = layers *
        // (NL(i)+1) per component, all single-precinct grids.
        let (Some(b01), Some(b11), Some(b12), Some(b14), Some(b16)) = (
            gate("p0_01"),
            gate("p0_11"),
            gate("p0_12"),
            gate("p0_14"),
            gate("p0_16"),
        ) else {
            eprintln!("jpx M3: gate corpus absent — skipping (dev-tools/jpx/download.sh).");
            return;
        };
        let counts = [
            (&b01, 4usize), // 1 layer * 4 resolutions
            (&b11, 1),      // 1 layer * NL=0
            (&b12, 4),      // 1 layer * 4 resolutions (SOP packets)
            (&b14, 18),     // 1 layer * 6 resolutions * 3 components (RCT)
            (&b16, 12),     // 3 layers * 4 resolutions (RLCP)
        ];
        for (bytes, want) in counts {
            let cs = codestream::parse(bytes).expect("gate stream must parse");
            let tp = &cs.tile_parts[0];
            let packets = parse_packets(&cs, tp, bytes)
                .expect("gate packets must parse and consume the data range exactly");
            assert_eq!(packets.len(), want, "packet count for one stream");
            let total_segments = packets
                .iter()
                .flat_map(|p| p.contributions.iter())
                .map(|c| c.segments.len())
                .sum::<usize>();
            assert!(total_segments > 0);
        }
    }
}
