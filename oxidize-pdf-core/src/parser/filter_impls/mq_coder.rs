//! MQ Arithmetic Coder for JBIG2 decoding
//!
//! Implementation of the MQ coder as specified in ITU-T T.88 Section 7 (Arithmetic Coding).
//! This is the entropy decoder used by JBIG2 for context-dependent binary arithmetic coding.
//!
//! References:
//! - ITU-T T.88 (02/2000) Section 7: Arithmetic entropy coding procedure
//! - ITU-T T.88 Table E.1: Qe values and probability estimation state machine

use crate::parser::{ParseError, ParseResult};

/// QE probability estimation table entry per ITU-T T.88 Table E.1
///
/// Each entry contains:
/// - `qe`: Probability estimate for LPS (Less Probable Symbol)
/// - `nmps`: Next state index after MPS (More Probable Symbol) occurs
/// - `nlps`: Next state index after LPS occurs
/// - `switch_mps`: Whether to switch MPS sense after LPS
#[derive(Debug, Clone, Copy)]
struct QeEntry {
    qe: u16,
    nmps: u8,
    nlps: u8,
    switch_mps: bool,
}

/// Complete QE table with 47 states per ITU-T T.88 Table E.1
///
/// This table drives the probability adaptation in the MQ coder.
/// State 0 is the initial state with probability ~0.5 (0x5601/0xFFFF ≈ 0.336)
const QE_TABLE: [QeEntry; 47] = [
    QeEntry {
        qe: 0x5601,
        nmps: 1,
        nlps: 1,
        switch_mps: true,
    }, // 0
    QeEntry {
        qe: 0x3401,
        nmps: 2,
        nlps: 6,
        switch_mps: false,
    }, // 1
    QeEntry {
        qe: 0x1801,
        nmps: 3,
        nlps: 9,
        switch_mps: false,
    }, // 2
    QeEntry {
        qe: 0x0AC1,
        nmps: 4,
        nlps: 12,
        switch_mps: false,
    }, // 3
    QeEntry {
        qe: 0x0521,
        nmps: 5,
        nlps: 29,
        switch_mps: false,
    }, // 4
    QeEntry {
        qe: 0x0221,
        nmps: 38,
        nlps: 33,
        switch_mps: false,
    }, // 5
    QeEntry {
        qe: 0x5601,
        nmps: 7,
        nlps: 6,
        switch_mps: true,
    }, // 6
    QeEntry {
        qe: 0x5401,
        nmps: 8,
        nlps: 14,
        switch_mps: false,
    }, // 7
    QeEntry {
        qe: 0x4801,
        nmps: 9,
        nlps: 14,
        switch_mps: false,
    }, // 8
    QeEntry {
        qe: 0x3801,
        nmps: 10,
        nlps: 14,
        switch_mps: false,
    }, // 9
    QeEntry {
        qe: 0x3001,
        nmps: 11,
        nlps: 17,
        switch_mps: false,
    }, // 10
    QeEntry {
        qe: 0x2401,
        nmps: 12,
        nlps: 18,
        switch_mps: false,
    }, // 11
    QeEntry {
        qe: 0x1C01,
        nmps: 13,
        nlps: 20,
        switch_mps: false,
    }, // 12
    QeEntry {
        qe: 0x1601,
        nmps: 29,
        nlps: 21,
        switch_mps: false,
    }, // 13
    QeEntry {
        qe: 0x5601,
        nmps: 15,
        nlps: 14,
        switch_mps: true,
    }, // 14
    QeEntry {
        qe: 0x5401,
        nmps: 16,
        nlps: 14,
        switch_mps: false,
    }, // 15
    QeEntry {
        qe: 0x5101,
        nmps: 17,
        nlps: 15,
        switch_mps: false,
    }, // 16
    QeEntry {
        qe: 0x4801,
        nmps: 18,
        nlps: 16,
        switch_mps: false,
    }, // 17
    QeEntry {
        qe: 0x3801,
        nmps: 19,
        nlps: 17,
        switch_mps: false,
    }, // 18
    QeEntry {
        qe: 0x3401,
        nmps: 20,
        nlps: 18,
        switch_mps: false,
    }, // 19
    QeEntry {
        qe: 0x3001,
        nmps: 21,
        nlps: 19,
        switch_mps: false,
    }, // 20
    QeEntry {
        qe: 0x2801,
        nmps: 22,
        nlps: 19,
        switch_mps: false,
    }, // 21
    QeEntry {
        qe: 0x2401,
        nmps: 23,
        nlps: 20,
        switch_mps: false,
    }, // 22
    QeEntry {
        qe: 0x2201,
        nmps: 24,
        nlps: 21,
        switch_mps: false,
    }, // 23
    QeEntry {
        qe: 0x1C01,
        nmps: 25,
        nlps: 22,
        switch_mps: false,
    }, // 24
    QeEntry {
        qe: 0x1801,
        nmps: 26,
        nlps: 23,
        switch_mps: false,
    }, // 25
    QeEntry {
        qe: 0x1601,
        nmps: 27,
        nlps: 24,
        switch_mps: false,
    }, // 26
    QeEntry {
        qe: 0x1401,
        nmps: 28,
        nlps: 25,
        switch_mps: false,
    }, // 27
    QeEntry {
        qe: 0x1201,
        nmps: 29,
        nlps: 26,
        switch_mps: false,
    }, // 28
    QeEntry {
        qe: 0x1101,
        nmps: 30,
        nlps: 27,
        switch_mps: false,
    }, // 29
    QeEntry {
        qe: 0x0AC1,
        nmps: 31,
        nlps: 28,
        switch_mps: false,
    }, // 30
    QeEntry {
        qe: 0x09C1,
        nmps: 32,
        nlps: 29,
        switch_mps: false,
    }, // 31
    QeEntry {
        qe: 0x08A1,
        nmps: 33,
        nlps: 30,
        switch_mps: false,
    }, // 32
    QeEntry {
        qe: 0x0521,
        nmps: 34,
        nlps: 31,
        switch_mps: false,
    }, // 33
    QeEntry {
        qe: 0x0441,
        nmps: 35,
        nlps: 32,
        switch_mps: false,
    }, // 34
    QeEntry {
        qe: 0x02A1,
        nmps: 36,
        nlps: 33,
        switch_mps: false,
    }, // 35
    QeEntry {
        qe: 0x0221,
        nmps: 37,
        nlps: 34,
        switch_mps: false,
    }, // 36
    QeEntry {
        qe: 0x0141,
        nmps: 38,
        nlps: 35,
        switch_mps: false,
    }, // 37
    QeEntry {
        qe: 0x0111,
        nmps: 39,
        nlps: 36,
        switch_mps: false,
    }, // 38
    QeEntry {
        qe: 0x0085,
        nmps: 40,
        nlps: 37,
        switch_mps: false,
    }, // 39
    QeEntry {
        qe: 0x0049,
        nmps: 41,
        nlps: 38,
        switch_mps: false,
    }, // 40
    QeEntry {
        qe: 0x0025,
        nmps: 42,
        nlps: 39,
        switch_mps: false,
    }, // 41
    QeEntry {
        qe: 0x0015,
        nmps: 43,
        nlps: 40,
        switch_mps: false,
    }, // 42
    QeEntry {
        qe: 0x0009,
        nmps: 44,
        nlps: 41,
        switch_mps: false,
    }, // 43
    QeEntry {
        qe: 0x0005,
        nmps: 45,
        nlps: 42,
        switch_mps: false,
    }, // 44
    QeEntry {
        qe: 0x0001,
        nmps: 45,
        nlps: 43,
        switch_mps: false,
    }, // 45
    QeEntry {
        qe: 0x5601,
        nmps: 46,
        nlps: 46,
        switch_mps: false,
    }, // 46
];

/// MQ decoder context state
///
/// Each context maintains its own probability state index and MPS value.
/// JBIG2 uses multiple contexts for different prediction scenarios.
#[derive(Debug, Clone, Copy)]
pub struct MQContext {
    /// Current state index into QE_TABLE (0-46)
    state_index: u8,
    /// More Probable Symbol value (0 or 1)
    mps: u8,
}

impl Default for MQContext {
    fn default() -> Self {
        Self::new()
    }
}

impl MQContext {
    /// Create a new context in initial state
    ///
    /// Per ITU-T T.88, contexts start at state 0 with MPS=0
    pub fn new() -> Self {
        Self {
            state_index: 0,
            mps: 0,
        }
    }

    /// Get the current QE probability value for this context
    #[inline]
    pub fn qe(&self) -> u16 {
        QE_TABLE[self.state_index as usize].qe
    }

    /// Get the MPS (More Probable Symbol) value
    #[inline]
    pub fn mps(&self) -> u8 {
        self.mps
    }

    /// Get the current state index
    #[inline]
    pub fn state_index(&self) -> u8 {
        self.state_index
    }

    /// Update context after MPS occurrence
    #[inline]
    pub fn update_mps(&mut self) {
        self.state_index = QE_TABLE[self.state_index as usize].nmps;
    }

    /// Update context after LPS occurrence
    #[inline]
    pub fn update_lps(&mut self) {
        let entry = &QE_TABLE[self.state_index as usize];
        if entry.switch_mps {
            self.mps ^= 1; // Toggle MPS
        }
        self.state_index = entry.nlps;
    }
}

/// MQ Arithmetic Decoder
///
/// Implements the MQ coder decoding procedure per ITU-T T.88 Section 7.
/// The decoder maintains:
/// - A register (interval width)
/// - C register (code value)
/// - CT counter (bits remaining in current byte)
#[derive(Debug)]
pub struct MQDecoder<'a> {
    /// Input data stream
    data: &'a [u8],
    /// Current byte position in data
    position: usize,
    /// A register - interval width (16-bit, kept in range [0x8000, 0x10000))
    a: u32,
    /// C register - code value (32-bit with 16-bit fraction)
    c: u32,
    /// CT - count of remaining bits in current byte (renormalization counter)
    ct: i32,
}

impl<'a> MQDecoder<'a> {
    /// Annex G initialization for a length-delimited arithmetic block.
    /// ITU FLUSH output ends in FF; an explicit FF AC marker is also accepted.
    /// Indeterminate segment framing must locate its marker before this call.
    pub(crate) fn new_strict(data: &'a [u8]) -> ParseResult<Self> {
        if !data.ends_with(&[0xff]) && !data.ends_with(&[0xff, 0xac]) {
            return Err(ParseError::StreamDecodeError(
                "JBIG2 arithmetic segment lacks its termination marker".into(),
            ));
        }
        if data
            .windows(2)
            .enumerate()
            .any(|(index, pair)| pair[0] == 0xff && pair[1] > 0x8f && index + 2 != data.len())
        {
            return Err(ParseError::StreamDecodeError(
                "JBIG2 arithmetic segment has an interior marker".into(),
            ));
        }
        Self::initialize(data)
    }
    /// T.88 E.2.9: the terminal marker overlaps the final coded bits. Here
    /// `position` points just after the 0xFF prefix, at its marker byte.
    pub(crate) fn ensure_terminated(&self) -> ParseResult<()> {
        let at_end = if self.data.ends_with(&[0xff, 0xac]) {
            self.position.checked_add(1) == Some(self.data.len())
        } else {
            self.data.ends_with(&[0xff]) && self.position == self.data.len()
        };
        if !at_end {
            return Err(ParseError::StreamDecodeError(
                "JBIG2 arithmetic block has unconsumed bytes".into(),
            ));
        }
        Ok(())
    }

    /// Create a new MQ decoder from input data
    ///
    /// Initializes the decoder per ITU-T T.88 INITDEC procedure:
    /// - Load first bytes into C register
    /// - Set A = 0x8000 (half interval)
    /// - Initialize CT counter
    pub fn new(data: &'a [u8]) -> ParseResult<Self> {
        if data.len() < 2 {
            return Err(ParseError::StreamDecodeError(
                "MQ decoder requires at least 2 bytes of data".to_string(),
            ));
        }

        Self::initialize(data)
    }

    fn initialize(data: &'a [u8]) -> ParseResult<Self> {
        let mut decoder = Self {
            data,
            position: 0,
            a: 0x8000,
            c: 0,
            ct: 0,
        };

        // Annex G software convention complements the first byte. BYTEIN
        // below likewise adds complemented input, unlike Annex E's C register.
        decoder.c = u32::from(data[0] ^ 0xff) << 16;
        decoder.position = 1;
        decoder.bytein();
        decoder.c <<= 7;
        decoder.ct -= 7;

        Ok(decoder)
    }

    /// BYTEIN procedure - load next byte into C register
    ///
    /// Distinguishes marker bytes (>0x8F) from coded bytes following 0xFF.
    fn bytein(&mut self) {
        if self.position >= self.data.len() {
            // End of data - use 0xFF padding per spec
            self.ct = 8;
            return;
        }

        let prev_byte = if self.position > 0 {
            self.data[self.position - 1]
        } else {
            0
        };

        if prev_byte == 0xFF {
            let current = self.data[self.position];
            if current > 0x8F {
                // Marker segment - don't consume
                self.ct = 8;
            } else {
                self.position += 1;
                // Annex G uses 32-bit modular register arithmetic. For coded
                // bytes 0x80..=0x8F, the complemented increment is negative.
                self.c = self
                    .c
                    .wrapping_add(0xFE00u32.wrapping_sub((current as u32) << 9));
                self.ct = 7;
            }
        } else {
            let byte = self.data[self.position];
            self.position += 1;
            self.c = self.c.wrapping_add(0xFF00 - ((byte as u32) << 8));
            self.ct = 8;
        }
    }

    /// RENORMD procedure - renormalize decoder
    ///
    /// Called when A register falls below 0x8000.
    /// Shifts A and C left until A >= 0x8000.
    #[inline]
    fn renormalize(&mut self) {
        while self.a < 0x8000 {
            if self.ct == 0 {
                self.bytein();
            }
            self.a <<= 1;
            self.c <<= 1;
            self.ct -= 1;
        }
    }

    /// Decode one bit using the given context
    ///
    /// Per ITU-T T.88 DECODE procedure:
    /// 1. Subtract Qe from A
    /// 2. If C < A (MPS path) or C >= A (LPS path)
    /// 3. Update context and renormalize if needed
    pub fn decode(&mut self, context: &mut MQContext) -> u8 {
        let qe = context.qe() as u32;

        // A = A - Qe
        self.a -= qe;

        // Check if C < A (code value in MPS region)
        let chigh = self.c >> 16;

        if chigh < self.a {
            // MPS case
            if self.a < 0x8000 {
                // Need renormalization - could be conditional exchange
                let d = self.mps_exchange(context, qe);
                self.renormalize();
                d
            } else {
                // Simple MPS - no exchange needed
                context.mps()
            }
        } else {
            // LPS case
            let d = self.lps_exchange(context, qe);
            self.renormalize();
            d
        }
    }

    /// MPS exchange procedure
    ///
    /// Called when A < 0x8000 in MPS region. May switch to LPS if A < Qe.
    #[inline]
    fn mps_exchange(&mut self, context: &mut MQContext, qe: u32) -> u8 {
        if self.a < qe {
            // Conditional exchange: LPS and MPS regions swapped
            let d = 1 - context.mps();
            context.update_lps();
            d
        } else {
            // Normal MPS
            let d = context.mps();
            context.update_mps();
            d
        }
    }

    /// LPS exchange procedure
    ///
    /// Called when C >= A (in LPS region). May switch to MPS if A < Qe.
    #[inline]
    fn lps_exchange(&mut self, context: &mut MQContext, qe: u32) -> u8 {
        // Remove interval from C
        // ITU-T T.88 invariant: chigh >= self.a when in LPS path, so this
        // subtraction should never underflow. Use saturating_sub for robustness
        // against malformed streams (avoids panic in debug builds).
        self.c = self.c.saturating_sub((self.a as u32) << 16);

        if self.a < qe {
            // Conditional exchange: actually in MPS region
            self.a = qe;
            let d = context.mps();
            context.update_mps();
            d
        } else {
            // Normal LPS
            self.a = qe;
            let d = 1 - context.mps();
            context.update_lps();
            d
        }
    }

    /// Decode a symbol ID using the Annex A.3 context tree.
    ///
    /// The caller supplies at least `2^codewidth` contexts. Width zero consumes
    /// no bits or contexts. Widths through 32 cover the returned `u32` domain;
    /// callers must budget context storage before allocating it.
    /// Invalid width or insufficient storage leaves decoder and contexts intact.
    pub fn decode_iaid(&mut self, contexts: &mut [MQContext], codewidth: u8) -> ParseResult<u32> {
        if codewidth > 32 {
            return Err(ParseError::StreamDecodeError(format!(
                "IAID codewidth {codewidth} exceeds maximum 32"
            )));
        }
        if codewidth == 0 {
            return Ok(0);
        }
        let count = 1u64 << codewidth;
        if (contexts.len() as u64) < count {
            return Err(ParseError::StreamDecodeError(format!(
                "IAID context storage too small: need {count}, got {}",
                contexts.len()
            )));
        }
        // The leading context-tree bit requires 33 bits at width 32.
        let mut prev = 1u64;
        for _ in 0..codewidth {
            let bit = self.decode(&mut contexts[prev as usize]);
            prev = (prev << 1) | u64::from(bit);
        }
        Ok((prev - count) as u32)
    }

    /// Get current position in data stream
    pub fn position(&self) -> usize {
        self.position
    }

    /// Get remaining bytes in data stream
    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.position)
    }
}

/// Compatibility Annex A integer decoder.
///
/// Returns `None` for OOB, insufficient context storage, or a value outside i32.
/// Use [`decode_integer_arith_checked`] to distinguish errors and preserve the
/// complete Annex A magnitude range. Contexts are retained between integers.
pub fn decode_integer_arith(
    decoder: &mut MQDecoder<'_>,
    contexts: &mut [MQContext],
) -> Option<i32> {
    decode_integer_arith_checked(decoder, contexts)
        .ok()
        .flatten()
        .and_then(|value| i32::try_from(value).ok())
}

/// Decode one Annex A integer with all six ranges and negative-zero OOB.
///
/// Requires at least 512 initialized contexts. Values use i64 because the last
/// range adds 4436 to an unsigned 32-bit magnitude before applying its sign.
pub fn decode_integer_arith_checked(
    decoder: &mut MQDecoder<'_>,
    contexts: &mut [MQContext],
) -> ParseResult<Option<i64>> {
    if contexts.len() < 512 {
        return Err(ParseError::StreamDecodeError(
            "JBIG2 arithmetic integer requires 512 contexts".into(),
        ));
    }
    let mut previous = 1usize;
    let mut read = || {
        let bit = decoder.decode(&mut contexts[previous]);
        previous = if previous < 256 {
            (previous << 1) | usize::from(bit)
        } else {
            (((previous << 1) | usize::from(bit)) & 511) | 256
        };
        bit
    };
    let negative = read() != 0;
    let ranges = [(2, 0u64), (4, 4), (6, 20), (8, 84), (12, 340), (32, 4436)];
    let mut range = 0;
    while range < 5 && read() != 0 {
        range += 1;
    }
    let (bits, offset) = ranges[range];
    let mut magnitude = 0u64;
    for _ in 0..bits {
        magnitude = (magnitude << 1) | u64::from(read());
    }
    magnitude += offset;
    if negative && magnitude == 0 {
        return Ok(None);
    }
    let value = if negative {
        -(magnitude as i64)
    } else {
        magnitude as i64
    };
    Ok(Some(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    // ==================== Cycle 1.1: MQ Context State Machine ====================

    const ANNEX_A_VALUES: [Option<i64>; 37] = [
        Some(0),
        Some(1),
        Some(2),
        Some(3),
        Some(4),
        Some(19),
        Some(20),
        Some(83),
        Some(84),
        Some(339),
        Some(340),
        Some(4435),
        Some(4436),
        Some(65535),
        Some(2147483647),
        Some(-1),
        Some(-2),
        Some(-3),
        Some(-4),
        Some(-19),
        Some(-20),
        Some(-83),
        Some(-84),
        Some(-339),
        Some(-340),
        Some(-4435),
        Some(-4436),
        Some(-2147483648),
        None,
        Some(0),
        Some(4),
        Some(83),
        None,
        Some(2147483648),
        Some(4294967295),
        Some(4294971731),
        Some(-4294971731),
    ];
    const ANNEX_A_STREAM: &[u8] =
        include_bytes!("../../../tests/fixtures/issue882/annex-a-integers.bin");

    #[test]
    fn annex_a_public_integer_decoder_matches_independent_ranges_and_oob() {
        let mut decoder = MQDecoder::new(ANNEX_A_STREAM).unwrap();
        let mut contexts = [MQContext::new(); 512];
        for expected in ANNEX_A_VALUES {
            let expected = expected.and_then(|value| i32::try_from(value).ok());
            assert_eq!(decode_integer_arith(&mut decoder, &mut contexts), expected);
        }
    }

    #[test]
    fn annex_a_checked_integer_decoder_preserves_full_magnitude() {
        let mut decoder = MQDecoder::new_strict(ANNEX_A_STREAM).unwrap();
        let mut contexts = [MQContext::new(); 512];
        for expected in ANNEX_A_VALUES {
            let value = decode_integer_arith_checked(&mut decoder, &mut contexts).unwrap();
            assert_eq!(value, expected);
        }
        decoder.ensure_terminated().unwrap();
    }

    #[test]
    fn annex_a_short_context_storage_is_an_error_before_decoding() {
        let mut decoder = MQDecoder::new(ANNEX_A_STREAM).unwrap();
        let before = decoder.position;
        assert!(decode_integer_arith_checked(&mut decoder, &mut [MQContext::new(); 511]).is_err());
        assert_eq!(decoder.position, before);
        assert_eq!(decode_integer_arith(&mut decoder, &mut []), None);
    }

    // ITU-T T.88 (2018), H.2: one context, initial state 0 / MPS 0.
    const H2_CODE: [u8; 30] = [
        0x84, 0xc7, 0x3b, 0xfc, 0xe1, 0xa1, 0x43, 0x04, 0x02, 0x20, 0, 0, 0x41, 0x0d, 0xbb, 0x86,
        0xf4, 0x31, 0x7f, 0xff, 0x88, 0xff, 0x37, 0x47, 0x1a, 0xdb, 0x6a, 0xdf, 0xff, 0xac,
    ];
    const H2_DECISIONS: [u8; 32] = [
        0, 2, 0, 0x51, 0, 0, 0, 0xc0, 3, 0x52, 0x87, 0x2a, 0xaa, 0xaa, 0xaa, 0xaa, 0x82, 0xc0,
        0x20, 0, 0xfc, 0xd7, 0x9e, 0xf6, 0xbf, 0x7f, 0xed, 0x90, 0x4f, 0x46, 0xa3, 0xbf,
    ];

    fn h2_decisions(decoder: &mut MQDecoder<'_>) -> [u8; 32] {
        let mut context = MQContext::new();
        let mut output = [0; 32];
        for byte in &mut output {
            for _ in 0..8 {
                *byte = (*byte << 1) | decoder.decode(&mut context);
            }
        }
        output
    }

    #[test]
    fn annex_h2_public_decoder_matches_independent_decisions() {
        let mut decoder = MQDecoder::new(&H2_CODE).unwrap();
        assert_eq!(h2_decisions(&mut decoder), H2_DECISIONS);
    }

    #[test]
    fn annex_h2_strict_decoder_matches_independent_decisions() {
        let mut decoder = MQDecoder::new_strict(&H2_CODE).unwrap();
        assert_eq!(h2_decisions(&mut decoder), H2_DECISIONS);
        decoder.ensure_terminated().unwrap();
    }

    #[test]
    fn annex_h2_stuffed_bytes_are_discriminant() {
        // H.2 contains FF88 and FF37. Both successors are coded seven-bit
        // bytes; 88 also exercises the modular complemented-register path.
        assert!(H2_CODE.windows(2).any(|pair| pair == [0xff, 0x88]));
        assert!(H2_CODE.windows(2).any(|pair| pair == [0xff, 0x37]));

        let mut changed = H2_CODE;
        let stuffed = changed
            .windows(2)
            .position(|pair| pair == [0xff, 0x88])
            .unwrap();
        changed[stuffed + 1] = 0x08;
        let mut decoder = MQDecoder::new_strict(&changed).unwrap();
        assert_ne!(h2_decisions(&mut decoder), H2_DECISIONS);

        changed[stuffed + 1] = 0x90;
        assert!(MQDecoder::new_strict(&changed)
            .unwrap_err()
            .to_string()
            .contains("interior marker"));
    }

    #[test]
    fn finite_mq_flush_decodes_without_an_explicit_marker_byte() {
        // Unmodified output of the separately compiled ITU encoder's H.2 control.
        let flush = &H2_CODE[..29];
        let mut decoder = MQDecoder::new_strict(flush).unwrap();
        assert_eq!(h2_decisions(&mut decoder), H2_DECISIONS);
        decoder.ensure_terminated().unwrap();
        assert!(MQDecoder::new_strict(&flush[..28]).is_err());
        assert!(MQDecoder::new_strict(&[]).is_err());
    }

    #[test]
    fn annex_h2_byte_prefixes_cannot_reproduce_the_complete_block() {
        // The final AC byte is an optional explicit marker; the preceding FF
        // is the finite flush. Earlier byte prefixes are truncated blocks.
        for end in 0..H2_CODE.len() - 1 {
            let prefix = &H2_CODE[..end];
            if let Ok(mut decoder) = MQDecoder::new_strict(prefix) {
                let decisions = h2_decisions(&mut decoder);
                assert!(
                    decisions != H2_DECISIONS || decoder.ensure_terminated().is_err(),
                    "prefix length {end} reproduces the complete H.2 block"
                );
            }
        }
    }

    #[test]
    fn nonstandard_resynchronization_is_rejected_instead_of_scanning() {
        let flush = &H2_CODE[..29];
        let mut trailing = flush.to_vec();
        trailing.extend_from_slice(&[0, 0xff]);
        let mut decoder = MQDecoder::new_strict(&trailing).unwrap();
        assert_eq!(h2_decisions(&mut decoder), H2_DECISIONS);
        let error = decoder.ensure_terminated().unwrap_err();
        assert!(error
            .to_string()
            .contains("arithmetic block has unconsumed bytes"));
    }

    #[test]
    fn finite_mq_edges_match_external_itu_encoder() {
        let fixtures: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/issue882/mq-finite-edges.json"
        ))
        .unwrap();
        for case in fixtures["cases"].as_array().unwrap() {
            let name = case["name"].as_str().unwrap();
            let hex = case["encoded"].as_str().unwrap();
            let bytes: Vec<u8> = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect();
            for explicit in [false, true] {
                let mut input = bytes.clone();
                if explicit {
                    input.push(0xac);
                }
                let mut decoder = MQDecoder::new_strict(&input).unwrap();
                let mut contexts = [MQContext::new(); 16];
                for (index, event) in case["events"].as_array().unwrap().iter().enumerate() {
                    let cx = event[0].as_u64().unwrap() as usize;
                    let bit = event[1].as_u64().unwrap() as u8;
                    assert_eq!(
                        decoder.decode(&mut contexts[cx]),
                        bit,
                        "{name} decision {index}, explicit={explicit}"
                    );
                }
                decoder
                    .ensure_terminated()
                    .unwrap_or_else(|e| panic!("{name}, explicit={explicit}: {e}"));
            }
        }
    }

    #[test]
    fn all_mq_probability_states_match_external_itu_transitions() {
        let fixtures: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/issue882/mq-state-transitions.json"
        ))
        .unwrap();
        for case in fixtures["cases"].as_array().unwrap() {
            let state = case["state"].as_u64().unwrap() as u8;
            let mps = case["mps"].as_u64().unwrap() as u8;
            let hex = case["encoded"].as_str().unwrap();
            let bytes: Vec<u8> = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect();
            let mut decoder = MQDecoder::new_strict(&bytes).unwrap();
            let mut context = MQContext {
                state_index: state,
                mps,
            };
            for (index, bit) in case["bits"].as_str().unwrap().bytes().enumerate() {
                assert_eq!(
                    decoder.decode(&mut context),
                    bit - b'0',
                    "initial {state}/{mps}, decision {index}"
                );
                let expected = case["states"][index].as_u64().unwrap() as u8;
                assert_eq!(
                    (context.state_index(), context.mps()),
                    (expected & 127, expected >> 7),
                    "initial {state}/{mps}, transition {index}"
                );
            }
            decoder.ensure_terminated().unwrap();
        }
    }

    #[test]
    fn test_mq_context_initialization() {
        let ctx = MQContext::new();

        // Per ITU-T T.88, initial state is 0 with MPS=0
        assert_eq!(ctx.state_index(), 0);
        assert_eq!(ctx.mps(), 0);

        // State 0 has Qe = 0x5601 (per Table E.1)
        assert_eq!(ctx.qe(), 0x5601);
    }

    #[test]
    fn test_mq_context_default() {
        let ctx = MQContext::default();
        assert_eq!(ctx.state_index(), 0);
        assert_eq!(ctx.mps(), 0);
        assert_eq!(ctx.qe(), 0x5601);
    }

    #[test]
    fn test_qe_table_state_0() {
        // Verify state 0 matches ITU-T T.88 Table E.1
        let entry = &QE_TABLE[0];
        assert_eq!(entry.qe, 0x5601);
        assert_eq!(entry.nmps, 1);
        assert_eq!(entry.nlps, 1);
        assert!(entry.switch_mps);
    }

    #[test]
    fn test_qe_table_all_states_valid() {
        // All NMPS and NLPS indices must be valid
        for (i, entry) in QE_TABLE.iter().enumerate() {
            assert!(
                (entry.nmps as usize) < QE_TABLE.len(),
                "State {} has invalid NMPS {}",
                i,
                entry.nmps
            );
            assert!(
                (entry.nlps as usize) < QE_TABLE.len(),
                "State {} has invalid NLPS {}",
                i,
                entry.nlps
            );
            // QE values must be non-zero and <= 0x8000
            assert!(entry.qe > 0, "State {} has zero QE", i);
            assert!(entry.qe <= 0x8000, "State {} has QE > 0x8000", i);
        }
    }

    #[test]
    fn test_qe_table_switch_states() {
        // States with switch_mps=true per ITU-T T.88
        let switch_states = [0, 6, 14];
        for state in switch_states {
            assert!(
                QE_TABLE[state].switch_mps,
                "State {} should have switch_mps=true",
                state
            );
        }
    }

    #[test]
    fn test_context_update_mps() {
        let mut ctx = MQContext::new();
        assert_eq!(ctx.state_index(), 0);

        // After MPS in state 0, should go to state 1
        ctx.update_mps();
        assert_eq!(ctx.state_index(), 1);
        assert_eq!(ctx.mps(), 0); // MPS unchanged

        // After MPS in state 1, should go to state 2
        ctx.update_mps();
        assert_eq!(ctx.state_index(), 2);
    }

    #[test]
    fn test_context_update_lps_with_switch() {
        let mut ctx = MQContext::new();
        assert_eq!(ctx.state_index(), 0);
        assert_eq!(ctx.mps(), 0);

        // State 0 has switch_mps=true, NLPS=1
        ctx.update_lps();
        assert_eq!(ctx.state_index(), 1);
        assert_eq!(ctx.mps(), 1); // MPS switched!
    }

    #[test]
    fn test_context_update_lps_without_switch() {
        let mut ctx = MQContext::new();
        ctx.state_index = 1; // State 1 has switch_mps=false
        ctx.mps = 0;

        // State 1 NLPS=6, no switch
        ctx.update_lps();
        assert_eq!(ctx.state_index(), 6);
        assert_eq!(ctx.mps(), 0); // MPS unchanged
    }

    // ==================== Cycle 1.2: MQ Decoder Initialization ====================

    #[test]
    fn test_mq_decoder_creation() {
        let data = vec![0x00, 0x00, 0x00, 0x00];
        let decoder = MQDecoder::new(&data);
        assert!(decoder.is_ok());
    }

    #[test]
    fn test_mq_decoder_too_short() {
        let data = vec![0x00]; // Only 1 byte
        let result = MQDecoder::new(&data);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("at least 2 bytes"));
    }

    #[test]
    fn test_mq_decoder_initial_state() {
        let data = vec![0x00, 0x00, 0x00, 0x00, 0x00];
        let decoder = MQDecoder::new(&data).unwrap();

        // A should be initialized to 0x8000
        assert_eq!(decoder.a, 0x8000);
        // Position should have advanced
        assert!(decoder.position > 0);
    }

    // ==================== Cycle 1.3-1.6: MQ Decode Operations ====================

    #[test]
    fn test_mq_decode_simple() {
        // Simple test data - all zeros should decode predictably
        let data = vec![0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        let mut decoder = MQDecoder::new(&data).unwrap();
        let mut ctx = MQContext::new();

        // Decode should not panic
        let bit = decoder.decode(&mut ctx);
        assert!(bit == 0 || bit == 1);
    }

    #[test]
    fn test_mq_decode_multiple_bits() {
        let data = vec![0xFF, 0x00, 0xFF, 0x00, 0xFF, 0x00, 0xFF, 0x00];
        let mut decoder = MQDecoder::new(&data).unwrap();
        let mut ctx = MQContext::new();

        // Decode 16 bits - should not panic
        for _ in 0..16 {
            let _bit = decoder.decode(&mut ctx);
        }
    }

    #[test]
    fn test_mq_decode_context_evolution() {
        let data = vec![0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        let mut decoder = MQDecoder::new(&data).unwrap();
        let mut ctx = MQContext::new();

        let initial_state = ctx.state_index();

        // After decoding, state should have changed
        for _ in 0..5 {
            decoder.decode(&mut ctx);
        }

        // Context state should have evolved
        // (exact state depends on decoded values)
        assert!(ctx.state_index() != initial_state || ctx.mps() != 0);
    }

    #[test]
    fn annex_a_iaid_matches_independent_context_paths() {
        let cases: &[(u8, &[u8])] = &[
            (
                1,
                include_bytes!("../../../tests/fixtures/issue882/annex-a-iaid-1.bin"),
            ),
            (
                3,
                include_bytes!("../../../tests/fixtures/issue882/annex-a-iaid-3.bin"),
            ),
            (
                9,
                include_bytes!("../../../tests/fixtures/issue882/annex-a-iaid-9.bin"),
            ),
            (
                25,
                include_bytes!("../../../tests/fixtures/issue882/annex-a-iaid-25.bin"),
            ),
        ];
        for &(width, data) in cases {
            let maximum = (1u32 << width) - 1;
            let expected = [0, maximum, 1, maximum - 1, maximum / 3, 0, maximum, 1];
            let mut contexts = vec![MQContext::new(); 1 << width];
            let mut decoder = MQDecoder::new_strict(data).unwrap();
            for value in expected {
                assert_eq!(decoder.decode_iaid(&mut contexts, width).unwrap(), value);
            }
            decoder.ensure_terminated().unwrap();
        }
    }

    #[test]
    fn annex_a_iaid_rejects_short_storage_without_mutating_state() {
        let data = include_bytes!("../../../tests/fixtures/issue882/annex-a-iaid-3.bin");
        let mut decoder = MQDecoder::new_strict(data).unwrap();
        let mut contexts = [MQContext::new(); 7];
        let initial = format!("{contexts:?}");
        let registers = (decoder.a, decoder.c, decoder.ct, decoder.position);
        assert!(decoder.decode_iaid(&mut contexts, 3).is_err());
        assert_eq!(format!("{contexts:?}"), initial);
        assert_eq!(
            (decoder.a, decoder.c, decoder.ct, decoder.position),
            registers
        );
        assert_eq!(decoder.decode_iaid(&mut [], 0).unwrap(), 0);
        assert_eq!(
            (decoder.a, decoder.c, decoder.ct, decoder.position),
            registers
        );
    }

    #[test]
    fn test_mq_decode_iaid_basic() {
        let data = vec![0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        let mut decoder = MQDecoder::new(&data).unwrap();

        // IAID with 4-bit codewidth needs 16 contexts (2^4)
        let mut contexts = vec![MQContext::new(); 16];

        let value = decoder.decode_iaid(&mut contexts, 4).unwrap();
        assert!(value < 16); // Must be in valid range
    }

    #[test]
    fn test_mq_decode_iaid_codewidth_zero() {
        let data = vec![0x00; 8];
        let mut decoder = MQDecoder::new(&data).unwrap();
        let mut contexts = vec![MQContext::new(); 4];

        let value = decoder.decode_iaid(&mut contexts, 0).unwrap();
        assert_eq!(value, 0);
    }

    #[test]
    fn test_mq_decode_iaid_codewidth_too_large() {
        let data = vec![0x00; 8];
        let mut decoder = MQDecoder::new(&data).unwrap();
        let mut contexts = vec![MQContext::new(); 4];

        let result = decoder.decode_iaid(&mut contexts, 33);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("exceeds maximum"));
    }

    #[test]
    fn test_mq_decode_iaid_context_too_small() {
        let data = vec![0x00; 32];
        let mut decoder = MQDecoder::new(&data).unwrap();
        // codewidth=4 needs up to context index 15, but only 4 contexts provided
        let mut contexts = vec![MQContext::new(); 4];

        let result = decoder.decode_iaid(&mut contexts, 4);
        assert!(result.is_err());
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("context storage too small"));
    }

    #[test]
    fn test_mq_decoder_position_tracking() {
        let data = vec![0xFF, 0x00, 0xFF, 0x00, 0xFF, 0x00, 0xFF, 0x00, 0xFF, 0x00];
        let mut decoder = MQDecoder::new(&data).unwrap();
        let mut ctx = MQContext::new();

        let initial_remaining = decoder.remaining();

        // Decode many bits to consume data
        for _ in 0..32 {
            decoder.decode(&mut ctx);
        }

        // Position should have advanced
        assert!(decoder.remaining() < initial_remaining);
    }

    #[test]
    fn test_mq_byte_stuffing() {
        // Test 0xFF byte stuffing: 0xFF 0x00 should be treated specially
        let data = vec![0xFF, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00];
        let mut decoder = MQDecoder::new(&data).unwrap();
        let mut ctx = MQContext::new();

        // Should handle stuffing without panic
        for _ in 0..16 {
            decoder.decode(&mut ctx);
        }
    }

    #[test]
    fn test_qe_entry_debug() {
        let entry = QE_TABLE[0];
        let debug_str = format!("{:?}", entry);
        assert!(debug_str.contains("QeEntry"));
        // Debug prints decimal, 0x5601 = 22017
        assert!(debug_str.contains("22017") || debug_str.contains("qe:"));
    }

    #[test]
    fn test_mq_context_clone() {
        let ctx1 = MQContext::new();
        let ctx2 = ctx1;

        assert_eq!(ctx1.state_index(), ctx2.state_index());
        assert_eq!(ctx1.mps(), ctx2.mps());
    }

    #[test]
    fn test_mq_context_debug() {
        let ctx = MQContext::new();
        let debug_str = format!("{:?}", ctx);
        assert!(debug_str.contains("MQContext"));
        assert!(debug_str.contains("state_index: 0"));
    }

    // ==================== decode_integer_arith Tests ====================

    #[test]
    fn test_decode_integer_arith_returns_some() {
        let mut decoder = MQDecoder::new(ANNEX_A_STREAM).unwrap();
        let mut contexts = [MQContext::new(); 512];
        assert_eq!(decode_integer_arith(&mut decoder, &mut contexts), Some(0));
        assert_eq!(decode_integer_arith(&mut decoder, &mut contexts), Some(1));
    }

    #[test]
    fn test_decode_integer_arith_zero_is_not_none() {
        let mut decoder = MQDecoder::new(ANNEX_A_STREAM).unwrap();
        let mut contexts = [MQContext::new(); 512];
        for expected in &ANNEX_A_VALUES[..29] {
            assert_eq!(
                decode_integer_arith(&mut decoder, &mut contexts),
                expected.map(|v| v as i32)
            );
        }
        // The independent stream contains OOB followed immediately by positive zero.
        assert_eq!(ANNEX_A_VALUES[28], None);
        assert_eq!(decode_integer_arith(&mut decoder, &mut contexts), Some(0));
    }

    #[test]
    fn test_decode_integer_arith_multiple_calls_stable() {
        let mut decoder = MQDecoder::new(ANNEX_A_STREAM).unwrap();
        let mut contexts = [MQContext::new(); 512];
        for expected in &ANNEX_A_VALUES[..12] {
            assert_eq!(
                decode_integer_arith(&mut decoder, &mut contexts),
                expected.map(|v| v as i32)
            );
        }
    }

    #[test]
    fn test_lps_exchange_no_panic_on_malformed_data() {
        // Malformed data patterns that could trigger underflow in lps_exchange
        // if not using saturating_sub. The decoder must not panic.
        let patterns: &[&[u8]] = &[
            &[0x00; 32],
            &[0xFF; 32],
            &[
                0xFF, 0x00, 0xFF, 0x00, 0xFF, 0x00, 0xFF, 0x00, 0x00, 0x00, 0x00, 0x00,
            ],
            &[
                0x01, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x00,
            ],
        ];

        for (i, pattern) in patterns.iter().enumerate() {
            let mut decoder = MQDecoder::new(pattern).unwrap();
            let mut contexts = vec![MQContext::new(); 512];
            // Must not panic regardless of internal state
            for _ in 0..20 {
                let _ = decoder.decode(&mut contexts[0]);
            }
            // Verify decoder is still functional after stress
            let _ = decoder.decode(&mut contexts[i.min(511)]);
        }
    }
}
