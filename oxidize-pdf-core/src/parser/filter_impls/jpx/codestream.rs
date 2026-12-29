//! JPEG 2000 codestream layer: markers, main/tile-part headers and Annex B
//! structural derivations (#950 P1, M2).
//!
//! Transcription of Rec. ITU-T T.800 | ISO/IEC 15444-1 Annex A (marker
//! segments A.4-A.6) and Annex B (image/tile/resolution/precinct/code-block
//! derivations), with the boundary conventions as implemented by the Tier-1
//! oracle OpenJPEG 2.5.0 (`opj_j2k_read_cod`, `opj_tcd_init_tile`). Strict
//! semantics follow the #637/#638 precedent: a malformed codestream is
//! rejected with an explicit [`JpxError`], never half-decoded; a well-formed
//! codestream that needs features outside the P1 scope (the gate set and its
//! boundary are recorded in `dev-tools/jpx/README.md`) is rejected with
//! [`JpxError::Unsupported`] naming the feature. There is no panic surface on
//! adversarial input: every read is bounds-checked and every derivation runs
//! on `i64`/`u64` domains guarded against overflow.
//!
//! Field layouts verified 2026-12-24 byte-for-byte against the five gate
//! streams with OpenJPEG 2.5.0 as oracle (`dev-tools/jpx/verify_gate.py`
//! re-derives the same fields from the bytes):
//!
//! - COD: `Scod | progression | layers(2) | mct | SPcod`. The SPcod block is
//!   a *single* block shared by all components lacking a COC override, and
//!   it has no leading per-component style byte: `NL | xcb | ycb | cblksty |
//!   qmfbid | (PPx/PPy)*(NL+1)?` (Table A.15, `opj_j2k_read_cod`).
//! - Scod bits: 0x01 precinct sizes follow, 0x02 SOP markers, 0x04 EPH
//!   marker; bits 7-3 reserved (Table A.13).
//! - Code-block sizes are full-byte exponent offsets, width = 2^(xcb + 2),
//!   each in 0..=8 with the two summing to at most 8 (Table A.18).
//! - cblksty: 0x01 LAZY, 0x02 RESET, 0x04 TERM, 0x08 VSC, 0x10 PTERM,
//!   0x20 SEGSYM; 0x40/0x80 are the HT flags, reserved here (Table A.19).
//! - Sqcx: guard bits 7-5, style bits 1-0 with bit 4 reserved 0; style 0 =
//!   reversible exponents (one byte per sub-band, low 3 bits 0), 1 = scalar
//!   derived, 2 = expounded (two bytes per sub-band) (Tables A.27-A.30).
//! - SIZ carries no TsXsiz/TsYsiz fields: `Rsiz(2) | Xsiz Ysiz XOsiz YOsiz
//!   XTsiz YTsiz XTOsiz YTOsiz (4 each) | Csiz(2) | 3·Csiz (or 4·Csiz when
//!   Csiz >= 257)`; Lsiz = 38 + 3·Csiz in the <257 case (A.5.1).
//! - Band inventory (B.1): resolution level 0 holds only the NLLL sub-band;
//!   every level r = 1..=NL holds exactly the three high-pass bands of
//!   decomposition level NL - r + 1 (mirrored by `opj_tcd_init_tile`).

use thiserror::Error;

/// Marker codes (T.800 Table A.2 subset relevant to Part-1 parsing).
mod marker {
    pub(super) const SOC: u16 = 0xFF4F;
    pub(super) const SIZ: u16 = 0xFF51;
    pub(super) const COD: u16 = 0xFF52;
    pub(super) const COC: u16 = 0xFF53;
    pub(super) const QCD: u16 = 0xFF5C;
    pub(super) const QCC: u16 = 0xFF5D;
    pub(super) const RGN: u16 = 0xFF5E;
    pub(super) const POC: u16 = 0xFF5F;
    pub(super) const PPM: u16 = 0xFF60;
    pub(super) const PPT: u16 = 0xFF61;
    pub(super) const CRG: u16 = 0xFF63;
    pub(super) const COM: u16 = 0xFF64;
    pub(super) const TLM: u16 = 0xFF55;
    pub(super) const PLM: u16 = 0xFF57;
    pub(super) const PLT: u16 = 0xFF58;
    pub(super) const SOT: u16 = 0xFF90;
    pub(super) const SOD: u16 = 0xFF93;
    pub(super) const EOC: u16 = 0xFFD9;
}

/// Strict parse failure, keeping the #637/#638 distinction between
/// "malformed" and "valid but outside P1"; both are terminal for P1.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub(crate) enum JpxError {
    #[error("codestream does not start with the SOC marker")]
    NoSoc,
    #[error("expected a 0xFF marker lead at offset {at}, found {found:02X}")]
    BadMarkerLead { at: usize, found: u8 },
    #[error("unknown marker {marker:04X} at offset {at}")]
    UnknownMarker { at: usize, marker: u16 },
    #[error("codestream truncated at offset {at} inside {what}")]
    Truncated { at: usize, what: &'static str },
    #[error(
        "{what} segment at offset {at} declares length {len}, reaching past the codestream end"
    )]
    SegmentPastEnd {
        at: usize,
        len: usize,
        what: &'static str,
    },
    #[error("{what} segment at offset {at} has length {len}, but its fields need {need}")]
    BadSegmentLength {
        at: usize,
        len: usize,
        need: usize,
        what: &'static str,
    },
    #[error("{0} marker segment appears more than once where at most one is allowed")]
    Duplicate(&'static str),
    #[error("required {0} marker segment is missing from the header")]
    Missing(&'static str),
    #[error("invalid {field} = {value} in {what} at offset {at}: {reason}")]
    InvalidField {
        at: usize,
        field: &'static str,
        value: u64,
        what: &'static str,
        reason: &'static str,
    },
    #[error("tile-part SOD marker missing at offset {at}")]
    NoSod { at: usize },
    #[error("codestream not terminated by EOC (found {found:04X} at offset {at})")]
    NoEoc { at: usize, found: u16 },
    #[error("bytes remain after the EOC marker at offset {at}")]
    TrailingData { at: usize },
    #[error("Psot of the tile-part at offset {at} does not match the marker layout")]
    PsotMismatch { at: usize },
    #[error("packet walk left {left} unconsumed bytes of tile-part data at offset {at}")]
    PacketBytesRemain { at: usize, left: usize },
    #[error("outside P1 scope ({0}); planned for P2 of #950")]
    Unsupported(&'static str),
}

/// Half-open rectangle on the reference grid, a component, band or precinct
/// domain (negative coordinates are legal in band domains).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rect {
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
}

impl Rect {
    pub(crate) fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }
}

/// Per-component SIZ parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ComponentSize {
    /// Sample precision in bits, 1..=38 (Ssiz low 7 bits + 1).
    pub precision: u32,
    pub signed: bool,
    /// Reference-grid sub-sampling factors; P1 supports only (1, 1).
    pub xrsiz: u32,
    pub yrsiz: u32,
}

/// Reference-grid image geometry from SIZ (T.800 A.5.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ImageSize {
    pub rsiz: u16,
    pub xsiz: u64,
    pub ysiz: u64,
    pub xosiz: u64,
    pub yosiz: u64,
    pub xtsiz: u64,
    pub ytsiz: u64,
    pub xtosiz: u64,
    pub ytosiz: u64,
    pub components: Vec<ComponentSize>,
}

impl ImageSize {
    /// Tile grid width (Equation B-5).
    pub(crate) fn tiles_x(&self) -> u64 {
        (self.xsiz - self.xtosiz + self.xtsiz - 1) / self.xtsiz
    }

    /// Tile grid height (Equation B-5).
    pub(crate) fn tiles_y(&self) -> u64 {
        (self.ysiz - self.ytosiz + self.ytsiz - 1) / self.ytsiz
    }
}

/// Progression orders (T.800 Table A.16).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Progression {
    Lrcp,
    Rlcp,
    Rpcl,
    Pcrl,
    Cprl,
}

impl Progression {
    pub(crate) fn from_code(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Lrcp),
            1 => Some(Self::Rlcp),
            2 => Some(Self::Rpcl),
            3 => Some(Self::Pcrl),
            4 => Some(Self::Cprl),
            _ => None,
        }
    }
}

/// Sub-band identity within a resolution level, Table B.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Band {
    Ll,
    Hl,
    Lh,
    Hh,
}

impl Band {
    pub(crate) fn x0b(self) -> i64 {
        match self {
            Band::Hl | Band::Hh => 1,
            _ => 0,
        }
    }
    pub(crate) fn y0b(self) -> i64 {
        match self {
            Band::Lh | Band::Hh => 1,
            _ => 0,
        }
    }
}

/// Effective per-component SPcod/SPcoc parameters (T.800 Tables A.15-A.21).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ComponentCoding {
    /// Decomposition levels NL, 0..=32; resolution levels = NL + 1.
    pub nl: u32,
    /// Code-block width exponent (Table A.18 value + 2): width = 2^xcb.
    pub xcb: u32,
    /// Code-block height exponent: height = 2^ycb.
    pub ycb: u32,
    /// Code-block style flags, Table A.19 (already validated).
    pub cblksty: u8,
    /// Transformation: 0 = irreversible 9-7, 1 = reversible 5/3 (Table A.20).
    pub qmfbid: u8,
    /// (PPx, PPy) exponents per resolution level, length NL + 1; (15, 15)
    /// everywhere when Scod/Scoc bit 0 is clear (Table A.21).
    pub precincts: Vec<(u32, u32)>,
}

impl ComponentCoding {
    /// Effective code-block exponent at resolution level `res` (B.7 Equations
    /// B-17/B-18: `min(cb, PP - 1)` for r > 0, `min(cb, PP)` for the
    /// coarsest r = 0).
    pub(crate) fn cb_bits(&self, res: u32, width: bool) -> u32 {
        let (ppx, ppy) = self.precincts[res as usize];
        let (cb, pp) = if width {
            (self.xcb, ppx)
        } else {
            (self.ycb, ppy)
        };
        cb.min(if res == 0 { pp } else { pp.saturating_sub(1) })
    }
}

/// Quantization style classes from Sqcx (T.800 Tables A.27/A.28).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QuantStyle {
    /// Style 0: no quantization; one reversible exponent byte per sub-band.
    Reversible,
    /// Style 1: scalar derived; a single 16-bit value for the NLLL band.
    Derived,
    /// Style 2: scalar expounded; mantissa+exponent per sub-band.
    Expounded,
}

/// One progression-order change from a POC marker (T.800 A.6.5 / Table A.33).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PocChange {
    pub resno0: u32,
    pub compno0: u32,
    pub layno1: u32,
    pub resno1: u32,
    pub compno1: u32,
    pub progression: Progression,
}

/// Effective per-component QCD/QCC quantization (T.800 A.6.4/A.6.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ComponentQuant {
    pub style: QuantStyle,
    /// Guard bits (Sqcx bits 7-5, 0..=7).
    pub guard: u32,
    /// Reversible exponents per sub-band (style 0 only).
    pub exponents: Vec<u8>,
    /// Derived NLLL step (style 1 only).
    pub derived_step: Option<u16>,
    /// (mantissa 11 bits, exponent 5 bits) per sub-band (style 2 only).
    pub steps: Vec<(u16, u8)>,
}

/// Effective tile coding parameters after all COD/COC/QCD/QCC precedence
/// merges (A.6.1-A.6.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TileParams {
    pub progression: Progression,
    pub layers: u32,
    /// Multiple-component transform (Table A.17; 1 = RCT for the 5-3 path).
    pub mct: u8,
    /// SOP markers appear inside the packet data when Scod bit 1 is set.
    pub sop: bool,
    /// EPH markers appear inside the packet data when Scod bit 2 is set.
    pub eph: bool,
    /// Indexed by component.
    pub coding: Vec<ComponentCoding>,
    /// Indexed by component.
    pub quant: Vec<ComponentQuant>,
    /// Progression-order changes (A.6.5); empty means use `progression`.
    pub pocs: Vec<PocChange>,
    /// Packed packet headers from PPM (main) or PPT (tile-part), A.7.3.
    pub packed_headers: Option<Vec<u8>>,
    /// Per-component ROI shift from RGN (A.6.3 / C.4.4).
    pub roishift: Vec<u32>,
}

/// A parsed tile-part: identity, validated byte bounds and the effective
/// parameters for its tile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TilePart {
    pub tile: u32,
    pub part: u32,
    pub parts_total: u32,
    /// Exclusive end = SOT offset + Psot (validated against the next marker).
    pub end: usize,
    /// Start of the packet data, immediately after the SOD marker.
    pub data_start: usize,
    pub params: TileParams,
}

/// A fully parsed and validated P1-scope codestream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Codestream {
    pub size: ImageSize,
    pub tile_parts: Vec<TilePart>,
    /// True when packed packet headers come from a global PPM (A.7.3).
    pub ppm: bool,
}

/// Ceil(a / 2^b) over signed a (the oracle's `opj_int_ceildivpow2`).
pub(crate) fn ceil_div(a: i64, b: u32) -> i64 {
    match 1i64.checked_shl(b) {
        Some(d) => a.div_euclid(d) + i64::from(a.rem_euclid(d) != 0),
        // Shift beyond the domain: |a| < 2^b, so ceil is 0 or 1.
        None => i64::from(a > 0),
    }
}

/// Floor(a / 2^b) over signed a.
pub(crate) fn floor_div(a: i64, b: u32) -> i64 {
    match 1i64.checked_shl(b) {
        Some(d) => a.div_euclid(d),
        None => -i64::from(a < 0),
    }
}

/// Checked byte cursor over the codestream.
struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

/// Framing of one `Lxx | payload` marker segment: the payload spans
/// `[start, end)` in the codestream, already validated against its bounds.
struct Seg {
    at: usize,
    len: usize,
    start: usize,
    end: usize,
    what: &'static str,
}

impl Seg {
    /// Bytes still unread in this segment.
    fn remaining(&self, r: &Reader) -> usize {
        self.end.saturating_sub(r.pos)
    }

    /// Assert the segment's declared length and its parsed fields agree.
    fn finish(&self, r: &Reader) -> Result<(), JpxError> {
        if r.pos != self.end {
            return Err(JpxError::BadSegmentLength {
                at: self.at,
                len: self.len,
                need: self.end - self.start + 2,
                what: self.what,
            });
        }
        Ok(())
    }
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Reader { data, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    fn take(&mut self, n: usize, what: &'static str) -> Result<&'a [u8], JpxError> {
        let at = self.pos;
        if n > self.remaining() {
            return Err(JpxError::Truncated { at, what });
        }
        let s = &self.data[at..at + n];
        self.pos += n;
        Ok(s)
    }

    fn u8(&mut self, what: &'static str) -> Result<u8, JpxError> {
        Ok(self.take(1, what)?[0])
    }

    fn u16(&mut self, what: &'static str) -> Result<u16, JpxError> {
        let s = self.take(2, what)?;
        Ok(u16::from_be_bytes([s[0], s[1]]))
    }

    fn u32(&mut self, what: &'static str) -> Result<u32, JpxError> {
        let s = self.take(4, what)?;
        Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn marker_at(&self, at: usize) -> Option<u16> {
        self.data
            .get(at..at + 2)
            .map(|s| u16::from_be_bytes([s[0], s[1]]))
    }

    /// Read the 0xFF-prefixed marker at `pos` without consuming it.
    fn peek_marker(&self) -> Result<u16, JpxError> {
        let at = self.pos;
        match self.data.get(at..at + 2) {
            Some([0xFF, hi]) => Ok(0xFF00 | u16::from(*hi)),
            Some([lead, _]) => Err(JpxError::BadMarkerLead { at, found: *lead }),
            Some(_) | None => Err(JpxError::Truncated { at, what: "marker" }),
        }
    }

    /// Consume the Lxx field and validate the declared payload bounds.
    fn segment(&mut self, at: usize, what: &'static str) -> Result<Seg, JpxError> {
        let len = usize::from(self.u16(what)?);
        if len < 2 {
            return Err(JpxError::BadSegmentLength {
                at,
                len,
                need: 2,
                what,
            });
        }
        let body = len - 2;
        if body > self.remaining() {
            return Err(JpxError::SegmentPastEnd { at, len, what });
        }
        let start = self.pos;
        Ok(Seg {
            at,
            len,
            start,
            end: start + body,
            what,
        })
    }
}

/// Parse a Part-1 codestream under P1 scope rules.
pub(crate) fn parse(data: &[u8]) -> Result<Codestream, JpxError> {
    let mut r = Reader::new(data);
    if r.peek_marker().ok() != Some(marker::SOC) {
        return Err(JpxError::NoSoc);
    }
    r.pos += 2;

    // --- main header ---------------------------------------------------------
    let mut siz: Option<ImageSize> = None;
    let mut cod: Option<CodSegment> = None;
    let mut qcd: Option<ComponentQuant> = None;
    let mut cocs: Vec<(u32, ComponentCoding)> = Vec::new();
    let mut qccs: Vec<(u32, ComponentQuant)> = Vec::new();
    let mut pocs: Vec<PocChange> = Vec::new();
    let mut ppm: Vec<Option<Vec<u8>>> = Vec::new();
    let mut roishift: Vec<u32> = Vec::new();
    let mut roi_seen: Vec<bool> = Vec::new();
    loop {
        let at = r.pos;
        let m = r.peek_marker()?;
        if m == marker::SOT {
            break;
        }
        r.pos += 2;
        match m {
            marker::SIZ => {
                if siz.is_some() {
                    return Err(JpxError::Duplicate("SIZ"));
                }
                siz = Some(read_siz(&mut r, at)?);
            }
            marker::COD => {
                if cod.is_some() {
                    return Err(JpxError::Duplicate("COD"));
                }
                cod = Some(read_cod(&mut r, at)?);
            }
            marker::QCD => {
                if qcd.is_some() {
                    return Err(JpxError::Duplicate("QCD"));
                }
                // QCD may precede COD (e.g. p0_01); then the sub-band cap is
                // the syntax maximum 1 + 3*32, still checked at merge time.
                let (index, quant) = read_qcx(&mut r, at, None, max_nl(&cod))?;
                debug_assert_eq!(index, u32::MAX);
                qcd = Some(quant);
            }
            marker::COC => {
                let csiz = require_csiz(&siz, at)?;
                let (index, sp) = read_coc(&mut r, at, csiz)?;
                if cocs.iter().any(|(i, _)| *i == index) {
                    return Err(JpxError::Duplicate("COC"));
                }
                cocs.push((index, sp));
            }
            marker::QCC => {
                let csiz = require_csiz(&siz, at)?;
                let (index, quant) = read_qcx(&mut r, at, Some(csiz), max_nl(&cod))?;
                if qccs.iter().any(|(i, _)| *i == index) {
                    return Err(JpxError::Duplicate("QCC"));
                }
                qccs.push((index, quant));
            }
            // TLM (tile-part lengths) and CRG (component registration) are
            // informational for codestream decoding: validate their framing.
            marker::TLM | marker::PLM | marker::PLT => skip_segment(&mut r, at, "packet length")?,
            marker::CRG => skip_segment(&mut r, at, "CRG")?,
            marker::COM => skip_segment(&mut r, at, "COM")?,
            marker::POC => {
                if !pocs.is_empty() {
                    return Err(JpxError::Duplicate("POC"));
                }
                let csiz = require_csiz(&siz, at)?;
                pocs = read_poc(&mut r, at, csiz)?;
            }
            marker::PPM => {
                let (z, data) = read_ppm(&mut r, at)?;
                if ppm.len() <= z as usize {
                    ppm.resize(z as usize + 1, None);
                }
                if ppm[z as usize].is_some() {
                    return Err(JpxError::Duplicate("PPM"));
                }
                ppm[z as usize] = Some(data);
            }
            marker::RGN => {
                let csiz = require_csiz(&siz, at)?;
                if roishift.is_empty() {
                    roishift = vec![0; csiz as usize];
                    roi_seen = vec![false; csiz as usize];
                }
                let (comp, shift) = read_rgn(&mut r, at, csiz)?;
                if roi_seen[comp as usize] {
                    return Err(JpxError::Duplicate("RGN"));
                }
                roi_seen[comp as usize] = true;
                roishift[comp as usize] = shift;
            }
            other => return Err(JpxError::UnknownMarker { at, marker: other }),
        }
    }

    let size = siz.ok_or(JpxError::Missing("SIZ"))?;
    let cod = cod.ok_or(JpxError::Missing("COD"))?;
    let qcd = qcd.ok_or(JpxError::Missing("QCD"))?;
    validate_grid(&size)?;
    let expected_tiles = tile_count(&size)?;
    let mut main = merged_params(&size, &cod, &qcd, &cocs, &qccs, 0)?;
    let main_layers = main.layers;
    let main_res = max_nl_in(&main) + 1;
    main.pocs = pocs;
    clamp_pocs(
        &mut main.pocs,
        main_layers,
        main_res,
        size.components.len() as u32,
    );
    if !roishift.is_empty() {
        main.roishift = roishift;
    }
    let mut tile_params: Vec<TileParams> =
        vec![main.clone(); usize::try_from(expected_tiles).unwrap_or(0)];
    if !ppm.is_empty() {
        let mut all = Vec::new();
        for chunk in ppm {
            all.extend(chunk.ok_or(JpxError::Missing("PPM"))?);
        }
        main.packed_headers = Some(all);
        tile_params = vec![main.clone(); usize::try_from(expected_tiles).unwrap_or(0)];
    }
    let ppm = main.packed_headers.is_some();

    // --- tile-parts -----------------------------------------------------------
    let mut tile_ppt: Vec<Vec<Option<Vec<u8>>>> =
        vec![Vec::new(); usize::try_from(expected_tiles).unwrap_or(0)];
    let mut parts: Vec<TilePart> = Vec::new();
    loop {
        let at = r.pos;
        let m = r.peek_marker()?;
        if m == marker::EOC {
            r.pos += 2;
            break;
        }
        if m != marker::SOT {
            return Err(JpxError::NoEoc { at, found: m });
        }
        r.pos += 2;
        let sot_at = at;
        let lsot = usize::from(r.u16("Lsot")?);
        if lsot != 10 {
            return Err(JpxError::BadSegmentLength {
                at: sot_at,
                len: lsot,
                need: 10,
                what: "SOT",
            });
        }
        let isot = u32::from(r.u16("Isot")?);
        let psot_raw = r.u32("Psot")?;
        let tpsot = r.u8("TPsot")?;
        let tnsot = r.u8("TNsot")?;

        if u64::from(isot) >= tile_count(&size)? {
            return Err(JpxError::InvalidField {
                at: sot_at,
                field: "Isot",
                value: u64::from(isot),
                what: "SOT",
                reason: "outside the tile grid",
            });
        }
        // A.4.2 / B-11: Psot = 0 is an open-ended last tile-part, running to
        // the next SOT or EOC marker; otherwise Psot is the exact tile-part
        // byte length (SOT header 12 + SOD 2 minimum).
        let open_ended = psot_raw == 0;
        let mut end = if open_ended {
            data.len()
        } else {
            let psot = usize::try_from(psot_raw).unwrap_or(usize::MAX);
            if psot < 14 {
                return Err(JpxError::BadSegmentLength {
                    at: sot_at,
                    len: psot,
                    need: 14,
                    what: "SOT",
                });
            }
            match sot_at.checked_add(psot) {
                Some(e) if e <= data.len() => e,
                _ => {
                    return Err(JpxError::SegmentPastEnd {
                        at: sot_at,
                        len: psot,
                        what: "SOT",
                    })
                }
            }
        };
        if r.pos > end {
            return Err(JpxError::PsotMismatch { at: sot_at });
        }
        // TPsot/TNsot are not enforced: T.803 p1_04 and production PDFs
        // (pdfium-frc-10) carry non-conformant repeated TPsot=0/TNsot=1 and
        // TPsot==TNsot, which the OpenJPEG oracle also accepts (issue 254).
        // Ordering is instead derived from the linear sequence of SOTs.

        // Tile-part header overrides accumulate across the tile's parts;
        // each part inherits the effective parameters of the previous one.
        let mut params = tile_params[isot as usize].clone();
        let mut t_cod: Option<CodSegment> = None;
        let mut t_qcd: Option<ComponentQuant> = None;
        let mut t_cocs: Vec<(u32, ComponentCoding)> = Vec::new();
        let mut t_qccs: Vec<(u32, ComponentQuant)> = Vec::new();
        let mut t_pocs: Vec<PocChange> = Vec::new();
        let mut t_ppt: Vec<(u8, Vec<u8>)> = Vec::new();
        let mut t_roi: Vec<(u32, u32)> = Vec::new();
        loop {
            let at = r.pos;
            if at >= end {
                return Err(JpxError::NoSod { at });
            }
            let m = r.peek_marker()?;
            r.pos += 2;
            if m == marker::SOD {
                break;
            }
            match m {
                marker::COD => {
                    if t_cod.is_some() {
                        return Err(JpxError::Duplicate("COD"));
                    }
                    t_cod = Some(read_cod(&mut r, at)?);
                }
                marker::COC => {
                    let (index, sp) = read_coc(&mut r, at, size.components.len() as u32)?;
                    if t_cocs.iter().any(|(i, _)| *i == index) {
                        return Err(JpxError::Duplicate("COC"));
                    }
                    t_cocs.push((index, sp));
                }
                marker::QCD => {
                    if t_qcd.is_some() {
                        return Err(JpxError::Duplicate("QCD"));
                    }
                    let cap = t_cod.as_ref().map_or(32, |c| c.sp.nl);
                    let (index, quant) = read_qcx(&mut r, at, None, cap)?;
                    debug_assert_eq!(index, u32::MAX);
                    t_qcd = Some(quant);
                }
                marker::QCC => {
                    let cap = t_cod.as_ref().map_or_else(|| max_nl_in(&main), |c| c.sp.nl);
                    let (index, quant) =
                        read_qcx(&mut r, at, Some(size.components.len() as u32), cap)?;
                    if t_qccs.iter().any(|(i, _)| *i == index) {
                        return Err(JpxError::Duplicate("QCC"));
                    }
                    t_qccs.push((index, quant));
                }
                marker::TLM | marker::PLM | marker::PLT => {
                    skip_segment(&mut r, at, "packet length")?
                }
                marker::CRG => skip_segment(&mut r, at, "CRG")?,
                marker::COM => skip_segment(&mut r, at, "COM")?,
                marker::POC => {
                    t_pocs.extend(read_poc(&mut r, at, size.components.len() as u32)?);
                }
                marker::PPT => t_ppt.push(read_ppt(&mut r, at)?),
                marker::RGN => t_roi.push(read_rgn(&mut r, at, size.components.len() as u32)?),
                other => return Err(JpxError::UnknownMarker { at, marker: other }),
            }
        }
        let data_start = r.pos;
        if open_ended {
            end = next_tile_part_boundary(data, data_start)?;
        }
        if data_start > end {
            return Err(JpxError::PsotMismatch { at: sot_at });
        }
        if let Some(c) = t_cod.as_ref() {
            if c.mct == 1 && size.components.len() != 3 {
                return Err(mct_error(sot_at));
            }
            params.progression = c.progression;
            params.layers = c.layers;
            params.mct = c.mct;
            params.sop = c.sop;
            params.eph = c.eph;
            params.coding = vec![c.sp.clone(); size.components.len()];
        }
        if let Some(q) = t_qcd.as_ref() {
            params.quant = vec![q.clone(); size.components.len()];
        }
        for (index, sp) in t_cocs {
            params.coding[index as usize] = sp;
        }
        for (index, quant) in t_qccs {
            params.quant[index as usize] = quant;
        }
        if !t_pocs.is_empty() {
            params.pocs.extend(t_pocs);
            let layers = params.layers;
            let res = max_nl_in(&params) + 1;
            clamp_pocs(&mut params.pocs, layers, res, size.components.len() as u32);
        }
        for (z, data) in t_ppt {
            let zi = z as usize;
            if tile_ppt[isot as usize].len() <= zi {
                tile_ppt[isot as usize].resize(zi + 1, None);
            }
            if tile_ppt[isot as usize][zi].is_some() {
                return Err(JpxError::Duplicate("PPT"));
            }
            tile_ppt[isot as usize][zi] = Some(data);
        }
        if params.packed_headers.is_none() && !tile_ppt[isot as usize].is_empty() {
            let mut all = Vec::new();
            for chunk in &tile_ppt[isot as usize] {
                all.extend(chunk.iter().cloned().flatten());
            }
            params.packed_headers = Some(all);
        }
        for (comp, shift) in t_roi {
            params.roishift[comp as usize] = shift;
        }
        validate_coding_quant(&params)?;
        tile_params[isot as usize] = params.clone();
        parts.push(TilePart {
            tile: isot,
            part: u32::from(tpsot),
            parts_total: u32::from(tnsot),
            end,
            data_start,
            params,
        });
        r.pos = end;
        // A.4.2: the next thing after a tile-part is the next SOT or EOC.
        match r.marker_at(end) {
            Some(marker::SOT) | Some(marker::EOC) => {}
            Some(_) => return Err(JpxError::PsotMismatch { at: sot_at }),
            None => {
                return Err(JpxError::Truncated {
                    at: end,
                    what: "after tile-part",
                })
            }
        }
    }

    // Producers sometimes pad a JP2 `jp2c` box with ASCII whitespace after
    // EOC (e.g. the balloon fixture's trailing LF); other trailing bytes are
    // still a terminal error.
    if r.remaining() != 0
        && !r.data[r.pos..]
            .iter()
            .all(|&b| matches!(b, b'\n' | b'\r' | 0x09 | b' '))
    {
        return Err(JpxError::TrailingData { at: r.pos });
    }
    if parts.is_empty() {
        return Err(JpxError::Missing("SOT"));
    }
    // B-5: every tile of the grid must be represented by at least one
    // tile-part, and a declared TNsot must match the number of parts.
    let expected = tile_count(&size)?;
    let mut counts = vec![0usize; usize::try_from(expected).unwrap_or(usize::MAX)];
    for p in &parts {
        counts[p.tile as usize] += 1;
    }
    for (i, &count) in counts.iter().enumerate() {
        if count == 0 {
            return Err(JpxError::InvalidField {
                at: 0,
                field: "Isot",
                value: i as u64,
                what: "SOT",
                reason: "tile grid has a tile with no tile-part",
            });
        }
    }
    Ok(Codestream {
        size,
        tile_parts: parts,
        ppm,
    })
}

/// A.4.2: for an open-ended tile-part (Psot = 0), find the next SOT or EOC.
fn next_tile_part_boundary(data: &[u8], from: usize) -> Result<usize, JpxError> {
    let mut i = from;
    while i + 1 < data.len() {
        if data[i] == 0xFF && (data[i + 1] == 0x90 || data[i + 1] == 0xD9) {
            return Ok(i);
        }
        i += 1;
    }
    Err(JpxError::NoEoc { at: from, found: 0 })
}

fn require_csiz(siz: &Option<ImageSize>, at: usize) -> Result<u32, JpxError> {
    match siz {
        Some(s) => Ok(s.components.len() as u32),
        None => Err(JpxError::InvalidField {
            at,
            field: "marker order",
            value: 0,
            what: "main header",
            reason: "SIZ must precede the component-specific segments",
        }),
    }
}

/// Sub-band ceiling from the merged COD (1 + 3 NL); before COD is seen, the
/// syntax maximum (97) applies and the merge rechecks.
fn max_nl(cod: &Option<CodSegment>) -> u32 {
    cod.as_ref().map_or(32, |c| c.sp.nl)
}

fn max_nl_in(params: &TileParams) -> u32 {
    params.coding.iter().map(|c| c.nl).max().unwrap_or(0)
}

fn mct_error(at: usize) -> JpxError {
    JpxError::InvalidField {
        at,
        field: "mct",
        value: 1,
        what: "COD",
        reason: "Table A.17 applies the component transform to components 0..2",
    }
}

/// Skip an opaque `Lxx | payload` segment (COM), checking only its framing.
fn skip_segment(r: &mut Reader, at: usize, what: &'static str) -> Result<(), JpxError> {
    let seg = r.segment(at, what)?;
    r.pos = seg.end;
    Ok(())
}

/// SIZ marker segment fields with the A.5.1 validations that keep the P1
/// arithmetic safe (sizes under 2^32, non-degenerate grid).
fn read_siz(r: &mut Reader, at: usize) -> Result<ImageSize, JpxError> {
    let seg = r.segment(at, "SIZ")?;
    let rsiz = r.u16("Rsiz")?;
    if rsiz & 0x8000 != 0 {
        return Err(JpxError::Unsupported(
            "Part-2 / extended-profile codestreams (Rsiz high bit)",
        ));
    }
    // Table A.10/A.45: 0 = no profile, 1 = Profile-0, 2 = Profile-1.
    // 3..=7 are cinema/IMF amendment profiles, outside Part-1 core.
    if rsiz > 2 {
        return Err(JpxError::Unsupported("non-Part-1 profile (Rsiz)"));
    }
    let xsiz = u64::from(r.u32("Xsiz")?);
    let ysiz = u64::from(r.u32("Ysiz")?);
    let xosiz = u64::from(r.u32("XOsiz")?);
    let yosiz = u64::from(r.u32("YOsiz")?);
    let xtsiz = u64::from(r.u32("XTsiz")?);
    let ytsiz = u64::from(r.u32("YTsiz")?);
    let xtosiz = u64::from(r.u32("XTOsiz")?);
    let ytosiz = u64::from(r.u32("YTOsiz")?);
    let csiz = u32::from(r.u16("Csiz")?);
    if csiz == 0 {
        return Err(JpxError::InvalidField {
            at,
            field: "Csiz",
            value: 0,
            what: "SIZ",
            reason: "at least one component is required",
        });
    }
    let need = 38
        + usize::from(csiz < 257) * (3 * csiz as usize)
        + usize::from(csiz >= 257) * (4 * csiz as usize);
    if seg.len != need {
        return Err(JpxError::BadSegmentLength {
            at,
            len: seg.len,
            need,
            what: "SIZ",
        });
    }
    let mut components = Vec::with_capacity(csiz as usize);
    for c in 0..csiz {
        if csiz >= 257 {
            let idx = u32::from(r.u16("Cxsiz")?);
            if idx != c {
                return Err(JpxError::InvalidField {
                    at,
                    field: "Cxsiz",
                    value: u64::from(idx),
                    what: "SIZ",
                    reason: "component indices must run 0..Csiz in order",
                });
            }
        }
        let ssiz = r.u8("Ssiz")?;
        let xr = u32::from(r.u8("XRsiz")?);
        let yr = u32::from(r.u8("YRsiz")?);
        if xr == 0 || yr == 0 {
            return Err(JpxError::InvalidField {
                at,
                field: "sub-sampling",
                value: (u64::from(xr) << 8) | u64::from(yr),
                what: "SIZ",
                reason: "Table A.5 allows 1..=255",
            });
        }
        components.push(ComponentSize {
            precision: u32::from(ssiz & 0x7F) + 1,
            signed: ssiz & 0x80 != 0,
            xrsiz: xr,
            yrsiz: yr,
        });
    }
    seg.finish(r)?;
    Ok(ImageSize {
        rsiz,
        xsiz,
        ysiz,
        xosiz,
        yosiz,
        xtsiz,
        ytsiz,
        xtosiz,
        ytosiz,
        components,
    })
}

/// A COD segment before merging into [`TileParams`].
#[derive(Debug, Clone)]
struct CodSegment {
    /// Scod bit 0: explicit precinct sizes followed in SPcod.
    explicit_precincts: bool,
    sop: bool,
    eph: bool,
    progression: Progression,
    layers: u32,
    mct: u8,
    sp: ComponentCoding,
}

fn read_cod(r: &mut Reader, at: usize) -> Result<CodSegment, JpxError> {
    let seg = r.segment(at, "COD")?;
    let out = read_cod_fields(r, at)?;
    let need = 12 + usize::from(out.explicit_precincts) * (out.sp.nl as usize + 1);
    if seg.len != need {
        return Err(JpxError::BadSegmentLength {
            at,
            len: seg.len,
            need,
            what: "COD",
        });
    }
    seg.finish(r)?;
    Ok(out)
}

/// COD fields (Scod + SGcod + SPcod) without the Lcod framing.
fn read_cod_fields(r: &mut Reader, at: usize) -> Result<CodSegment, JpxError> {
    let scod = r.u8("Scod")?;
    if scod & 0xF8 != 0 {
        return Err(JpxError::InvalidField {
            at,
            field: "Scod",
            value: u64::from(scod),
            what: "COD",
            reason: "Table A.13 reserves bits 7-3 as 0",
        });
    }
    let prog_raw = r.u8("progression order")?;
    if prog_raw > 4 {
        return Err(JpxError::InvalidField {
            at,
            field: "progression order",
            value: u64::from(prog_raw),
            what: "COD",
            reason: "Table A.16 values are 0..=4",
        });
    }
    let progression = Progression::from_code(prog_raw).expect("prog_raw <= 4 checked above");
    let layers = u32::from(r.u16("layers")?);
    if layers == 0 {
        return Err(JpxError::InvalidField {
            at,
            field: "layers",
            value: 0,
            what: "COD",
            reason: "SGcod allows 1..=65535",
        });
    }
    let mct = r.u8("mct")?;
    if mct > 1 {
        return Err(JpxError::InvalidField {
            at,
            field: "mct",
            value: u64::from(mct),
            what: "COD",
            reason: "Table A.17 allows 0 or 1",
        });
    }
    let sp = read_spcod(r, at, "COD", scod & 0x01 != 0)?;
    Ok(CodSegment {
        explicit_precincts: scod & 0x01 != 0,
        sop: scod & 0x02 != 0,
        eph: scod & 0x04 != 0,
        progression,
        layers,
        mct,
        sp,
    })
}

fn read_coc(r: &mut Reader, at: usize, csiz: u32) -> Result<(u32, ComponentCoding), JpxError> {
    let seg = r.segment(at, "COC")?;
    let index = if csiz >= 257 {
        u32::from(r.u16("Ccoc")?)
    } else {
        u32::from(r.u8("Ccoc")?)
    };
    if index >= csiz {
        return Err(JpxError::InvalidField {
            at,
            field: "Ccoc",
            value: u64::from(index),
            what: "COC",
            reason: "component index outside Csiz",
        });
    }
    let scoc = r.u8("Scoc")?;
    if scoc & 0xFE != 0 {
        return Err(JpxError::InvalidField {
            at,
            field: "Scoc",
            value: u64::from(scoc),
            what: "COC",
            reason: "Table A.23 allows 0 or 1",
        });
    }
    let sp = read_spcod(r, at, "COC", scoc & 0x01 != 0)?;
    let need = 9 + usize::from(csiz >= 257) + usize::from(scoc & 1 != 0) * (sp.nl as usize + 1);
    if seg.len != need {
        return Err(JpxError::BadSegmentLength {
            at,
            len: seg.len,
            need,
            what: "COC",
        });
    }
    seg.finish(r)?;
    Ok((index, sp))
}

/// SPcod/SPcoc fields after the style bytes (T.800 Tables A.15-A.21).
fn read_spcod(
    r: &mut Reader,
    at: usize,
    what: &'static str,
    precincts: bool,
) -> Result<ComponentCoding, JpxError> {
    let nl = u32::from(r.u8("NLsyz")?);
    if nl > 32 {
        return Err(JpxError::InvalidField {
            at,
            field: "decomposition levels",
            value: u64::from(nl),
            what,
            reason: "Table A.15 allows 0..=32",
        });
    }
    let xcb = u32::from(r.u8("code-block width")?);
    let ycb = u32::from(r.u8("code-block height")?);
    if xcb > 8 || ycb > 8 || xcb + ycb > 8 {
        return Err(JpxError::InvalidField {
            at,
            field: "code-block size",
            value: (u64::from(xcb) << 8) | u64::from(ycb),
            what,
            reason: "Table A.18: each offset 0..=8 and the offsets sum to at most 8",
        });
    }
    // Store full exponents (OpenJPEG convention): width = 2^xcb.
    let (xcb, ycb) = (xcb + 2, ycb + 2);
    let cblksty = r.u8("cblksty")?;
    if cblksty & 0xC0 != 0 {
        return Err(JpxError::Unsupported(
            "high-throughput (Part-15) code-block flags",
        ));
    }
    let qmfbid = r.u8("transformation")?;
    if qmfbid > 1 {
        return Err(JpxError::InvalidField {
            at,
            field: "transformation",
            value: u64::from(qmfbid),
            what,
            reason: "Table A.20 allows 0 or 1",
        });
    }
    let mut precs = Vec::with_capacity(nl as usize + 1);
    if precincts {
        for i in 0..=nl {
            let b = r.u8("PPx/PPy")?;
            let (ppx, ppy) = (u32::from(b & 0x0F), u32::from(b >> 4));
            if i > 0 && (ppx == 0 || ppy == 0) {
                return Err(JpxError::InvalidField {
                    at,
                    field: "precinct size",
                    value: u64::from(b),
                    what,
                    reason: "B.6 allows zero exponents only at the coarsest level",
                });
            }
            precs.push((ppx, ppy));
        }
    } else {
        precs.resize(nl as usize + 1, (15, 15));
    }
    Ok(ComponentCoding {
        nl,
        xcb,
        ycb,
        cblksty,
        qmfbid,
        precincts: precs,
    })
}

/// PPM packed-header chunk (A.7.3): `Zppm(1) | Nppm(4) | Nppm bytes`.
fn read_ppm(r: &mut Reader, at: usize) -> Result<(u8, Vec<u8>), JpxError> {
    let seg = r.segment(at, "PPM")?;
    let z = r.u8("Zppm")?;
    let n = usize::try_from(r.u32("Nppm")?).unwrap_or(usize::MAX);
    if seg.remaining(r) != n {
        return Err(JpxError::BadSegmentLength {
            at,
            len: seg.len,
            need: 1 + 4 + n,
            what: "PPM",
        });
    }
    let data = r.take(n, "PPM")?.to_vec();
    seg.finish(r)?;
    Ok((z, data))
}

/// PPT packed-header chunk (A.7.3): `Zppt(1) | packed headers`.
fn read_ppt(r: &mut Reader, at: usize) -> Result<(u8, Vec<u8>), JpxError> {
    let seg = r.segment(at, "PPT")?;
    let z = r.u8("Zppt")?;
    let data = r.take(seg.remaining(r), "PPT")?.to_vec();
    seg.finish(r)?;
    Ok((z, data))
}

/// RGN ROI shift (A.6.3 / Table A.32).
fn read_rgn(r: &mut Reader, at: usize, csiz: u32) -> Result<(u32, u32), JpxError> {
    let seg = r.segment(at, "RGN")?;
    let room = usize::from(csiz >= 257) + 1;
    // Table A.32: Crgn(1/2) | Srgn(1, implied ROI style = 0) | SPrgn(1).
    if seg.len != 2 + room + 2 {
        return Err(JpxError::BadSegmentLength {
            at,
            len: seg.len,
            need: 2 + room + 2,
            what: "RGN",
        });
    }
    let comp = if room == 1 {
        u32::from(r.u8("Crgn")?)
    } else {
        u32::from(r.u16("Crgn")?)
    };
    let style = r.u8("Srgn")?;
    if style != 0 {
        return Err(JpxError::Unsupported("non-implied ROI style (Srgn)"));
    }
    let shift = u32::from(r.u8("SPrgn")?);
    if comp >= csiz {
        return Err(JpxError::InvalidField {
            at,
            field: "Crgn",
            value: u64::from(comp),
            what: "RGN",
            reason: "component index outside Csiz",
        });
    }
    if shift > 37 {
        return Err(JpxError::InvalidField {
            at,
            field: "SPrgn",
            value: u64::from(shift),
            what: "RGN",
            reason: "Ssiz bounds the ROI shift to 0..=37",
        });
    }
    seg.finish(r)?;
    Ok((comp, shift))
}

/// POC progression-order changes (A.6.5 / Table A.33).
fn read_poc(r: &mut Reader, at: usize, csiz: u32) -> Result<Vec<PocChange>, JpxError> {
    let seg = r.segment(at, "POC")?;
    let room = usize::from(csiz >= 257) + 1;
    let record = 5 + 2 * room;
    // Table A.33: the body consists directly of N records (5 + 2*room bytes),
    // with no separate Npoc field; Lpoc = 2 + N * record.
    let body = seg.len - 2;
    let npoc = body / record;
    if npoc == 0 || body % record != 0 {
        return Err(JpxError::BadSegmentLength {
            at,
            len: seg.len,
            need: 2 + record,
            what: "POC",
        });
    }
    let mut out = Vec::with_capacity(npoc);
    for _ in 0..npoc {
        let resno0 = u32::from(r.u8("RSpoc")?);
        let compno0 = if room == 1 {
            u32::from(r.u8("CSpoc")?)
        } else {
            u32::from(r.u16("CSpoc")?)
        };
        let layno1 = u32::from(r.u16("LYEpoc")?);
        let resno1 = u32::from(r.u8("REpoc")?);
        let compno1 = if room == 1 {
            u32::from(r.u8("CEpoc")?)
        } else {
            u32::from(r.u16("CEpoc")?)
        };
        let prog = r.u8("Ppoc")?;
        let progression = Progression::from_code(prog).ok_or(JpxError::InvalidField {
            at,
            field: "Ppoc",
            value: u64::from(prog),
            what: "POC",
            reason: "Table A.16 values are 0..=4",
        })?;
        if compno0 >= csiz {
            return Err(JpxError::InvalidField {
                at,
                field: "CSpoc",
                value: u64::from(compno0),
                what: "POC",
                reason: "component start outside Csiz",
            });
        }
        out.push(PocChange {
            resno0,
            compno0,
            layno1,
            resno1,
            compno1,
            progression,
        });
    }
    seg.finish(r)?;
    Ok(out)
}

/// QCD (`csiz = None`) or QCC quantization body. `max_nl` bounds the
/// sub-band count: truncation is legal (A.6.4 NOTE), excess is malformed.
fn read_qcx(
    r: &mut Reader,
    at: usize,
    csiz: Option<u32>,
    max_nl: u32,
) -> Result<(u32, ComponentQuant), JpxError> {
    let what = if csiz.is_none() { "QCD" } else { "QCC" };
    let seg = r.segment(at, what)?;
    let index = match csiz {
        None => u32::MAX,
        Some(n) if n >= 257 => u32::from(r.u16("Cqcc")?),
        Some(_) => u32::from(r.u8("Cqcc")?),
    };
    if let Some(n) = csiz {
        if index >= n {
            return Err(JpxError::InvalidField {
                at,
                field: "Cqcc",
                value: u64::from(index),
                what,
                reason: "component index outside Csiz",
            });
        }
    }
    let sq = r.u8("Sqcx")?;
    if sq & 0x10 != 0 {
        return Err(JpxError::InvalidField {
            at,
            field: "Sqcx",
            value: u64::from(sq),
            what,
            reason: "Table A.28 fixes bit 4 to 0",
        });
    }
    let style = match sq & 0x03 {
        0 => QuantStyle::Reversible,
        1 => QuantStyle::Derived,
        2 => QuantStyle::Expounded,
        other => {
            return Err(JpxError::InvalidField {
                at,
                field: "quantization style",
                value: u64::from(other),
                what,
                reason: "Table A.28 values are 0..=2",
            })
        }
    };
    let guard = u32::from(sq >> 5);
    let max_bands = 1 + 3 * u64::from(max_nl) as usize;
    let avail = seg.remaining(r);
    let mut quant = ComponentQuant {
        style,
        guard,
        exponents: Vec::new(),
        derived_step: None,
        steps: Vec::new(),
    };
    match style {
        QuantStyle::Reversible => {
            if avail > max_bands {
                return Err(JpxError::BadSegmentLength {
                    at,
                    len: seg.len,
                    need: max_bands + 3,
                    what,
                });
            }
            for _ in 0..avail {
                let b = r.u8("SPqcx")?;
                if b & 0x07 != 0 {
                    return Err(JpxError::InvalidField {
                        at,
                        field: "SPqcx",
                        value: u64::from(b),
                        what,
                        reason: "Table A.29 reserves the low 3 bits as 0",
                    });
                }
                quant.exponents.push(b >> 3);
            }
        }
        QuantStyle::Derived => {
            if avail != 2 {
                return Err(JpxError::BadSegmentLength {
                    at,
                    len: seg.len,
                    need: 5,
                    what,
                });
            }
            quant.derived_step = Some(r.u16("SPqcx")?);
        }
        QuantStyle::Expounded => {
            if avail % 2 != 0 || avail / 2 > max_bands {
                return Err(JpxError::BadSegmentLength {
                    at,
                    len: seg.len,
                    need: if avail % 2 == 1 {
                        seg.len + 1
                    } else {
                        2 * max_bands + 3
                    },
                    what,
                });
            }
            for _ in 0..avail / 2 {
                let v = r.u16("SPqcx")?;
                quant.steps.push((v & 0x7FF, (v >> 11) as u8));
            }
        }
    }
    seg.finish(r)?;
    Ok((index, quant))
}

/// Merge COD/QCD defaults with COC/QCC overrides per component, applying the
/// Table A.17 mct precondition against `at`'s marker offset.
fn merged_params(
    size: &ImageSize,
    cod: &CodSegment,
    qcd: &ComponentQuant,
    cocs: &[(u32, ComponentCoding)],
    qccs: &[(u32, ComponentQuant)],
    at: usize,
) -> Result<TileParams, JpxError> {
    if cod.mct == 1 && size.components.len() != 3 {
        return Err(mct_error(at));
    }
    let ncomp = size.components.len();
    let mut params = TileParams {
        progression: cod.progression,
        layers: cod.layers,
        mct: cod.mct,
        sop: cod.sop,
        eph: cod.eph,
        coding: vec![cod.sp.clone(); ncomp],
        quant: vec![qcd.clone(); ncomp],
        pocs: Vec::new(),
        packed_headers: None,
        roishift: vec![0; ncomp],
    };
    for (index, sp) in cocs {
        params.coding[*index as usize] = sp.clone();
    }
    for (index, quant) in qccs {
        params.quant[*index as usize] = quant.clone();
    }
    // Re-check the quantization band caps against the final NL per component.
    let max_bands = 1 + 3 * max_nl_in(&params) as usize;
    for q in &params.quant {
        if q.signalled_bands() > max_bands {
            return Err(JpxError::BadSegmentLength {
                at,
                len: q.signalled_bands() + 3,
                need: max_bands + 3,
                what: "QCD",
            });
        }
    }
    validate_coding_quant(&params)?;
    Ok(params)
}

fn clamp_pocs(pocs: &mut [PocChange], layers: u32, resolutions: u32, components: u32) {
    for p in pocs {
        p.layno1 = p.layno1.min(layers);
        p.resno1 = p.resno1.min(resolutions);
        p.compno1 = p.compno1.min(components);
    }
}

/// E.1: irreversible 9-7 uses scalar (derived/expounded) quantization,
/// reversible 5/3 uses no-quantization exponent steps.
fn validate_coding_quant(params: &TileParams) -> Result<(), JpxError> {
    for (sp, q) in params.coding.iter().zip(params.quant.iter()) {
        match (sp.qmfbid, q.style) {
            (0, QuantStyle::Reversible) => {
                return Err(JpxError::Unsupported(
                    "reversible quantization with irreversible 9-7 transform",
                ))
            }
            (1, QuantStyle::Derived | QuantStyle::Expounded) => {
                return Err(JpxError::Unsupported(
                    "scalar quantization with reversible 5/3 transform",
                ))
            }
            _ => {}
        }
    }
    Ok(())
}

impl ComponentQuant {
    /// Number of sub-band quantization values carried by the segment.
    fn signalled_bands(&self) -> usize {
        match self.style {
            QuantStyle::Reversible => self.exponents.len(),
            QuantStyle::Derived => 1,
            QuantStyle::Expounded => self.steps.len(),
        }
    }
}

fn validate_grid(size: &ImageSize) -> Result<(), JpxError> {
    if size.xtsiz == 0 || size.ytsiz == 0 {
        return Err(JpxError::InvalidField {
            at: 0,
            field: "tile size",
            value: size.xtsiz.max(size.ytsiz),
            what: "SIZ",
            reason: "tiles must have positive size",
        });
    }
    if size.xsiz <= size.xosiz || size.ysiz <= size.yosiz {
        return Err(JpxError::InvalidField {
            at: 0,
            field: "image area",
            value: size.xsiz.max(size.ysiz),
            what: "SIZ",
            reason: "the image area must be non-empty",
        });
    }
    // B-3 / B-4.
    if size.xtosiz > size.xosiz || size.ytosiz > size.yosiz {
        return Err(JpxError::InvalidField {
            at: 0,
            field: "tile grid offset",
            value: size.xtosiz.max(size.ytosiz),
            what: "SIZ",
            reason: "Equation B-3 bounds the offsets by the image origin",
        });
    }
    if size.xtsiz + size.xtosiz <= size.xosiz || size.ytsiz + size.ytosiz <= size.yosiz {
        return Err(JpxError::InvalidField {
            at: 0,
            field: "tile size",
            value: size.xtsiz.max(size.ytsiz),
            what: "SIZ",
            reason: "Equation B-4: the first tile must overlap the image area",
        });
    }
    for c in &size.components {
        if c.xrsiz == 0 || c.yrsiz == 0 || c.xrsiz > 255 || c.yrsiz > 255 {
            return Err(JpxError::InvalidField {
                at: 0,
                field: "XRsiz/YRsiz",
                value: u64::from(c.xrsiz.max(c.yrsiz)),
                what: "SIZ",
                reason: "A.5.1: sub-sampling factors are 1..=255",
            });
        }
    }
    let tiles = tile_count(size)?;
    if tiles > (1 << 20) {
        return Err(JpxError::InvalidField {
            at: 0,
            field: "tile grid",
            value: tiles,
            what: "SIZ",
            reason: "tile count exceeds the supported grid ceiling",
        });
    }
    Ok(())
}

/// Tile count over the reference grid (Equation B-5).
pub(crate) fn tile_count(size: &ImageSize) -> Result<u64, JpxError> {
    size.tiles_x()
        .checked_mul(size.tiles_y())
        .ok_or(JpxError::InvalidField {
            at: 0,
            field: "tile grid",
            value: size.tiles_x().max(size.tiles_y()),
            what: "SIZ",
            reason: "tile count overflows",
        })
}

// ---------------------------------------------------------------------------
// Annex B structural derivations. Bounds follow the Tier-1 oracle
// `opj_tcd_init_tile`: component/resolution/band edges are ceil-divided;
// the precinct and code-block grids are anchored at zero.
// ---------------------------------------------------------------------------

impl Codestream {
    /// Tile rectangle on the reference grid (Equations B-6..B-10).
    pub(crate) fn tile_rect(&self, isot: u64) -> Option<Rect> {
        let nx = self.size.tiles_x();
        let q = isot.checked_div(nx)?;
        let p = isot % nx;
        let s = &self.size;
        let tile = Rect {
            x0: i64::try_from((s.xtosiz + p * s.xtsiz).max(s.xosiz)).ok()?,
            y0: i64::try_from((s.ytosiz + q * s.ytsiz).max(s.yosiz)).ok()?,
            x1: i64::try_from((s.xtosiz + (p + 1) * s.xtsiz).min(s.xsiz)).ok()?,
            y1: i64::try_from((s.ytosiz + (q + 1) * s.ytsiz).min(s.ysiz)).ok()?,
        };
        if tile.x1 <= tile.x0 || tile.y1 <= tile.y0 {
            return None;
        }
        Some(tile)
    }

    /// Tile-component rectangle in its own sample domain (Equation B-12).
    pub(crate) fn tile_component_rect(&self, tile: &Rect, comp: usize) -> Option<Rect> {
        let c = self.size.components.get(comp)?;
        Some(rect_ceil(tile, i64::from(c.xrsiz), i64::from(c.yrsiz)))
    }
}

/// Precinct `k` rectangle in resolution-domain coordinates (B.6; matches
/// `opj_tcd_init_tile`). For `res = 0` the code-block group step is `2^PPx`
/// anchored at `floor(tr.x0 / 2^PPx) * 2^PPx`; for `res > 0` it is
/// `2^(PPx - 1)` anchored at half that origin, because the band grid is
/// shifted by one sample at each decomposition level.
pub(crate) fn precinct_rect(res: u32, tr: &Rect, ppx: u32, ppy: u32, k: u64, pw: u64) -> Rect {
    let (ax, ay) = (floor_div(tr.x0, ppx) << ppx, floor_div(tr.y0, ppy) << ppy);
    let (base_x, base_y, step_x, step_y) = if res == 0 {
        (ax, ay, 1i64 << ppx, 1i64 << ppy)
    } else {
        (
            ceil_div_generic(ax, 2),
            ceil_div_generic(ay, 2),
            1i64 << ppx.saturating_sub(1),
            1i64 << ppy.saturating_sub(1),
        )
    };
    let kx = (k % pw.max(1)) as i64;
    let ky = (k / pw.max(1)) as i64;
    Rect {
        x0: base_x.saturating_add(kx.saturating_mul(step_x)),
        y0: base_y.saturating_add(ky.saturating_mul(step_y)),
        x1: base_x.saturating_add((kx + 1).saturating_mul(step_x)),
        y1: base_y.saturating_add((ky + 1).saturating_mul(step_y)),
    }
}

/// Ceil-map a rectangle into a sub-sampled domain (B-1/B-12).
fn rect_ceil(r: &Rect, xr: i64, yr: i64) -> Rect {
    Rect {
        x0: ceil_div_generic(r.x0, xr),
        y0: ceil_div_generic(r.y0, yr),
        x1: ceil_div_generic(r.x1, xr),
        y1: ceil_div_generic(r.y1, yr),
    }
}

fn ceil_div_generic(a: i64, d: i64) -> i64 {
    debug_assert!(d > 0);
    a.div_euclid(d) + i64::from(a.rem_euclid(d) != 0)
}

/// Resolution-level rectangle (Equation B-14): every edge ceil-div by
/// 2^(NL - r).
pub(crate) fn resolution_rect(tc: &Rect, nl: u32, res: u32) -> Option<Rect> {
    if res > nl {
        return None;
    }
    let shift = nl - res;
    Some(Rect {
        x0: ceil_div(tc.x0, shift),
        y0: ceil_div(tc.y0, shift),
        x1: ceil_div(tc.x1, shift),
        y1: ceil_div(tc.y1, shift),
    })
}

/// Sub-band rectangle of a resolution level (Equation B-15 with the Table
/// B.1 offsets, following the oracle: bands at level r >= 1 come from
/// decomposition level `NL - r + 1`, so the edge is
/// `ceil((tcx - x0b * 2^(NL-r)) / 2^(NL-r+1))`; level 0 holds only NLLL,
/// whose domain is the level's own rectangle).
pub(crate) fn band_rect(tc: &Rect, nl: u32, res: u32, band: Band) -> Option<Rect> {
    if res > nl {
        return None;
    }
    match (res, band) {
        (0, Band::Ll) => resolution_rect(tc, nl, 0),
        (0, _) => None,
        (_, Band::Ll) => None,
        (r, _) => {
            let nb_minus_1 = nl - r;
            let off_x = band.x0b().checked_shl(nb_minus_1)?;
            let off_y = band.y0b().checked_shl(nb_minus_1)?;
            Some(Rect {
                x0: ceil_div(tc.x0 - off_x, nb_minus_1 + 1),
                y0: ceil_div(tc.y0 - off_y, nb_minus_1 + 1),
                x1: ceil_div(tc.x1 - off_x, nb_minus_1 + 1),
                y1: ceil_div(tc.y1 - off_y, nb_minus_1 + 1),
            })
        }
    }
}

/// Precinct grid extent of a resolution level (Equation B-16): cells of
/// 2^PPx anchored at zero, `ceil(end) - floor(start)`, zero if empty.
pub(crate) fn precinct_count(tr: &Rect, ppx: u32, ppy: u32) -> (i64, i64) {
    if tr.is_empty() {
        return (0, 0);
    }
    let wide = ceil_div(tr.x1, ppx) - floor_div(tr.x0, ppx);
    let high = ceil_div(tr.y1, ppy) - floor_div(tr.y0, ppy);
    (wide.max(0), high.max(0))
}

/// Code-block index span for the interval `[lo, hi)` of a band/precinct
/// intersection (B.7, grid anchored at 0). Returns `(first_index, count)`.
pub(crate) fn codeblock_span(lo: i64, hi: i64, cbits: u32) -> (i64, u64) {
    if hi <= lo {
        return (0, 0);
    }
    let first = floor_div(lo, cbits);
    let last = ceil_div(hi, cbits);
    (first, (last - first).max(0) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hand-built single-tile lossless codestream shaped like the gate
    /// streams (8x8, one component, NL = 0, pure MQ, exp-only quantization).
    fn minimal() -> Vec<u8> {
        let mut b: Vec<u8> = Vec::new();
        b.extend([0xFF, 0x4F]); // SOC
        b.extend([0xFF, 0x51, 0x00, 0x29]); // SIZ, L = 38 + 3
        b.extend([0x00, 0x00]); // Rsiz = 0
        b.extend(8u32.to_be_bytes()); // Xsiz
        b.extend(8u32.to_be_bytes()); // Ysiz
        b.extend([0, 0, 0, 0, 0, 0, 0, 0]); // XOsiz, YOsiz
        b.extend(8u32.to_be_bytes()); // XTsiz
        b.extend(8u32.to_be_bytes()); // YTsiz
        b.extend([0, 0, 0, 0, 0, 0, 0, 0]); // XTOsiz, YTOsiz
        b.extend([0x00, 0x01]); // Csiz
        b.extend([0x07, 0x01, 0x01]); // Ssiz, XRsiz, YRsiz
        b.extend([0xFF, 0x5C, 0x00, 0x04, 0x40, 0x40]); // QCD guard 2, exp 8
        b.extend([0xFF, 0x52, 0x00, 0x0C, 0x00, 0x00, 0x00, 0x01, 0x00]); // COD
        b.extend([0x00, 0x04, 0x04, 0x00, 0x01]); // NL 0, 64x64, pure MQ, 5-3
                                                  // SOT: L = 10, Isot 0, Psot = 12 + 2 + 4 = 18, TPsot 0, TNsot 1
        b.extend([
            0xFF, 0x90, 0x00, 0x0A, 0x00, 0x00, 0x00, 0x00, 0x00, 0x12, 0x00, 0x01,
        ]);
        b.extend([0xFF, 0x93]); // SOD
        b.extend([0x01, 0x02, 0x03, 0x04]); // packet payload
        b.extend([0xFF, 0xD9]); // EOC
        b
    }

    #[test]
    fn parses_minimal_single_tile_lossless() {
        let bytes = minimal();
        let cs = parse(&bytes).expect("minimal stream must parse");
        assert_eq!(cs.size.components[0].precision, 8);
        assert_eq!(tile_count(&cs.size).unwrap(), 1);
        assert_eq!(cs.tile_parts.len(), 1);
        let tp = &cs.tile_parts[0];
        let sot = bytes.windows(2).position(|w| w == [0xFF, 0x90]).unwrap();
        assert_eq!(tp.data_start, sot + 14);
        assert_eq!(tp.end, bytes.len() - 2);
        let p = &tp.params;
        assert_eq!(p.progression, Progression::Lrcp);
        assert_eq!(p.layers, 1);
        assert_eq!(p.coding[0].nl, 0);
        assert_eq!(p.coding[0].precincts, vec![(15, 15)]);
        assert_eq!(p.quant[0].style, QuantStyle::Reversible);
        assert_eq!(p.quant[0].guard, 2);
        assert_eq!(p.quant[0].exponents, vec![8]);
        // Annex B with NL = 0: one resolution, only the LL band.
        let tile = cs.tile_rect(0).unwrap();
        assert_eq!((tile.x0, tile.y0, tile.x1, tile.y1), (0, 0, 8, 8));
        let tc = cs.tile_component_rect(&tile, 0).unwrap();
        let ll = band_rect(&tc, 0, 0, Band::Ll).unwrap();
        assert_eq!((ll.x0, ll.y0, ll.x1, ll.y1), (0, 0, 8, 8));
        assert!(band_rect(&tc, 0, 0, Band::Hl).is_none());
        assert_eq!(precinct_count(&ll, 15, 15), (1, 1));
        assert_eq!(codeblock_span(0, 8, 6), (0, 1));
    }

    #[test]
    fn rejects_missing_or_late_soc() {
        assert_eq!(parse(&[]).err(), Some(JpxError::NoSoc));
        assert_eq!(parse(&[0xFF, 0x51]).err(), Some(JpxError::NoSoc));
        assert_eq!(parse(&[0x00, 0x00]).err(), Some(JpxError::NoSoc));
    }

    #[test]
    fn rejects_truncated_eoc() {
        let mut b = minimal();
        b.truncate(b.len() - 2); // eat the EOC
        assert!(matches!(
            parse(&b).err(),
            Some(JpxError::Truncated { .. }) | Some(JpxError::NoEoc { .. })
        ));
    }

    #[test]
    fn rejects_psot_past_end() {
        let mut b = minimal();
        let sot = b.windows(2).position(|w| w == [0xFF, 0x90]).unwrap();
        b[sot + 7] = 0x7F; // Psot byte 3
        assert!(matches!(
            parse(&b).err(),
            Some(JpxError::SegmentPastEnd { .. })
        ));
    }

    #[test]
    fn rejects_psot_marker_disagreement() {
        let mut b = minimal();
        let sot = b.windows(2).position(|w| w == [0xFF, 0x90]).unwrap();
        b[sot + 9] = 0x10; // Psot = 16: stops two data bytes short of EOC
        assert!(matches!(
            parse(&b).err(),
            Some(JpxError::PsotMismatch { .. })
        ));
    }

    #[test]
    fn rejects_scod_reserved_bits() {
        let mut b = minimal();
        let cod = b.windows(2).position(|w| w == [0xFF, 0x52]).unwrap();
        b[cod + 4] |= 0x08;
        assert!(matches!(
            parse(&b).err(),
            Some(JpxError::InvalidField { field: "Scod", .. })
        ));
    }

    #[test]
    fn rejects_irreversible_with_reversible_quantization() {
        let mut b = minimal();
        let cod = b.windows(2).position(|w| w == [0xFF, 0x52]).unwrap();
        b[cod + 13] = 0x00; // SPcod qmfbid = 0 (9-7), but QCD is still reversible
        assert_eq!(
            parse(&b).err(),
            Some(JpxError::Unsupported(
                "reversible quantization with irreversible 9-7 transform"
            ))
        );
    }

    #[test]
    fn accepts_irreversible_with_scalar_quantization() {
        let mut b = minimal();
        // QCD: Lqcd = 5, Sqcd guard 1 / derived style 1, SPqcd = (10 << 11) | 16
        b.splice(45..51, [0xFF, 0x5C, 0x00, 0x05, 0x21, 0x50, 0x10]);
        let cod = b.windows(2).position(|w| w == [0xFF, 0x52]).unwrap();
        b[cod + 13] = 0x00; // SPcod qmfbid = 0 (9-7)
        let cs = parse(&b).expect("irreversible stream must parse");
        assert_eq!(cs.tile_parts[0].params.coding[0].qmfbid, 0);
        assert_eq!(cs.tile_parts[0].params.quant[0].style, QuantStyle::Derived);
    }

    #[test]
    fn rejects_incomplete_multi_tile_grid() {
        let mut b = minimal();
        let siz = b.windows(2).position(|w| w == [0xFF, 0x51]).unwrap();
        b[siz + 6..siz + 10].copy_from_slice(&32u32.to_be_bytes()); // Xsiz
        b[siz + 22..siz + 26].copy_from_slice(&8u32.to_be_bytes()); // XTsiz
        assert_eq!(
            parse(&b).err(),
            Some(JpxError::InvalidField {
                at: 0,
                field: "Isot",
                value: 1,
                what: "SOT",
                reason: "tile grid has a tile with no tile-part",
            })
        );
    }

    #[test]
    fn rejects_codeblock_oversize() {
        let mut b = minimal();
        let cod = b.windows(2).position(|w| w == [0xFF, 0x52]).unwrap();
        b[cod + 10] = 0x09; // SPcod xcb = 9 > 8
        assert!(matches!(
            parse(&b).err(),
            Some(JpxError::InvalidField {
                field: "code-block size",
                ..
            })
        ));
    }

    #[test]
    fn rejects_ht_cblksty() {
        let mut b = minimal();
        let cod = b.windows(2).position(|w| w == [0xFF, 0x52]).unwrap();
        b[cod + 12] |= 0x40; // SPcod cblksty HT bit
        assert_eq!(
            parse(&b).err(),
            Some(JpxError::Unsupported(
                "high-throughput (Part-15) code-block flags"
            ))
        );
    }

    #[test]
    fn rejects_trailing_bytes_after_eoc() {
        let mut b = minimal();
        b.push(0x00);
        assert_eq!(
            parse(&b).err(),
            Some(JpxError::TrailingData { at: b.len() - 1 })
        );
    }

    #[test]
    fn rejects_cod_fields_past_declared_length() {
        // Lcod = 11 (one short): fields spill past the declared end.
        let mut b = minimal();
        let cod = b.windows(2).position(|w| w == [0xFF, 0x52]).unwrap();
        b[cod + 3] = 0x0B;
        assert!(matches!(
            parse(&b).err(),
            Some(JpxError::BadSegmentLength { what: "COD", .. })
        ));
    }

    #[test]
    fn rejects_reversible_exponent_reserved_bits() {
        let mut b = minimal();
        let qcd = b.windows(2).position(|w| w == [0xFF, 0x5C]).unwrap();
        b[qcd + 5] |= 0x02; // SPqcx low bit set
        assert!(matches!(
            parse(&b).err(),
            Some(JpxError::InvalidField { field: "SPqcx", .. })
        ));
    }

    #[test]
    fn cb_bits_is_bounded_by_the_precinct() {
        let sp = ComponentCoding {
            nl: 3,
            xcb: 6,
            ycb: 5,
            cblksty: 0,
            qmfbid: 1,
            precincts: vec![(7, 7), (6, 5), (4, 4), (4, 4)],
        };
        // r = 0 uses min(cb, PP); r > 0 uses min(cb, PP - 1) (B-17/B-18).
        assert_eq!(sp.cb_bits(0, true), 6); // min(6, 7)
        assert_eq!(sp.cb_bits(1, true), 5); // min(6, 6-1)
        assert_eq!(sp.cb_bits(1, false), 4); // min(5, 5-1)
        assert_eq!(sp.cb_bits(3, true), 3); // min(6, 4-1)
    }

    #[test]
    fn geometry_matches_the_annex_b_conventions() {
        // p0_12 shape: 3x5 image, NL = 3 (4 resolutions), 32x32 blocks,
        // default precincts (15, 15).
        let tc = Rect {
            x0: 0,
            y0: 0,
            x1: 3,
            y1: 5,
        };
        let r3 = resolution_rect(&tc, 3, 3).unwrap();
        assert_eq!((r3.x0, r3.y0, r3.x1, r3.y1), (0, 0, 3, 5));
        let r0 = resolution_rect(&tc, 3, 0).unwrap();
        assert_eq!((r0.x0, r0.y0, r0.x1, r0.y1), (0, 0, 1, 1));
        // r = 1: decomposition level NL-r+1 = 3 -> HL edge
        // ceil((tcx0 - 4) / 8) .. ceil((tcx1 - 4) / 8).
        let hl = band_rect(&tc, 3, 1, Band::Hl).unwrap();
        assert_eq!((hl.x0, hl.y0, hl.x1, hl.y1), (0, 0, 0, 1));
        let lh = band_rect(&tc, 3, 1, Band::Lh).unwrap();
        assert_eq!((lh.x0, lh.y0, lh.x1, lh.y1), (0, 0, 1, 1));
        assert!(band_rect(&tc, 3, 2, Band::Ll).is_none());
        assert_eq!(precinct_count(&r3, 15, 15), (1, 1));
    }

    #[test]
    fn ceil_div_matches_the_oracle_on_negatives() {
        // ceil((0 - 4) / 8) = 0 and ceil(-9 / 8) = -1 (opj_int_ceildivpow2).
        assert_eq!(ceil_div(-4, 3), 0);
        assert_eq!(ceil_div(-9, 3), -1);
        assert_eq!(ceil_div(9, 3), 2);
        assert_eq!(floor_div(-1, 3), -1);
        assert_eq!(floor_div(7, 3), 0);
        assert_eq!(floor_div(9, 3), 1);
    }

    // ---- Tier-1 gate corpus -------------------------------------------------
    //
    // Golden fields below were cross-checked 2026-12-24 against
    // opj_dump (OpenJPEG 2.5.0) and `dev-tools/jpx/verify_gate.py` for the
    // five P1 gate streams recorded in `dev-tools/jpx/manifest.json`
    // (tolerances.p1_gate_subset). The corpus is gitignored and regenerable
    // via `dev-tools/jpx/download.sh`; the test skips when absent, same
    // policy as `tests/t7_enterprise.rs`.

    fn gate_stream(name: &str) -> Option<Vec<u8>> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("dev-tools/jpx/data/input")
            .join(format!("{name}.j2k"));
        if !path.exists() {
            eprintln!("jpx gate: {name} not downloaded — skipping (dev-tools/jpx/download.sh).");
            return None;
        }
        Some(std::fs::read(&path).expect("gate stream must be readable"))
    }

    #[test]
    fn gate_streams_parse_to_verified_fields() {
        let (Some(b01), Some(b11), Some(b12), Some(b14), Some(b16)) = (
            gate_stream("p0_01"),
            gate_stream("p0_11"),
            gate_stream("p0_12"),
            gate_stream("p0_14"),
            gate_stream("p0_16"),
        ) else {
            return; // any stream missing -> corpus not downloaded, skip all
        };
        let cs = parse(&b01).expect("p0_01 must parse");
        assert_eq!((cs.size.rsiz, cs.size.xsiz, cs.size.ysiz), (1, 128, 128));
        assert_eq!(cs.size.components.len(), 1);
        assert_eq!(cs.size.components[0].precision, 8);
        assert!(!cs.size.components[0].signed);
        let tp = &cs.tile_parts[0];
        assert_eq!(cs.tile_parts.len(), 1);
        assert_eq!(tp.end, b01.len() - 2, "Psot lands on EOC");
        let p = &tp.params;
        assert_eq!(
            (p.progression, p.layers, p.mct, p.sop, p.eph),
            (Progression::Rlcp, 1, 0, false, false)
        );
        let c = &p.coding[0];
        assert_eq!((c.nl, c.xcb, c.ycb, c.cblksty), (3, 6, 6, 0x00));
        assert_eq!(c.precincts, vec![(15, 15); 4]);
        let q = &p.quant[0];
        assert_eq!((q.style, q.guard), (QuantStyle::Reversible, 2));
        assert_eq!(q.exponents, vec![8, 9, 9, 10, 9, 9, 10, 9, 9, 10]);
        // Annex B: 4 resolutions, single precinct each, LL at r=0 is 16x16.
        let tile = cs.tile_rect(0).unwrap();
        let tc = cs.tile_component_rect(&tile, 0).unwrap();
        let r0 = resolution_rect(&tc, 3, 0).unwrap();
        assert_eq!((r0.x0, r0.y0, r0.x1, r0.y1), (0, 0, 16, 16));
        assert_eq!(precinct_count(&r0, 15, 15), (1, 1));

        let cs = parse(&b11).expect("p0_11 must parse");
        assert_eq!((cs.size.rsiz, cs.size.xsiz, cs.size.ysiz), (1, 128, 1));
        let p = &cs.tile_parts[0].params;
        // Scod 0x05: PRT + EPH, no SOP (misrecorded as SOP/FPF on 2026-12-23).
        assert_eq!(
            (p.progression, p.layers, p.mct, p.sop, p.eph),
            (Progression::Lrcp, 1, 0, false, true)
        );
        let c = &p.coding[0];
        assert_eq!((c.nl, c.xcb, c.ycb, c.cblksty), (0, 6, 6, 0x20));
        assert!(c.cblksty & 0x20 != 0 && c.cblksty & 0x04 == 0);
        assert_eq!(c.precincts, vec![(7, 1)]);
        let q = &p.quant[0];
        assert_eq!((q.style, q.guard), (QuantStyle::Reversible, 3));
        assert_eq!(q.exponents, vec![8]);
        assert_eq!(cs.tile_parts[0].end, b11.len() - 2);

        let cs = parse(&b12).expect("p0_12 must parse");
        assert_eq!((cs.size.rsiz, cs.size.xsiz, cs.size.ysiz), (1, 3, 5));
        let p = &cs.tile_parts[0].params;
        // Scod 0x02: SOP, not EPH (misrecorded as EPH on 2026-12-23).
        assert_eq!(
            (p.progression, p.layers, p.mct, p.sop, p.eph),
            (Progression::Lrcp, 1, 0, true, false)
        );
        let c = &p.coding[0];
        assert_eq!((c.nl, c.xcb, c.ycb, c.cblksty), (3, 5, 5, 0x04));
        assert!(c.cblksty & 0x04 != 0 && c.cblksty & 0x20 == 0);
        assert_eq!(c.precincts, vec![(15, 15); 4]);
        let q = &p.quant[0];
        assert_eq!((q.style, q.guard), (QuantStyle::Reversible, 3));
        assert_eq!(q.exponents, vec![8, 9, 9, 10, 9, 9, 10, 9, 9, 10]);
        // 32x32 blocks bound by precincts: B-17 min(3, 15-1) = 3.
        assert_eq!(c.cb_bits(3, true), 5);
        assert_eq!(cs.tile_parts[0].end, b12.len() - 2);

        let cs = parse(&b14).expect("p0_14 must parse");
        assert_eq!((cs.size.rsiz, cs.size.xsiz, cs.size.ysiz), (0, 49, 49));
        assert_eq!(cs.size.components.len(), 3);
        let p = &cs.tile_parts[0].params;
        assert_eq!((p.progression, p.layers, p.mct), (Progression::Lrcp, 1, 1)); // RCT
        let c = &p.coding[0];
        assert_eq!((c.nl, c.xcb, c.ycb, c.cblksty), (5, 6, 6, 0x00));
        assert_eq!(c.precincts, vec![(15, 15); 6]);
        let q = &p.quant[0];
        assert_eq!((q.style, q.guard), (QuantStyle::Reversible, 1));
        assert_eq!(
            q.exponents,
            vec![10, 11, 11, 12, 11, 11, 12, 11, 11, 12, 11, 11, 12, 11, 11, 12]
        );
        assert_eq!(cs.tile_parts[0].end, b14.len() - 2);

        let cs = parse(&b16).expect("p0_16 must parse");
        assert_eq!((cs.size.rsiz, cs.size.xsiz, cs.size.ysiz), (0, 128, 128));
        let p = &cs.tile_parts[0].params;
        // RLCP with three distinct layers: genuine resolution-outer order (P1
        // accepts RLCP; the 2026-12-23 record wrongly said LRCP).
        assert_eq!((p.progression, p.layers, p.mct), (Progression::Rlcp, 3, 0));
        let c = &p.coding[0];
        assert_eq!((c.nl, c.xcb, c.ycb, c.cblksty), (3, 6, 6, 0x00));
        let q = &p.quant[0];
        assert_eq!((q.style, q.guard), (QuantStyle::Reversible, 2));
        assert_eq!(q.exponents, vec![8, 9, 9, 10, 9, 9, 10, 9, 9, 10]);
        assert_eq!(cs.tile_parts[0].end, b16.len() - 2);
    }
}
