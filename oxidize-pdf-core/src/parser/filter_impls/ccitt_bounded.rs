//! Strict CCITT scanlines with bounded output and width-limited scratch state.
use crate::parser::filter_impls::decode_budget::DecodeBudget;
use crate::parser::filter_impls::jbig2::LimitKind;
use crate::parser::objects::{PdfDictionary, PdfObject};
use crate::parser::{ParseError, ParseResult};
use fax::{maps, BitReader};

const MAX_INPUT: usize = 64 * 1024 * 1024;
const MAX_OUTPUT: usize = 256 * 1024 * 1024;
const MAX_DIMENSION: usize = 65_535;
const MAX_WORKING_BYTES: usize = 512 * 1024;

fn error(message: &str) -> ParseError {
    ParseError::StreamDecodeError(format!("CCITT: {message}"))
}

fn integer(params: Option<&PdfDictionary>, name: &str, default: i64) -> ParseResult<i64> {
    match params.and_then(|p| p.get(name)) {
        None => Ok(default),
        Some(PdfObject::Integer(value)) => Ok(*value),
        _ => Err(error(&format!("{name} must be an integer"))),
    }
}

fn boolean(params: Option<&PdfDictionary>, name: &str, default: bool) -> ParseResult<bool> {
    match params.and_then(|p| p.get(name)) {
        None => Ok(default),
        Some(PdfObject::Boolean(value)) => Ok(*value),
        _ => Err(error(&format!("{name} must be a boolean"))),
    }
}

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
}

impl BitReader for Bits<'_> {
    type Error = ParseError;

    fn peek(&self, count: u8) -> Option<u16> {
        if self.pos >= self.data.len() * 8 || count > 16 {
            return None;
        }
        // Table lookup may look beyond a short terminating code. Zero padding
        // is only lookahead: consume rejects any code whose actual bits are absent.
        let mut value = 0;
        for offset in 0..usize::from(count) {
            let p = self.pos + offset;
            value = (value << 1)
                | u16::from(self.data.get(p / 8).map_or(0, |b| (b >> (7 - p % 8)) & 1));
        }
        Some(value)
    }

    fn consume(&mut self, count: u8) -> ParseResult<()> {
        if self.pos + usize::from(count) > self.data.len() * 8 {
            return Err(error("truncated code"));
        }
        self.pos += usize::from(count);
        Ok(())
    }

    fn bits_to_byte_boundary(&self) -> u8 {
        ((8 - self.pos % 8) % 8) as u8
    }
}

impl Bits<'_> {
    fn bit(&mut self) -> ParseResult<u16> {
        let value = self.peek(1).ok_or_else(|| error("truncated bitstream"))?;
        self.consume(1)?;
        Ok(value)
    }

    fn eol(&mut self) -> ParseResult<()> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
        }
        if zeros < 11 {
            return Err(error("missing EOL"));
        }
        Ok(())
    }

    fn end_marker(&mut self, k: i64) -> bool {
        let saved = self.pos;
        let count = if k < 0 { 2 } else { 6 };
        for _ in 0..count {
            if self.eol().is_err() || (k > 0 && !matches!(self.bit(), Ok(1))) {
                self.pos = saved;
                return false;
            }
        }
        true
    }
}

fn run(reader: &mut Bits<'_>, black: bool, remaining: usize) -> ParseResult<usize> {
    let mut total = 0;
    loop {
        let code = if black {
            maps::black::decode(reader)
        } else {
            maps::white::decode(reader)
        }
        .ok_or_else(|| error("invalid or truncated run"))?;
        total += usize::from(code);
        if total > remaining {
            return Err(error(&format!(
                "run length {total} exceeds remaining Columns {remaining}"
            )));
        }
        if code < 64 {
            return Ok(total);
        }
    }
}

fn row_1d(reader: &mut Bits<'_>, row: &mut [u8], transitions: &mut Vec<u16>) -> ParseResult<()> {
    let mut position = 0;
    let mut black = false;
    while position < row.len() {
        let length = run(reader, black, row.len() - position)?;
        row[position..position + length].fill(u8::from(black));
        position += length;
        if position < row.len() {
            transitions.push(position as u16);
        }
        black = !black;
    }
    Ok(())
}

fn changes(
    transitions: &[u16],
    start: usize,
    initial: bool,
    black: bool,
    width: usize,
) -> (usize, usize) {
    let mut index = transitions.partition_point(|position| {
        usize::from(*position) < start || (!initial && usize::from(*position) == start)
    });
    // Even entries change white to black, odd entries black to white.
    if index % 2 != usize::from(black) {
        index += 1;
    }
    (
        transitions.get(index).map_or(width, |p| usize::from(*p)),
        transitions
            .get(index + 1)
            .map_or(width, |p| usize::from(*p)),
    )
}

fn row_2d(
    reader: &mut Bits<'_>,
    reference: &[u16],
    transitions: &mut Vec<u16>,
    row: &mut [u8],
) -> ParseResult<()> {
    let mut position = 0;
    let mut initial = true;
    let mut black = false;
    while position < row.len() {
        let (b1, b2) = changes(reference, position, initial, black, row.len());
        let mode =
            maps::mode::decode(reader).ok_or_else(|| error("invalid or truncated 2D mode"))?;
        match mode {
            maps::Mode::Pass => {
                if initial
                    && position == 0
                    && !black
                    && reference.get(0) == Some(&0)
                    && reference.get(1) == Some(&0)
                {
                    initial = false;
                    continue;
                }
                if b2 <= position {
                    return Err(error("non-advancing pass mode"));
                }
                row[position..b2].fill(u8::from(black));
                position = b2;
            }
            maps::Mode::Horizontal => {
                let first = run(reader, black, row.len() - position).map_err(|cause| {
                    error(&format!("horizontal first run at {position}: {cause}"))
                })?;
                let second =
                    run(reader, !black, row.len() - position - first).map_err(|cause| {
                        error(&format!("horizontal second run at {position}: {cause}"))
                    })?;
                // Zero-length runs are valid, including a 0+0 pair. The mode
                // and both run codes consume input bits, so this cannot spin
                // without advancing the bounded reader.
                row[position..position + first].fill(u8::from(black));
                row[position + first..position + first + second].fill(u8::from(!black));
                if position + first < row.len() {
                    transitions.push((position + first) as u16);
                }
                if position + first + second < row.len() {
                    transitions.push((position + first + second) as u16);
                }
                position += first + second;
            }
            maps::Mode::Vertical(offset) => {
                let end = b1 as i64 + i64::from(offset);
                if end < position as i64 || end > row.len() as i64 {
                    return Err(error("vertical transition outside row"));
                }
                row[position..end as usize].fill(u8::from(black));
                if (end as usize) < row.len() {
                    transitions.push(end as u16);
                }
                position = end as usize;
                black = !black;
            }
            _ => return Err(error("unexpected end marker or unsupported 2D extension")),
        }
        initial = false;
    }
    Ok(())
}

pub(crate) fn decode(
    data: &[u8],
    params: Option<&PdfDictionary>,
    max_bytes: usize,
) -> ParseResult<Vec<u8>> {
    decode_with_consumed(data, params, max_bytes).map(|(bytes, _)| bytes)
}

pub(crate) fn decode_with_budget(
    data: &[u8],
    params: Option<&PdfDictionary>,
    max_bytes: usize,
    budget: &mut DecodeBudget,
) -> ParseResult<Vec<u8>> {
    let max_bytes = max_bytes.min(budget.remaining(LimitKind::Output) as usize);
    let columns = integer(params, "Columns", 1728)?;
    let rows = integer(params, "Rows", 0)?;
    if columns <= 0 || rows < 0 {
        return Err(error("invalid image dimensions"));
    }
    let width = columns as usize;
    let stride = width.div_ceil(8);
    let rows_to_decode = if rows == 0 {
        (max_bytes / stride).min(MAX_DIMENSION)
    } else {
        (rows as usize).min(MAX_DIMENSION)
    };
    let output_bound = stride
        .checked_mul(rows_to_decode)
        .filter(|size| *size <= max_bytes.min(MAX_OUTPUT))
        .ok_or_else(|| error("decoded output exceeds byte limit"))?;
    let scratch = width
        .checked_mul(8)
        .and_then(|bytes| bytes.checked_add((width + 2).checked_mul(2)?))
        .ok_or_else(|| error("working buffer size overflow"))?;
    let allocation = scratch
        .checked_add(output_bound)
        .ok_or_else(|| error("working buffer size overflow"))?;
    budget.charge(allocation).map_err(ParseError::from)?;
    let work = data
        .len()
        .checked_mul(8)
        .and_then(|bits| bits.checked_add(width.checked_mul(rows_to_decode)?))
        .ok_or_else(|| error("work estimate overflow"))?;
    budget
        .reserve(&[(LimitKind::Work, work as u64)])
        .map_err(ParseError::from)?;
    let decoded = decode(data, params, max_bytes)?;
    budget
        .reserve(&[(LimitKind::Output, decoded.len() as u64)])
        .map_err(ParseError::from)?;
    Ok(decoded)
}

pub(super) fn decode_with_consumed(
    data: &[u8],
    params: Option<&PdfDictionary>,
    max_bytes: usize,
) -> ParseResult<(Vec<u8>, usize)> {
    if data.len() > MAX_INPUT {
        return Err(error("encoded input exceeds 64 MiB limit"));
    }
    let columns = integer(params, "Columns", 1728)?;
    let rows = integer(params, "Rows", 0)?;
    let k = integer(params, "K", 0)?;
    if columns <= 0 || columns > MAX_DIMENSION as i64 || rows < 0 || rows > MAX_DIMENSION as i64 {
        return Err(error(
            "dimensions outside supported range 1..65535 (Rows may be 0)",
        ));
    }
    let eob = boolean(params, "EndOfBlock", true)?;
    let eol = boolean(params, "EndOfLine", false)?;
    let align = boolean(params, "EncodedByteAlign", false)?;
    let black_is_one = boolean(params, "BlackIs1", false)?;
    if integer(params, "DamagedRowsBeforeError", 0)? != 0 {
        return Err(error(
            "damaged-row recovery is not supported by strict decoding",
        ));
    }
    if rows == 0 && !eob {
        return Err(error("Rows is required when EndOfBlock is false"));
    }
    let width = columns as usize;
    let stride = width.div_ceil(8);
    let limit = max_bytes.min(MAX_OUTPUT);
    if stride > limit || (!eob && stride * rows as usize > limit) {
        return Err(error("decoded output exceeds byte limit"));
    }
    // One byte row plus current and reference transition positions. Check and
    // reserve before use; the output limit does not account for this state.
    let transition_bytes = width
        .checked_add(2)
        .and_then(|entries| entries.checked_mul(std::mem::size_of::<u16>()))
        .and_then(|bytes| bytes.checked_mul(2))
        .ok_or_else(|| error("working buffer size overflow"))?;
    let scratch_bytes = width
        .checked_add(transition_bytes)
        .ok_or_else(|| error("working buffer size overflow"))?;
    if scratch_bytes > MAX_WORKING_BYTES {
        return Err(error("working buffers exceed the decoder limit"));
    }
    let mut row = Vec::new();
    row.try_reserve_exact(width)
        .map_err(|_| error("current row allocation failed"))?;
    row.resize(width, 0);
    let mut transitions = Vec::new();
    transitions
        .try_reserve_exact(width + 2)
        .map_err(|_| error("transition table allocation failed"))?;
    let mut reference_transitions = Vec::new();
    reference_transitions
        .try_reserve_exact(width + 2)
        .map_err(|_| error("reference transition allocation failed"))?;
    let mut output = Vec::new();
    let mut reader = Bits { data, pos: 0 };
    let mut count = 0;
    let mut consecutive_2d = 0i64;
    loop {
        if eob && reader.end_marker(k) {
            break;
        }
        if !eob && count == rows as usize {
            break;
        }
        if count >= MAX_DIMENSION || output.len() + stride > limit {
            return Err(error("decoded output or row count exceeds limit"));
        }
        if eol || k > 0 {
            reader.eol()?;
        } else if k == 0 {
            let saved = reader.pos;
            if reader.eol().is_err() {
                reader.pos = saved;
            }
        }
        let one_d = k == 0 || (k > 0 && reader.bit()? == 1);
        transitions.clear();
        if one_d {
            consecutive_2d = 0;
            row_1d(&mut reader, &mut row, &mut transitions)
                .map_err(|cause| error(&format!("row {count}: {cause}")))?;
        } else {
            if k > 0 {
                consecutive_2d += 1;
                if count == 0 || consecutive_2d >= k {
                    return Err(error("Group3 2D cadence violates K"));
                }
            }
            row_2d(
                &mut reader,
                &reference_transitions,
                &mut transitions,
                &mut row,
            )
            .map_err(|cause| error(&format!("row {count}: {cause}")))?;
        }
        if output.capacity() - output.len() < stride {
            let capacity = if eob {
                output
                    .capacity()
                    .saturating_mul(2)
                    .max(output.len() + stride)
                    .min(limit)
            } else {
                stride * rows as usize
            };
            output
                .try_reserve_exact(capacity - output.len())
                .map_err(|_| error("output allocation failed"))?;
        }
        for pixels in row.chunks(8) {
            let mut byte = 0;
            for (i, pixel) in pixels.iter().enumerate() {
                byte |= (if black_is_one { *pixel } else { 1 - *pixel }) << (7 - i);
            }
            output.push(byte);
        }
        count += 1;
        std::mem::swap(&mut reference_transitions, &mut transitions);
        if align {
            reader.consume(reader.bits_to_byte_boundary())?;
        }
    }
    if count == 0 {
        return Err(error("empty image"));
    }
    Ok((output, reader.pos.div_ceil(8)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fax::{
        decoder::{decode_g3, decode_g4, pels},
        encoder::Encoder,
        Color, VecWriter,
    };

    fn parameters(k: i64) -> PdfDictionary {
        let mut params = PdfDictionary::new();
        params.insert("K".into(), PdfObject::Integer(k));
        params.insert("Columns".into(), PdfObject::Integer(8));
        params.insert("Rows".into(), PdfObject::Integer(2));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        params
    }

    #[test]
    fn group4_decodes_two_white_rows_with_exact_bound() {
        assert_eq!(
            decode(&[0xc0], Some(&parameters(-1)), 2).unwrap(),
            [0xff; 2]
        );
        assert!(decode(&[0xc0], Some(&parameters(-1)), 1).is_err());
    }

    #[test]
    fn group4_preserves_initial_pass_after_zero_reference_runs() {
        // Pass, then horizontal 30 white + 3 black. The reference row's
        // leading duplicate changes are zero-length white/black runs.
        let mut reader = Bits {
            data: &[0x12, 0x07, 0x00],
            pos: 0,
        };
        let reference = [0, 0, 20, 24];
        let mut transitions = Vec::new();
        let mut row = [0; 33];
        row_2d(&mut reader, &reference, &mut transitions, &mut row).unwrap();
        assert!(row[..30].iter().all(|pixel| *pixel == 0));
        assert!(row[30..].iter().all(|pixel| *pixel == 1));
        assert_eq!(transitions, [30]);
    }

    #[test]
    fn group4_preserves_reference_edges_through_vertical_modes() {
        // Pass skips the duplicate zero edges, then V(0) follows the real
        // reference transitions at 20 and 24.
        let mut reader = Bits {
            data: &[0x1e],
            pos: 0,
        };
        let reference = [0, 0, 20, 24];
        let mut transitions = Vec::new();
        let mut row = [0; 33];
        row_2d(&mut reader, &reference, &mut transitions, &mut row).unwrap();
        assert!(row[..20].iter().all(|pixel| *pixel == 0));
        assert!(row[20..24].iter().all(|pixel| *pixel == 1));
        assert!(row[24..].iter().all(|pixel| *pixel == 0));
        assert_eq!(transitions, [20, 24]);
    }

    #[test]
    fn group4_matches_independent_encoder_and_decoder_for_row_patterns() {
        let manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/issue882/ccitt-t6-group4.json"
        ))
        .unwrap();
        let width = manifest["width"].as_u64().unwrap() as usize;
        for vector in manifest["vectors"].as_array().unwrap() {
            let name = vector["name"].as_str().unwrap();
            let rows: Vec<Vec<u8>> = vector["black_runs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|runs| {
                    let mut pixels = vec![0; width];
                    for run in runs.as_array().unwrap() {
                        let start = run[0].as_u64().unwrap() as usize;
                        let end = run[1].as_u64().unwrap() as usize;
                        assert!(start < end && end <= width, "invalid run in {name}");
                        pixels[start..end].fill(1);
                    }
                    pixels
                })
                .collect();
            let hex = vector["encoded_hex"].as_str().unwrap();
            let encoded: Vec<u8> = hex
                .as_bytes()
                .chunks_exact(2)
                .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                .collect();

            // Re-encode the source rows to prove the frozen bytes are reproducible.
            let mut encoder = Encoder::new(VecWriter::new());
            for source_row in &rows {
                encoder
                    .encode_line(
                        source_row.iter().map(|pixel| {
                            if *pixel == 1 {
                                Color::Black
                            } else {
                                Color::White
                            }
                        }),
                        width as u32,
                    )
                    .unwrap();
            }
            // `finish` appends the T.6 EOFB marker (clause 2.4.1.1).
            assert_eq!(
                encoder.finish().unwrap().finish(),
                encoded,
                "frozen bytes changed for {name}"
            );

            let mut reference_rows = Vec::new();
            assert!(
                decode_g4(
                    encoded.iter().copied(),
                    width as u32,
                    Some(rows.len() as u32),
                    |transitions| reference_rows.push(
                        pels(transitions, width as u32)
                            .map(|color| u8::from(color == Color::Black))
                            .collect::<Vec<_>>()
                    ),
                )
                .is_some(),
                "independent fax decoder rejected {name}"
            );
            assert_eq!(reference_rows, rows, "source round-trip failed for {name}");

            let mut params = parameters(-1);
            params.insert("Columns".into(), PdfObject::Integer(width as i64));
            params.insert("Rows".into(), PdfObject::Integer(0));
            params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
            params.insert("BlackIs1".into(), PdfObject::Boolean(true));
            let expected: Vec<u8> = rows
                .iter()
                .flat_map(|source_row| {
                    source_row.chunks(8).map(|chunk| {
                        chunk
                            .iter()
                            .enumerate()
                            .fold(0, |byte, (bit, pixel)| byte | (pixel << (7 - bit)))
                    })
                })
                .collect();
            assert_eq!(
                decode(&encoded, Some(&params), expected.len()).unwrap(),
                expected,
                "bounded decoder output mismatch for {name}"
            );
        }
    }

    #[test]
    fn group3_mixed_1d_2d_decodes_without_fallback() {
        let mut params = parameters(2);
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        assert_eq!(
            decode(&[0x00, 0x1c, 0xc0, 0x05], Some(&params), 2).unwrap(),
            [0xff; 2]
        );

        // The first row must be 1-D; a 2-D tag is malformed and is not retried as 1-D.
        assert!(decode(&[0x00, 0x08, 0x00], Some(&params), 2).is_err());
    }

    #[test]
    fn group3_1d_decodes_alternating_runs() {
        // EOL, white 3, black 2, white 3, and RTC.
        let data = [
            0x00, 0x18, 0xe0, 0x00, 0x40, 0x04, 0x00, 0x40, 0x04, 0x00, 0x40, 0x04,
        ];
        let mut params = parameters(0);
        params.insert("Rows".into(), PdfObject::Integer(0));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        assert_eq!(decode(&data, Some(&params), 1).unwrap(), [0x18]);

        let mut reference = Vec::new();
        assert!(decode_g3(data.into_iter(), |transitions| {
            reference.push(
                pels(transitions, 8)
                    .map(|color| u8::from(color == Color::Black))
                    .collect::<Vec<_>>(),
            );
        })
        .is_some());
        assert_eq!(reference, [vec![0, 0, 0, 1, 1, 0, 0, 0]]);
    }

    #[test]
    fn group3_accepts_variable_fill_before_eol() {
        let mut params = parameters(0);
        params.insert("Rows".into(), PdfObject::Integer(1));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        // 24 fill zeros, EOL, then white 3 / black 2 / white 3.
        assert_eq!(
            decode(&[0x00, 0x00, 0x00, 0xc7, 0x00], Some(&params), 1).unwrap(),
            [0x18]
        );
    }

    #[test]
    fn group3_honors_encoded_byte_alignment_between_rows() {
        let mut params = parameters(0);
        params.insert("Rows".into(), PdfObject::Integer(2));
        params.insert("EncodedByteAlign".into(), PdfObject::Boolean(true));
        assert_eq!(
            decode(&[0x98, 0x98], Some(&params), 2).unwrap(),
            [0xff, 0xff]
        );
    }

    #[test]
    fn group3_end_of_block_uses_six_eol_tag_words_for_mixed_mode() {
        let mut params = parameters(2);
        params.insert("Rows".into(), PdfObject::Integer(0));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
        assert_eq!(
            decode(
                &[0x00, 0x1c, 0xc0, 0x06, 0x00, 0x30, 0x01, 0x80, 0x0c, 0x00, 0x60, 0x03],
                Some(&params),
                1
            )
            .unwrap(),
            [0xff]
        );
    }

    #[test]
    fn group3_2d_decodes_vertical_shifts_from_1d_reference() {
        // First row is 1-D (white 3, black 2, white 3); the second is 2-D
        // with V(-1), V(-1), moving its black run one pixel left.
        let mut params = parameters(2);
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        assert_eq!(
            decode(&[0x00, 0x1c, 0x70, 0x00, 0x24, 0xa0], Some(&params), 2).unwrap(),
            [0x18, 0x30]
        );
    }

    #[test]
    fn group3_2d_cadence_and_run_lengths_are_checked() {
        let mut params = parameters(2);
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        assert!(decode(&[0x00, 0x1c], Some(&params), 2).is_err());
        assert!(decode(&[0x98], Some(&parameters(0)), 2).is_err());
    }
}
