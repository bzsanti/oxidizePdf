//! Strict CCITT scanlines with bounded output and width-limited scratch state.
use crate::parser::filter_impls::decode_budget::DecodeBudget;
use crate::parser::filter_impls::jbig2::LimitKind;
use crate::parser::objects::{PdfDictionary, PdfObject};
use crate::parser::{ParseError, ParseResult};
use fax::{maps, BitReader};

const MAX_INPUT: usize = 64 * 1024 * 1024;
const MAX_OUTPUT: usize = 256 * 1024 * 1024;
const MAX_COLUMNS: usize = u32::MAX as usize;
const MAX_ROWS: usize = u32::MAX as usize;
const MAX_WORKING_BYTES: usize = 4 * 1024 * 1024;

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

pub(super) fn scratch_bytes(width: usize) -> ParseResult<usize> {
    width
        .checked_add(2)
        .and_then(|entries| entries.checked_mul(2 * std::mem::size_of::<u32>()))
        .and_then(|tables| width.checked_add(tables))
        .ok_or_else(|| error("working buffer size overflow"))
}

fn scratch_with_recovery(width: usize, recovery: bool) -> ParseResult<usize> {
    scratch_bytes(width)?
        .checked_add(if recovery { width } else { 0 })
        .ok_or_else(|| error("working buffer size overflow"))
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

    fn zero_pad_to_byte(&mut self, message: &str) -> ParseResult<()> {
        while self.pos % 8 != 0 {
            if self.bit()? != 0 {
                return Err(error(message));
            }
        }
        Ok(())
    }

    fn skip_to_byte(&mut self) {
        self.pos = self.pos.div_ceil(8) * 8;
    }

    fn is_final_zero_fill(&self, start: usize) -> bool {
        let end = self.data.len() * 8;
        end.saturating_sub(start) <= 7
            && (start..end).all(|bit| self.data[bit / 8] & (1 << (7 - bit % 8)) == 0)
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

    fn next_is_eol(&mut self) -> bool {
        let saved = self.pos;
        let found = self.eol().is_ok();
        self.pos = saved;
        found
    }

    fn end_marker(&mut self, k: i64) -> bool {
        let saved = self.pos;
        if k < 0 {
            for _ in 0..2 {
                for _ in 0..11 {
                    if !matches!(self.bit(), Ok(0)) {
                        self.pos = saved;
                        return false;
                    }
                }
                if !matches!(self.bit(), Ok(1)) {
                    self.pos = saved;
                    return false;
                }
            }
            return true;
        }
        for word in 0..6 {
            // T.4 permits fill between the last data line and RTC, but RTC
            // itself is six consecutive EOL (or EOL+1) codewords.
            let eol = if word == 0 {
                self.eol().is_ok()
            } else {
                (0..11).all(|_| matches!(self.bit(), Ok(0))) && matches!(self.bit(), Ok(1))
            };
            if !eol || (k > 0 && !matches!(self.bit(), Ok(1))) {
                self.pos = saved;
                return false;
            }
        }
        true
    }
}

fn next_eol(
    data: &[u8],
    start: usize,
    byte_aligned: bool,
    end_of_block: bool,
    k: i64,
    mut budget: Option<&mut DecodeBudget>,
) -> ParseResult<Option<usize>> {
    let end = data.len() * 8;
    let mut zeros = 0usize;
    let mut run_start = start;
    for pos in start..end {
        if pos == start || pos % 8 == 0 {
            let bits_in_byte = (8 - pos % 8).min(end - pos);
            if let Some(budget) = budget.as_deref_mut() {
                budget
                    .reserve(&[(LimitKind::Work, bits_in_byte as u64)])
                    .map_err(ParseError::from)?;
            }
        }
        if data[pos / 8] & (1 << (7 - pos % 8)) == 0 {
            if zeros == 0 {
                run_start = pos;
            }
            zeros += 1;
        } else {
            if zeros >= 11 {
                let aligned = !byte_aligned || (pos + 1) % 8 == 0;
                let rtc = end_of_block
                    && !aligned
                    && Bits {
                        data,
                        pos: run_start,
                    }
                    .end_marker(k);
                if aligned || rtc {
                    return Ok(Some(run_start));
                }
            }
            zeros = 0;
        }
    }
    Ok(None)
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

fn row_1d(
    reader: &mut Bits<'_>,
    row: &mut [u8],
    transitions: &mut Vec<u32>,
    uncompressed: &mut UncompressedState,
) -> ParseResult<()> {
    let mut position = 0;
    let mut black = false;
    while position < row.len() {
        if reader.peek(12) == Some(0b000000001111) {
            reader.consume(12)?;
            uncompressed.active = true;
            if transitions.last() == Some(&(position as u32)) {
                transitions.pop();
            }
            black = position != 0 && !black;
            uncompressed_2d(
                reader,
                row,
                transitions,
                &mut position,
                &mut black,
                uncompressed,
            )?;
            continue;
        }
        let length = run(reader, black, row.len() - position)?;
        row[position..position + length].fill(u8::from(black));
        position += length;
        if position < row.len() {
            transitions.push(position as u32);
        }
        black = !black;
    }
    Ok(())
}

fn changes(
    transitions: &[u32],
    start: usize,
    initial: bool,
    black: bool,
    width: usize,
) -> (usize, usize) {
    let mut index = transitions.partition_point(|position| {
        (*position as usize) < start || (!initial && *position as usize == start)
    });
    // Even entries change white to black, odd entries black to white.
    if index % 2 != usize::from(black) {
        index += 1;
    }
    (
        transitions.get(index).map_or(width, |p| *p as usize),
        transitions.get(index + 1).map_or(width, |p| *p as usize),
    )
}

fn raw_pixel(
    row: &mut [u8],
    transitions: &mut Vec<u32>,
    position: &mut usize,
    black: &mut bool,
    next_black: bool,
) -> ParseResult<()> {
    if *position >= row.len() {
        return Err(error("uncompressed pixels exceed Columns"));
    }
    if *black != next_black {
        if transitions.len() >= row.len() + 2 {
            return Err(error("uncompressed transition table exceeds Columns"));
        }
        transitions.push(*position as u32);
        *black = next_black;
    }
    row[*position] = u8::from(next_black);
    *position += 1;
    Ok(())
}

#[derive(Default)]
struct UncompressedState {
    active: bool,
    pending: [bool; 5],
    pending_len: usize,
    pending_at: usize,
    exit_color: Option<bool>,
}

impl UncompressedState {
    fn finish_group4_row(&mut self, reader: &mut Bits<'_>) -> ParseResult<()> {
        if self.active
            && self.pending_at == self.pending_len
            && self.exit_color.is_none()
            && reader.peek(8).is_some_and(|word| word & !1 == 2)
        {
            reader.consume(8)?;
            self.active = false;
        }
        Ok(())
    }

    fn finish_group3_row(&mut self, reader: &mut Bits<'_>) -> ParseResult<()> {
        if self.pending_at < self.pending_len || self.exit_color.is_some() {
            return Err(error("Group3 uncompressed pixels cross a row boundary"));
        }
        // T.4 still requires an exit word before the row's EOL. Once every
        // pixel is emitted, only the zero-pixel exit code can fit.
        for _ in 0..6 {
            if reader.bit()? != 0 {
                return Err(error("Group3 uncompressed pixels cross a row boundary"));
            }
        }
        if reader.bit()? != 1 {
            return Err(error("Group3 uncompressed pixels cross a row boundary"));
        }
        reader.bit()?;
        self.active = false;
        Ok(())
    }

    fn emit_pending(
        &mut self,
        row: &mut [u8],
        transitions: &mut Vec<u32>,
        position: &mut usize,
        black: &mut bool,
    ) -> ParseResult<()> {
        while self.pending_at < self.pending_len && *position < row.len() {
            raw_pixel(
                row,
                transitions,
                position,
                black,
                self.pending[self.pending_at],
            )?;
            self.pending_at += 1;
        }
        if self.pending_at == self.pending_len {
            self.pending_at = 0;
            self.pending_len = 0;
            if let Some(color) = self.exit_color.take() {
                self.active = false;
                if *position < row.len() {
                    if *black != color {
                        if transitions.len() >= row.len() + 2 {
                            return Err(error("uncompressed transition table exceeds Columns"));
                        }
                        transitions.push(*position as u32);
                    }
                    *black = color;
                }
            }
        }
        Ok(())
    }
}

fn uncompressed_2d(
    reader: &mut Bits<'_>,
    row: &mut [u8],
    transitions: &mut Vec<u32>,
    position: &mut usize,
    black: &mut bool,
    state: &mut UncompressedState,
) -> ParseResult<()> {
    if !state.active {
        // T.4 table 4 / T.6 section 2.4.1.3: extension selector 111.
        for _ in 0..3 {
            if reader.bit()? != 1 {
                return Err(error("unsupported 2D extension selector"));
            }
        }
        state.active = true;
    }
    state.emit_pending(row, transitions, position, black)?;
    while state.active && *position < row.len() {
        let mut zeros = 0;
        while reader.bit()? == 0 {
            zeros += 1;
            if zeros > 10 {
                return Err(error("invalid uncompressed mode code"));
            }
        }
        // T.4 table 5 / T.6 table 4: up to four white pixels then a
        // black pixel; five white pixels have the special code 000001.
        if zeros <= 5 {
            state.pending[..zeros].fill(false);
            state.pending_len = zeros;
            if zeros < 5 {
                state.pending[zeros] = true;
                state.pending_len += 1;
            }
            state.emit_pending(row, transitions, position, black)?;
        } else {
            // Exit code has 6..10 zero bits, then 1T. The extra zeros
            // describe 0..4 white pixels before T sets the next run color.
            state.pending[..zeros - 6].fill(false);
            state.pending_len = zeros - 6;
            state.exit_color = Some(reader.bit()? == 1);
            state.emit_pending(row, transitions, position, black)?;
        }
    }
    Ok(())
}

fn row_2d(
    reader: &mut Bits<'_>,
    reference: &[u32],
    transitions: &mut Vec<u32>,
    row: &mut [u8],
    uncompressed: &mut UncompressedState,
    forbid_extensions: bool,
) -> ParseResult<()> {
    let mut position = 0;
    let mut initial = true;
    let mut black = false;
    while position < row.len() {
        if uncompressed.active {
            uncompressed_2d(
                reader,
                row,
                transitions,
                &mut position,
                &mut black,
                uncompressed,
            )?;
            initial = false;
            continue;
        }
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
                    transitions.push((position + first) as u32);
                }
                if position + first + second < row.len() {
                    transitions.push((position + first + second) as u32);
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
                    transitions.push(end as u32);
                }
                position = end as usize;
                black = !black;
            }
            maps::Mode::Extension => {
                if forbid_extensions {
                    return Err(error("T.6 extensions are forbidden in JBIG2 MMR"));
                }
                uncompressed_2d(
                    reader,
                    row,
                    transitions,
                    &mut position,
                    &mut black,
                    uncompressed,
                )?;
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
    let recovery = integer(params, "DamagedRowsBeforeError", 0)? > 0;
    if columns <= 0 || columns > MAX_COLUMNS as i64 || rows < 0 || rows > MAX_ROWS as i64 {
        return Err(error("invalid image dimensions"));
    }
    let width = columns as usize;
    let scratch = scratch_with_recovery(width, recovery)?;
    budget.charge(scratch).map_err(ParseError::from)?;
    let input_bits = data
        .len()
        .checked_mul(8)
        .ok_or_else(|| error("work estimate overflow"))?;
    budget
        .reserve(&[(LimitKind::Work, input_bits as u64)])
        .map_err(ParseError::from)?;
    let decoded =
        decode_with_consumed_mode(data, params, max_bytes, false, Some(budget), false, None)?.0;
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
    decode_with_consumed_mode(
        data,
        params,
        max_bytes,
        false,
        None,
        false,
        Some(MAX_WORKING_BYTES),
    )
}

pub(super) fn decode_jbig2_mmr_with_consumed(
    data: &[u8],
    params: Option<&PdfDictionary>,
    max_bytes: usize,
) -> ParseResult<(Vec<u8>, usize)> {
    // The JBIG2 caller has already charged scratch to its shared budget.
    decode_with_consumed_mode(data, params, max_bytes, true, None, false, None)
}

pub(super) fn decode_jbig2_generic_mmr(
    data: &[u8],
    params: Option<&PdfDictionary>,
    max_bytes: usize,
) -> ParseResult<Vec<u8>> {
    // The JBIG2 caller has already charged scratch to its shared budget.
    decode_with_consumed_mode(data, params, max_bytes, true, None, true, None)
        .map(|(bytes, _)| bytes)
}

fn decode_with_consumed_mode(
    data: &[u8],
    params: Option<&PdfDictionary>,
    max_bytes: usize,
    forbid_extensions: bool,
    mut budget: Option<&mut DecodeBudget>,
    complete_mmr: bool,
    scratch_limit: Option<usize>,
) -> ParseResult<(Vec<u8>, usize)> {
    // A scratch cap is supplied only by the legacy entry point. The bounded
    // entry points use their caller's input, output, allocation and work limits.
    if scratch_limit.is_some() && data.len() > MAX_INPUT {
        return Err(error("encoded input exceeds 64 MiB limit"));
    }
    let columns = integer(params, "Columns", 1728)?;
    let rows = integer(params, "Rows", 0)?;
    let k = integer(params, "K", 0)?;
    if columns <= 0 || columns > MAX_COLUMNS as i64 || rows < 0 || rows > MAX_ROWS as i64 {
        return Err(error(
            "dimensions outside supported column/row range (Rows may be 0)",
        ));
    }
    let eob = boolean(params, "EndOfBlock", true)?;
    let eol = boolean(params, "EndOfLine", false)?;
    let align = boolean(params, "EncodedByteAlign", false)?;
    let black_is_one = boolean(params, "BlackIs1", false)?;
    let damaged_limit = integer(params, "DamagedRowsBeforeError", 0)?;
    if damaged_limit < 0 || (damaged_limit > 0 && (!eol || k < 0)) {
        return Err(error("invalid damaged-row recovery parameters"));
    }
    let width = columns as usize;
    let stride = width.div_ceil(8);
    let limit = if scratch_limit.is_some() {
        max_bytes.min(MAX_OUTPUT)
    } else {
        max_bytes
    };
    if stride > limit {
        return Err(error("decoded output exceeds byte limit"));
    }
    // One byte row plus current and reference transition positions. Check and
    // reserve before use; the output limit does not account for this state.
    if let Some(limit) = scratch_limit {
        if scratch_with_recovery(width, damaged_limit > 0)? > limit {
            return Err(error("working buffers exceed the decoder limit"));
        }
    }
    let mut row = Vec::new();
    row.try_reserve_exact(width)
        .map_err(|_| error("current row allocation failed"))?;
    row.resize(width, 0);
    let mut previous_row = Vec::new();
    if damaged_limit > 0 {
        previous_row
            .try_reserve_exact(width)
            .map_err(|_| error("previous row allocation failed"))?;
        previous_row.resize(width, 0);
    }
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
    let mut damaged_rows = 0u64;
    let mut previous_was_damaged = false;
    let mut uncompressed = UncompressedState::default();
    loop {
        if eob && !uncompressed.active && reader.end_marker(k) {
            break;
        }
        if !eob {
            if rows > 0 && count == rows as usize {
                break;
            }
            if count > 0 && !uncompressed.active && reader.is_final_zero_fill(reader.pos) {
                break;
            }
        }
        let at_limit = count >= MAX_ROWS || output.len() + stride > limit;
        if at_limit
            && (eob || count == 0 || uncompressed.active || !reader.is_final_zero_fill(reader.pos))
        {
            return Err(error("decoded output or row count exceeds limit"));
        }
        let row_start = reader.pos;
        if damaged_limit > 0 {
            previous_row.copy_from_slice(&row);
        }
        let mut search_start = row_start;
        let mut recovered = false;
        if let Some(budget) = budget.as_deref_mut() {
            budget
                .reserve(&[(LimitKind::Work, width as u64)])
                .map_err(ParseError::from)?;
        }
        let row_result = (|| {
            let had_eol = if k < 0 && uncompressed.active {
                // A T.6 uncompressed word may straddle scanlines. Its next
                // bits are still part of that word, even when they look like
                // the first 12 bits of EOFB (one optional EOL).
                if eol {
                    return Err(error("EOL cannot split T.6 uncompressed mode"));
                }
                false
            } else if eol {
                reader.eol()?;
                search_start = reader.pos;
                true
            } else {
                // PDF permits EOL in every CCITT mode but requires it only
                // when EndOfLine is true. Mixed Group 3 still has a row tag.
                let saved = reader.pos;
                if reader.eol().is_err() {
                    reader.pos = saved;
                    false
                } else {
                    true
                }
            };
            if had_eol && align && reader.pos % 8 != 0 {
                return Err(error("encoded line is not byte aligned after EOL"));
            }
            let one_d = k == 0 || (k > 0 && reader.bit()? == 1);
            transitions.clear();
            if one_d {
                row_1d(&mut reader, &mut row, &mut transitions, &mut uncompressed)
                    .map_err(|cause| error(&format!("row {count}: {cause}")))?;
            } else {
                if k > 0 && count == 0 {
                    return Err(error("Group3 first row must use 1D coding"));
                }
                row_2d(
                    &mut reader,
                    &reference_transitions,
                    &mut transitions,
                    &mut row,
                    &mut uncompressed,
                    forbid_extensions,
                )
                .map_err(|cause| error(&format!("row {count}: {cause}")))?;
            }
            if k >= 0 && uncompressed.active {
                uncompressed.finish_group3_row(&mut reader)?;
            } else if k < 0 {
                uncompressed.finish_group4_row(&mut reader)?;
            }
            Ok(())
        })();
        if let Err(cause) = row_result {
            if !eob && count > 0 && !uncompressed.active && reader.is_final_zero_fill(row_start) {
                reader.pos = data.len() * 8;
                break;
            }
            if damaged_limit == 0 || damaged_rows >= damaged_limit as u64 {
                return Err(cause);
            }
            let Some(next) = next_eol(data, search_start, align, eob, k, budget.as_deref_mut())?
            else {
                return Err(cause);
            };
            reader.pos = next;
            uncompressed = UncompressedState::default();
            transitions.clear();
            if count > 0 && !previous_was_damaged {
                row.copy_from_slice(&previous_row);
                transitions.extend_from_slice(&reference_transitions);
            } else {
                row.fill(0);
            }
            damaged_rows += 1;
            previous_was_damaged = true;
            recovered = true;
        } else {
            previous_was_damaged = false;
        }
        if at_limit {
            return Err(error("decoded output or row count exceeds limit"));
        }
        if output.capacity() - output.len() < stride {
            let required = output.len() + stride;
            let preferred = output.capacity().saturating_mul(2).max(required).min(limit);
            let mut capacity = preferred;
            if let Some(budget) = budget.as_deref_mut() {
                budget
                    .ensure_available(
                        LimitKind::Allocation,
                        required.saturating_sub(output.capacity()) as u64,
                    )
                    .map_err(ParseError::from)?;
                let available = budget
                    .remaining(LimitKind::Allocation)
                    .min(usize::MAX as u64) as usize;
                capacity = preferred.min(output.capacity().saturating_add(available));
                budget
                    .charge(capacity.saturating_sub(output.capacity()))
                    .map_err(ParseError::from)?;
            }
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
        // T.4 fill bits precede EOL so that the following row begins on a
        // byte boundary. Padding directly after the row would consume the
        // first zero bits of that EOL. Without EOL, pad the row itself.
        if align
            && !recovered
            && (eob || rows == 0 || count < rows as usize)
            && !eol
            && !reader.next_is_eol()
        {
            reader.zero_pad_to_byte("nonzero encoded byte alignment bit")?;
        }
    }
    if count == 0 {
        return Err(error("empty image"));
    }
    // With EndOfBlock=false, PDF Rows ends decoding even if the final T.6
    // uncompressed word still has pixels for an encoded line beyond Rows.
    if uncompressed.active && (eob || rows == 0 || count < rows as usize) {
        return Err(error("uncompressed mode has no exit code"));
    }
    if complete_mmr {
        let has_eofb = reader.end_marker(-1);
        // T.88 6.2.6 skips the unused bits of the final MMR byte.
        reader.skip_to_byte();
        if !has_eofb && reader.pos != data.len() * 8 {
            return Err(error("trailing MMR data"));
        }
    }
    if eob && k < 0 {
        if forbid_extensions {
            reader.skip_to_byte();
        } else {
            reader.zero_pad_to_byte("nonzero EOFB pad bit")?;
        }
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
    fn pdf_decode_params_defaults_match_explicit_values() {
        // T.4 white 1728 makeup plus white zero terminator, then six-EOL RTC.
        // This exercises the PDF default width, not the 8-pixel test width.
        let data = encoded_bits(&format!("01001101100110101{}", "000000000001".repeat(6)));
        let expected = vec![0xff; 216];
        let mut explicit = PdfDictionary::new();
        for (name, value) in [
            ("K", 0),
            ("Columns", 1728),
            ("Rows", 0),
            ("DamagedRowsBeforeError", 0),
        ] {
            explicit.insert(name.into(), PdfObject::Integer(value));
        }
        for (name, value) in [
            ("EndOfLine", false),
            ("EncodedByteAlign", false),
            ("EndOfBlock", true),
            ("BlackIs1", false),
        ] {
            explicit.insert(name.into(), PdfObject::Boolean(value));
        }
        assert_eq!(decode(&data, None, 216).unwrap(), expected);
        assert_eq!(decode(&data, Some(&explicit), 216).unwrap(), expected);
        for name in [
            "K",
            "Columns",
            "Rows",
            "DamagedRowsBeforeError",
            "EndOfLine",
            "EncodedByteAlign",
            "EndOfBlock",
            "BlackIs1",
        ] {
            let mut missing = explicit.clone();
            missing
                .0
                .remove(&crate::parser::objects::PdfName(name.to_string()));
            assert_eq!(
                decode(&data, Some(&missing), 216).unwrap(),
                expected,
                "missing {name}"
            );
        }
    }

    #[test]
    fn pdf_decode_params_reject_wrong_types_and_out_of_range_values() {
        let data = [0x98]; // One 8-pixel white row.
        let valid = parameters(0);
        for name in ["K", "Columns", "Rows", "DamagedRowsBeforeError"] {
            for wrong in [
                PdfObject::Boolean(false),
                PdfObject::Real(1.0),
                PdfObject::Null,
            ] {
                let mut params = valid.clone();
                params.insert(name.into(), wrong);
                assert!(
                    decode(&data, Some(&params), 1)
                        .unwrap_err()
                        .to_string()
                        .contains(name),
                    "{name}"
                );
            }
        }
        for name in ["EndOfLine", "EncodedByteAlign", "EndOfBlock", "BlackIs1"] {
            for wrong in [PdfObject::Integer(0), PdfObject::Real(1.0), PdfObject::Null] {
                let mut params = valid.clone();
                params.insert(name.into(), wrong);
                assert!(
                    decode(&data, Some(&params), 1)
                        .unwrap_err()
                        .to_string()
                        .contains(name),
                    "{name}"
                );
            }
        }
        for (name, value) in [
            ("Columns", 0),
            ("Columns", -1),
            ("Columns", u32::MAX as i64 + 1),
            ("Rows", -1),
            ("Rows", u32::MAX as i64 + 1),
            ("DamagedRowsBeforeError", -1),
        ] {
            let mut params = valid.clone();
            params.insert(name.into(), PdfObject::Integer(value));
            assert!(decode(&data, Some(&params), 1).is_err(), "{name}={value}");
        }
    }

    fn encoded_bits(bits: &str) -> Vec<u8> {
        let mut bytes = vec![0; bits.len().div_ceil(8)];
        for (index, bit) in bits.bytes().enumerate() {
            assert!(matches!(bit, b'0' | b'1'));
            bytes[index / 8] |= (bit - b'0') << (7 - index % 8);
        }
        bytes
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
    fn budgeted_group4_accepts_input_above_legacy_cap_when_limits_permit() {
        // PDF Rows=1 ends decoding after the first white V(0) row. The
        // remaining stream bytes exercise the caller's input budget.
        let mut data = vec![0; MAX_INPUT + 1];
        data[0] = 0x80;
        let mut params = parameters(-1);
        params.insert("Rows".into(), PdfObject::Integer(1));
        let limits = crate::parser::filter_impls::decode_budget::DecodeLimits {
            max_input_bytes: data.len() as u64,
            max_work: data.len() as u64 * 8 + 8,
            ..Default::default()
        };
        let mut budget = DecodeBudget::configured(limits, data.len()).unwrap();
        assert_eq!(
            decode_with_budget(&data, Some(&params), 1, &mut budget).unwrap(),
            [0xff]
        );
        assert!(decode(&data, Some(&params), 1)
            .unwrap_err()
            .to_string()
            .contains("encoded input exceeds"));
    }

    #[test]
    fn budgeted_ccitt_input_limit_is_exact() {
        let mut params = parameters(-1);
        params.insert("Rows".into(), PdfObject::Integer(1));
        let mut limits = crate::parser::filter_impls::decode_budget::DecodeLimits::default();
        limits.max_input_bytes = 1;
        let mut budget = DecodeBudget::configured(limits, 1).unwrap();
        assert_eq!(
            decode_with_budget(&[0x80], Some(&params), 1, &mut budget).unwrap(),
            [0xff]
        );
        limits.max_input_bytes = 0;
        assert!(DecodeBudget::configured(limits, 1)
            .err()
            .unwrap()
            .to_string()
            .contains("Input limit"));
    }

    #[test]
    fn maximum_dimensions_reject_before_geometric_allocation() {
        let mut params = parameters(-1);
        params.insert("Columns".into(), PdfObject::Integer(u32::MAX as i64));
        params.insert("Rows".into(), PdfObject::Integer(u32::MAX as i64));
        let mut budget = DecodeBudget::configured(
            crate::parser::filter_impls::decode_budget::DecodeLimits::default(),
            1,
        )
        .unwrap();
        let error = decode_with_budget(&[0x80], Some(&params), 1, &mut budget).unwrap_err();
        assert!(
            matches!(&error, ParseError::StreamDecodeError(message) if message.contains("Allocation limit")),
            "{error}"
        );
        let error = decode(&[0x80], Some(&params), 1).unwrap_err();
        assert!(error.to_string().contains("byte limit"), "{error}");
    }

    #[test]
    fn budgeted_group4_allows_wide_row_when_caller_limits_permit() {
        // T.6 V(0) codes an all-white reference row with one bit. Rows=1
        // ends the PDF filter before a second row or EOFB is required.
        let width = 500_000usize;
        let output_len = width.div_ceil(8);
        let scratch = scratch_bytes(width).unwrap();
        assert!(scratch > MAX_WORKING_BYTES);
        let mut params = parameters(-1);
        params.insert("Columns".into(), PdfObject::Integer(width as i64));
        params.insert("Rows".into(), PdfObject::Integer(1));
        let limits = crate::parser::filter_impls::decode_budget::DecodeLimits {
            max_allocation_bytes: (scratch + output_len) as u64,
            max_output_bytes: output_len as u64,
            max_work: (8 + width) as u64,
            ..Default::default()
        };
        let mut budget = DecodeBudget::configured(limits, 1).unwrap();
        assert_eq!(
            decode_with_budget(&[0x80], Some(&params), output_len, &mut budget).unwrap(),
            vec![0xff; output_len]
        );
        assert!(decode(&[0x80], Some(&params), output_len)
            .unwrap_err()
            .to_string()
            .contains("working buffers exceed"));
        for (mut short, resource) in [
            (limits, LimitKind::Allocation),
            (limits, LimitKind::Work),
            (limits, LimitKind::Output),
        ] {
            match resource {
                LimitKind::Allocation => short.max_allocation_bytes -= 1,
                LimitKind::Work => short.max_work -= 1,
                LimitKind::Output => short.max_output_bytes -= 1,
                _ => unreachable!(),
            }
            let mut budget = DecodeBudget::configured(short, 1).unwrap();
            let error =
                decode_with_budget(&[0x80], Some(&params), output_len, &mut budget).unwrap_err();
            assert!(
                matches!(&error, ParseError::StreamDecodeError(message)
                if if resource == LimitKind::Output {
                    message.contains("decoded output exceeds byte limit")
                } else {
                    message.contains(&format!("{resource:?} limit"))
                }),
                "{resource:?} one below the exact bound: {error}"
            );
        }
    }

    #[test]
    fn group3_mixed_accepts_optional_eol_when_end_of_line_is_false() {
        // Row 1: 1D tag 1 + white run 8 (10011). Row 2: 2D tag 0 + V(0) (1).
        let encoded = [0b1100_1101];
        let mut params = parameters(2);
        for k in [1, 2, 4] {
            params.insert("K".into(), PdfObject::Integer(k));
            assert_eq!(
                decode(&encoded, Some(&params), 2).unwrap(),
                [0xff, 0xff],
                "K={k}"
            );
        }
        let with_eol = encoded_bits(concat!(
            "000000000001",
            "1",
            "10011", // EOL, 1D tag, white run 8.
            "000000000001",
            "0",
            "1" // EOL, 2D tag, V(0).
        ));
        assert_eq!(decode(&with_eol, Some(&params), 2).unwrap(), [0xff; 2]);
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        assert!(decode(&encoded, Some(&params), 2).is_err());
        assert_eq!(decode(&with_eol, Some(&params), 2).unwrap(), [0xff; 2]);

        // The second row is black, so a renderer oracle can distinguish it
        // from a decoder that silently leaves the image blank on failure.
        params.insert("EndOfLine".into(), PdfObject::Boolean(false));
        let contrasting_rows = encoded_bits(concat!(
            "1", "10011", // 1D tag, white 8.
            "0", "001", "00110101", "000101" // 2D tag, H, white 0, black 8.
        ));
        assert_eq!(contrasting_rows, [0xcc, 0x4d, 0x45]);
        assert_eq!(
            decode(&contrasting_rows, Some(&params), 2).unwrap(),
            [0xff, 0x00]
        );
        params.insert("EncodedByteAlign".into(), PdfObject::Boolean(true));
        let aligned_rows = encoded_bits(concat!(
            "1", "10011", "00", // First row and zero fill to byte boundary.
            "0", "001", "00110101", "000101" // Second row.
        ));
        assert_eq!(aligned_rows, [0xcc, 0x13, 0x51, 0x40]);
        assert_eq!(
            decode(&aligned_rows, Some(&params), 2).unwrap(),
            [0xff, 0x00]
        );
        let mut invalid_fill = aligned_rows.clone();
        invalid_fill[0] |= 0b0000_0010;
        assert!(decode(&invalid_fill, Some(&params), 2)
            .unwrap_err()
            .to_string()
            .contains("nonzero encoded byte alignment bit"));
    }

    #[test]
    fn group4_accepts_optional_eol_between_rows() {
        let mut params = parameters(-1);
        let with_eol = encoded_bits(concat!(
            "000000000001",
            "1", // EOL and white V(0) row.
            "000000000001",
            "1" // EOL and another white V(0) row.
        ));
        assert_eq!(decode(&with_eol, Some(&params), 2).unwrap(), [0xff; 2]);
        let contrasting_without_eol = [0x93, 0x51, 0x40];
        let contrasting_with_eol = [0x00, 0x18, 0x00, 0x93, 0x51, 0x40];
        assert_eq!(
            decode(&contrasting_without_eol, Some(&params), 2).unwrap(),
            [0xff, 0x00]
        );
        assert_eq!(
            decode(&contrasting_with_eol, Some(&params), 2).unwrap(),
            [0xff, 0x00]
        );
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        assert_eq!(decode(&with_eol, Some(&params), 2).unwrap(), [0xff; 2]);
        assert!(decode(&[0xc0], Some(&params), 2).is_err());
        assert!(decode(&contrasting_without_eol, Some(&params), 2).is_err());
        assert_eq!(
            decode(&contrasting_with_eol, Some(&params), 2).unwrap(),
            [0xff, 0x00]
        );
    }

    #[test]
    fn group4_eofb_requires_exact_t6_codewords() {
        let mut params = parameters(-1);
        params.insert("Rows".into(), PdfObject::Integer(0));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
        // One V(0) white row, then two exact 12-bit EOL codewords.
        assert_eq!(
            decode(&[0x80, 0x08, 0x00, 0x80], Some(&params), 1).unwrap(),
            [0xff]
        );
        // An inserted zero before EOFB is not a T.6 pad bit: padding follows EOFB.
        assert!(decode(&[0x80, 0x04, 0x00, 0x40], Some(&params), 1).is_err());
        // Bits after EOFB may align its final byte, but must be zero.
        assert!(decode(&[0x80, 0x08, 0x00, 0x81], Some(&params), 1).is_err());
    }

    #[test]
    fn group4_eofb_is_exact_at_every_bit_alignment_and_never_pads_a_row() {
        let mut params = parameters(-1);
        params.insert("Rows".into(), PdfObject::Integer(0));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
        let marker = "000000000001000000000001"; // T.6 §2.4.1.1: exactly 24 bits.
        for rows in 1..=8 {
            let row_bits = "1".repeat(rows);
            let encoded = encoded_bits(&format!("{row_bits}{marker}"));
            assert_eq!(
                decode(&encoded, Some(&params), rows).unwrap(),
                vec![0xff; rows]
            );
            assert!(decode(&encoded, Some(&params), rows - 1).is_err());
            if rows < 8 {
                let mut nonzero_pad = encoded.clone();
                *nonzero_pad.last_mut().unwrap() |= 1;
                assert!(decode(&nonzero_pad, Some(&params), rows).is_err());
            }
        }

        // A missing portion of EOFB cannot be synthesized from byte padding.
        for prefix in 0..marker.len() {
            let encoded = encoded_bits(&format!("1{}", &marker[..prefix]));
            assert!(
                decode(&encoded, Some(&params), 1).is_err(),
                "accepted {prefix} of 24 EOFB bits"
            );
        }
    }

    #[test]
    fn known_length_jbig2_mmr_skips_bytes_after_optional_eofb_only() {
        let mut params = parameters(-1);
        params.insert("Rows".into(), PdfObject::Integer(1));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));

        // T.88 §6.2.6 note 2 permits skipping bytes left in a known-size
        // MMR block after its optional EOFB. One V(0) row is all white.
        assert_eq!(
            decode_jbig2_generic_mmr(&[0x80, 0x08, 0x00, 0x80, 0x42], Some(&params), 1).unwrap(),
            [0]
        );
        assert_eq!(
            decode_jbig2_generic_mmr(&[0x80], Some(&params), 1).unwrap(),
            [0]
        );
        assert!(decode_jbig2_generic_mmr(&[0x80, 0x42], Some(&params), 1).is_err());
    }

    #[test]
    fn group4_end_marker_overrides_rows_in_allocation_budget() {
        // Two V(0) white rows and exact EOFB; Rows=1 is overridden by EOB.
        let encoded = [0xc0, 0x04, 0x00, 0x40];
        let mut params = parameters(-1);
        params.insert("Rows".into(), PdfObject::Integer(1));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
        // Scratch: 8 row bytes + two tables of ten u32 entries = 88 bytes.
        // The two output bytes bring the requested allocation to 90.
        for (allocation_limit, should_succeed) in [(89, false), (90, true)] {
            let mut limits = crate::parser::filter_impls::decode_budget::DecodeLimits::default();
            limits.max_allocation_bytes = allocation_limit;
            limits.max_output_bytes = 2;
            let mut budget = DecodeBudget::configured(limits, encoded.len()).unwrap();
            let result = decode_with_budget(&encoded, Some(&params), 2, &mut budget);
            if should_succeed {
                assert_eq!(result.unwrap(), [0xff; 2]);
            } else {
                let err = result.unwrap_err();
                assert!(err.to_string().contains("Allocation limit"), "{err}");
            }
        }
    }

    #[test]
    fn group4_budget_charges_actual_output_growth_before_eofb() {
        let encoded = [0xc0, 0x04, 0x00, 0x40];
        let mut params = parameters(-1);
        params.insert("Rows".into(), PdfObject::Integer(1));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
        let mut limits = crate::parser::filter_impls::decode_budget::DecodeLimits::default();
        limits.max_output_bytes = 4;
        for (allocation_limit, should_succeed) in [(89, false), (90, true)] {
            limits.max_allocation_bytes = allocation_limit; // 88 scratch + 2 decoded bytes.
            let mut budget = DecodeBudget::configured(limits, encoded.len()).unwrap();
            let result = decode_with_budget(&encoded, Some(&params), 4, &mut budget);
            if should_succeed {
                assert_eq!(result.unwrap(), [0xff; 2]);
            } else {
                assert!(result.unwrap_err().to_string().contains("Allocation limit"));
            }
        }

        limits.max_allocation_bytes = 90;
        for (work_limit, should_succeed) in [(47, false), (48, true)] {
            limits.max_work = work_limit; // 32 encoded bits + 8 pixels in each of 2 rows.
            let mut budget = DecodeBudget::configured(limits, encoded.len()).unwrap();
            let result = decode_with_budget(&encoded, Some(&params), 4, &mut budget);
            if should_succeed {
                assert_eq!(result.unwrap(), [0xff; 2]);
            } else {
                assert!(result.unwrap_err().to_string().contains("Work limit"));
            }
        }
    }

    #[test]
    fn declared_rows_do_not_preallocate_rows_after_early_eod() {
        let mut params = parameters(0);
        params.insert("Rows".into(), PdfObject::Integer(u32::MAX as i64));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        // One complete white row; the remaining three zero bits are EOD fill.
        // Scratch is 88 bytes, and only one output byte is materialized,
        // despite the maximum declared row count.
        for (allocation, should_succeed) in [(88, false), (89, true)] {
            let limits = crate::parser::filter_impls::decode_budget::DecodeLimits {
                max_allocation_bytes: allocation,
                max_output_bytes: 100,
                ..Default::default()
            };
            let mut budget = DecodeBudget::configured(limits, 1).unwrap();
            let result = decode_with_budget(&[0x98], Some(&params), 100, &mut budget);
            if should_succeed {
                assert_eq!(result.unwrap(), [0xff]);
            } else {
                assert!(result.unwrap_err().to_string().contains("Allocation limit"));
            }
        }

        params.insert("K".into(), PdfObject::Integer(-1));
        // Three Group 4 V(0) rows fit in one byte; a tight allocation limit
        // should permit all three even if geometric growth prefers four.
        for (allocation, should_succeed) in [(90, false), (91, true)] {
            let limits = crate::parser::filter_impls::decode_budget::DecodeLimits {
                max_allocation_bytes: allocation,
                max_output_bytes: 100,
                ..Default::default()
            };
            let mut budget = DecodeBudget::configured(limits, 1).unwrap();
            let result = decode_with_budget(&[0xe0], Some(&params), 100, &mut budget);
            if should_succeed {
                assert_eq!(result.unwrap(), [0xff; 3]);
            } else {
                assert!(result.unwrap_err().to_string().contains("Allocation limit"));
            }
        }
    }

    #[test]
    fn final_zero_fill_does_not_charge_a_phantom_row() {
        let mut params = parameters(0);
        params.insert("Rows".into(), PdfObject::Integer(0));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        let mut limits = crate::parser::filter_impls::decode_budget::DecodeLimits::default();
        limits.max_output_bytes = 1;
        limits.max_work = 16; // 8 input bits + one 8-pixel row.
        let mut budget = DecodeBudget::configured(limits, 1).unwrap();
        assert_eq!(
            decode_with_budget(&[0x98], Some(&params), 1, &mut budget).unwrap(),
            [0xff]
        );
    }

    #[test]
    fn damaged_group3_row_reuses_previous_good_row() {
        let data = encoded_bits(concat!(
            "00000000000100110101000101", // EOL, white 0, black 8.
            "00000000000111111111",       // EOL, invalid run.
            "00000000000110011"           // EOL, white 8.
        ));
        let mut params = parameters(0);
        params.insert("Rows".into(), PdfObject::Integer(3));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        assert!(decode(&data, Some(&params), 3).is_err());
        params.insert("DamagedRowsBeforeError".into(), PdfObject::Integer(1));
        assert_eq!(decode(&data, Some(&params), 3).unwrap(), [0xff, 0xff, 0]);

        let mut limits = crate::parser::filter_impls::decode_budget::DecodeLimits::default();
        limits.max_output_bytes = 3;
        for (allocation_limit, should_succeed) in [(98, false), (99, true)] {
            limits.max_allocation_bytes = allocation_limit; // 96 scratch + 3 output.
            let mut budget = DecodeBudget::configured(limits, data.len()).unwrap();
            let result = decode_with_budget(&data, Some(&params), 3, &mut budget);
            if should_succeed {
                assert_eq!(result.unwrap(), [0xff, 0xff, 0]);
            } else {
                assert!(result.unwrap_err().to_string().contains("Allocation limit"));
            }
        }
        limits.max_allocation_bytes = 99;
        limits.max_work = (data.len() * 8 + 3 * 8) as u64;
        let mut budget = DecodeBudget::configured(limits, data.len()).unwrap();
        assert!(decode_with_budget(&data, Some(&params), 3, &mut budget)
            .unwrap_err()
            .to_string()
            .contains("Work limit"));

        // 64 input bits + 3 × 8 decoded pixels + 26 searched bits through
        // the next EOL. Recovery search is charged, including its final byte.
        for (work_limit, should_succeed) in [(113, false), (114, true)] {
            limits.max_work = work_limit;
            let mut budget = DecodeBudget::configured(limits, data.len()).unwrap();
            let result = decode_with_budget(&data, Some(&params), 3, &mut budget);
            if should_succeed {
                assert_eq!(result.unwrap(), [0xff, 0xff, 0]);
            } else {
                assert!(result.unwrap_err().to_string().contains("Work limit"));
            }
        }
    }

    #[test]
    fn first_and_consecutive_damaged_rows_use_white_recovery() {
        let first_damaged = encoded_bits(concat!(
            "00000000000111111111",       // Invalid first row.
            "00000000000100110101000101"  // Black second row.
        ));
        let mut params = parameters(0);
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        params.insert("DamagedRowsBeforeError".into(), PdfObject::Integer(1));
        assert_eq!(decode(&first_damaged, Some(&params), 2).unwrap(), [0, 0xff]);

        let consecutive = encoded_bits(concat!(
            "00000000000100110101000101", // Black first row.
            "00000000000111111111",       // Reuse black row.
            "00000000000111111111",       // White: previous row was damaged.
            "00000000000110011"           // White fourth row.
        ));
        params.insert("Rows".into(), PdfObject::Integer(4));
        params.insert("DamagedRowsBeforeError".into(), PdfObject::Integer(2));
        assert_eq!(
            decode(&consecutive, Some(&params), 4).unwrap(),
            [0xff, 0xff, 0, 0]
        );
        params.insert("DamagedRowsBeforeError".into(), PdfObject::Integer(1));
        assert!(decode(&consecutive, Some(&params), 4).is_err());
    }

    #[test]
    fn damaged_row_recovery_requires_group3_eol() {
        let mut params = parameters(0);
        params.insert("DamagedRowsBeforeError".into(), PdfObject::Integer(1));
        assert!(decode(&[0x98], Some(&params), 1).is_err());
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("K".into(), PdfObject::Integer(-1));
        assert!(decode(&[0x98], Some(&params), 1).is_err());
        params.insert("K".into(), PdfObject::Integer(0));
        params.insert("DamagedRowsBeforeError".into(), PdfObject::Integer(-1));
        assert!(decode(&[0x98], Some(&params), 1).is_err());

        params.insert("DamagedRowsBeforeError".into(), PdfObject::Integer(1));
        params.insert("Rows".into(), PdfObject::Integer(1));
        let no_resync_marker = encoded_bits("00000000000111111111");
        assert!(decode(&no_resync_marker, Some(&params), 1).is_err());
    }

    #[test]
    fn recovered_group3_row_remains_reference_for_next_2d_row() {
        let data = encoded_bits(concat!(
            "000000000001100110101000101", // 1D: black 8.
            "000000000001111111111",       // 1D: invalid run.
            "000000000001011"              // 2D: two V(0) codes copy black.
        ));
        let mut params = parameters(2);
        params.insert("Rows".into(), PdfObject::Integer(3));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        params.insert("DamagedRowsBeforeError".into(), PdfObject::Integer(1));
        assert_eq!(decode(&data, Some(&params), 3).unwrap(), [0xff; 3]);
    }

    #[test]
    fn recovered_mixed_row_preserves_reference_through_aligned_eol_and_rtc() {
        let bits = format!(
            "{}{}{}{}{}{}{}{}",
            "0000",                        // First EOL ends on a byte boundary.
            "000000000001100110101000101", // 1D black row.
            "00000",                       // Fill before second EOL.
            "000000000001111111111",       // Invalid 1D row.
            "00000000000",                 // Fill before third EOL.
            "000000000001011",             // 2D V(0) twice: copy recovered black.
            "0000000000011".repeat(6),     // Mixed Group 3 RTC.
            ""
        );
        let data = encoded_bits(&bits);
        let mut params = parameters(2);
        params.insert("Rows".into(), PdfObject::Integer(1));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("EncodedByteAlign".into(), PdfObject::Boolean(true));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        params.insert("DamagedRowsBeforeError".into(), PdfObject::Integer(1));
        assert_eq!(decode(&data, Some(&params), 3).unwrap(), [0xff; 3]);
        params.insert("DamagedRowsBeforeError".into(), PdfObject::Integer(0));
        assert!(decode(&data, Some(&params), 3).is_err());
    }

    #[test]
    fn recovered_group3_row_resynchronizes_with_byte_aligned_eol() {
        let data = encoded_bits(concat!(
            "0000",                             // Align first row's code after EOL.
            "00000000000100110101000101000000", // Black row, 6 pad bits.
            "000000000001111111110000",         // Damaged row, 4 pad bits.
            "000000000001100110000000"          // White row, 7 pad bits.
        ));
        let mut params = parameters(0);
        params.insert("Rows".into(), PdfObject::Integer(3));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("EncodedByteAlign".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        params.insert("DamagedRowsBeforeError".into(), PdfObject::Integer(1));
        assert_eq!(decode(&data, Some(&params), 3).unwrap(), [0xff, 0xff, 0]);
    }

    #[test]
    fn damaged_row_skips_unaligned_eol_before_aligned_resynchronization() {
        let data = encoded_bits(concat!(
            "0000",                             // Align the first row after its EOL.
            "00000000000100110101000101000000", // Black row and fill bits.
            "00000000000111111111",             // Damaged row.
            "000000000001",                     // EOL ending four bits into a byte.
            "00000000000110011"                 // Aligned EOL and white row.
        ));
        let mut params = parameters(0);
        params.insert("Rows".into(), PdfObject::Integer(3));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("EncodedByteAlign".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        params.insert("DamagedRowsBeforeError".into(), PdfObject::Integer(1));
        assert_eq!(decode(&data, Some(&params), 3).unwrap(), [0xff, 0xff, 0]);
    }

    #[test]
    fn damaged_aligned_row_resynchronizes_at_unaligned_rtc() {
        let bits = format!(
            "{}{}{}{}",
            "0000",                             // Align the first row after its EOL.
            "00000000000100110101000101000000", // Black row and fill bits.
            "00000000000111111111",             // Damaged row.
            "000000000001".repeat(6)            // RTC begins at bit 56.
        );
        let data = encoded_bits(&bits);
        let mut params = parameters(0);
        params.insert("Rows".into(), PdfObject::Integer(1));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("EncodedByteAlign".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        params.insert("DamagedRowsBeforeError".into(), PdfObject::Integer(1));
        assert_eq!(decode(&data, Some(&params), 2).unwrap(), [0xff; 2]);
        let truncated_rtc = encoded_bits(&bits[..bits.len() - 12]);
        assert!(decode(&truncated_rtc, Some(&params), 2).is_err());
    }

    #[test]
    fn damaged_mixed_group3_row_resynchronizes_at_unaligned_rtc() {
        let bits = format!(
            "{}{}{}{}",
            "0000",                             // Align the first row after its EOL.
            "00000000000110011010100010100000", // 1D black row and fill bits.
            "000000000001111111111",            // Damaged 1D row.
            "0000000000011".repeat(6)           // Mixed-mode RTC begins at bit 57.
        );
        let data = encoded_bits(&bits);
        let mut params = parameters(2);
        params.insert("Rows".into(), PdfObject::Integer(1));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("EncodedByteAlign".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        params.insert("DamagedRowsBeforeError".into(), PdfObject::Integer(1));
        assert_eq!(decode(&data, Some(&params), 2).unwrap(), [0xff; 2]);
        let truncated_rtc = encoded_bits(&bits[..bits.len() - 13]);
        assert!(decode(&truncated_rtc, Some(&params), 2).is_err());
    }

    #[test]
    fn recovered_group3_row_stops_at_rtc() {
        let rtc = "000000000001".repeat(6);
        let bits = format!(
            "{}{}{}",
            "00000000000100110101000101", // Black row.
            "00000000000111111111",       // Damaged row.
            rtc
        );
        let data = encoded_bits(&bits);
        let mut params = parameters(0);
        params.insert("Rows".into(), PdfObject::Integer(1));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        params.insert("DamagedRowsBeforeError".into(), PdfObject::Integer(1));
        assert_eq!(decode(&data, Some(&params), 2).unwrap(), [0xff; 2]);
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
        row_2d(
            &mut reader,
            &reference,
            &mut transitions,
            &mut row,
            &mut UncompressedState::default(),
            false,
        )
        .unwrap();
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
        row_2d(
            &mut reader,
            &reference,
            &mut transitions,
            &mut row,
            &mut UncompressedState::default(),
            false,
        )
        .unwrap();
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
    fn group4_matches_independent_fax_across_widths_and_changing_rows() {
        for width in (1usize..=129).chain([255, 256, 257, 511, 512, 513, 1023, 1024, 1728]) {
            let mut seed = 0x9e37_79b9_u32 ^ width as u32;
            let rows: Vec<Vec<u8>> = (0..12)
                .map(|row| {
                    (0..width)
                        .map(|x| match row {
                            0 => 0,
                            1 => 1,
                            2 => u8::from(x % 2 == 0),
                            3 => u8::from(x % 2 == 1),
                            4 => u8::from(x < width / 2),
                            5 => u8::from(x >= width / 2),
                            _ => {
                                seed ^= seed << 13;
                                seed ^= seed >> 17;
                                seed ^= seed << 5;
                                (seed & 1) as u8
                            }
                        })
                        .collect()
                })
                .collect();
            let mut encoder = Encoder::new(VecWriter::new());
            for row in &rows {
                encoder
                    .encode_line(
                        row.iter().map(|pixel| {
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
            let encoded = encoder.finish().unwrap().finish();
            let mut reference_rows = Vec::new();
            assert!(decode_g4(
                encoded.iter().copied(),
                width as u32,
                Some(rows.len() as u32),
                |transitions| reference_rows.push(
                    pels(transitions, width as u32)
                        .map(|color| u8::from(color == Color::Black))
                        .collect::<Vec<_>>()
                ),
            )
            .is_some());
            assert_eq!(reference_rows, rows, "fax round trip width={width}");

            let mut params = parameters(-1);
            params.insert("Columns".into(), PdfObject::Integer(width as i64));
            params.insert("Rows".into(), PdfObject::Integer(0));
            params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
            for black_is_one in [true, false] {
                let expected: Vec<u8> = rows
                    .iter()
                    .flat_map(|row| {
                        row.chunks(8).map(|chunk| {
                            chunk.iter().enumerate().fold(0, |byte, (bit, pixel)| {
                                let pixel = if black_is_one { *pixel } else { 1 - pixel };
                                byte | (pixel << (7 - bit))
                            })
                        })
                    })
                    .collect();
                params.insert("BlackIs1".into(), PdfObject::Boolean(black_is_one));
                assert_eq!(
                    decode(&encoded, Some(&params), expected.len()).unwrap(),
                    expected,
                    "bounded decoder width={width} BlackIs1={black_is_one}"
                );
            }
        }
    }

    #[test]
    fn group4_preserves_transitions_beyond_16_bits() {
        use fax::encoder::Encoder;
        use fax::{Color, VecWriter};

        let width = 65_537usize;
        let mut encoder = Encoder::new(VecWriter::new());
        for last_black in [true, false, true] {
            encoder
                .encode_line(
                    (0..width).map(|x| {
                        if last_black && x == width - 1 {
                            Color::Black
                        } else {
                            Color::White
                        }
                    }),
                    width as u32,
                )
                .unwrap();
        }
        let encoded = encoder.finish().unwrap().finish();
        let mut params = parameters(-1);
        params.insert("Columns".into(), PdfObject::Integer(width as i64));
        params.insert("Rows".into(), PdfObject::Integer(3));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        let stride = width.div_ceil(8);
        let mut expected = vec![0; stride * 3];
        expected[stride - 1] = 0x80;
        expected[3 * stride - 1] = 0x80;
        assert_eq!(
            decode(&encoded, Some(&params), expected.len()).unwrap(),
            expected
        );
    }

    #[test]
    fn group4_accepts_more_than_65535_rows_within_output_budget() {
        // T.6 V(0) for every all-white row; each code is the single bit 1.
        let encoded = vec![0xff; 65_536 / 8];
        let mut params = parameters(-1);
        params.insert("Columns".into(), PdfObject::Integer(1));
        params.insert("Rows".into(), PdfObject::Integer(65_536));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        let decoded = decode(&encoded, Some(&params), 65_536).unwrap();
        assert_eq!(decoded.len(), 65_536);
        assert!(decoded.iter().all(|byte| *byte == 0x80));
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
    fn group3_1d_matches_libtiff_long_runs() {
        // libtiff 4.5.1, one unaligned Group 3 1D strip, 1728x3 pixels:
        // white; black; white 800, black 800, white 128. The raw strip was
        // verified with TIFFReadScanline before freezing these bytes.
        let encoded = [
            0x00, 0x14, 0xd9, 0xa8, 0x00, 0x9a, 0x81, 0x94, 0x37, 0x00, 0x16, 0x68, 0xd8, 0x13,
            0x01, 0xaa, 0x46, 0xa0,
        ];
        let mut params = parameters(0);
        params.insert("Columns".into(), PdfObject::Integer(1728));
        params.insert("Rows".into(), PdfObject::Integer(3));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        let mut expected = vec![0xff; 216];
        expected.extend([0x00; 216]);
        expected.extend([0xff; 100]);
        expected.extend([0x00; 100]);
        expected.extend([0xff; 16]);
        assert_eq!(
            decode(&encoded, Some(&params), expected.len()).unwrap(),
            expected
        );
        assert!(decode(&encoded, Some(&params), expected.len() - 1).is_err());
    }

    #[test]
    fn group3_1d_matches_libtiff_run_table_corpus() {
        let encoded = include_bytes!("../../../tests/fixtures/issue882/ccitt-g3-run-table.bin");
        let rows = 167usize;
        let mut params = parameters(0);
        params.insert("Columns".into(), PdfObject::Integer(2560));
        params.insert("Rows".into(), PdfObject::Integer(rows as i64));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        let mut expected = Vec::with_capacity(rows * 320);
        for y in 0..rows {
            // 0–63 tests white terminating runs, 64–2496 every makeup
            // multiple, and 2497–2560 tests black terminating runs.
            let white = if y < 64 {
                y
            } else if y < 103 {
                (y - 63) * 64
            } else {
                2560 - 63 + (y - 103)
            };
            let mut row = [0u8; 320];
            for x in 0..white {
                row[x / 8] |= 1 << (7 - x % 8);
            }
            expected.extend_from_slice(&row);
        }
        assert_eq!(
            decode(encoded, Some(&params), expected.len()).unwrap(),
            expected
        );
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        let opposite = expected.iter().map(|byte| !byte).collect::<Vec<_>>();
        assert_eq!(
            decode(encoded, Some(&params), opposite.len()).unwrap(),
            opposite
        );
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
        // The first white row uses five code bits. Its three alignment bits
        // must be zero before the second row begins on the next byte.
        assert!(decode(&[0x9c, 0x98], Some(&params), 2).is_err());
    }

    #[test]
    fn explicit_eol_aligns_the_following_row_code() {
        let mut params = parameters(0);
        params.insert("EncodedByteAlign".into(), PdfObject::Boolean(true));
        let aligned = encoded_bits(concat!(
            "0000000000000001", // Fill + EOL; first run begins at bit 16.
            "10011",            // White 8.
            "0000000",          // Fill before EOL.
            "000000000001",     // EOL; second run begins at bit 40.
            "10011"             // White 8.
        ));
        let unaligned = encoded_bits(concat!(
            "0000000000000001",
            "10011",
            "000000",
            "000000000001",
            "10011"
        ));
        for required in [true, false] {
            params.insert("EndOfLine".into(), PdfObject::Boolean(required));
            assert_eq!(decode(&aligned, Some(&params), 2).unwrap(), [0xff; 2]);
            assert!(decode(&unaligned, Some(&params), 2).is_err());
        }
    }

    #[test]
    fn unknown_rows_honor_encoded_byte_alignment_between_rows() {
        let mut params = parameters(0);
        params.insert("Rows".into(), PdfObject::Integer(0));
        params.insert("EncodedByteAlign".into(), PdfObject::Boolean(true));
        // White-8 uses five bits (10011). Three zero bits align the next row.
        assert_eq!(decode(&[0x98, 0x98], Some(&params), 2).unwrap(), [0xff; 2]);
        assert!(decode(&[0x9c, 0xc0], Some(&params), 2).is_err());
        assert!(decode(&[0x9c, 0x98], Some(&params), 2).is_err());
    }

    #[test]
    fn unknown_rows_without_end_marker_stop_at_input_end() {
        let mut params = parameters(0);
        params.insert("Rows".into(), PdfObject::Integer(0));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        assert_eq!(decode(&[0x98], Some(&params), 1).unwrap(), [0xff]);
        // Two five-bit white runs share a byte; the last six bits are EOD fill.
        assert_eq!(decode(&[0x9c, 0xc0], Some(&params), 2).unwrap(), [0xff; 2]);
        // A further byte cannot be discarded as padding for a failed row.
        assert!(decode(&[0x98, 0x00], Some(&params), 2).is_err());
        assert!(decode(&[], Some(&params), 1).is_err());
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
    fn group3_rtc_requires_consecutive_eol_words_after_initial_fill() {
        for (k, tag) in [(0, ""), (2, "1")] {
            let mut params = parameters(k);
            params.insert("Rows".into(), PdfObject::Integer(0));
            params.insert("EndOfLine".into(), PdfObject::Boolean(true));
            params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
            params.insert("BlackIs1".into(), PdfObject::Boolean(true));
            let word = format!("000000000001{tag}");
            let row = format!("{word}10011"); // White 8.
            let with_initial_fill = encoded_bits(&format!("{row}0000{}", word.repeat(6)));
            assert_eq!(decode(&with_initial_fill, Some(&params), 1).unwrap(), [0]);

            let with_interword_fill = encoded_bits(&format!("{row}{word}0{}", word.repeat(5)));
            assert!(
                decode(&with_interword_fill, Some(&params), 1).is_err(),
                "K={k}: fill is permitted before RTC, not between its words"
            );
        }
    }

    #[test]
    fn group3_1d_termination_obeys_eob_rows_and_final_fill() {
        let eol = "000000000001";
        let row = format!("{eol}10011"); // Eight white pixels.
        let one_row_rtc = encoded_bits(&format!("{row}{}", eol.repeat(6)));
        let two_row_rtc = encoded_bits(&format!("{row}{row}{}", eol.repeat(6)));
        let mut params = parameters(0);
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
        params.insert("Rows".into(), PdfObject::Integer(2));
        assert_eq!(decode(&one_row_rtc, Some(&params), 2).unwrap(), [0xff]);
        let mut post_rtc_bits = one_row_rtc.clone();
        *post_rtc_bits.last_mut().unwrap() |= 1;
        assert_eq!(decode(&post_rtc_bits, Some(&params), 2).unwrap(), [0xff]);
        params.insert("Rows".into(), PdfObject::Integer(1));
        assert_eq!(decode(&two_row_rtc, Some(&params), 2).unwrap(), [0xff; 2]);
        assert!(decode(&two_row_rtc, Some(&params), 1).is_err());
        let missing_required_eol = encoded_bits(&format!("10011{}", eol.repeat(6)));
        assert!(decode(&missing_required_eol, Some(&params), 1).is_err());

        let truncated = encoded_bits(&format!("{row}{}", eol.repeat(5)));
        assert!(decode(&truncated, Some(&params), 2).is_err());
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        assert_eq!(decode(&two_row_rtc, Some(&params), 1).unwrap(), [0xff]);

        params.insert("EndOfLine".into(), PdfObject::Boolean(false));
        params.insert("Rows".into(), PdfObject::Integer(0));
        let final_zero_fill = encoded_bits("1001110011");
        assert_eq!(
            decode(&final_zero_fill, Some(&params), 2).unwrap(),
            [0xff; 2]
        );
        let nonzero_trailing_bit = encoded_bits("10011100111");
        assert!(decode(&nonzero_trailing_bit, Some(&params), 2).is_err());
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
    fn group3_2d_all_vertical_offsets_move_both_reference_edges() {
        // T.4 Table 4: the reference row has black pixels [6,10). Two
        // vertical codes shift its first and second transitions together.
        let mut params = parameters(2);
        params.insert("Columns".into(), PdfObject::Integer(16));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        for (offset, word) in [
            (-3, "0000010"),
            (-2, "000010"),
            (-1, "010"),
            (0, "1"),
            (1, "011"),
            (2, "000011"),
            (3, "0000011"),
        ] {
            let encoded = encoded_bits(&format!(
                "0000000000011{}0000000000010{}{}1",
                "11100111110", // 1D: white 6, black 4, white 6.
                word,
                word
            ));
            let mut expected = [0u8; 4];
            expected[..2].copy_from_slice(&[0x03, 0xc0]);
            for x in (6 + offset)..(10 + offset) {
                expected[2 + x as usize / 8] |= 0x80 >> (x as usize % 8);
            }
            assert_eq!(
                decode(&encoded, Some(&params), expected.len())
                    .unwrap_or_else(|error| panic!("vertical offset {offset}: {error}")),
                expected,
                "vertical offset {offset}"
            );
        }
    }

    #[test]
    fn group3_2d_pass_skips_the_reference_black_run() {
        let mut params = parameters(1);
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        let encoded = encoded_bits(concat!(
            "0000000000011", // 1D: EOL + tag.
            "1000111000",    // White 3, black 2, white 3.
            "0000000000010", // 2D: EOL + tag.
            "0001",          // Pass: skip reference black [3,5).
            "1"              // V(0): finish the white row.
        ));
        assert_eq!(decode(&encoded, Some(&params), 2).unwrap(), [0x18, 0x00]);
    }

    #[test]
    fn group3_2d_rejects_vertical_and_horizontal_runs_past_columns() {
        let mut params = parameters(1);
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        let first = "000000000001110011"; // EOL + 1D tag + white run 8.
        for (mode, expected_error) in [
            ("011", "vertical transition outside row"),
            ("00110011010", "horizontal second run"),
            (
                "000000000000",
                "unexpected end marker or unsupported 2D extension",
            ),
        ] {
            let encoded = encoded_bits(&format!("{first}0000000000010{mode}"));
            let error = decode(&encoded, Some(&params), 2).unwrap_err();
            assert!(
                error.to_string().contains(expected_error),
                "mode={mode}: {error}"
            );
        }
    }

    #[test]
    fn group3_2d_uncompressed_extension_decodes_t4_exit_codes() {
        let mut params = parameters(2);
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        // T.4 tables 4/5: EOL+1, white 8; EOL+0, extension 111;
        // raw 01, then exit with four white pixels and T=1. Horizontal
        // mode resumes with black 2 and white 0, yielding 01000011.
        let exited = encoded_bits(concat!(
            "0000000000011",
            "10011",
            "0000000000010",
            "0000001111",
            "01",
            "000000000011",
            "001",
            "11",
            "00110101"
        ));
        assert_eq!(decode(&exited, Some(&params), 2).unwrap(), [0x00, 0x43]);

        let mut group4 = parameters(-1);
        group4.insert("Rows".into(), PdfObject::Integer(1));
        group4.insert("BlackIs1".into(), PdfObject::Boolean(true));
        let group4_exited = encoded_bits(concat!(
            "0000001111",
            "01",
            "000000000011",
            "001",
            "11",
            "00110101"
        ));
        assert_eq!(decode(&group4_exited, Some(&group4), 1).unwrap(), [0x43]);

        // A raw code that reaches the row end without an exit requires
        // cross-row state; reject it until that state is implemented.
        let crossing = encoded_bits(concat!(
            "0000000000011",
            "10011",
            "0000000000010",
            "0000001111",
            "01",
            "000001",
            "1"
        ));
        assert!(decode(&crossing, Some(&params), 2).is_err());

        // Selector 110 is reserved, so it cannot decode as uncompressed mode.
        let reserved = encoded_bits(concat!(
            "0000000000011",
            "10011",
            "0000000000010",
            "0000001110",
            "01",
            "000001",
            "1"
        ));
        assert!(decode(&reserved, Some(&params), 2).is_err());
    }

    #[test]
    fn group4_uncompressed_pattern_crosses_row_boundary() {
        let mut params = parameters(-1);
        params.insert("Columns".into(), PdfObject::Integer(4));
        params.insert("Rows".into(), PdfObject::Integer(2));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        // Five white pixels straddle the two rows. Exit with no pixels
        // and continue in basic 2D mode for the remainder of row two.
        let encoded = encoded_bits(concat!("0000001111", "000001", "00000010", "1"));
        assert_eq!(decode(&encoded, Some(&params), 2).unwrap(), [0x00, 0x00]);

        // The exit code contributes the final four white pixels of row one;
        // its T bit does not change the imaginary white start of row two.
        let exit_at_boundary = encoded_bits(concat!("0000001111", "000000000011", "1"));
        assert_eq!(
            decode(&exit_at_boundary, Some(&params), 2).unwrap(),
            [0x00, 0x00]
        );

        // An exit code can itself straddle a row. Its trailing white
        // pixels are emitted before its T bit resumes basic 2D coding.
        let exit_crossing = encoded_bits(concat!("0000001111", "001", "000000000011", "1"));
        assert_eq!(
            decode(&exit_crossing, Some(&params), 2).unwrap(),
            [0x20, 0x10]
        );
        assert!(decode(&encoded, Some(&params), 1).is_err());
        assert!(decode(&encoded[..2], Some(&params), 2).is_err());
    }

    #[test]
    fn group4_uncompressed_code_spans_three_rows() {
        let mut params = parameters(-1);
        params.insert("Columns".into(), PdfObject::Integer(2));
        params.insert("Rows".into(), PdfObject::Integer(3));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        // T.6 §2.3.1/Table 4: 000001 means five white pixels. The first
        // two rows consume four; the fifth begins row three. A raw black
        // pixel then completes that row, followed by the zero-pixel exit.
        let encoded = encoded_bits(concat!("0000001111", "000001", "1", "00000010"));
        assert_eq!(decode(&encoded, Some(&params), 3).unwrap(), [0, 0, 0x40]);

        // The four-white exit word itself can span four one-pixel rows.
        params.insert("Columns".into(), PdfObject::Integer(1));
        params.insert("Rows".into(), PdfObject::Integer(5));
        let exiting = encoded_bits(concat!("0000001111", "1", "000000000010"));
        assert_eq!(
            decode(&exiting, Some(&params), 5).unwrap(),
            [0x80, 0, 0, 0, 0]
        );
        assert!(decode(&exiting, Some(&params), 4).is_err());
        assert!(decode(&exiting[..2], Some(&params), 5).is_err());

        params.insert("Rows".into(), PdfObject::Integer(0));
        assert_eq!(
            decode(&exiting, Some(&params), 5).unwrap(),
            [0x80, 0, 0, 0, 0]
        );

        // PDF Rows terminates a block after four lines even when the
        // encoded uncompressed word has more pixels for a fifth line.
        params.insert("Rows".into(), PdfObject::Integer(4));
        assert_eq!(decode(&exiting, Some(&params), 4).unwrap(), [0x80, 0, 0, 0]);
    }

    #[test]
    fn group4_uncompressed_cross_rows_match_independent_t6_table_encoder() {
        // Independent reference encoder for T.6 §2.3.1/Table 4 only. Build
        // codewords from source pixels, with no row boundary in this encoder:
        // 0^n1 emits n white + one black (n=0..4), 000001 emits five white,
        // and 0^(6+n)1T exits after n white (n=0..4).
        for width in 1usize..=9 {
            for pattern in 0..4 {
                let rows = 5;
                let pixels: Vec<bool> = (0..width * rows)
                    .map(|index| match pattern {
                        0 => false,
                        1 => true,
                        2 => index % 2 == 0,
                        _ => (index * 7 + width * 3) % 11 < 5,
                    })
                    .collect();
                let mut bits = String::from("0000001111"); // T.6 entry from 2D.
                let mut at = 0;
                loop {
                    let start = at;
                    while at < pixels.len() && !pixels[at] {
                        at += 1;
                    }
                    let mut whites = at - start;
                    while whites >= 5 {
                        bits.push_str("000001");
                        whites -= 5;
                    }
                    if at == pixels.len() {
                        bits.push_str(&"0".repeat(6 + whites));
                        bits.push_str("10"); // Exit tag T=0; no following run.
                        break;
                    }
                    bits.push_str(&"0".repeat(whites));
                    bits.push('1'); // Black pixel from the source raster.
                    at += 1;
                }
                bits.push_str("000000000001000000000001"); // Exact T.6 EOFB.
                let encoded = encoded_bits(&bits);
                let expected: Vec<u8> = pixels
                    .chunks(width)
                    .flat_map(|row| {
                        row.chunks(8).map(|chunk| {
                            chunk.iter().enumerate().fold(0u8, |byte, (bit, black)| {
                                byte | (u8::from(*black) << (7 - bit))
                            })
                        })
                    })
                    .collect();
                let mut params = parameters(-1);
                params.insert("Columns".into(), PdfObject::Integer(width as i64));
                params.insert("Rows".into(), PdfObject::Integer(0));
                params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
                params.insert("BlackIs1".into(), PdfObject::Boolean(true));
                assert_eq!(
                    decode(&encoded, Some(&params), expected.len())
                        .unwrap_or_else(|error| panic!("width={width} pattern={pattern}: {error}")),
                    expected,
                    "width={width} pattern={pattern}"
                );
                assert!(decode(&encoded, Some(&params), expected.len() - 1).is_err());
            }
        }
    }

    #[test]
    fn group3_1d_uncompressed_extension_returns_to_run_codes() {
        let mut params = parameters(2);
        params.insert("Rows".into(), PdfObject::Integer(1));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        // White 3; 1D extension; raw black; exit with two whites and
        // black T; black run 2. T.4 table 5 yields 00010011.
        let encoded = encoded_bits(concat!(
            "0000000000011",
            "1000",
            "000000001111",
            "1",
            "0000000011",
            "11"
        ));
        assert_eq!(decode(&encoded, Some(&params), 1).unwrap(), [0x13]);

        params.insert("Rows".into(), PdfObject::Integer(2));
        let two_rows = encoded_bits(concat!(
            "0000000000011",
            "1000",
            "000000001111",
            "1",
            "0000000011",
            "11",
            "0000000000010",
            "1111"
        ));
        assert_eq!(decode(&two_rows, Some(&params), 2).unwrap(), [0x13, 0x13]);
    }

    #[test]
    fn group3_uncompressed_exit_at_row_end_resets_next_row_color() {
        let mut params = parameters(2);
        params.insert("Columns".into(), PdfObject::Integer(4));
        params.insert("Rows".into(), PdfObject::Integer(2));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        // The exit's T=1 has no run left in row one. T.4 starts row two
        // after EOL+0 with its own imaginary white starting element.
        let encoded = encoded_bits(concat!(
            "0000000000011", // EOL + 1D
            "000000001111",  // 1D extension
            "000000000011",  // four white pixels, exit with T=1
            "0000000000010", // EOL + 2D
            "1"              // V(0): second row remains white
        ));
        assert_eq!(decode(&encoded, Some(&params), 2).unwrap(), [0x00, 0x00]);

        let mut mixed = parameters(3);
        mixed.insert("Columns".into(), PdfObject::Integer(4));
        mixed.insert("Rows".into(), PdfObject::Integer(3));
        mixed.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        mixed.insert("EndOfLine".into(), PdfObject::Boolean(true));
        mixed.insert("BlackIs1".into(), PdfObject::Boolean(true));
        let from_2d = encoded_bits(concat!(
            "0000000000011",
            "1011", // 1D white reference row
            "0000000000010",
            "0000001111",
            "000000000011", // 2D exit at row end
            "0000000000010",
            "1" // next 2D row starts with white a0
        ));
        assert_eq!(decode(&from_2d, Some(&mixed), 3).unwrap(), [0x00; 3]);
    }

    #[test]
    fn uncompressed_rows_match_independent_tiff_encoder() {
        // OxiArc oxiarc-tiff 0.4.2 (Apache-2.0), CCITT uncompressed mode
        // enabled, MSB-first. Four 16-pixel rows were encoded independently.
        let expected = [0xaa, 0x55, 0xcc, 0x33, 0xf0, 0x0f, 0x99, 0x66];
        let group3_1d = [
            0x00, 0x10, 0x0f, 0xaa, 0x55, 0x02, 0x00, 0x13, 0x5d, 0xfb, 0xdf, 0x00, 0x13, 0x57,
            0x36, 0x00, 0x20, 0x1f, 0x32, 0xcc, 0x04,
        ];
        let group3_2d = [
            0x00, 0x18, 0x07, 0xd5, 0x2a, 0x81, 0x00, 0x0a, 0xed, 0xdc, 0x00, 0x50, 0xc3, 0x80,
            0x08, 0x0f, 0x99, 0x66, 0x02,
        ];
        let group4 = [
            0x03, 0xea, 0x95, 0x40, 0xae, 0xdd, 0xe1, 0x87, 0x03, 0xe6, 0x59, 0x80, 0x80, 0x04,
            0x00, 0x40,
        ];
        for (k, encoded) in [(0, &group3_1d[..]), (4, &group3_2d[..]), (-1, &group4[..])] {
            let mut params = parameters(k);
            params.insert("Columns".into(), PdfObject::Integer(16));
            params.insert("Rows".into(), PdfObject::Integer(4));
            params.insert("EndOfLine".into(), PdfObject::Boolean(k >= 0));
            params.insert("EndOfBlock".into(), PdfObject::Boolean(k < 0));
            params.insert("BlackIs1".into(), PdfObject::Boolean(true));
            assert_eq!(
                decode(encoded, Some(&params), expected.len()).unwrap(),
                expected,
                "K={k}"
            );
        }
    }

    #[test]
    fn group3_2d_matches_libtiff_mixed_rows() {
        // Generated from eight known 32-pixel rows with libtiff 4.5.1:
        // Compression=CCITT Group 3, T4Options=1 (2D), FillOrder=MSB-first.
        let encoded = [
            0x00, 0x18, 0xd8, 0x00, 0x8d, 0xb3, 0x6c, 0xdb, 0x36, 0xc0, 0x07, 0x0e, 0xdd, 0xbb,
            0x63, 0x80, 0x08, 0x10, 0x88, 0xb0, 0x01, 0x9a, 0xbb, 0x76, 0xed, 0xd8, 0x00, 0x84,
            0x44, 0x60, 0x03, 0x35, 0x40, 0x68, 0x00, 0x4c, 0xa3, 0x0a,
        ];
        let expected = [
            0x00, 0x00, 0x00, 0x00, 0x0f, 0x0f, 0x0f, 0x0f, 0x1e, 0x1e, 0x1e, 0x1e, 0xff, 0xff,
            0xff, 0xff, 0xf0, 0xf0, 0xf0, 0xf0, 0x00, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00, 0x01,
            0x40, 0x00, 0x00, 0x02,
        ];
        let mut params = parameters(2);
        params.insert("Columns".into(), PdfObject::Integer(32));
        params.insert("Rows".into(), PdfObject::Integer(8));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        for k in [1, 2, 4, 8, i64::MAX] {
            params.insert("K".into(), PdfObject::Integer(k));
            assert_eq!(
                decode(&encoded, Some(&params), expected.len()).unwrap(),
                expected,
                "K={k}"
            );
        }
        assert!(decode(&encoded, Some(&params), expected.len() - 1).is_err());
    }

    #[test]
    fn group3_and_group4_match_libtiff_across_widths_and_row_patterns() {
        // Generated by generate_ccitt_group3_libtiff.c with libtiff 4.5.1.
        // The source image is independent of this decoder; each of 150 cases
        // has alternating, full-width, edge and varying runs over twelve rows.
        let fixture = include_str!("../../../tests/fixtures/issue882/ccitt-group3-libtiff.txt");
        for line in fixture.lines() {
            let mut fields = line.split_whitespace();
            let mode: i64 = fields
                .next()
                .unwrap()
                .strip_prefix("mode=")
                .unwrap()
                .parse()
                .unwrap();
            let align: i64 = fields
                .next()
                .unwrap()
                .strip_prefix("align=")
                .unwrap()
                .parse()
                .unwrap();
            let width: i64 = fields
                .next()
                .unwrap()
                .strip_prefix("width=")
                .unwrap()
                .parse()
                .unwrap();
            let decode_hex = |value: &str| {
                value
                    .as_bytes()
                    .chunks_exact(2)
                    .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                    .collect::<Vec<_>>()
            };
            let encoded = decode_hex(fields.next().unwrap().strip_prefix("encoded=").unwrap());
            let expected = decode_hex(fields.next().unwrap().strip_prefix("expected=").unwrap());
            assert!(fields.next().is_none());
            let k_values: &[i64] = match mode {
                0 => &[0],
                1 => &[1, 2, 4, i64::MAX],
                2 => &[-1, i64::MIN],
                _ => panic!("unexpected CCITT mode {mode}"),
            };
            for k in k_values {
                for eol in if mode == 2 {
                    &[false][..]
                } else {
                    &[false, true][..]
                } {
                    for rows in [0, 12] {
                        let mut params = parameters(*k);
                        params.insert("Columns".into(), PdfObject::Integer(width));
                        params.insert("Rows".into(), PdfObject::Integer(rows));
                        if mode == 2 {
                            params.insert("EndOfBlock".into(), PdfObject::Boolean(true));
                        }
                        params.insert("EndOfLine".into(), PdfObject::Boolean(*eol));
                        params.insert("EncodedByteAlign".into(), PdfObject::Boolean(align == 1));
                        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
                        let decoded = decode(&encoded, Some(&params), expected.len())
                        .unwrap_or_else(|cause| {
                            panic!("mode={mode} align={align} width={width} K={k} EndOfLine={eol} Rows={rows}: {cause}")
                        });
                        assert_eq!(
                        decoded, expected,
                        "mode={mode} align={align} width={width} K={k} EndOfLine={eol} Rows={rows}"
                    );
                    }
                }
            }
            if matches!(width, 1 | 9 | 33) {
                let stride = (width as usize).div_ceil(8);
                for rows in [1, 6, 12] {
                    let mut params = parameters(k_values[0]);
                    params.insert("Columns".into(), PdfObject::Integer(width));
                    params.insert("Rows".into(), PdfObject::Integer(rows));
                    params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
                    params.insert("EndOfLine".into(), PdfObject::Boolean(mode != 2));
                    params.insert("EncodedByteAlign".into(), PdfObject::Boolean(align == 1));
                    let source = &expected[..rows as usize * stride];
                    let tail_mask = if width % 8 == 0 {
                        0xff
                    } else {
                        0xff << (8 - width % 8)
                    };
                    let inverted: Vec<u8> = source
                        .chunks(stride)
                        .flat_map(|row| {
                            row.iter().enumerate().map(|(index, byte)| {
                                !byte & if index + 1 == stride { tail_mask } else { 0xff }
                            })
                        })
                        .collect();
                    assert_eq!(
                        decode(&encoded, Some(&params), inverted.len()).unwrap(),
                        inverted,
                        "mode={mode} align={align} width={width} Rows={rows} BlackIs1=false"
                    );
                    assert!(decode(&encoded, Some(&params), inverted.len() - 1).is_err());
                }
            }
        }
    }

    #[test]
    fn group3_run_tables_match_libtiff_for_terminal_and_makeup_lengths() {
        use std::collections::BTreeSet;

        let fixture = include_str!("../../../tests/fixtures/issue882/ccitt-run-table-libtiff.txt");
        let mut params = parameters(0);
        params.insert("Columns".into(), PdfObject::Integer(2561));
        params.insert("Rows".into(), PdfObject::Integer(1));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        let mut cases = 0;
        let mut white_codes = BTreeSet::new();
        let mut black_codes = BTreeSet::new();
        for line in fixture.lines() {
            let mut fields = line.split_whitespace();
            let black_run = fields.next().unwrap().strip_prefix("black_run=").unwrap() == "1";
            let length: usize = fields
                .next()
                .unwrap()
                .strip_prefix("length=")
                .unwrap()
                .parse()
                .unwrap();
            let hex = fields.next().unwrap().strip_prefix("encoded=").unwrap();
            assert!(fields.next().is_none());
            let encoded: Vec<u8> = hex
                .as_bytes()
                .chunks_exact(2)
                .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                .collect();
            let mut codes = Bits {
                data: &encoded,
                pos: 0,
            };
            codes.eol().unwrap();
            let mut x = 0;
            let mut black = false;
            while x < 2561 {
                loop {
                    let value = if black {
                        maps::black::decode(&mut codes).unwrap()
                    } else {
                        maps::white::decode(&mut codes).unwrap()
                    };
                    if black {
                        black_codes.insert(value);
                    } else {
                        white_codes.insert(value);
                    }
                    x += usize::from(value);
                    if value < 64 {
                        break;
                    }
                }
                black = !black;
            }
            assert_eq!(x, 2561, "black_run={black_run} length={length}");
            let mut expected = vec![0; 2561_usize.div_ceil(8)];
            for x in 0..2561 {
                if (x < length) == black_run {
                    expected[x / 8] |= 0x80 >> (x % 8);
                }
            }
            assert_eq!(
                decode(&encoded, Some(&params), expected.len()).unwrap(),
                expected,
                "black_run={black_run} length={length}"
            );
            cases += 1;
        }
        assert_eq!(cases, 206);
        for value in 1..64 {
            assert!(
                white_codes.contains(&value),
                "missing white terminal {value}"
            );
            assert!(
                black_codes.contains(&value),
                "missing black terminal {value}"
            );
        }
        assert!(white_codes.contains(&0), "missing white zero terminal");
        for value in (64..=2560).step_by(64) {
            assert!(white_codes.contains(&value), "missing white makeup {value}");
            assert!(black_codes.contains(&value), "missing black makeup {value}");
        }
    }

    #[test]
    fn group3_compound_runs_match_libtiff_pixels() {
        let fixture =
            include_str!("../../../tests/fixtures/issue882/ccitt-group3-compound-libtiff.txt");
        let mut params = parameters(0);
        params.insert("Columns".into(), PdfObject::Integer(8193));
        params.insert("Rows".into(), PdfObject::Integer(1));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        let mut cases = 0;
        for line in fixture.lines() {
            let (runs_field, hex) = line.split_once(" encoded=").unwrap();
            let runs = runs_field
                .strip_prefix("runs=")
                .unwrap()
                .split(',')
                .map(|run| run.parse::<usize>().unwrap())
                .collect::<Vec<_>>();
            let encoded = hex
                .as_bytes()
                .chunks_exact(2)
                .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
                .collect::<Vec<_>>();
            let mut expected = vec![0; 8193_usize.div_ceil(8)];
            let mut x = 0;
            for (index, length) in runs.iter().copied().enumerate() {
                for _ in 0..length {
                    if index % 2 == 1 {
                        expected[x / 8] |= 0x80 >> (x % 8);
                    }
                    x += 1;
                }
            }
            assert_eq!(x, 8193, "{runs_field}");
            assert_eq!(
                decode(&encoded, Some(&params), expected.len()).unwrap(),
                expected,
                "{runs_field}"
            );
            cases += 1;
        }
        assert_eq!(cases, 6);
    }

    #[test]
    fn group3_accepts_zero_black_run_between_white_runs() {
        // T.4 terminal words: white 3 = 1000, black 0 = 0000110111,
        // white 5 = 1100. The zero run leaves duplicate transitions at x=3.
        let encoded = encoded_bits(concat!(
            "000000000001", // EOL.
            "1",            // Mixed-mode 1D tag.
            "1000",         // White 3.
            "0000110111",   // Black 0.
            "1100",         // White 5.
            "000000000001", // EOL.
            "0",            // Mixed-mode 2D tag.
            "0001",         // Pass the duplicate transitions at x=3.
            "1"             // V(0) finishes the white row.
        ));
        let mut params = parameters(1);
        params.insert("Rows".into(), PdfObject::Integer(2));
        params.insert("EndOfBlock".into(), PdfObject::Boolean(false));
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        params.insert("BlackIs1".into(), PdfObject::Boolean(true));
        assert_eq!(decode(&encoded, Some(&params), 2).unwrap(), [0, 0]);
    }

    #[test]
    fn group3_2d_first_row_and_run_lengths_are_checked() {
        let mut params = parameters(2);
        params.insert("EndOfLine".into(), PdfObject::Boolean(true));
        // EOL, a 2D tag, then V(0): the first row must use 1D coding.
        assert!(decode(&[0x00, 0x14], Some(&params), 2)
            .unwrap_err()
            .to_string()
            .contains("first row must use 1D"));
        assert!(decode(&[0x98, 0x00], Some(&parameters(0)), 2).is_err());
    }
}
