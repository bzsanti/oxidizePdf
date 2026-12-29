//! Text extraction from PDF content streams
//!
//! This module provides functionality to extract text from PDF pages,
//! handling text positioning, transformations, and basic encodings.

mod annotations;
mod recovery;
mod streams;
mod visual_lines;

use streams::{FontScope, PreparedStream};

use std::collections::HashMap;
use std::io::{Read, Seek};
use std::sync::Arc;

pub use recovery::{RecoveredText, RecoveryLocation, TextRecoveryAction, TextRecoveryDiagnostic};

use crate::graphics::Color;
use crate::parser::content::{ContentOperation, ContentParser, TextElement};
use crate::parser::document::PdfDocument;
use crate::parser::objects::{PdfDictionary, PdfObject};
use crate::parser::page_tree::ParsedPage;
use crate::parser::ParseResult;
use crate::text::extraction_cmap::{CMapTextExtractor, FontInfo};
use crate::text::graphics_state_stack::GraphicsStateStack;
use crate::text::{flat_reading_order, TextRenderingMode};

/// Controls how carriage returns decoded from PDF text-showing strings are
/// represented in extracted plain text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarriageReturnHandling {
    /// Remove each standalone carriage return.
    Remove,
    /// Replace each standalone carriage return with a collapsible `U+0020` space.
    ReplaceWithSpace,
    /// Preserve standalone carriage returns and normalize CRLF to one line feed.
    NormalizeLineEnding,
}

impl Default for CarriageReturnHandling {
    fn default() -> Self {
        Self::Remove
    }
}

/// Text extraction options
#[derive(Debug, Clone)]
pub struct ExtractionOptions {
    /// Preserve the original layout (spacing and positioning)
    pub preserve_layout: bool,
    /// Minimum space width to insert space character (in text space units)
    pub space_threshold: f64,
    /// Threshold for synthesising an implicit `U+0020` from a `TJ` numeric
    /// kerning offset, expressed as a fraction of the current font size.
    /// A TJ kern advances the text matrix by `-adjustment/1000 * font_size`
    /// without rendering any glyph; many PDFs (academic publishers, LaTeX,
    /// kerned typography) encode inter-word gaps purely as wide negative
    /// kerns rather than literal space bytes. When the synthesised advance
    /// exceeds `tj_space_threshold * font_size`, the extractor inserts one
    /// `U+0020`. Default `0.17` (170 milli-em) also admits word gaps in
    /// tightly justified text, which can be narrower than a font's natural
    /// space advance (#864). Smaller adjustments remain within a word.
    /// This is a geometric heuristic: wide letter spacing can be ambiguous.
    /// Set `0.2` explicitly for the previous, less sensitive threshold, or
    /// choose a higher value for wider tracking. Separate from
    /// `space_threshold` (which governs the
    /// post-glyph gap between separate text-show operators) because the TJ
    /// numeric kern normally carries no glyph advance baseline and needs
    /// a more sensitive threshold (issue #272).
    ///
    /// Negative character spacing (`Tc`) can compensate a TJ advance. In that
    /// case, flat-text inference measures the cumulative numeric run from the
    /// preceding glyph end before its negative Tc contribution. Positive Tc
    /// remains tracking, not evidence of a word boundary. Choosing `0.2` changes
    /// the threshold only; it does not disable this compensation.
    /// For alternating single-glyph TJ arrays with explicitly zero source
    /// widths and a repeated forward advance, the inferred advance is first
    /// subtracted; only the excess is compared with this threshold (#649).
    /// This conservative inference needs at least two matching adjustments
    /// forming a strict majority and no Tc/Tw spacing. Unknown widths,
    /// nonuniform advances, and leading/trailing kerns use the ordinary rule.
    pub tj_space_threshold: f64,
    /// Minimum vertical distance to insert newline (in text space units)
    pub newline_threshold: f64,
    /// Sort text fragments by position (useful for multi-column layouts)
    pub sort_by_position: bool,
    /// Detect and handle columns
    pub detect_columns: bool,
    /// Column separation threshold (in page units)
    pub column_threshold: f64,
    /// Merge hyphenated words at line ends
    pub merge_hyphenated: bool,
    /// Track space insertion decisions in each TextFragment (default: false).
    /// When false: zero overhead. When true: populates `TextFragment::space_decisions`.
    pub track_space_decisions: bool,
    /// Reconstruct visual lines and paragraphs from the raw text fragments
    /// produced by PDF text-show operators. When `true`, the extractor groups
    /// fragments by baseline into single-line fragments, then groups
    /// consecutive lines with normal leading into paragraph-level fragments.
    /// This is what the partition pipeline needs to produce Element values at
    /// paragraph granularity rather than at per-`Tj` granularity (see
    /// [issue #261](https://github.com/bzsanti/oxidizePdf/issues/261)).
    ///
    /// Default `false` for backward compatibility with direct `extract_text`
    /// callers. The `PdfDocument::partition*` entry points force this to
    /// `true`.
    pub reconstruct_paragraphs: bool,
    /// Include content inside `/Artifact` marked-content scopes (page headers,
    /// footers, watermarks, decorative content). Default `false` — Artifact
    /// content is filtered out, as the PDF/UA conformance level recommends
    /// for accessibility tooling and as RAG callers consistently want
    /// (issue #269 Phase 1). Opt-in by setting `true` when extracting
    /// page furniture matters (e.g. forensic auditing, redaction tools).
    pub include_artifacts: bool,
    /// Reorder flat-text output by column so per-column tokens stay adjacent in
    /// multi-column layouts (issue #389). Only affects the flat path
    /// (`preserve_layout = false`); in layout mode `detect_columns` already
    /// reorders. Default `false` → the flat path is byte-identical to before.
    /// When on, `.text` is produced by the fragment pipeline (its shape matches
    /// the layout path's reconstruction, not stream order); `.fragments` stays
    /// empty.
    ///
    /// Column reflow only triggers for column blocks whose rows are spaced at
    /// least one line height apart. Layouts pitched tighter than that are
    /// geometrically indistinguishable from tight-leading prose that merely
    /// contains a wide gap, so they are intentionally left in reading order
    /// rather than risk shredding prose (issue #417); text is never corrupted.
    ///
    /// Column blocks require gaps that align horizontally across rows: a set of
    /// unrelated wide gaps at different X (e.g. a label/value form with varying
    /// label lengths) is left in reading order, never reflowed (#422). A genuine
    /// table whose column corridor drifts more than ~10pt between rows may also
    /// be left un-reordered; text is never corrupted.
    pub reorder_columns: bool,
    /// Stop accumulating decoded text for a page once this many bytes have been
    /// collected, bounding the per-page peak memory of extraction. The limit is
    /// enforced *during* accumulation, not by truncating the finished string, so
    /// a single page with a huge or adversarially inflated content stream cannot
    /// materialise an unbounded `String` before the caller sees it (issue #382).
    ///
    /// Semantics are *undershoot*: extraction stops before the fragment that
    /// would push the accumulated bytes past the limit, so the returned
    /// `text.len() <= max_extracted_bytes` and a multi-byte UTF-8 character is
    /// never split. When the limit cuts extraction short,
    /// [`ExtractedText::truncated`] is set to `true`.
    ///
    /// `None` (default) means no limit — output is byte-identical to before.
    /// The `text.len() <= max_extracted_bytes` invariant holds on **every** path
    /// (flat, `reorder_columns`, `preserve_layout`): the layout paths rebuild
    /// `.text` from the already-bounded fragment set and are then clamped to the
    /// limit at a UTF-8 char boundary as a final safety net.
    ///
    /// Because whole decoded runs are the unit of truncation, a page whose text
    /// is a single run larger than the whole budget (e.g. one huge `Tj`, or an
    /// `/ActualText` override) comes back with `text == ""` and
    /// `truncated == true` rather than a partial run — the limit is never
    /// satisfied by splitting a run mid-character.
    pub max_extracted_bytes: Option<usize>,
}

impl Default for ExtractionOptions {
    fn default() -> Self {
        Self {
            preserve_layout: false,
            space_threshold: 0.3,
            tj_space_threshold: 0.17,
            newline_threshold: 10.0,
            sort_by_position: true,
            detect_columns: false,
            column_threshold: 50.0,
            merge_hyphenated: true,
            track_space_decisions: false,
            reconstruct_paragraphs: false,
            include_artifacts: false,
            reorder_columns: false,
            max_extracted_bytes: None,
        }
    }
}

/// Extracted text with position information.
///
/// Pipeline output: returned by the `extract_text*` entry points on
/// [`Page`](crate::page::Page) / [`PdfDocument`](crate::parser::PdfDocument).
/// `#[non_exhaustive]` so future fields (e.g. per-run diagnostics) can be added
/// without a breaking change — construct one outside the crate via
/// [`ExtractedText::new`].
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ExtractedText {
    /// The extracted text content
    pub text: String,
    /// Text fragments with position information (if preserve_layout is true)
    pub fragments: Vec<TextFragment>,
    /// `true` when extraction stopped early because
    /// [`ExtractionOptions::max_extracted_bytes`] was reached, so `text` is a
    /// bounded prefix of the page's full text rather than the whole page
    /// (issue #382). Always `false` when no limit is set.
    pub truncated: bool,
}

impl ExtractedText {
    /// Build an `ExtractedText` from its text and fragments, with `truncated`
    /// set to `false`. Provided because `ExtractedText` is `#[non_exhaustive]`,
    /// so external callers cannot use a struct literal. Set [`truncated`](Self::truncated)
    /// afterwards if you are synthesizing a bounded result.
    pub fn new(text: String, fragments: Vec<TextFragment>) -> Self {
        Self {
            text,
            fragments,
            truncated: false,
        }
    }
}

/// Metadata about a space insertion decision during text extraction.
/// Only populated when [`ExtractionOptions::track_space_decisions`] is `true`.
#[derive(Debug, Clone)]
pub struct SpaceDecision {
    /// Character offset in the extracted text.
    pub offset: usize,
    /// Actual horizontal gap (dx) in text space units.
    pub dx: f64,
    /// The threshold used at this point.
    pub threshold: f64,
    /// Confidence: `|dx - threshold| / threshold`, clamped to [0.0, 1.0].
    pub confidence: f64,
    /// Whether a space was inserted.
    pub inserted: bool,
}

/// A fragment of text with position information
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct TextFragment {
    /// Text content
    pub text: String,
    /// X position in page coordinates
    pub x: f64,
    /// Y position in page coordinates
    pub y: f64,
    /// Width of the text
    pub width: f64,
    /// Height of the text
    pub height: f64,
    /// Font size
    pub font_size: f64,
    /// Font name (if known) - used for kerning-aware text spacing
    pub font_name: Option<String>,
    /// Whether the font is bold (detected from font name)
    pub is_bold: bool,
    /// Whether the font is italic (detected from font name)
    pub is_italic: bool,
    /// Fill color of the text (from graphics state)
    pub color: Option<Color>,
    /// PDF text rendering mode (`Tr`) active when this fragment was emitted.
    /// Invisible text is retained so OCR layers remain available to callers.
    pub render_mode: TextRenderingMode,
    /// Space insertion decisions (empty unless `track_space_decisions` is true).
    pub space_decisions: Vec<SpaceDecision>,
    /// Marked-content identifier from the innermost ancestor BDC with `/MCID`
    /// (issue #269 Phase 1). `None` for non-tagged PDFs, which preserves the
    /// pre-Phase-1 grouping behavior (`None == None` collapses to legacy keys).
    pub mcid: Option<u32>,
    /// Structural tag of the owning BDC (e.g. `"P"`, `"H1"`, `"Figure"`,
    /// `"Artifact"`). Set on the same ancestor that supplied `mcid`. Phase 3
    /// will consume this for partitioner classification; Phase 1 only carries it.
    pub struct_tag: Option<String>,
}

impl TextFragment {
    /// Create a text fragment with default style and metadata.
    pub fn new(
        text: impl Into<String>,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        font_size: f64,
    ) -> Self {
        Self {
            text: text.into(),
            x,
            y,
            width,
            height,
            font_size,
            font_name: None,
            is_bold: false,
            is_italic: false,
            color: None,
            render_mode: TextRenderingMode::Fill,
            space_decisions: Vec::new(),
            mcid: None,
            struct_tag: None,
        }
    }
}

/// One entry on the marked-content stack maintained by `TextState`.
///
/// PDF marked-content operators (BDC/BMC/EMC) form a balanced LIFO stack
/// per content stream. Each entry remembers the tag (`"P"`, `"H1"`,
/// `"Artifact"`, …), the optional `MCID` for fragment grouping, the
/// optional `/ActualText` substitution string, and a computed
/// `is_artifact` flag that inherits from any ancestor (so nested
/// `/P` inside `/Artifact` is still filtered out).
#[derive(Debug, Clone)]
struct MarkedContentEntry {
    /// The BDC/BMC tag (e.g. `"P"`, `"Figure"`, `"Artifact"`, `"Span"`).
    tag: String,
    /// MCID from `/MCID <int>` if present in the BDC props.
    mcid: Option<u32>,
    /// Decoded ActualText from `/ActualText (...)` if present. Decoded
    /// once at BDC time (UTF-16BE BOM detection in `decode_pdf_string`)
    /// rather than per-fragment.
    #[allow(dead_code)] // Task 9 reads this via pending_actualtext flush path
    actual_text: Option<String>,
    /// True if this entry's tag == `"Artifact"` OR any ancestor on the
    /// stack at push time had `is_artifact == true`. Inheritance lets the
    /// emitter check only the innermost entry to decide filtering.
    is_artifact: bool,
}

/// A pending ActualText run. Created when a BDC pushes an entry with
/// `actual_text == Some(_)`; drained and emitted as a single synthetic
/// `TextFragment` when the matching EMC pops the entry.
///
/// Spec §3a/§4 (collapse-on-EMC): per-`Tj` emission inside an ActualText
/// scope is suppressed; on scope close we emit one fragment whose `text`
/// is the substitution string, `x`/`y` is the first `Tj` origin, and
/// `width` is the sum of suppressed text widths.
#[derive(Debug, Clone)]
struct PendingActualText {
    /// Substitution text from the BDC's `/ActualText` (already decoded).
    text: String,
    /// Pen origin of the first suppressed `Tj` (page-space).
    first_x: f64,
    /// Same for Y.
    first_y: f64,
    /// Accumulated effective width of suppressed `Tj` runs.
    width: f64,
    /// Effective font size at the time the first `Tj` was suppressed.
    font_size: f64,
    /// Font name + style at first `Tj`. Set on first suppression.
    font_name: Option<String>,
    /// Bold/italic from the font name at first suppression.
    is_bold: bool,
    is_italic: bool,
    /// Fill color at first suppression.
    color: Option<Color>,
    /// Rendering mode active at the first suppressed text-show operation.
    render_mode: TextRenderingMode,
    /// Depth in `mc_stack` at which this run was opened. When the entry at
    /// this depth is popped, the pending run is flushed.
    stack_depth: usize,
    /// Whether a `Tj`/`TJ`/`'`/`"` has been observed yet inside the scope.
    /// Until the first one fires, the run has no origin to record.
    populated: bool,
    space_threshold: f64,
}

#[derive(Default)]
struct StructureActualText {
    owners: HashMap<usize, crate::parser::objects::PdfObject>,
    cache: HashMap<u32, Option<String>>,
}

impl StructureActualText {
    fn get<R: Read + Seek>(
        &mut self,
        mcid: u32,
        document: &PdfDocument<R>,
        max_bytes: Option<usize>,
    ) -> Result<Option<String>, ()> {
        if let Some(cached) = self.cache.get(&mcid) {
            return Ok(cached.clone());
        }
        let Some(owner) = self.owners.get(&(mcid as usize)) else {
            self.cache.insert(mcid, None);
            return Ok(None);
        };
        let Ok(owner) = document.resolve(owner) else {
            self.cache.insert(mcid, None);
            return Ok(None);
        };
        let Some(crate::parser::objects::PdfObject::String(value)) =
            owner.as_dict().and_then(|dict| dict.get("ActualText"))
        else {
            self.cache.insert(mcid, None);
            return Ok(None);
        };
        if max_bytes
            .is_some_and(|limit| value.as_bytes().len() > limit.saturating_mul(4).saturating_add(2))
        {
            return Err(());
        }
        let version = document.effective_version().map_err(|_| ())?;
        let decoded =
            crate::parser::objects::decode_text_string_with_version(value.as_bytes(), &version);
        self.cache.insert(mcid, Some(decoded.clone()));
        Ok(Some(decoded))
    }
}

#[derive(Clone, Copy)]
struct PendingTjGap {
    origin: (f64, f64),
    width: f64,
    is_word_gap: bool,
    fragment: Option<usize>,
}

impl PendingTjGap {
    fn extend_fragment(self, fragments: &mut [TextFragment]) {
        if let Some(fragment) = self.fragment.and_then(|index| fragments.get_mut(index)) {
            if !fragment.text.ends_with(char::is_whitespace) {
                fragment.text.push(' ');
                fragment.width += self.width;
            }
        }
    }
}

/// Text extraction state
struct TextState {
    /// Current text matrix
    text_matrix: [f64; 6],
    /// Current text line matrix
    text_line_matrix: [f64; 6],
    /// Current transformation matrix (CTM)
    ctm: [f64; 6],
    /// Text leading (line spacing)
    leading: f64,
    /// Character spacing
    char_space: f64,
    /// Word spacing
    word_space: f64,
    /// Horizontal scaling
    horizontal_scale: f64,
    /// Text rise
    text_rise: f64,
    /// Current font size
    font_size: f64,
    /// Current font name
    font_name: Option<String>,
    /// Current PDF text rendering mode.
    render_mode: TextRenderingMode,
    /// Fill color (for text rendering)
    fill_color: Option<Color>,
    /// Graphics state stack for `q`/`Q` operators. Each entry holds the CTM
    /// and other graphics state items that the text extractor needs to restore.
    /// Per PDF spec §8.4.4, `q` pushes the full graphics state and `Q` pops it;
    /// here we save only the fields that influence text extraction.
    ///
    /// Bounded: see [`GraphicsStateStack`] for the depth cap and for why the
    /// pushes it refuses have to be counted (issue #455).
    saved_states: GraphicsStateStack<SavedGraphicsState>,
    /// Marked-content stack (issue #269 Phase 1). Pushed on BMC/BDC,
    /// popped on EMC. Empty on entry to each page.
    mc_stack: Vec<MarkedContentEntry>,
    /// Pending ActualText run if any BDC ancestor declared `/ActualText`.
    /// At most one active run at a time — nested ActualText replaces the
    /// outer (innermost wins, per spec §4).
    pending_actualtext: Option<PendingActualText>,
    /// A trailing TJ gap is text only if a later glyph uses its final origin.
    pending_tj_origin: Option<PendingTjGap>,
    /// End of the preceding glyph before a negative Tc contribution.
    negative_spacing_origin: Option<(f64, f64)>,
}

impl TextState {
    fn consume_tj_gap(&mut self, origin: (f64, f64)) -> Option<PendingTjGap> {
        self.pending_tj_origin.take().filter(|pending| {
            pending.is_word_gap
                && (pending.origin.0 - origin.0).abs() <= SAME_LINE_EPS
                && (pending.origin.1 - origin.1).abs() <= SAME_LINE_EPS
        })
    }

    fn validate_geometry(&self) -> ParseResult<()> {
        let scalars = [
            self.font_size,
            self.leading,
            self.char_space,
            self.word_space,
            self.horizontal_scale,
            self.text_rise,
        ];
        if self
            .text_matrix
            .iter()
            .chain(self.text_line_matrix.iter())
            .chain(self.ctm.iter())
            .chain(scalars.iter())
            .all(|v| v.is_finite())
            && self
                .negative_spacing_origin
                .is_none_or(|(x, y)| x.is_finite() && y.is_finite())
        {
            Ok(())
        } else {
            Err(geometry_error())
        }
    }

    /// `q` (§8.4.4): snapshot the graphics state.
    ///
    /// The snapshot is built lazily so that past the depth cap it is not built
    /// at all: a `q` flood must not pay for the font-name clone of an entry the
    /// stack is about to refuse (issue #455).
    ///
    /// That laziness is what forces the stack out of the state and back: the
    /// closure calls [`SavedGraphicsState::capture`], which borrows the WHOLE
    /// `TextState` — the ten fields of the snapshot are defined in one place on
    /// purpose, so the `q` path and the implicit save around `Do` cannot drift
    /// apart — and that borrow overlaps the mutable borrow of `saved_states`.
    /// Moving a four-word stack twice per `q` is the price of not duplicating
    /// the snapshot definition. The plain extractor reads its three fields
    /// inline instead, so its borrows are disjoint and it needs none of this.
    fn save_graphics_state(&mut self) {
        let mut stack = std::mem::take(&mut self.saved_states);
        stack.push_with(|| SavedGraphicsState::capture(self));
        self.saved_states = stack;
    }
}

/// Graphics state saved by `q` and restored by `Q` (issues #262, #452).
///
/// Holds the CTM, the fill colour, and the TEXT STATE parameters. The text
/// state is graphics state per ISO 32000-1 §9.3 and Table 52 — leading,
/// character and word spacing, horizontal scaling, font and size, text rise
/// and render mode all live there, so `Q` must put them back. Before #452 only
/// the CTM and the colour were restored, and a leading set inside a `q … Q`
/// block kept driving line breaks after the block closed.
///
/// `text_matrix` and `text_line_matrix` are deliberately NOT here: they are
/// text OBJECT state, established by `BT` and discarded by `ET` (§9.4.1), not
/// graphics state. Restoring them on `Q` would be a different bug.
///
/// Character/word spacing and text rise affect the emitted geometry; render
/// mode is retained on fragments. Restoring these fields is observable after
/// both explicit q/Q and the implicit save around a Form XObject.
struct SavedGraphicsState {
    ctm: [f64; 6],
    fill_color: Option<Color>,
    leading: f64,
    char_space: f64,
    word_space: f64,
    horizontal_scale: f64,
    text_rise: f64,
    font_size: f64,
    font_name: Option<String>,
    render_mode: TextRenderingMode,
}

impl SavedGraphicsState {
    /// Snapshot the graphics state, for `q` and for the implicit save around
    /// `Do` (§8.10.1). Both callers go through here so the two can never drift
    /// into disagreeing about what the graphics state contains.
    fn capture(state: &TextState) -> Self {
        Self {
            ctm: state.ctm,
            fill_color: state.fill_color,
            leading: state.leading,
            char_space: state.char_space,
            word_space: state.word_space,
            horizontal_scale: state.horizontal_scale,
            text_rise: state.text_rise,
            font_size: state.font_size,
            font_name: state.font_name.clone(),
            render_mode: state.render_mode,
        }
    }

    /// Put the snapshot back. Consumes it, so the `String` moves instead of
    /// being cloned.
    ///
    /// Note the fields it does NOT touch: the text matrices (text object state,
    /// §9.4.1), the marked-content stack (its nesting is independent of
    /// `q`/`Q`, §14.6) and the saved-state stack itself.
    fn restore_into(self, state: &mut TextState) {
        state.ctm = self.ctm;
        state.fill_color = self.fill_color;
        state.leading = self.leading;
        state.char_space = self.char_space;
        state.word_space = self.word_space;
        state.horizontal_scale = self.horizontal_scale;
        state.text_rise = self.text_rise;
        state.font_size = self.font_size;
        state.font_name = self.font_name;
        state.render_mode = self.render_mode;
    }
}

/// Mutable accumulator threaded through `process_operations` so the op loop
/// can be driven recursively (page content stream → Form XObjects) while
/// carrying text state, position, and accumulated output. Bundled into one
/// struct so the op match moves verbatim into the recursive method (#319).
struct OpRunState {
    state: TextState,
    in_text_object: bool,
    /// True until the first show-text operator after `BT`. A backward jump at
    /// this boundary is an independent positioned run, not intra-object
    /// kerning, and can therefore delimit a grid cell (issue #495).
    at_text_object_start: bool,
    last_x: f64,
    last_y: f64,
    /// Font that drew the preceding glyph run. This travels through Form
    /// XObject recursion because the next page-level run is compared with the
    /// form's final pen position (issue #602).
    last_shown_font_name: Option<String>,
    extracted_text: String,
    fragments: Vec<TextFragment>,
    /// Set once the per-page byte budget (`max_extracted_bytes`) has cut text
    /// accumulation short. Propagates through Form XObject recursion and into
    /// [`ExtractedText::truncated`] (issue #382).
    truncated: bool,
    /// Closed line groups for the reading-order option (issue #448). Empty and
    /// untouched unless `ExtractionOptions::reading_order` is on. Each group
    /// records the byte range of its text in `extracted_text` plus its page-space
    /// box, so the finalizer can permute groups without rebuilding their text —
    /// the identity permutation is byte-identical (design §5.2).
    line_groups: Vec<LineGroupGeom>,
    /// The group currently being accumulated (opens on the first glyph after a
    /// newline separator). Flushed into `line_groups` at page end.
    cur_group: Option<LineGroupGeom>,
    visual_space_thresholds: Vec<f64>,
}

/// One flat-path line group for the reading-order option (issue #448): the byte
/// range of its text within `extracted_text`, and the page-space box the
/// ordering primitive sees. Byte offsets (not owned text) keep the identity
/// permutation provably byte-identical — the finalizer joins the recorded
/// slices with `'\n'`, which is exactly the separator the flat path put between
/// groups in the first place.
#[derive(Debug, Clone, Copy)]
struct LineGroupGeom {
    start: usize,
    end: usize,
    min_x: f64,
    max_x: f64,
    min_y: f64,
    max_y: f64,
    font_size: f64,
}

impl Default for TextState {
    fn default() -> Self {
        Self {
            text_matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            text_line_matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            ctm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            leading: 0.0,
            char_space: 0.0,
            word_space: 0.0,
            horizontal_scale: 100.0,
            text_rise: 0.0,
            font_size: 0.0,
            font_name: None,
            render_mode: TextRenderingMode::Fill,
            fill_color: None,
            saved_states: GraphicsStateStack::default(),
            mc_stack: Vec::new(),
            pending_actualtext: None,
            pending_tj_origin: None,
            negative_spacing_origin: None,
        }
    }
}

/// Parse font style (bold/italic) from font name
///
/// Detects bold and italic styles from common font naming patterns.
/// Works with PostScript font names (e.g., "Helvetica-Bold", "Times-BoldItalic")
/// and TrueType names (e.g., "Arial Bold", "Courier Oblique").
///
/// # Examples
///
/// ```
/// use oxidize_pdf::text::extraction::parse_font_style;
///
/// assert_eq!(parse_font_style("Helvetica-Bold"), (true, false));
/// assert_eq!(parse_font_style("Times-BoldItalic"), (true, true));
/// assert_eq!(parse_font_style("Courier"), (false, false));
/// assert_eq!(parse_font_style("Arial-Italic"), (false, true));
/// ```
///
/// # Returns
///
/// Tuple of (is_bold, is_italic)
pub fn parse_font_style(font_name: &str) -> (bool, bool) {
    let name_lower = font_name.to_lowercase();

    // Detect bold from common patterns
    let is_bold = name_lower.contains("bold")
        || name_lower.contains("-b")
        || name_lower.contains(" b ")
        || name_lower.ends_with(" b");

    // Detect italic/oblique from common patterns
    let is_italic = name_lower.contains("italic")
        || name_lower.contains("oblique")
        || name_lower.contains("-i")
        || name_lower.contains(" i ")
        || name_lower.ends_with(" i");

    (is_bold, is_italic)
}

/// Relative font-size difference below which two lines still count as the same
/// typographic style. Absorbs the sub-point jitter a scaled text matrix
/// produces (11.96 vs 12.0) without absorbing a real size step: the smallest
/// step in common use is 12 → 13pt (8%).
const PARAGRAPH_STYLE_SIZE_TOLERANCE: f64 = 0.05;

/// Whether two consecutive lines share the typographic style that makes them
/// one paragraph.
///
/// A paragraph is a run of lines set in the same face; a change of size or
/// weight marks a new block. Vertical gap alone cannot tell a heading from its
/// body — a title set 40pt above 10pt body text falls inside the same 1.5×
/// median-line-height window as ordinary line spacing (issue #436).
///
/// The cost of the two errors is asymmetric, which is why this splits on a
/// signal as weak as a weight change. An over-split leaves two adjacent
/// fragments that downstream chunking can still group. An under-split is
/// irreversible: the merged fragment inherits the heading's size and weight,
/// so `partition` classifies the whole block as a `Title` and its text becomes
/// the `heading_path` breadcrumb of everything that follows.
fn same_paragraph_style(a: &TextFragment, b: &TextFragment) -> bool {
    if a.is_bold != b.is_bold || a.render_mode != b.render_mode {
        return false;
    }
    let scale = a.font_size.abs().max(b.font_size.abs());
    if scale <= 0.0 {
        return true; // no usable size on either line: gap decides
    }
    (a.font_size - b.font_size).abs() / scale <= PARAGRAPH_STYLE_SIZE_TOLERANCE
}

/// Whether the configured Y gap permits removing a line-wrap hyphen.
/// Close horizontal row resets may add a newline, but do not establish that
/// a literal hyphen is soft. This legacy threshold is shared with final text
/// reconstruction; the early pass protects fusion from later fragment sorting.
fn is_line_wrap_geometry(prev: &TextFragment, next: &TextFragment, newline_threshold: f64) -> bool {
    (prev.y - next.y).abs() > newline_threshold
}

/// Leaf policy for the flat-path reading-order primitive (issue #957).
///
/// `TextExtractor::with_reading_order(true)` permutes line groups with a
/// scale-relative XY-cut. When the cut can no longer split a region (a leaf),
/// the two policies order it differently, and **neither is universally
/// correct**: PDF content-stream order is authoring order, and different
/// producers emit the same visual page in different sequences.
///
/// - [`LeafOrder::Stream`] (default): the leaf is emitted in content-stream
///   order — the shipped behaviour of every release through 5.9.0 and of
///   5.10.0 onward. Streams whose emission already is the reading order (the
///   bulk of born-digital text-layer PDFs) come out correct untouched; a
///   genuinely bottom-to-top shuffled single-column stream stays shuffled.
/// - [`LeafOrder::Bands`]: the leaf's boxes are clustered into horizontal
///   bands (vertical-interval overlap widened by the band tolerance) emitted
///   top-to-bottom, content-stream order preserved within a band — the
///   behaviour issue #899 shipped in 5.9.1. It recovers visual order for
///   shuffled single-column streams but reorders streams that were already
///   correct.
///
/// The limit, measured on the sealed OmniDocBench v1.0 baseline
/// (`docs/benchmarks/bracketing-5.9.1/README.md`): banding improved 90 pages
/// and regressed 112, and the two populations' geometric signatures overlap
/// (leaf-violation-rate medians 0.034 vs 0.029) — no ground-truth-free signal
/// separates them, so the choice is caller policy, not a library default. The
/// enum carries no `Auto` variant for exactly that reason: an automatic pick
/// would advertise a discrimination the primitive does not have (same honesty
/// policy as the #903 engine-selector retirement).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LeafOrder {
    /// Read an unsplittable leaf in content-stream order (behaviour through
    /// 5.9.0; the default since #957).
    #[default]
    Stream,
    /// Read an unsplittable leaf in horizontal bands, top-to-bottom, stream
    /// order inside each band (the 5.9.1 behaviour, issue #899).
    Bands,
}

/// Text extractor for PDF pages with CMap support
pub struct TextExtractor {
    recovery: Option<recovery::RecoveryContext>,
    options: ExtractionOptions,
    /// Emit figure text decoded only through a custom `/Differences` table.
    /// Disabled by default because such text lacks an authoritative Unicode
    /// mapping and can be misleading; callers performing forensic extraction
    /// can opt in with [`Self::with_unreliable_figure_text`].
    include_unreliable_figure_text: bool,
    /// Append URI targets from interactive `/Link` annotations to extracted
    /// page text. Kept here rather than on `ExtractionOptions` so enabling it
    /// is a non-breaking method addition for downstream users of that public
    /// struct (issue #584).
    include_link_annotations: bool,
    /// Extract text drawn by annotation normal appearance streams (`/AP /N`),
    /// such as signature widgets and filled form fields (issue #861). Held
    /// here for the same non-breaking reason as `include_link_annotations`.
    include_annotation_appearances: bool,
    /// Reorder the flat `.text` line groups into reading order (issue #448).
    /// Off by default; set via [`TextExtractor::with_reading_order`]. Held here,
    /// not on the public [`ExtractionOptions`], so enabling it is a
    /// non-breaking method addition rather than a breaking struct-field addition.
    reading_order: bool,
    /// How the reading-order primitive orders leaves it cannot cut (#957).
    /// [`LeafOrder::Stream`] by default, restoring the pre-5.9.1 contract for
    /// callers of [`Self::with_reading_order`]; set
    /// [`Self::with_leaf_order(LeafOrder::Bands)`] for the #899 band recovery.
    /// Same non-bundling rationale as `reading_order` above.
    leaf_order: LeafOrder,
    /// #911: keep source run geometry in positioned results. Held here rather
    /// than in [`ExtractionOptions`] so the surface grows without changing that
    /// exhaustively constructible struct (minor-release SemVer gate).
    preserve_run_geometry: bool,
    visual_line_order: bool,
    /// PlainTextConfig uses only its explicit vertical threshold for line breaks.
    infer_backward_line_wraps: bool,
    /// Policy for CR bytes decoded from text-showing strings. Held outside the
    /// public `ExtractionOptions` so adding it does not break exhaustive struct
    /// literals in downstream crates.
    carriage_return_handling: CarriageReturnHandling,
    /// Normalize non-breaking spaces (U+00A0, U+202F) to ASCII space (U+0020).
    normalize_non_breaking_spaces: bool,
    /// Resolve symbolic simple TrueType codes through the embedded font
    /// program instead of U+FFFD (issue #715).
    symbolic_truetype_fallback: bool,
    incomplete_tounicode_encoding_fallback: bool,
    /// Font cache for the current page (name-keyed, rebuilt per page since names are page-local)
    font_cache: HashMap<String, Arc<FontInfo>>,
    /// Spacing proxies derived once per cached font: the narrowest positive CID
    /// width for Type0, or half the mean positive simple-font width. Avoids
    /// scanning attacker-controlled width tables for each text operation.
    implicit_space_widths: HashMap<String, f64>,
    /// Persistent font cache keyed by PDF object reference — avoids re-parsing the same font
    /// object across pages. Most multi-page PDFs reuse the same font objects.
    font_object_cache: HashMap<(u32, u16), Arc<FontInfo>>,
}

impl TextExtractor {
    /// Create a new text extractor with default options
    pub fn new() -> Self {
        Self {
            options: ExtractionOptions::default(),
            include_unreliable_figure_text: false,
            include_link_annotations: false,
            include_annotation_appearances: false,
            reading_order: false,
            leaf_order: LeafOrder::default(),
            preserve_run_geometry: false,
            visual_line_order: false,
            infer_backward_line_wraps: true,
            carriage_return_handling: CarriageReturnHandling::default(),
            normalize_non_breaking_spaces: false,
            symbolic_truetype_fallback: false,
            incomplete_tounicode_encoding_fallback: false,
            font_cache: HashMap::new(),
            implicit_space_widths: HashMap::new(),
            font_object_cache: HashMap::new(),
            recovery: None,
        }
    }

    /// Create a text extractor with custom options
    pub fn with_options(options: ExtractionOptions) -> Self {
        Self {
            options,
            include_unreliable_figure_text: false,
            include_link_annotations: false,
            include_annotation_appearances: false,
            reading_order: false,
            leaf_order: LeafOrder::default(),
            preserve_run_geometry: false,
            visual_line_order: false,
            infer_backward_line_wraps: true,
            carriage_return_handling: CarriageReturnHandling::default(),
            normalize_non_breaking_spaces: false,
            symbolic_truetype_fallback: false,
            incomplete_tounicode_encoding_fallback: false,
            font_cache: HashMap::new(),
            implicit_space_widths: HashMap::new(),
            font_object_cache: HashMap::new(),
            recovery: None,
        }
    }

    /// Retain one positioned fragment per source text-show run (#911).
    ///
    /// With `preserve_layout` extraction, the kerning-artifact merge, the
    /// emission-region close-run coalescing, and paragraph reconstruction are
    /// all skipped, so independently placed words — e.g. OCR-layer spans —
    /// keep their own x/width/height for search and selection. This matches
    /// the per-word box granularity `pdftotext -bbox` reports for the same
    /// file. Flat `.text` output keeps its default merged form. Default off:
    /// every existing behaviour is unchanged.
    pub fn with_preserve_run_geometry(mut self, enable: bool) -> Self {
        self.preserve_run_geometry = enable;
        self
    }

    /// Enable (or disable) flat-path reading-order reordering (issues #448, #899, #957).
    ///
    /// Off by default. When on, the flat `.text` path permutes its line groups
    /// into reading order (left column before right, top block before bottom)
    /// using the scale-relative XY-cut primitive. How the cut orders a region
    /// it cannot split is [`LeafOrder`]: the default `Stream` keeps
    /// content-stream order for such leaves (behaviour through 5.9.0);
    /// `with_leaf_order(LeafOrder::Bands)` (5.9.1 behaviour, #899) reads them
    /// in horizontal bands top-to-bottom, recovering visual order for
    /// bottom-to-top shuffled streams at the cost of reordering streams that
    /// were already the reading order (#957). The text inside each group is
    /// untouched, and the result is byte-identical whenever the stream order
    /// is already the reading order. Only affects the flat path
    /// (`ExtractionOptions::preserve_layout = false`, no `reorder_columns`);
    /// `PlainTextExtractor::preserve_layout` runs this reordering but pins
    /// `LeafOrder::Stream`, so band selection is available only through this
    /// builder (#957).
    ///
    /// Consuming builder, so it chains after the constructors:
    /// `TextExtractor::with_options(opts).with_reading_order(true)`.
    ///
    /// Known ceiling (issue #448 design §5.1): only reorders groups the
    /// newline heuristic already separated (two columns drawn row-interleaved
    /// fall into one group). `/Rotate ≠ 0` pages are ordered in unrotated
    /// page space.
    pub fn with_reading_order(mut self, enable: bool) -> Self {
        self.reading_order = enable;
        self
    }

    /// Choose how the reading-order primitive orders leaves it cannot split
    /// (issue #957). Only meaningful together with
    /// [`Self::with_reading_order(true)`].
    ///
    /// [`LeafOrder::Stream`] (default) keeps the content-stream emission of a
    /// leaf, the behaviour of every release through 5.9.0.
    /// [`LeafOrder::Bands`] reads the leaf in horizontal bands top-to-bottom,
    /// recovering visual order for bottom-to-top shuffled single-column
    /// streams (issue #899) at the cost of reordering streams that were
    /// already correct. See [`LeafOrder`] for why the library does not pick
    /// for the caller.
    pub fn with_leaf_order(mut self, leaf_order: LeafOrder) -> Self {
        self.leaf_order = leaf_order;
        self
    }

    /// Order horizontal text by visual baseline, then left-to-right within it.
    ///
    /// Disabled by default; the default retains content-stream order. This
    /// flat-output mode takes precedence over `with_reading_order`, and leaves
    /// layout/column modes to their own ordering. It is intended for horizontal
    /// single-column forms, not multi-column or rotated writing. Lines containing
    /// Hebrew or Arabic characters retain their source run order. It does not
    /// perform a bidirectional-text conversion or reverse characters.
    pub fn with_visual_line_order(mut self, enable: bool) -> Self {
        self.visual_line_order = enable;
        self
    }

    /// Recover unmapped ToUnicode codes through an explicit simple-font encoding.
    ///
    /// Disabled by default. Applies only to Type1, MMType1 and TrueType fonts
    /// with WinAnsi, MacRoman, Standard or MacExpert encoding. Existing ToUnicode
    /// mappings win; missing codes use that encoding and its Differences. This
    /// recovery cannot establish that a damaged producer intended those glyphs.
    /// Type0, Type3 and fonts without a supported declared encoding stay strict.
    pub fn with_incomplete_tounicode_encoding_fallback(mut self, enable: bool) -> Self {
        self.incomplete_tounicode_encoding_fallback = enable;
        self
    }

    pub(crate) fn with_backward_line_wraps(mut self, enable: bool) -> Self {
        self.infer_backward_line_wraps = enable;
        self
    }

    /// Enable (or disable) appending URI targets from interactive `/Link`
    /// annotations after a page's visible text.
    ///
    /// The extractor reads only `/Annots /Subtype /Link /A /S /URI /URI`; it
    /// never follows, opens, or otherwise executes a PDF action. Disabled by
    /// default. URI targets retain `/Annots` array order and each is appended
    /// on a new line.
    pub fn with_link_annotation_extraction(mut self, enable: bool) -> Self {
        self.include_link_annotations = enable;
        self
    }

    /// Enable (or disable) extracting text drawn by annotation appearance
    /// streams, such as signature widgets, filled form fields and free-text
    /// notes (issue #861).
    ///
    /// Disabled by default. When enabled, each annotation's normal appearance
    /// (`/AP /N`, or the `/AS` state of an appearance subdictionary) is run
    /// through the same Form XObject machinery as page content, placed at the
    /// annotation's `/Rect` (ISO 32000-1 §12.5.5). Appearance text follows
    /// the page text in `/Annots` order, each annotation on a new line, and
    /// counts against `max_extracted_bytes`.
    ///
    /// `/Link` and `/Popup` annotations and annotations flagged `Hidden` are
    /// skipped. `NoView` annotations are included independently of `Print`.
    /// Invalid appearance entries are skipped. Stream decoding errors propagate;
    /// use [`Self::extract_from_page_with_recovery`] for diagnostic recovery.
    /// Each appearance is finalized independently, including in layout mode,
    /// so hyphen repair and reading-order sorting never cross source boundaries.
    /// Missing font resources use the existing unknown-font decoding fallback;
    /// page-local font names are not inherited by appearances.
    pub fn with_annotation_appearance_extraction(mut self, enable: bool) -> Self {
        self.include_annotation_appearances = enable;
        self
    }

    /// Include text from `/Figure` scopes whose font has no `/ToUnicode` map
    /// and relies on `/Differences` glyph names.
    ///
    /// This fallback can be useful for forensic workflows, but it is disabled
    /// by default because those glyph names are not an authoritative Unicode
    /// mapping and may produce plausible but incorrect text.
    pub fn with_unreliable_figure_text(mut self, enable: bool) -> Self {
        self.include_unreliable_figure_text = enable;
        self
    }

    /// Select how standalone carriage returns decoded from PDF text strings
    /// are represented. CRLF is always normalized to one line feed.
    ///
    /// The default is [`CarriageReturnHandling::Remove`].
    pub fn with_carriage_return_handling(mut self, handling: CarriageReturnHandling) -> Self {
        self.carriage_return_handling = handling;
        self
    }

    /// Enable (or disable) normalizing Unicode non-breaking spaces (`U+00A0`, `U+202F`)
    /// to standard ASCII space (`U+0020`).
    ///
    /// Off by default to preserve exact font encoding contracts. When enabled,
    /// non-breaking spaces in extracted text and fragments are normalized to
    /// standard ASCII spaces (`U+0020`), improving pattern matching and tokenizer
    /// compatibility in downstream NLP/RAG pipelines (issue #687).
    pub fn with_non_breaking_space_normalization(mut self, enable: bool) -> Self {
        self.normalize_non_breaking_spaces = enable;
        self
    }

    /// Enable (or disable) decoding symbolic simple TrueType fonts without
    /// `/Encoding` or `/ToUnicode` through their embedded font program
    /// (issue #715).
    ///
    /// Off by default: such codes are glyph selectors with no authoritative
    /// Unicode assignment, so the strict policy emits U+FFFD for each one.
    /// Office exports post-processed by Ghostscript commonly mark ordinary
    /// Latin subset fonts this way, which makes whole pages unreadable.
    ///
    /// When enabled, each code is resolved to a glyph via the embedded
    /// `FontFile2` (3,0) subtable (at `code` or `0xF000`/`0xF100`/`0xF200` +
    /// `code`) or the (1,0) subtable, per ISO 32000-1 §9.6.6.4. The glyph's
    /// `post` name is used when it has a Unicode assignment; unnamed glyphs
    /// fall back to the code's WinAnsiEncoding (via (3,0)) or MacRomanEncoding
    /// (via (1,0)) character. Codes the program does not map, glyphs the
    /// `post` table names without a Unicode assignment, and fonts without a
    /// parseable embedded program still yield U+FFFD. `/ToUnicode` and valid
    /// `/Differences` names continue to take precedence.
    ///
    /// Genuinely symbolic fonts (dingbats, pictographs) without glyph names
    /// may decode to plausible-looking but wrong Latin characters, which is
    /// why this is opt-in.
    pub fn with_symbolic_truetype_fallback(mut self, enable: bool) -> Self {
        if self.symbolic_truetype_fallback != enable {
            // FontInfo includes the decoded name layer, which depends on this policy.
            self.font_object_cache.clear();
            self.font_cache.clear();
            self.implicit_space_widths.clear();
            self.symbolic_truetype_fallback = enable;
        }
        self
    }

    /// Run the full fragment-merge chain used by the partition pipeline:
    /// kerning fix → line reconstruction → paragraph reconstruction.
    ///
    /// Honors `ExtractionOptions::reconstruct_paragraphs`: when `false`, only
    /// `merge_close_fragments` (the kerning fix) runs and the input is
    /// returned at fragment granularity.
    ///
    /// This method is `pub` so the integration test in
    /// `tests/paragraph_reconstruction_test.rs` can exercise it without going
    /// through a PDF file. Production callers should prefer
    /// `PdfDocument::partition()` and friends, which use this internally.
    pub fn merge_fragments_for_partition(&self, fragments: &[TextFragment]) -> Vec<TextFragment> {
        let kerning_fixed = self.merge_close_fragments(fragments);
        if !self.options.reconstruct_paragraphs {
            return kerning_fixed;
        }
        let lines = self.merge_into_lines(&kerning_fixed);
        self.merge_into_paragraphs(&lines)
    }

    /// Group fragments by baseline into single-line fragments.
    ///
    /// Two fragments are on the same line when their Y centers differ by less
    /// than `0.2 * min(head.height, frag.height)`. The 0.2 ratio absorbs
    /// sub-point baseline jitter from text-matrix arithmetic while keeping
    /// tightly-spaced visual rows (e.g. table cells whose baselines are
    /// separated by ~2-3pt at 9pt font) on distinct logical lines — see
    /// issue #265.
    ///
    /// Fragments are grouped by `(row_id, Y_bucket, mcid)`, where `row_id`
    /// comes from `assign_row_ids` (increments on Y-up-jumps in emission
    /// order). Within a line the tie-break is emission index for tagged PDFs
    /// (any fragment carries an mcid — ISO 32000 mandates logical order) and
    /// X coordinate for non-tagged PDFs. A space is inserted between adjacent
    /// fragments when the X gap exceeds `space_threshold * font_size`.
    ///
    /// The output bounding box for each line is the axis-aligned union of the
    /// input fragments' bounding boxes; `font_size` and `font_name` are
    /// inherited from the line's first fragment.
    fn merge_into_lines(&self, fragments: &[TextFragment]) -> Vec<TextFragment> {
        if fragments.is_empty() {
            return Vec::new();
        }

        // Pre-pass: assign row_id from Y-up-jumps in emission order. This
        // disambiguates columns in multi-column layouts where a single outer
        // BDC makes mcid uniform across visually distinct columns. See
        // `docs/superpowers/specs/2026-05-23-issue-265-line-interleaving-design.md`.
        let row_ids = assign_row_ids(fragments);

        // Whether this page has at least one tagged (mcid-carrying) fragment.
        // `.any()` returns true if even one fragment has mcid=Some; the within-line
        // tie-break then uses emission index for the whole page rather than X.
        // See `docs/superpowers/specs/2026-05-23-issue-265-line-interleaving-design.md`.
        //
        // For tagged PDFs (PDF/UA, ISO 32000-2 tagged), the content stream delivers
        // text in logical reading order, so within a visual line we preserve emission
        // order rather than sorting by X. Out-of-left-to-right glyph placement
        // (common in typeset tagged PDFs where the PDF author lays out glyphs via
        // non-monotone Td/Tm operators) is correctly rendered by keeping emission order.
        //
        // For non-tagged PDFs (all mcid=None), we retain the X-sort fallback
        // because many generators emit glyphs in arbitrary (often right-to-left
        // or random) order and only the X coordinate gives reading order.
        let is_tagged = fragments.iter().any(|f| f.mcid.is_some());

        // Sort for line GROUPING only: row_id, then Y descending, then X.
        // row_id keeps fragments from different visual rows in separate
        // Y-bucket groups; Y descending puts higher-on-page lines first. The
        // X tie-break only makes same-line fragments adjacent for grouping —
        // the authoritative reading order WITHIN each line is decided per line
        // below (#302 symptom 1), so this grouping order is not the final order.
        let mut indexed: Vec<(u32, usize, &TextFragment)> = row_ids
            .iter()
            .copied()
            .zip(fragments.iter().enumerate())
            .map(|(rid, (idx, f))| (rid, idx, f))
            .collect();
        indexed.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then(b.2.y.total_cmp(&a.2.y))
                .then(a.2.x.total_cmp(&b.2.x))
        });

        // Group into visual lines, carrying each fragment's emission index so
        // the per-line ordering decision below can restore emission order.
        let mut lines: Vec<Vec<(usize, &TextFragment)>> = Vec::new();
        let mut last_seen_row_id: Option<u32> = None;
        for (rid, idx, frag) in indexed {
            let same_batch = last_seen_row_id == Some(rid);
            let placed = same_batch
                && lines.last_mut().is_some_and(|line| {
                    let head = line[0].1;
                    let tol = (head.height.min(frag.height)) * 0.2;
                    (head.y - frag.y).abs() < tol
                        && head.mcid == frag.mcid
                        && head.render_mode == frag.render_mode
                });
            if placed {
                lines.last_mut().unwrap().push((idx, frag));
            } else {
                lines.push(vec![(idx, frag)]);
                last_seen_row_id = Some(rid);
            }
        }

        // Decide reading order per visual line (#302 symptom 1).
        //
        // X-sort is wrong when one line mixes fonts whose glyph metrics differ
        // (e.g. an italic particle symbol set in roman body text): the producer
        // gives the font-switched run an x-origin that falls INSIDE the x-span
        // of its neighbours, so sorting by x interleaves it
        // ("to the Z boson" -> "tZboso theon"). The content stream still emits
        // these runs in correct reading order, so when a line's emission order
        // has no DISJOINT backward x-step (only span overlaps, or is already
        // x-monotone) we keep emission order. A disjoint backward step signals
        // a genuinely scrambled stream (right-to-left / random generators), for
        // which x-order stays authoritative. Deciding per line — not per
        // column — prevents one scrambled line from forcing x-sort on the rest.
        lines
            .into_iter()
            .map(|mut line| {
                if is_tagged || line_prefers_emission_order(&line) {
                    line.sort_by_key(|&(idx, _)| idx);
                } else {
                    line.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
                }
                let frags: Vec<&TextFragment> = line.into_iter().map(|(_, f)| f).collect();
                self.build_line_fragment(frags)
            })
            .collect()
    }

    /// Space-glyph advance for `font_name` in text space (point units at
    /// `font_size`), or `None` when unknown. Prefers the font's embedded
    /// `/Widths` entry for code 32; falls back to the Adobe Core-14 AFM space
    /// width for the standard base fonts (Times/Helvetica/Courier/Symbol/
    /// ZapfDingbats), which ship no `/Widths` array (#302 symptom 2).
    fn font_space_advance(&self, font_name: Option<&str>, font_size: f64) -> Option<f64> {
        let info = self.font_cache.get(font_name?)?;
        if let (Some(to_unicode), Some(descendant)) =
            (info.to_unicode.as_ref(), info.descendant_font.as_deref())
        {
            let space_code = to_unicode.source_code_for_unicode(' ')?;
            let cid = cids_for_codes(&space_code, info)?.first()?.1;
            let width = descendant.metrics.cid_widths.as_ref()?.width_for(cid);
            if width > 0.0 {
                return Some(width / 1000.0 * font_size);
            }
        }
        if let Some(ref widths) = info.metrics.widths {
            let first = info.metrics.first_char.unwrap_or(0);
            if first <= 32 {
                if let Some(&w) = widths.get((32 - first) as usize) {
                    if w > 0.0 {
                        return Some(w / 1000.0 * font_size);
                    }
                }
            }
        }
        standard_14_space_width(&info.name).map(|em| em / 1000.0 * font_size)
    }

    /// Font-derived spacing proxy when no space-glyph advance is available.
    /// Type0 retains its narrowest positive CID width (#500); simple fonts use
    /// half the mean positive width. Neither proxy claims a Unicode space code.
    fn implicit_space_advance(&self, font_name: Option<&str>, font_size: f64) -> Option<f64> {
        let width = self.implicit_space_widths.get(font_name?)?;
        Some(width / 1000.0 * font_size.abs())
    }

    /// `dx` (from [`pen_delta`]) is measured in *user space* — the pen's
    /// `text_matrix × CTM` origin already folds in any scale the PDF puts in
    /// `Tm`/CTM rather than `Tf`. `font_space_advance`/`implicit_space_advance`
    /// compute a *text-space* advance from the nominal `Tf` font size alone,
    /// so a document that draws at `Tf 1` with its real point size baked into
    /// `Tm` (a common generator technique) would otherwise compare a
    /// Tm-scaled `dx` against an unscaled threshold, letting an ordinary
    /// sub-point positioning residue between glyph runs cross the threshold
    /// and insert a spurious mid-token space (issue #510). Scaling by the
    /// same `combined_text_scale` x-factor `emit_text_fragment` already
    /// applies to page-space widths, plus the horizontal text scaling (`Tz`)
    /// used by [`advance_pen`], brings both sides of the `dx > threshold`
    /// comparison into the same unit space.
    fn flat_space_gap_threshold(&self, state: &TextState) -> f64 {
        let (x_scale, _) = combined_text_scale(state);
        let x_scale = if x_scale.is_finite() && x_scale > f64::EPSILON {
            x_scale
        } else {
            1.0
        };
        let horizontal_scale = if state.horizontal_scale.is_finite() {
            state.horizontal_scale.abs() / 100.0
        } else {
            1.0
        };
        let threshold = match self.font_space_advance(state.font_name.as_deref(), state.font_size) {
            Some(advance) if advance > 0.0 => 0.5 * advance,
            _ => {
                let legacy = self.options.space_threshold * state.font_size.abs();
                match self.implicit_space_advance(state.font_name.as_deref(), state.font_size) {
                    Some(advance) if advance > 0.0 && legacy > 0.0 => {
                        // Do not let a malformed near-zero `/W` entry make every
                        // positioning residue a word gap. Conversely, never make
                        // the fallback stricter than the established threshold.
                        (0.5 * advance).max(0.1 * state.font_size.abs()).min(legacy)
                    }
                    _ => legacy,
                }
            }
        };
        threshold * x_scale * horizontal_scale
    }

    /// Boundary gaps between separate `TJ` operators are measured from page-space
    /// pen origins, just like flat `Tj` gaps.  Scale the em-based threshold by
    /// the active text matrix, CTM, and horizontal text scale so both sides of
    /// the comparison use page-space units (issue #586).
    fn tj_boundary_space_gap_threshold(&self, state: &TextState) -> f64 {
        if self
            .font_space_advance(state.font_name.as_deref(), state.font_size)
            .is_some()
            || self
                .implicit_space_advance(state.font_name.as_deref(), state.font_size)
                .is_some()
        {
            self.flat_space_gap_threshold(state)
        } else {
            self.tj_space_gap_threshold(state, TJ_BOUNDARY_SPACE_EM)
        }
    }

    /// Infer a repeated advance only when the source font explicitly gives
    /// every glyph zero width. Unicode text and literal spaces cannot establish
    /// that property: simple widths are code-indexed and composite widths are
    /// CID-indexed. Unknown metrics retain the ordinary TJ gap rule.
    ///
    /// Accept only alternating single-glyph/forward-adjustment arrays. At least
    /// two adjustments and a strict majority must match the smallest advance
    /// within 0.05 em; larger outliers remain potential word gaps. Leading or
    /// trailing kerns, explicit Tc/Tw, and ambiguous/nonuniform advances retain
    /// the conservative rule. Non-strict recovery for unresolved horizontal
    /// Type0 descendants additionally requires complete ToUnicode and a dedicated
    /// space glyph; it does not certify missing metrics as zero widths.
    fn detect_tj_uniform_tracking(
        &self,
        array: &[TextElement],
        state: &TextState,
        allow_damaged_type0_recovery: bool,
    ) -> Option<f64> {
        if array.len() < 5
            || array.len() % 2 == 0
            || state.char_space != 0.0
            || state.word_space != 0.0
            || !state.font_size.is_finite()
            || state.font_size <= 0.0
            || !self.options.tj_space_threshold.is_finite()
        {
            return None;
        }
        let font = self.font_cache.get(state.font_name.as_ref()?)?;
        let mut baseline = f64::INFINITY;
        let mut all_explicit_zero = true;
        for (index, item) in array.iter().enumerate() {
            match item {
                TextElement::Text(codes) if index % 2 == 0 => {
                    match glyph_zero_width_status(codes, font) {
                        GlyphZeroWidthStatus::ExplicitZero => {}
                        GlyphZeroWidthStatus::ExplicitNonZero => return None,
                        GlyphZeroWidthStatus::UnknownMetrics => {
                            if !allow_damaged_type0_recovery
                                || font.font_type != "Type0"
                                || font.descendant_font.is_some()
                                || cids_for_codes(codes, font)?.len() != 1
                            {
                                return None;
                            }
                            // Recovery requires a complete, authoritative mapping
                            // for each source glyph, including Unicode sequences.
                            let map = font.to_unicode.as_ref()?;
                            let decoded = map.to_unicode(&map.map(codes)?)?;
                            if decoded.is_empty() || decoded.contains('\u{FFFD}') {
                                return None;
                            }
                            all_explicit_zero = false;
                        }
                    }
                }
                TextElement::Spacing(adjustment) if index % 2 == 1 => {
                    let advance = -f64::from(*adjustment) / 1000.0;
                    if !advance.is_finite() || advance <= self.options.tj_space_threshold.max(0.0) {
                        return None;
                    }
                    baseline = baseline.min(advance);
                }
                _ => return None,
            }
        }
        // When font metrics are unresolvable (e.g. malformed or missing /DescendantFonts
        // in Type0 fonts), allow tracking inference only when the array explicitly marks
        // word boundaries with space characters and the advance matches a full-em glyph
        // advance (~1000 units, issue #663).
        if !all_explicit_zero {
            let has_explicit_space = array.iter().any(|item| match item {
                TextElement::Text(bytes) => font
                    .to_unicode
                    .as_ref()
                    .and_then(|map| map.map(bytes).and_then(|mapped| map.to_unicode(&mapped)))
                    .is_some_and(|text| text == " "),
                _ => false,
            });
            if !has_explicit_space || !(0.85..=1.15).contains(&baseline) {
                return None;
            }
        }
        let matching = array
            .iter()
            .filter(|item| {
                matches!(item, TextElement::Spacing(adjustment)
                if (-f64::from(*adjustment) / 1000.0 - baseline).abs() <= 0.05)
            })
            .count();
        (matching >= 2 && matching > (array.len() / 2) / 2).then_some(baseline)
    }

    /// Preserve the separate font-switch rule for inline styled tokens, such
    /// as the QMF manual's 0.333em code/prose gaps. Same-font runs use their
    /// space metrics when available and the conservative fallback otherwise.
    fn tj_font_change_space_gap_threshold(&self, state: &TextState) -> f64 {
        self.tj_space_gap_threshold(state, TJ_FONT_CHANGE_BOUNDARY_SPACE_EM)
    }

    fn tj_space_gap_threshold(&self, state: &TextState, em: f64) -> f64 {
        let (x_scale, _) = combined_text_scale(state);
        let x_scale = if x_scale.is_finite() && x_scale > f64::EPSILON {
            x_scale
        } else {
            1.0
        };
        let horizontal_scale = if state.horizontal_scale.is_finite() {
            state.horizontal_scale.abs() / 100.0
        } else {
            1.0
        };
        em * state.font_size.abs() * x_scale * horizontal_scale
    }

    /// Minimum inter-fragment x-gap that counts as a word space for `frag`.
    /// Anchored to the font's real space-glyph advance when known — word gaps
    /// scale with the font's space metric, not with a fixed fraction of font
    /// size — falling back to `space_threshold * font_size` otherwise. Tightly
    /// set justified text (e.g. Standard-14 Times body) has word gaps near
    /// 0.2em, far below the legacy 0.3*font_size, which dropped spaces
    /// ("thequadrupletis"); a font with a 250-unit space then gets a 0.125em
    /// threshold instead (#302 symptom 2).
    fn space_gap_threshold(&self, frag: &TextFragment) -> f64 {
        match self.font_space_advance(frag.font_name.as_deref(), frag.font_size) {
            Some(adv) if adv > 0.0 => 0.5 * adv,
            _ => self.options.space_threshold * frag.font_size,
        }
    }

    /// Assemble one visual line's fragments into a single line `TextFragment`,
    /// inserting a space between consecutive fragments whose x-gap exceeds the
    /// font-anchored [`space_gap_threshold`](Self::space_gap_threshold).
    fn build_line_fragment(&self, line: Vec<&TextFragment>) -> TextFragment {
        let head = line[0];
        let mut text = String::new();
        let mut x_min = head.x;
        let mut x_max = head.x + head.width;
        let mut y_min = head.y;
        let mut y_max = head.y + head.height;

        for (i, frag) in line.iter().enumerate() {
            if i > 0 {
                let prev = line[i - 1];
                let gap = frag.x - (prev.x + prev.width);
                // Skip the inferred space when either side already carries
                // whitespace, so a literal space glyph is not doubled (#859).
                if gap > self.space_gap_threshold(frag)
                    && !text.ends_with(char::is_whitespace)
                    && !frag.text.starts_with(char::is_whitespace)
                {
                    text.push(' ');
                }
            }
            text.push_str(&frag.text);
            x_min = x_min.min(frag.x);
            x_max = x_max.max(frag.x + frag.width);
            y_min = y_min.min(frag.y);
            y_max = y_max.max(frag.y + frag.height);
        }

        TextFragment {
            text,
            x: x_min,
            y: y_min,
            width: x_max - x_min,
            height: y_max - y_min,
            font_size: head.font_size,
            font_name: head.font_name.clone(),
            is_bold: head.is_bold,
            is_italic: head.is_italic,
            color: head.color,
            render_mode: head.render_mode,
            space_decisions: Vec::new(),
            mcid: head.mcid,
            struct_tag: head.struct_tag.clone(),
        }
    }

    /// Group consecutive lines into paragraphs based on vertical gap and
    /// typographic style.
    ///
    /// Two consecutive lines are part of the same paragraph when the vertical
    /// gap between them is less than 1.5× the median line height in the input
    /// **and** they share the same style — see [`same_paragraph_style`].
    /// Hyphenated line breaks (previous line ends with `-` and
    /// `merge_hyphenated` is set) join without a separator and drop the
    /// hyphen; otherwise lines join with `'\n'`.
    fn merge_into_paragraphs(&self, lines: &[TextFragment]) -> Vec<TextFragment> {
        if lines.is_empty() {
            return Vec::new();
        }

        // Median line height — robust to outliers
        let mut heights: Vec<f64> = lines.iter().map(|l| l.height).collect();
        heights.sort_by(f64::total_cmp);
        let median_h = heights[heights.len() / 2];
        let max_paragraph_gap = median_h * 1.5;

        let mut paragraphs: Vec<TextFragment> = Vec::new();
        let mut current = lines[0].clone();

        for line in &lines[1..] {
            let prev_bottom = current.y;
            let line_top = line.y + line.height;
            let gap = prev_bottom - line_top;

            if gap < 0.0
                || gap > max_paragraph_gap
                || current.mcid != line.mcid
                || !same_paragraph_style(&current, line)
            {
                paragraphs.push(current);
                current = line.clone();
                continue;
            }

            // Same paragraph — join
            let joined_text = if self.options.merge_hyphenated {
                if let Some(prefix_len) = hyphen_wrap_prefix_len(&current.text) {
                    match hyphen_fusion_action(&current.text, &line.text) {
                        HyphenFusionAction::DropHyphen => {
                            format!("{}{}", &current.text[..prefix_len], line.text)
                        }
                        HyphenFusionAction::KeepHyphen => {
                            format!("{}{}", &current.text[..prefix_len + 1], line.text)
                        }
                        HyphenFusionAction::NoFusion => {
                            format!("{}\n{}", current.text, line.text)
                        }
                    }
                } else {
                    format!("{}\n{}", current.text, line.text)
                }
            } else {
                format!("{}\n{}", current.text, line.text)
            };

            let x_min = current.x.min(line.x);
            let x_max = (current.x + current.width).max(line.x + line.width);
            let y_min = current.y.min(line.y);
            let y_max = (current.y + current.height).max(line.y + line.height);

            current = TextFragment {
                text: joined_text,
                x: x_min,
                y: y_min,
                width: x_max - x_min,
                height: y_max - y_min,
                font_size: current.font_size,
                font_name: current.font_name.clone(),
                is_bold: current.is_bold,
                is_italic: current.is_italic,
                color: current.color,
                render_mode: current.render_mode,
                space_decisions: Vec::new(),
                mcid: current.mcid,
                struct_tag: current.struct_tag.clone(),
            };
        }
        paragraphs.push(current);

        paragraphs
    }

    /// Extract text from a PDF document
    pub fn extract_from_document<R: Read + Seek>(
        &mut self,
        document: &PdfDocument<R>,
    ) -> ParseResult<Vec<ExtractedText>> {
        let page_count = document.page_count()?;
        let mut results = Vec::new();

        for i in 0..page_count {
            let text = self.extract_from_page(document, i)?;
            results.push(text);
        }

        Ok(results)
    }

    /// Extract text from a specific page without recovering damaged Flate streams.
    ///
    /// This method propagates stream decoding errors even with lenient parser
    /// options. To explicitly recover incomplete content with diagnostics, use
    /// [`Self::extract_from_page_with_recovery`].
    ///
    /// Non-finite or unrepresentable text geometry returns an error in both
    /// strict and lenient modes, including overflow during layout reconstruction.
    pub fn extract_from_page<R: Read + Seek>(
        &mut self,
        document: &PdfDocument<R>,
        page_index: u32,
    ) -> ParseResult<ExtractedText> {
        self.recovery = None;
        self.extract_page_impl(document, page_index)
    }

    fn extract_page_impl<R: Read + Seek>(
        &mut self,
        document: &PdfDocument<R>,
        page_index: u32,
    ) -> ParseResult<ExtractedText> {
        // Get the page
        let page = document.get_page(page_index)?;
        // Tagged-PDF metadata is advisory: malformed mappings fall back to
        // visual text instead of failing otherwise valid page extraction.
        let mut structure_actual_text = resolve_structure_actual_text(&page.dict, document);

        // Extract font resources first
        {
            let _span = tracing::info_span!("font_resources").entered();
            self.extract_font_resources(&page, document)?;
        }

        // Get content streams
        let stream_groups = {
            let _span = tracing::info_span!("stream_decompress").entered();
            if self.recovery.is_some() {
                self.recovery_content_groups(document, &page)?
            } else {
                vec![page.content_streams_with_document(document)?]
            }
        };

        let extracted_text = String::new();
        let fragments = Vec::new();
        let state = TextState::default();
        let in_text_object = false;
        let last_x = 0.0;
        let last_y = 0.0;

        // Page resources (owned) for XObject + /Properties lookup during
        // recursive Form XObject extraction (issue #319).
        let page_resources: Option<crate::parser::objects::PdfDictionary> =
            if let Some(rr) = page.dict.get("Resources").and_then(|o| o.as_reference()) {
                document
                    .get_object(rr.0, rr.1)
                    .ok()
                    .and_then(|o| o.as_dict().cloned())
            } else {
                page.get_resources().cloned()
            };

        let mut run = OpRunState {
            state,
            in_text_object,
            at_text_object_start: false,
            last_x,
            last_y,
            last_shown_font_name: None,
            extracted_text,
            fragments,
            visual_space_thresholds: Vec::new(),
            truncated: false,
            line_groups: Vec::new(),
            cur_group: None,
        };

        // Process content streams. Per ISO 32000-1 §7.7.3.3 and ISO 32000-2 §7.7.3.3,
        // if `/Contents` is an array of streams, the effect shall be as if all streams
        // in the array were concatenated, in order, to form a single stream, with
        // whitespace inserted between streams. This preserves operands and operators
        // split across stream boundaries (issue #613).
        for streams in stream_groups {
            let operations = match {
                let _span = tracing::info_span!("content_parse").entered();
                ContentParser::parse_content_streams(&streams)
            } {
                Ok(ops) => ops,
                Err(e) => {
                    tracing::debug!(
                        "Warning: Failed to parse content stream on page {}: {}",
                        page_index + 1,
                        e
                    );
                    Vec::new()
                }
            };

            run = self.process_operations(
                operations,
                document,
                page_resources.as_ref(),
                &mut structure_actual_text,
                run,
                page_index,
                0,
                self.options.max_extracted_bytes,
            )?;
        }

        let mut text = self.finish_run(run, self.options.max_extracted_bytes, page.rotation)?;
        if self.include_annotation_appearances {
            text = self.append_annotation_appearances(document, page_index, text)?;
        }
        if self.include_link_annotations {
            append_link_annotation_uris(
                &mut text.text,
                document,
                page_index,
                self.options.max_extracted_bytes,
                &mut text.truncated,
            );
        }
        Ok(text)
    }

    fn collect_positioned_runs(&self) -> bool {
        self.options.preserve_layout || self.options.reorder_columns || self.visual_line_order
    }

    /// Finalize one content source without allowing layout merges across sources.
    /// `page_rotation` is the effective `/Rotate` in degrees; at 180 the visual
    /// reading direction is inverted on both axes in unrotated user space, and
    /// the positional sort must follow it (#910). 0/90/270 keep today's order.
    fn finish_run(
        &self,
        run: OpRunState,
        budget: Option<usize>,
        page_rotation: i32,
    ) -> ParseResult<ExtractedText> {
        let rotated_180 = page_rotation.rem_euclid(360) == 180;
        let OpRunState {
            mut extracted_text,
            mut fragments,
            visual_space_thresholds,
            mut truncated,
            mut line_groups,
            cur_group,
            ..
        } = run;
        if self.visual_line_order && !self.options.preserve_layout && !self.options.reorder_columns
        {
            validate_fragment_geometry(&fragments)?;
            extracted_text = visual_lines::reconstruct(
                &fragments,
                &visual_space_thresholds,
                self.options.merge_hyphenated,
            );
            clamp_to_budget(&mut extracted_text, budget, &mut truncated);
            return Ok(ExtractedText {
                text: extracted_text,
                fragments: Vec::new(),
                truncated,
            });
        }
        {
            let _span = tracing::info_span!("layout_finalize").entered();

            // Fuse hyphen-wrapped tokens while fragments are still in emission
            // order (issue #482), *before* any Y-sort below can interleave an
            // unrelated fragment between a wrapped line's two halves. Fragments
            // only exist here for the `preserve_layout`/`reorder_columns` paths
            // (see the `emit_text_fragment` call sites), both of which feed
            // `reconstruct_text_from_fragments` further down, so this always
            // runs ahead of the merge it's protecting.
            //
            // `merge_close_fragments` must run first: a word's trailing hyphen
            // is frequently its own separate glyph-run fragment (e.g. a style
            // or kerning boundary right at "3016" | "-"), so the hyphen check
            // below would otherwise fire against that lone "-" fragment (whose
            // own predecessor is the stranded "6") instead of against the real
            // "...3016-" line. Coalescing same-line adjacent runs first makes
            // the trailing-hyphen text end up on one fragment, as the check
            // assumes. `merge_close_fragments` is a local, order-preserving
            // pass over adjacent pairs (see its own doc comment on being used
            // this way for `reconstruct_paragraphs`), so it is safe to run here
            // on unsorted emission order.
            if !fragments.is_empty() && !self.preserve_run_geometry {
                fragments = self.merge_close_fragments_in_layout_regions(&fragments);
                fragments = self.merge_hyphenated_line_wraps_in_emission_order(fragments);
            }

            // Sort and process fragments if requested — but ONLY when we're not
            // going to run merge_into_lines later. merge_into_lines does its
            // own (row_id, y, x) sort that needs pre-sort emission order to
            // detect Y-up-jumps for column splitting (issue #265). For the
            // legacy path with reconstruct_paragraphs=false, the early sort is
            // still required because nothing downstream reorders fragments.
            if self.options.sort_by_position
                && !self.options.reconstruct_paragraphs
                && !fragments.is_empty()
            {
                self.sort_and_merge_fragments(&mut fragments, rotated_180);
            }

            // Merge close fragments to eliminate spacing artifacts (kerning fix)
            if self.options.preserve_layout && !self.preserve_run_geometry && !fragments.is_empty()
            {
                fragments = self.merge_close_fragments(&fragments);
            }

            // Reconstruct visual lines and paragraphs from raw fragments.
            // Required for the partition pipeline to produce Element values at
            // paragraph granularity (issue #261).
            if self.options.reconstruct_paragraphs
                && !self.preserve_run_geometry
                && !fragments.is_empty()
            {
                let lines = self.merge_into_lines(&fragments);
                fragments = self.merge_into_paragraphs(&lines);
            }

            validate_fragment_geometry(&fragments)?;

            // Reconstruct text from sorted fragments if layout is preserved
            if self.options.preserve_layout && !fragments.is_empty() {
                extracted_text = self.reconstruct_text_from_fragments(&fragments);
            }

            // Flat path with column reordering (issue #389): fragments were
            // collected only to reorder. `sort_and_merge_fragments` already ran
            // at the top of this block (sort_by_position defaults true) and now
            // applies column clustering via the gate above; call it here too so
            // the behaviour is independent of `sort_by_position`, then rebuild
            // the flat text from the reordered fragments and drop them (the
            // `.fragments` contract only exposes fragments under preserve_layout).
            if self.options.reorder_columns
                && !self.options.preserve_layout
                && !fragments.is_empty()
            {
                self.sort_and_merge_fragments(&mut fragments, rotated_180);
                validate_fragment_geometry(&fragments)?;
                extracted_text = self.reconstruct_text_from_fragments(&fragments);
                fragments.clear();
            }

            // Flat-path reading order (issue #448): permute the line groups into
            // reading order with the scale-relative XY-cut primitive. Only the
            // pure flat path — `preserve_layout` and `reorder_columns` rebuild
            // `.text` from fragments and own their ordering. Rejoining the
            // recorded group slices with `'\n'` (the flat path's own inter-group
            // separator) makes an identity permutation byte-identical (§5.2).
            if self.reading_order && !self.options.preserve_layout && !self.options.reorder_columns
            {
                if let Some(g) = cur_group {
                    line_groups.push(g);
                }
                if line_groups.len() > 1 {
                    let boxes: Vec<flat_reading_order::OrderBox> = line_groups
                        .iter()
                        .map(|g| flat_reading_order::OrderBox {
                            min_x: g.min_x,
                            max_x: g.max_x,
                            min_y: g.min_y,
                            max_y: g.max_y,
                            font_size: g.font_size,
                        })
                        .collect();
                    let order = flat_reading_order::reading_order(
                        &boxes,
                        &reading_order_cfg(self.leaf_order),
                    );
                    let mut rebuilt = String::with_capacity(extracted_text.len());
                    for (n, &i) in order.iter().enumerate() {
                        if n > 0 {
                            rebuilt.push('\n');
                        }
                        rebuilt.push_str(&extracted_text[line_groups[i].start..line_groups[i].end]);
                    }
                    extracted_text = rebuilt;
                }
            }

            // Final safety net (issue #382): the layout/reorder reconstruction
            // above rebuilds `.text` with its own separators, so guarantee the
            // `text.len() <= max_extracted_bytes` invariant for every path here.
            // No-op for the flat path (already bounded) and when no limit is set.
            clamp_to_budget(&mut extracted_text, budget, &mut truncated);
        }

        Ok(ExtractedText {
            text: extracted_text,
            fragments,
            truncated,
        })
    }

    /// Run a content-stream operation list, recursing into Form XObjects so
    /// text drawn inside a `Do`-painted Form XObject is extracted (issue #319).
    #[allow(clippy::too_many_arguments)]
    fn process_operations<R: Read + Seek>(
        &mut self,
        operations: Vec<ContentOperation>,
        document: &PdfDocument<R>,
        resources: Option<&crate::parser::objects::PdfDictionary>,
        structure_actual_text: &mut StructureActualText,
        run: OpRunState,
        page_index: u32,
        depth: u8,
        budget: Option<usize>,
    ) -> ParseResult<OpRunState> {
        let allow_damaged_type0_recovery = !document.options().strict_mode;
        let OpRunState {
            mut state,
            mut in_text_object,
            mut at_text_object_start,
            mut last_x,
            mut last_y,
            mut last_shown_font_name,
            mut extracted_text,
            mut fragments,
            mut visual_space_thresholds,
            mut truncated,
            mut line_groups,
            mut cur_group,
        } = run;
        let text_string_version = document.effective_version()?;
        let page_properties: Option<&crate::parser::objects::PdfDictionary> =
            resources.and_then(|res| match res.get("Properties") {
                Some(crate::parser::objects::PdfObject::Dictionary(d)) => Some(d),
                _ => None,
            });

        let _ops_span = tracing::info_span!("text_ops_loop").entered();
        for op in operations {
            // Per-page byte budget reached (issue #382): stop processing further
            // operators. Show-text arms also `break` mid-run, but a state-only
            // op between two show ops would otherwise keep the loop alive.
            if truncated {
                break;
            }
            match op {
                ContentOperation::BeginText => {
                    state.negative_spacing_origin = None;
                    in_text_object = true;
                    at_text_object_start = true;
                    // Reset text matrix to identity
                    state.text_matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                    state.text_line_matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                }

                ContentOperation::EndText => {
                    in_text_object = false;
                }

                ContentOperation::SetTextMatrix(a, b, c, d, e, f) => {
                    state.negative_spacing_origin = None;
                    state.text_matrix =
                        [a as f64, b as f64, c as f64, d as f64, e as f64, f as f64];
                    state.text_line_matrix =
                        [a as f64, b as f64, c as f64, d as f64, e as f64, f as f64];
                }

                ContentOperation::MoveText(tx, ty) => {
                    state.negative_spacing_origin = None;
                    // Update text matrix by translation
                    let new_matrix = multiply_matrix(
                        &[1.0, 0.0, 0.0, 1.0, tx as f64, ty as f64],
                        &state.text_line_matrix,
                    );
                    state.text_matrix = new_matrix;
                    state.text_line_matrix = new_matrix;
                }

                // `tx ty TD` (ISO 32000-1 §9.4.2) is defined as `-ty TL`
                // followed by `tx ty Td`: it moves to the next line AND sets
                // the leading. The operator was parsed but never handled, so
                // the line break did not exist for the extractor (`dx = dy =
                // 0` at the boundary) and every later `T*` inherited a stale
                // leading (issue #451).
                ContentOperation::MoveTextSetLeading(tx, ty) => {
                    state.negative_spacing_origin = None;
                    state.leading = -(ty as f64);
                    let new_matrix = multiply_matrix(
                        &[1.0, 0.0, 0.0, 1.0, tx as f64, ty as f64],
                        &state.text_line_matrix,
                    );
                    state.text_matrix = new_matrix;
                    state.text_line_matrix = new_matrix;
                }

                ContentOperation::NextLine => {
                    state.negative_spacing_origin = None;
                    // Move to next line using current leading
                    let new_matrix = multiply_matrix(
                        &[1.0, 0.0, 0.0, 1.0, 0.0, -state.leading],
                        &state.text_line_matrix,
                    );
                    state.text_matrix = new_matrix;
                    state.text_line_matrix = new_matrix;
                }

                ContentOperation::ShowText(text) => {
                    if in_text_object {
                        let text_bytes = &text;
                        if text_bytes.is_empty() {
                            continue;
                        }
                        let decoded = self.decode_text(text_bytes, &state)?;

                        // Pen origin in user space = (CTM × text_matrix)(0, 0).
                        let (x, y) = text_origin(&state);
                        let pending_tj_gap = state.consume_tj_gap((x, y));

                        // Mirror the gate inside `emit_text_fragment` so that
                        // `.text` and `.fragments` stay consistent for pages
                        // wrapped in an `/Artifact` marked-content scope —
                        // issue #330.
                        let skip_text = self.should_skip_text(&state);

                        // Add spacing based on position change
                        // Separator of the run that was actually appended, for the
                        // reading-order line grouping (issue #448); `None` when the
                        // run was skipped.
                        let mut emitted_sep: Option<Option<char>> = None;
                        if !skip_text {
                            let separator = if !extracted_text.is_empty() {
                                // Baseline-frame deltas (issue #443): identical
                                // to raw Δx/Δy for axis-aligned matrices,
                                // rotation-normalized otherwise.
                                let (dx, dy_signed) = pen_delta(&state, (last_x, last_y), (x, y));
                                let space_dx = state.negative_spacing_origin.map_or(dx, |origin| {
                                    pen_delta(&state, origin, (x, y)).0
                                        * state.horizontal_scale.signum()
                                });
                                let dy = dy_signed.abs();

                                // A large backward jump in x is a line wrap: the
                                // pen returns to the left margin on a new line.
                                // When the line height is below `newline_threshold`
                                // the dy check alone misses it, so treat a backward
                                // dx beyond one line-height (2× the threshold,
                                // conservative) as a newline even when dy is small
                                // (issue #390). With a nonzero leading that gate is
                                // enough; but at dy == 0 the jump is ambiguous with
                                // a same-line reposition (issue #441). Resolve it by
                                // magnitude: a reposition is local, a same-Y wrap
                                // returns across the whole column, so a jump beyond
                                // `SAME_Y_WRAP_EM` font sizes is a wrap even at dy == 0
                                // (issue #447). dx/dy are baseline-relative (issue
                                // #443), so this holds under rotation. A new text
                                // object's first run is independently positioned:
                                // a large backward jump warrants a separator, but
                                // does not by itself prove a line wrap (#495). The
                                // epsilon absorbs projection rounding noise.
                                let same_y_wrap = dx < -(state.font_size.abs() * SAME_Y_WRAP_EM);
                                let large_backward_jump =
                                    dx < -(self.options.newline_threshold * 2.0);
                                let line_wrap = self.infer_backward_line_wraps
                                    && ((large_backward_jump
                                        && (dy > SAME_LINE_EPS || same_y_wrap))
                                        || is_compact_line_wrap(&state, dx, dy));
                                let positioned_run_boundary = large_backward_jump
                                    && dy <= SAME_LINE_EPS
                                    && at_text_object_start;
                                let suppress_space = should_suppress_space_before_punctuation(
                                    &extracted_text,
                                    &decoded,
                                    dx,
                                    &state,
                                );
                                if dy > self.options.newline_threshold || line_wrap {
                                    Some('\n')
                                } else if !extracted_text.ends_with(char::is_whitespace)
                                    && !decoded.starts_with(char::is_whitespace)
                                    && (positioned_run_boundary
                                        || ((pending_tj_gap.is_some()
                                            || space_dx > self.flat_space_gap_threshold(&state))
                                            && !suppress_space))
                                {
                                    // A literal separator on either side already covers
                                    // this positional gap (#859).
                                    Some(' ')
                                } else {
                                    None
                                }
                            } else {
                                None
                            };

                            // Per-page byte budget (issue #382): stop before the
                            // run that would overshoot; the outer loop guard ends
                            // extraction on the next iteration. Hyphen-wrap fusion
                            // (issue #486) may replace the requested `\n` with no
                            // separator at all — `emitted_sep` must reflect what
                            // was actually applied, not what was requested, so
                            // reading-order line grouping below sees the run as a
                            // continuation rather than a new line.
                            let outcome = append_bounded(
                                &mut extracted_text,
                                separator,
                                if state.pending_actualtext.is_some() {
                                    ""
                                } else {
                                    &decoded
                                },
                                budget,
                                &mut truncated,
                                self.options.merge_hyphenated,
                            );
                            if !outcome.appended {
                                break;
                            }
                            if outcome.applied_separator == Some(' ') {
                                if let Some(gap) = pending_tj_gap {
                                    gap.extend_fragment(&mut fragments);
                                }
                            }
                            emitted_sep = Some(outcome.applied_separator);
                        }

                        // Get font info for accurate width calculation.
                        // Width comes from the char codes (`text_bytes`), not
                        // the decoded Unicode: the Widths array is code-indexed
                        // (issue #302).
                        let text_width = {
                            let font_info = state
                                .font_name
                                .as_ref()
                                .and_then(|name| self.font_cache.get(name).map(Arc::as_ref));
                            calculate_text_width_from_codes(
                                text_bytes,
                                &decoded,
                                state.font_size,
                                font_info,
                                state.char_space,
                                state.word_space,
                            )
                        };

                        if self.collect_positioned_runs() || state.pending_actualtext.is_some() {
                            emit_text_fragment(
                                &mut fragments,
                                &mut visual_space_thresholds,
                                self.flat_space_gap_threshold(&state),
                                &decoded,
                                text_width,
                                x,
                                y,
                                &mut state,
                                self.options.include_artifacts,
                                skip_text,
                            )?;
                        }

                        // Record the run into the reading-order line groups
                        // (issue #448) once its width is known.
                        if self.reading_order {
                            if let Some(sep) = emitted_sep {
                                record_line_group(
                                    &mut line_groups,
                                    &mut cur_group,
                                    extracted_text.len(),
                                    if state.pending_actualtext.is_some() {
                                        0
                                    } else {
                                        decoded.len()
                                    },
                                    sep,
                                    x,
                                    y,
                                    text_width,
                                    &state,
                                );
                            }
                        }

                        // Advance the text matrix and track the true post-advance
                        // pen point (folds in Tz and CTM scale, issue #386; a
                        // full point so rotated baselines advance y too, #443).
                        (last_x, last_y) =
                            self.advance_text_pen(&mut state, text_bytes, text_width);
                        last_shown_font_name = state.font_name.clone();
                        at_text_object_start = false;
                    }
                }

                ContentOperation::ShowTextArray(array) => {
                    if in_text_object {
                        // Detect whether the TJ array represents uniform per-glyph tracking
                        // (issue #649), where zero-advance glyphs have their horizontal advance
                        // encoded via uniform negative kern numbers in TJ.
                        let tracking_baseline_em = self
                            .detect_tj_uniform_tracking(
                                &array,
                                &state,
                                allow_damaged_type0_recovery,
                            )
                            .unwrap_or(0.0);

                        // True until this `TJ` array draws its first glyph. Only
                        // on that first text element can a forward pen jump come
                        // from the operator boundary (a `Tm`, or the previous
                        // operator's advance); once a glyph is drawn, a later
                        // forward jump is the array's own kerning, which
                        // `TextElement::Spacing` already turns into a space. A
                        // leading kern does NOT clear this (see the Spacing arm).
                        // See the boundary gate below.
                        let first_array_fragment = fragments.len();
                        let mut gap_fragment = state.pending_tj_origin.and_then(|gap| gap.fragment);
                        let mut at_array_start = true;
                        // A final adjustment moves only the pen. The next show operation
                        // may consume that position or replace it with Tm/BT; do not turn
                        // discarded cursor movement into text (issue #833).
                        let last_text = array.iter().rposition(
                            |item| matches!(item, TextElement::Text(bytes) if !bytes.is_empty()),
                        );
                        let mut items = array.into_iter().enumerate()
                            .filter(|(_, item)| !matches!(item, TextElement::Text(bytes) if bytes.is_empty()))
                            .peekable();
                        while let Some((item_index, item)) = items.next() {
                            match item {
                                TextElement::Text(text_bytes) => {
                                    if text_bytes.is_empty() {
                                        continue;
                                    }
                                    let decoded = self.decode_text(&text_bytes, &state)?;
                                    // Mirror the gate inside `emit_text_fragment`
                                    // so `.text` and `.fragments` stay consistent
                                    // for Artifact scopes (issue #330).
                                    let skip_text = self.should_skip_text(&state);

                                    // Pen origin in user space = (CTM × text_matrix)(0, 0).
                                    let (x, y) = text_origin(&state);
                                    let pending_tj_gap = state.consume_tj_gap((x, y));

                                    // Insert a newline when this TJ piece starts on a
                                    // different visual line than the previously shown
                                    // text (issue #381), or when the pen jumps far back
                                    // to the left — a line wrap whose line height is
                                    // below `newline_threshold` (issue #390). Only the
                                    // newline case is handled here: horizontal word
                                    // spacing within a line is governed by the
                                    // `TextElement::Spacing` kern logic below, and a
                                    // forward dx-based space would wrongly split a single
                                    // word that a TJ array draws as several positioned
                                    // pieces. A *backward* dx beyond one line-height
                                    // (2× the threshold, conservative) is a wrap, not a
                                    // kern, so it is safe to break there — but only when
                                    // the pen also moved vertically: with a nonzero
                                    // leading that gate identifies the wrap. At dy == 0
                                    // the backward jump is ambiguous with a same-line
                                    // reposition (issue #441); resolve it by magnitude,
                                    // treating a jump beyond `SAME_Y_WRAP_EM` font sizes
                                    // as a same-Y wrap (issue #447). Deltas are
                                    // baseline-relative (issue #443), so both gates hold
                                    // under rotation. At the start of a new text
                                    // object, a large backward jump warrants a
                                    // separator but does not by itself prove a line
                                    // wrap (issue #495). The epsilon absorbs
                                    // projection rounding noise.
                                    let (dx, dy_signed) =
                                        pen_delta(&state, (last_x, last_y), (x, y));
                                    let space_dx =
                                        state.negative_spacing_origin.map_or(dx, |origin| {
                                            pen_delta(&state, origin, (x, y)).0
                                                * state.horizontal_scale.signum()
                                        });
                                    let dy = dy_signed.abs();
                                    let same_y_wrap =
                                        dx < -(state.font_size.abs() * SAME_Y_WRAP_EM);
                                    let large_backward_jump =
                                        dx < -(self.options.newline_threshold * 2.0);
                                    let line_wrap = self.infer_backward_line_wraps
                                        && ((large_backward_jump
                                            && (dy > SAME_LINE_EPS || same_y_wrap))
                                            || is_compact_line_wrap(&state, dx, dy));
                                    let positioned_run_boundary = large_backward_jump
                                        && dy <= SAME_LINE_EPS
                                        && at_text_object_start
                                        && at_array_start;
                                    // Separator of the run actually appended, for the
                                    // reading-order line grouping (issue #448).
                                    let mut emitted_sep: Option<Option<char>> = None;
                                    if !skip_text {
                                        // Word spacing at the operator boundary.
                                        // The `Tj` arm turns a forward jump wider
                                        // than `space_threshold` into a space;
                                        // this arm used to decide newlines only,
                                        // so two `TJ` operators drawn side by side
                                        // on the same line came out glued: a
                                        // multi-column table cell read as
                                        // `CellOneCellTwo` (issue #458), and a list
                                        // bullet 0.75 em from its item text read as
                                        // `vlarge` (found on preserve_027613.pdf,
                                        // an IBM manual whose every bullet is a
                                        // separate `TJ`).
                                        //
                                        // Restricted to the array's first element
                                        // because that is the only jump the
                                        // boundary owns. Inside the array the jump
                                        // IS the kern, and `TextElement::Spacing`
                                        // below already synthesises its space —
                                        // firing here too would double it. A short
                                        // forward gap (below the threshold) is left
                                        // alone: the pen advance is only as
                                        // accurate as the font widths, so a
                                        // producer that draws one word as several
                                        // positioned runs must not be split.
                                        //
                                        // When the baseline shifts perpendicular
                                        // to text advance across text runs (e.g.
                                        // adjacent table cells or offset columns),
                                        // the pen was explicitly repositioned
                                        // rather than kerned within a single word
                                        // (issue #648). For same-baseline runs
                                        // (or sub-point vertical jitter from text-
                                        // matrix arithmetic, bounded by
                                        // `0.1 * font_size`), retain the
                                        // font-derived boundary threshold (#869),
                                        // falling back to 0.7em without metrics
                                        // (#458), or 0.3em on font change (#602).
                                        // When the baseline shifts past the
                                        // vertical jitter guard, use the same
                                        // `flat_space_gap_threshold` as `Tj`.
                                        let font_changed = last_shown_font_name.as_deref()
                                            != state.font_name.as_deref();
                                        // Match pen_delta's perpendicular projection. The
                                        // full Y-vector norm includes shear along the
                                        // baseline and would inflate the jitter guard.
                                        let m = multiply_matrix(&state.text_matrix, &state.ctm);
                                        let baseline = m[0].hypot(m[1]);
                                        let y_scale = (m[0] * m[3] - m[1] * m[2]).abs() / baseline;
                                        let y_scale =
                                            if y_scale.is_finite() && y_scale > f64::EPSILON {
                                                y_scale
                                            } else {
                                                1.0
                                            };
                                        let vertical_shift_guard =
                                            (0.1 * state.font_size.abs() * y_scale)
                                                .max(SAME_LINE_EPS);
                                        let baseline_shifted = dy > vertical_shift_guard;
                                        let boundary_threshold = if baseline_shifted {
                                            self.flat_space_gap_threshold(&state)
                                        } else if font_changed {
                                            self.tj_font_change_space_gap_threshold(&state)
                                        } else {
                                            self.tj_boundary_space_gap_threshold(&state)
                                        };
                                        let suppress_space =
                                            should_suppress_space_before_punctuation(
                                                &extracted_text,
                                                &decoded,
                                                dx,
                                                &state,
                                            );
                                        let boundary_space = at_array_start
                                            && (pending_tj_gap.is_some()
                                                || space_dx > boundary_threshold)
                                            && !extracted_text.ends_with(' ')
                                            && !suppress_space;
                                        let separator = if extracted_text.is_empty() {
                                            None
                                        } else if dy > self.options.newline_threshold || line_wrap {
                                            Some('\n')
                                        } else if positioned_run_boundary || boundary_space {
                                            Some(' ')
                                        } else {
                                            None
                                        };

                                        // Per-page byte budget (issue #382).
                                        // Hyphen-wrap fusion (issue #486) may
                                        // replace the requested `\n` with no
                                        // separator; `emitted_sep` reflects what
                                        // was actually applied (see the `Tj` arm
                                        // above for the full rationale).
                                        let outcome = append_bounded(
                                            &mut extracted_text,
                                            separator,
                                            if state.pending_actualtext.is_some() {
                                                ""
                                            } else {
                                                &decoded
                                            },
                                            budget,
                                            &mut truncated,
                                            self.options.merge_hyphenated,
                                        );
                                        if !outcome.appended {
                                            break;
                                        }
                                        if outcome.applied_separator == Some(' ') {
                                            if let Some(gap) = pending_tj_gap {
                                                gap.extend_fragment(&mut fragments);
                                            }
                                        }
                                        emitted_sep = Some(outcome.applied_separator);
                                    }

                                    let text_width = {
                                        let font_info = state.font_name.as_ref().and_then(|name| {
                                            self.font_cache.get(name).map(Arc::as_ref)
                                        });
                                        calculate_text_width_from_codes(
                                            &text_bytes,
                                            &decoded,
                                            state.font_size,
                                            font_info,
                                            state.char_space,
                                            state.word_space,
                                        )
                                    };

                                    if self.collect_positioned_runs()
                                        || state.pending_actualtext.is_some()
                                    {
                                        emit_text_fragment(
                                            &mut fragments,
                                            &mut visual_space_thresholds,
                                            self.flat_space_gap_threshold(&state),
                                            &decoded,
                                            text_width,
                                            x,
                                            y,
                                            &mut state,
                                            self.options.include_artifacts,
                                            skip_text,
                                        )?;
                                    }

                                    // Only an emitted source fragment owns its trailing gap.
                                    // ActualText and filtered runs must not modify earlier text.
                                    gap_fragment = if !decoded.is_empty()
                                        && !skip_text
                                        && state.pending_actualtext.is_none()
                                        && self.collect_positioned_runs()
                                    {
                                        fragments.len().checked_sub(1)
                                    } else {
                                        None
                                    };

                                    // Record the run into the reading-order line
                                    // groups (issue #448) once its width is known.
                                    if self.reading_order {
                                        if let Some(sep) = emitted_sep {
                                            record_line_group(
                                                &mut line_groups,
                                                &mut cur_group,
                                                extracted_text.len(),
                                                if state.pending_actualtext.is_some() {
                                                    0
                                                } else {
                                                    decoded.len()
                                                },
                                                sep,
                                                x,
                                                y,
                                                text_width,
                                                &state,
                                            );
                                        }
                                    }

                                    // Keep the pen position in sync so a following
                                    // `Tj`/`TJ` measures its gap from the right origin
                                    // (issue #381: a stale `last_y` dropped newlines;
                                    // issue #386: the pen must fold in Tz/CTM scale).
                                    (last_x, last_y) =
                                        self.advance_text_pen(&mut state, &text_bytes, text_width);
                                    last_shown_font_name = state.font_name.clone();
                                    at_array_start = false;
                                    at_text_object_start = false;
                                }
                                TextElement::Spacing(adjustment) => {
                                    // `at_array_start` is deliberately NOT cleared
                                    // here. It marks "no glyph drawn yet", not "no
                                    // item seen yet": a `TJ` array may open with a
                                    // small intra-word kern while the real
                                    // operator-boundary jump (a `Tm` to a new
                                    // column) still lands on the first *text*
                                    // element. Clearing the flag on the leading
                                    // kern would suppress the boundary space and
                                    // re-glue separate columns (issue #458). The
                                    // kern's own space synthesis below works off
                                    // `tx` (the kern delta), not `dx` (the full pen
                                    // jump), so the two checks measure different
                                    // quantities; the `!ends_with(' ')` guard on
                                    // each keeps a leading kern that IS wide from
                                    // producing a double space.
                                    // Text position adjustment (negative = move left,
                                    // i.e. shifts the pen forward). When the synthesised
                                    // forward advance exceeds `tj_space_threshold * font_size`
                                    // we treat the kern as an implicit `U+0020` (issue #272):
                                    // many PDFs encode word breaks purely as wide negative
                                    // kerns and never emit a literal space byte.
                                    // When uniform per-glyph tracking is detected (issue #649),
                                    // only the excess gap beyond the tracking baseline is tested.
                                    let tx = -(adjustment as f64) / 1000.0 * state.font_size;
                                    let gap_tx = tx - tracking_baseline_em * state.font_size;
                                    // Negative Tc can cancel a TJ advance. Measure from the
                                    // glyph end, once over the numeric run, without changing
                                    // the physical pen or treating positive tracking as a space.
                                    let compensated_gap =
                                        state.negative_spacing_origin.map(|origin| {
                                            let next = text_origin_after_advance(&state, tx);
                                            pen_delta(&state, origin, next).0
                                                * state.horizontal_scale.signum()
                                        });
                                    let gap_is_word = if let Some(gap) = compensated_gap {
                                        !matches!(items.peek(), Some((_, TextElement::Spacing(_))))
                                            && gap
                                                > self.tj_space_gap_threshold(
                                                    &state,
                                                    self.options.tj_space_threshold,
                                                )
                                    } else {
                                        gap_tx > self.options.tj_space_threshold * state.font_size
                                    };

                                    let skip_tj_space =
                                        skip_artifact_text(&state, self.options.include_artifacts);
                                    let vertical = state
                                        .font_name
                                        .as_ref()
                                        .and_then(|name| self.font_cache.get(name).map(Arc::as_ref))
                                        .is_some_and(is_vertical_font);
                                    if !skip_tj_space
                                        && !vertical
                                        && last_text.is_some_and(|last| item_index < last)
                                        && gap_is_word
                                        && !extracted_text.is_empty()
                                        && !extracted_text.ends_with(' ')
                                    {
                                        // Per-page byte budget (issue #382): even
                                        // the synthesised space counts, so the
                                        // `text.len() <= limit` invariant holds.
                                        // Always a space, never `\n` — hyphen-wrap
                                        // fusion (issue #486) does not apply here.
                                        if !append_bounded(
                                            &mut extracted_text,
                                            Some(' '),
                                            "",
                                            budget,
                                            &mut truncated,
                                            self.options.merge_hyphenated,
                                        )
                                        .appended
                                        {
                                            break;
                                        }
                                        // The synthesised space is intra-group
                                        // (issue #448): keep it inside the current
                                        // group's byte range, no new group.
                                        if self.reading_order {
                                            if let Some(g) = cur_group.as_mut() {
                                                g.end = extracted_text.len();
                                            }
                                        }

                                        // Skip the fragment-level emission while an
                                        // ActualText scope is pending: the synthesised
                                        // space is a heuristic, not real content, and
                                        // emitting it would call `emit_text_fragment`
                                        // whose ActualText short-circuit would inflate
                                        // `pending.width` and set `pending.populated`
                                        // even though no real `Tj` has fired yet. The
                                        // EMC flush will supply the canonical fragment
                                        // text from the override (Phase 1 #269 contract).
                                        if self.collect_positioned_runs()
                                            && state.pending_actualtext.is_none()
                                        {
                                            // Emit a synthetic single-space fragment at the
                                            // current pen origin so downstream layout merges
                                            // (e.g. `merge_close_fragments`) see the gap as
                                            // explicit content rather than as a sub-threshold
                                            // x-jump. Width = the kern advance so the next
                                            // text fragment begins flush against it.
                                            let skip_text = self.should_skip_text(&state);
                                            let (sx, sy, space_width) = if compensated_gap.is_some()
                                            {
                                                let next = text_origin_after_advance(&state, tx);
                                                let advance =
                                                    pen_delta(&state, (last_x, last_y), next).0
                                                        * state.horizontal_scale.signum();
                                                let (scale, _) = combined_text_scale(&state);
                                                let scale =
                                                    scale * (state.horizontal_scale / 100.0).abs();
                                                (last_x, last_y, advance / scale)
                                            } else {
                                                let (x, y) = text_origin(&state);
                                                (x, y, tx)
                                            };
                                            emit_text_fragment(
                                                &mut fragments,
                                                &mut visual_space_thresholds,
                                                self.flat_space_gap_threshold(&state),
                                                " ",
                                                space_width,
                                                sx,
                                                sy,
                                                &mut state,
                                                self.options.include_artifacts,
                                                skip_text,
                                            )?;
                                        }
                                    }

                                    // TJ uses the same horizontal scale as a
                                    // shown glyph advance (ISO 32000-1 9.4.4).
                                    // Keep gap inference in unscaled text units;
                                    // scale only when moving the text matrix.
                                    if vertical {
                                        state.text_matrix = multiply_matrix(
                                            &[1.0, 0.0, 0.0, 1.0, 0.0, tx],
                                            &state.text_matrix,
                                        );
                                    } else {
                                        advance_pen(&mut state, tx);
                                    }
                                    if last_text.is_none_or(|last| item_index > last)
                                        || (at_array_start && state.pending_tj_origin.is_some())
                                    {
                                        let origin = text_origin(&state);
                                        let (dx, dy) = pen_delta(&state, (last_x, last_y), origin);
                                        let classification_dx =
                                            state.negative_spacing_origin.map_or(dx, |glyph_end| {
                                                pen_delta(&state, glyph_end, origin).0
                                                    * state.horizontal_scale.signum()
                                            });
                                        state.pending_tj_origin = (!skip_tj_space && !vertical)
                                            .then_some(PendingTjGap {
                                                origin,
                                                width: dx,
                                                is_word_gap: dy.abs() <= SAME_LINE_EPS
                                                    && classification_dx
                                                        > self.tj_space_gap_threshold(
                                                            &state,
                                                            self.options.tj_space_threshold,
                                                        ),
                                                fragment: gap_fragment,
                                            });
                                    }
                                }
                            }
                        }
                        if tracking_baseline_em > 0.0 {
                            coalesce_tracked_array(&mut fragments, first_array_fragment)?;
                            visual_space_thresholds.truncate(fragments.len());
                        }
                    }
                }

                ContentOperation::NextLineShowText(text) => {
                    if in_text_object {
                        // ' = T* then Tj string. Advance line matrix by -leading.
                        let new_matrix = multiply_matrix(
                            &[1.0, 0.0, 0.0, 1.0, 0.0, -state.leading],
                            &state.text_line_matrix,
                        );
                        state.text_matrix = new_matrix;
                        state.text_line_matrix = new_matrix;

                        let decoded = self.decode_text(&text, &state)?;
                        let (x, y) = text_origin(&state);

                        // Mirror the artifact gate (issue #330).
                        let skip_text = self.should_skip_text(&state);
                        let mut emitted_sep: Option<Option<char>> = None;
                        if !skip_text {
                            let separator = if extracted_text.is_empty() {
                                None
                            } else {
                                Some('\n')
                            };
                            // Per-page byte budget (issue #382). Hyphen-wrap
                            // fusion (issue #486) may replace the requested `\n`
                            // with no separator; `emitted_sep` reflects what was
                            // actually applied (see the `Tj` arm for the full
                            // rationale). `'` (this operator) always requests a
                            // new line by definition (ISO 32000-1 §9.4.3's
                            // `T* Tj`), so this is where a hyphen at the end of
                            // one `'`-delimited line meets the start of the next.
                            let outcome = append_bounded(
                                &mut extracted_text,
                                separator,
                                if state.pending_actualtext.is_some() {
                                    ""
                                } else {
                                    &decoded
                                },
                                budget,
                                &mut truncated,
                                self.options.merge_hyphenated,
                            );
                            if !outcome.appended {
                                break;
                            }
                            emitted_sep = Some(outcome.applied_separator);
                        }

                        let text_width = {
                            let font_info = state
                                .font_name
                                .as_ref()
                                .and_then(|name| self.font_cache.get(name).map(Arc::as_ref));
                            calculate_text_width_from_codes(
                                &text,
                                &decoded,
                                state.font_size,
                                font_info,
                                state.char_space,
                                state.word_space,
                            )
                        };

                        if self.collect_positioned_runs() || state.pending_actualtext.is_some() {
                            emit_text_fragment(
                                &mut fragments,
                                &mut visual_space_thresholds,
                                self.flat_space_gap_threshold(&state),
                                &decoded,
                                text_width,
                                x,
                                y,
                                &mut state,
                                self.options.include_artifacts,
                                skip_text,
                            )?;
                        }

                        // Record into the reading-order line groups (issue #448).
                        if self.reading_order {
                            if let Some(sep) = emitted_sep {
                                record_line_group(
                                    &mut line_groups,
                                    &mut cur_group,
                                    extracted_text.len(),
                                    if state.pending_actualtext.is_some() {
                                        0
                                    } else {
                                        decoded.len()
                                    },
                                    sep,
                                    x,
                                    y,
                                    text_width,
                                    &state,
                                );
                            }
                        }

                        (last_x, last_y) = self.advance_text_pen(&mut state, &text, text_width);
                        at_text_object_start = false;
                    }
                }

                ContentOperation::SetSpacingNextLineShowText(word_space, char_space, text) => {
                    if in_text_object {
                        // " = aw Tw, ac Tc, then ' string. ISO 32000-1 §9.4.3.
                        // The variant fields mirror the spec field names:
                        // (word_spacing, char_spacing, text).
                        state.word_space = word_space as f64;
                        state.char_space = char_space as f64;

                        let new_matrix = multiply_matrix(
                            &[1.0, 0.0, 0.0, 1.0, 0.0, -state.leading],
                            &state.text_line_matrix,
                        );
                        state.text_matrix = new_matrix;
                        state.text_line_matrix = new_matrix;

                        let decoded = self.decode_text(&text, &state)?;
                        let (x, y) = text_origin(&state);

                        // Mirror the artifact gate (issue #330).
                        let skip_text = self.should_skip_text(&state);
                        let mut emitted_sep: Option<Option<char>> = None;
                        if !skip_text {
                            let separator = if extracted_text.is_empty() {
                                None
                            } else {
                                Some('\n')
                            };
                            // Per-page byte budget (issue #382). Hyphen-wrap
                            // fusion (issue #486) may replace the requested `\n`
                            // with no separator; `emitted_sep` reflects what was
                            // actually applied (see the `Tj` arm for the full
                            // rationale). `"` (this operator) always requests a
                            // new line by definition, same as `'` above.
                            let outcome = append_bounded(
                                &mut extracted_text,
                                separator,
                                if state.pending_actualtext.is_some() {
                                    ""
                                } else {
                                    &decoded
                                },
                                budget,
                                &mut truncated,
                                self.options.merge_hyphenated,
                            );
                            if !outcome.appended {
                                break;
                            }
                            emitted_sep = Some(outcome.applied_separator);
                        }

                        let text_width = {
                            let font_info = state
                                .font_name
                                .as_ref()
                                .and_then(|name| self.font_cache.get(name).map(Arc::as_ref));
                            calculate_text_width_from_codes(
                                &text,
                                &decoded,
                                state.font_size,
                                font_info,
                                state.char_space,
                                state.word_space,
                            )
                        };

                        if self.collect_positioned_runs() || state.pending_actualtext.is_some() {
                            emit_text_fragment(
                                &mut fragments,
                                &mut visual_space_thresholds,
                                self.flat_space_gap_threshold(&state),
                                &decoded,
                                text_width,
                                x,
                                y,
                                &mut state,
                                self.options.include_artifacts,
                                skip_text,
                            )?;
                        }

                        // Record into the reading-order line groups (issue #448).
                        if self.reading_order {
                            if let Some(sep) = emitted_sep {
                                record_line_group(
                                    &mut line_groups,
                                    &mut cur_group,
                                    extracted_text.len(),
                                    if state.pending_actualtext.is_some() {
                                        0
                                    } else {
                                        decoded.len()
                                    },
                                    sep,
                                    x,
                                    y,
                                    text_width,
                                    &state,
                                );
                            }
                        }

                        (last_x, last_y) = self.advance_text_pen(&mut state, &text, text_width);
                        at_text_object_start = false;
                    }
                }

                ContentOperation::SetFont(name, size) => {
                    state.font_name = Some(name);
                    state.font_size = size as f64;
                }

                ContentOperation::SetLeading(leading) => {
                    state.leading = leading as f64;
                }

                ContentOperation::SetCharSpacing(spacing) => {
                    state.char_space = spacing as f64;
                }

                ContentOperation::SetWordSpacing(spacing) => {
                    state.word_space = spacing as f64;
                }

                ContentOperation::SetHorizontalScaling(scale) => {
                    state.horizontal_scale = scale as f64;
                }

                ContentOperation::SetTextRise(rise) => {
                    state.text_rise = rise as f64;
                }

                ContentOperation::SetTextRenderMode(mode) => {
                    state.render_mode = TextRenderingMode::try_from(mode).unwrap_or_default();
                }

                ContentOperation::SetTransformMatrix(a, b, c, d, e, f) => {
                    // Update CTM: new_ctm = concat_matrix * current_ctm
                    let [a0, b0, c0, d0, e0, f0] = state.ctm;
                    let a = a as f64;
                    let b = b as f64;
                    let c = c as f64;
                    let d = d as f64;
                    let e = e as f64;
                    let f = f as f64;
                    state.ctm = [
                        a * a0 + b * c0,
                        a * b0 + b * d0,
                        c * a0 + d * c0,
                        c * b0 + d * d0,
                        e * a0 + f * c0 + e0,
                        e * b0 + f * d0 + f0,
                    ];
                }

                // Graphics state stack (issue #262). `q` snapshots the
                // current CTM and fill_color; `Q` restores the most recent
                // snapshot. Without these, every `cm` accumulates onto the
                // CTM forever, producing absurd page-space coordinates and
                // wrong font_size scaling on PDFs that nest graphics state.
                ContentOperation::SaveGraphicsState => {
                    state.save_graphics_state();
                }
                ContentOperation::RestoreGraphicsState => {
                    // Text state is graphics state (§9.3, Table 52): a leading,
                    // font or scale set inside the block dies with it (issue
                    // #452). Unbalanced Q (pop on empty stack) is silently
                    // ignored to keep extraction robust to malformed PDFs.
                    if let Some(saved) = state.saved_states.pop() {
                        saved.restore_into(&mut state);
                    }
                }

                // Color operations (Phase 4: Color extraction)
                ContentOperation::SetNonStrokingGray(gray) => {
                    state.fill_color = Some(Color::gray(gray as f64));
                }

                ContentOperation::SetNonStrokingRGB(r, g, b) => {
                    state.fill_color = Some(Color::rgb(r as f64, g as f64, b as f64));
                }

                ContentOperation::SetNonStrokingCMYK(c, m, y, k) => {
                    state.fill_color = Some(Color::cmyk(c as f64, m as f64, y as f64, k as f64));
                }

                // Issue #269 Phase 1: marked-content operators
                ContentOperation::BeginMarkedContent(tag) => {
                    let parent_artifact = state.mc_stack.last().is_some_and(|e| e.is_artifact);
                    state.mc_stack.push(MarkedContentEntry {
                        is_artifact: tag == "Artifact" || parent_artifact,
                        tag,
                        mcid: None,
                        actual_text: None,
                    });
                }

                ContentOperation::BeginMarkedContentWithProps(tag, props) => {
                    let parent_artifact = state.mc_stack.last().is_some_and(|e| e.is_artifact);
                    let (mcid, inline_actual_text) =
                        resolve_props_with_version(&props, page_properties, &text_string_version);
                    let actual_text = if inline_actual_text.is_some() {
                        inline_actual_text
                    } else if let Some(id) = mcid {
                        match structure_actual_text.get(id, document, budget) {
                            Ok(value) => value,
                            Err(()) => {
                                truncated = true;
                                break;
                            }
                        }
                    } else {
                        None
                    };

                    // If this scope declares ActualText, open a pending run that will be
                    // flushed on the matching EMC. Suppresses per-Tj emission inside the
                    // scope (innermost-ActualText-wins per spec §4).
                    if let Some(ref text) = actual_text {
                        state.pending_actualtext = Some(PendingActualText {
                            // ActualText bypasses glyph decoding/sanitization. Apply
                            // only the opt-in character substitution here, before
                            // byte accounting and fragment emission; preserve its
                            // other characters and intentional repeated spaces.
                            text: if self.normalize_non_breaking_spaces {
                                text.chars()
                                    .map(|ch| match ch {
                                        '\u{00a0}' | '\u{202f}' => ' ',
                                        _ => ch,
                                    })
                                    .collect()
                            } else {
                                text.clone()
                            },
                            first_x: 0.0,
                            first_y: 0.0,
                            width: 0.0,
                            font_size: state.font_size,
                            font_name: state.font_name.clone(),
                            is_bold: false, // overwritten on first Tj
                            is_italic: false,
                            color: state.fill_color,
                            render_mode: state.render_mode,
                            stack_depth: state.mc_stack.len(), // BEFORE the push below
                            populated: false,
                            space_threshold: 0.0,
                        });
                    }

                    state.mc_stack.push(MarkedContentEntry {
                        is_artifact: tag == "Artifact" || parent_artifact,
                        tag,
                        mcid,
                        actual_text,
                    });
                }

                ContentOperation::EndMarkedContent => {
                    let popped_depth = state.mc_stack.len();
                    let closed_entry = state.mc_stack.pop();
                    if closed_entry.is_none() {
                        // Unbalanced EMC — log and ignore. Real PDFs occasionally emit
                        // dangling EMC (e.g. from incremental updates). We must not panic.
                        tracing::debug!(
                            "extraction: EMC with empty marked-content stack on page {}",
                            page_index + 1
                        );
                    } else if let Some(pending) = state.pending_actualtext.as_ref() {
                        // If we just closed the scope that opened the pending run, flush it.
                        if pending.stack_depth + 1 == popped_depth {
                            let run = state.pending_actualtext.take().unwrap();
                            if run.populated {
                                // The ActualText owner has just been popped, so
                                // retain its structural identity explicitly
                                // instead of accidentally inheriting the parent.
                                let closed_entry = closed_entry.as_ref().unwrap();
                                let mcid = closed_entry.mcid;
                                let struct_tag = Some(closed_entry.tag.clone());
                                let in_artifact = closed_entry.is_artifact
                                    || state.mc_stack.iter().any(|e| e.is_artifact);
                                if !in_artifact || self.options.include_artifacts {
                                    // Per-page byte budget (issue #382): the
                                    // `/ActualText` override is this scope's
                                    // canonical text and can be arbitrarily
                                    // large. It bypasses the per-`Tj`
                                    // `append_bounded` gate, so account it here
                                    // against the same ledger (`extracted_text`,
                                    // which these paths rebuild from `fragments`).
                                    // If it would overshoot, drop the fragment and
                                    // stop — a huge override must not escape the
                                    // cap while reporting `truncated = false`.
                                    // The flat path already emitted only the
                                    // geometrical separator while this scope was
                                    // pending, so the replacement itself needs no
                                    // additional separator here.
                                    if !append_bounded(
                                        &mut extracted_text,
                                        None,
                                        &run.text,
                                        budget,
                                        &mut truncated,
                                        self.options.merge_hyphenated,
                                    )
                                    .appended
                                    {
                                        break;
                                    }
                                    if self.reading_order {
                                        if let Some(group) = cur_group.as_mut() {
                                            group.end = extracted_text.len();
                                        }
                                    }
                                    if self.collect_positioned_runs() {
                                        visual_space_thresholds.push(run.space_threshold);
                                        fragments.push(TextFragment {
                                            text: run.text,
                                            x: run.first_x,
                                            y: run.first_y,
                                            width: run.width,
                                            height: run.font_size,
                                            font_size: run.font_size,
                                            font_name: run.font_name,
                                            is_bold: run.is_bold,
                                            is_italic: run.is_italic,
                                            color: run.color,
                                            render_mode: run.render_mode,
                                            space_decisions: Vec::new(),
                                            mcid,
                                            struct_tag,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }

                ContentOperation::PaintXObject(name) => {
                    // Issue #319: recurse into Form XObjects. `Do` paints a
                    // Form XObject in an implicit q/Q, with the XObject's
                    // /Matrix composed onto the CTM and its own /Resources
                    // fonts in scope. Without this, text drawn inside the
                    // XObject (the page body, for RML2PDF "inclPDF" output)
                    // is never extracted.
                    const MAX_XOBJECT_DEPTH: u8 = 12;
                    if depth < MAX_XOBJECT_DEPTH {
                        if let Some((prepared, matrix)) =
                            self.load_form_xobject(resources, &name, document)?
                        {
                            let PreparedStream {
                                operations: xobj_ops,
                                resources: xobj_res,
                                mut structure_actual_text,
                            } = prepared;
                            // `Do` paints inside an IMPLICIT q/Q (§8.10.1),
                            // so the whole graphics state — text state included
                            // (issue #452) — comes back afterwards. Same
                            // snapshot the `q` arm takes, so the two cannot
                            // disagree about what that state is.
                            let outer = SavedGraphicsState::capture(&state);
                            // The form gets its own save-state stack: a stray
                            // `Q` inside it must not pop the page's snapshots.
                            // Truncating afterwards could not undo that — a
                            // popped entry is gone — and with the text state
                            // now in each snapshot, a mispaired restore
                            // corrupts font decoding, not just the CTM.
                            //
                            // The count of pushes the depth cap refused is part
                            // of the stack, so it changes hands here too: a
                            // form that inherited the page's count would let its
                            // own `Q` consume it, and the page would come back
                            // short (issue #455).
                            let outer_stack = std::mem::take(&mut state.saved_states);

                            if let Some(m) = matrix {
                                let [a0, b0, c0, d0, e0, f0] = state.ctm;
                                let [a, b, c, d, e, f] = m;
                                state.ctm = [
                                    a * a0 + b * c0,
                                    a * b0 + b * d0,
                                    c * a0 + d * c0,
                                    c * b0 + d * d0,
                                    e * a0 + f * c0 + e0,
                                    e * b0 + f * d0 + f0,
                                ];
                            }

                            let sub = OpRunState {
                                state,
                                in_text_object: false,
                                // Preserve the outer boundary if the form emits
                                // no text. A `BT` inside the form will replace it
                                // with the form's own boundary.
                                at_text_object_start,
                                last_x,
                                last_y,
                                last_shown_font_name,
                                extracted_text,
                                fragments,
                                visual_space_thresholds,
                                truncated,
                                line_groups,
                                cur_group,
                            };
                            let mut out = self.with_font_scope(
                                document,
                                xobj_res.as_ref(),
                                FontScope::Inherited,
                                |extractor| {
                                    extractor.process_operations(
                                        xobj_ops,
                                        document,
                                        xobj_res.as_ref(),
                                        &mut structure_actual_text,
                                        sub,
                                        page_index,
                                        depth + 1,
                                        budget,
                                    )
                                },
                            )?;

                            outer.restore_into(&mut out.state);
                            out.state.saved_states = outer_stack;

                            state = out.state;
                            at_text_object_start = out.at_text_object_start;
                            last_x = out.last_x;
                            last_y = out.last_y;
                            last_shown_font_name = out.last_shown_font_name;
                            extracted_text = out.extracted_text;
                            fragments = out.fragments;
                            visual_space_thresholds = out.visual_space_thresholds;
                            truncated = out.truncated;
                            line_groups = out.line_groups;
                            cur_group = out.cur_group;
                        }
                    }
                }
                _ => {
                    // Other operations don't affect text extraction
                }
            }
            state.validate_geometry()?;
        }

        Ok(OpRunState {
            state,
            in_text_object,
            at_text_object_start,
            last_x,
            last_y,
            last_shown_font_name,
            extracted_text,
            fragments,
            visual_space_thresholds,
            truncated,
            line_groups,
            cur_group,
        })
    }

    /// Load a Form XObject by name: parsed operations, resolved /Resources,
    /// and optional /Matrix. Non-forms or unresolvable resources return None;
    /// decoding errors propagate so corrupt form content cannot become empty text.
    fn load_form_xobject<R: Read + Seek>(
        &mut self,
        resources: Option<&crate::parser::objects::PdfDictionary>,
        name: &str,
        document: &PdfDocument<R>,
    ) -> ParseResult<Option<(PreparedStream, Option<[f64; 6]>)>> {
        use crate::parser::objects::PdfObject;
        let stream = (|| {
            let res = resources?;
            // Look the name up in place: pages that paint hundreds of figure
            // glyphs have as many entries, and this runs for every `Do`.
            let (n, g) = match res.get("XObject")? {
                PdfObject::Dictionary(d) => d.get(name)?.as_reference()?,
                // Match `Dictionary`, not `as_dict()`: that also accepts a stream.
                PdfObject::Reference(n, g) => match document.get_object(*n, *g).ok()? {
                    PdfObject::Dictionary(d) => d.get(name)?.as_reference()?,
                    _ => return None,
                },
                _ => return None,
            };
            let PdfObject::Stream(stream) = document.get_object(n, g).ok()? else {
                return None;
            };
            if stream
                .dict
                .get("Subtype")
                .and_then(|o| o.as_name())
                .map(|nm| nm.0.as_str())
                != Some("Form")
            {
                return None;
            }
            Some((stream, (n, g)))
        })();
        let Some((stream, object)) = stream else {
            return Ok(None);
        };
        let matrix = stream
            .dict
            .get("Matrix")
            .and_then(|o| o.as_array())
            .and_then(|a| {
                if a.0.len() == 6 {
                    let mut m = [0.0f64; 6];
                    for (i, slot) in m.iter_mut().enumerate() {
                        *slot = a.0[i]
                            .as_real()
                            .or_else(|| a.0[i].as_integer().map(|x| x as f64))?;
                    }
                    Some(m)
                } else {
                    None
                }
            });
        Ok(self
            .prepare_stream(
                document,
                stream,
                RecoveryLocation::FormXObject {
                    name: name.to_owned(),
                    object,
                },
            )?
            .map(|prepared| (prepared, matrix)))
    }

    /// Fuse a hyphen-ended fragment with its line-wrap continuation while
    /// fragments are still in emission (content-stream) order, before any
    /// Y-coordinate sort runs.
    ///
    /// `sort_and_merge_fragments`'s global Y-sort has no concept of separate
    /// content regions (issue #482): an unrelated fragment (an annotation's
    /// appearance stream, a watermark, …) whose Y-coordinate happens to fall
    /// between two wrapped lines of unrelated body text gets sorted in
    /// between them, and the hyphen-merge check in `reconstruct_text_from_fragments`
    /// — which only ever looks at the *immediately preceding* fragment in
    /// the already-sorted list — then joins the hyphen to the wrong
    /// fragment, corrupting both regions at once.
    ///
    /// Emission order does not have this problem: two fragments that are
    /// genuinely adjacent lines of the same wrapped text are (barring a
    /// pathological content stream) emitted consecutively, regardless of
    /// where an unrelated annotation's text happens to sit on the Y axis.
    /// Fusing the pair here, before the sort, makes the wrapped token a
    /// single atomic fragment that nothing can be spliced into afterward.
    ///
    /// Uses `is_line_wrap_geometry` (the same Y-gap test
    /// `reconstruct_text_from_fragments` already applies) to confirm the
    /// pair actually looks like consecutive lines before merging, so an
    /// unrelated same-line hyphen (e.g. "well-known" on one line) is not
    /// fused with whatever fragment happens to follow it in emission order.
    fn merge_hyphenated_line_wraps_in_emission_order(
        &self,
        fragments: Vec<TextFragment>,
    ) -> Vec<TextFragment> {
        if !self.options.merge_hyphenated || fragments.len() < 2 {
            return fragments;
        }

        let region_ids = assign_layout_region_ids(&fragments);
        let mut result: Vec<(u32, TextFragment)> = Vec::with_capacity(fragments.len());
        for (region_id, fragment) in region_ids.into_iter().zip(fragments) {
            let fusion_prefix_len = result.last().and_then(|(prev_region, prev)| {
                (*prev_region == region_id
                    && prev.render_mode == fragment.render_mode
                    && is_line_wrap_geometry(prev, &fragment, self.options.newline_threshold))
                .then(|| hyphen_wrap_prefix_len(&prev.text))
                .flatten()
            });

            if let Some(prefix_len) = fusion_prefix_len {
                // Safe: just checked `result.last()` is `Some` above.
                let (_, prev) = result.last_mut().expect("checked non-empty above");
                match hyphen_fusion_action(&prev.text, &fragment.text) {
                    HyphenFusionAction::DropHyphen => {
                        prev.text.truncate(prefix_len);
                        prev.text.push_str(&fragment.text);
                    }
                    HyphenFusionAction::KeepHyphen => {
                        prev.text.truncate(prefix_len + 1);
                        prev.text.push_str(&fragment.text);
                    }
                    HyphenFusionAction::NoFusion => {
                        result.push((region_id, fragment));
                        continue;
                    }
                }
                // Extend the fused fragment's box to cover both lines so
                // downstream geometry (space/newline decisions keyed on
                // `x + width`, `y`) still reasons about real coverage
                // rather than only the first line's box.
                let x_min = prev.x.min(fragment.x);
                let x_max = (prev.x + prev.width).max(fragment.x + fragment.width);
                let y_min = prev.y.min(fragment.y);
                let y_max = (prev.y + prev.height).max(fragment.y + fragment.height);
                prev.x = x_min;
                prev.width = x_max - x_min;
                prev.y = y_min;
                prev.height = y_max - y_min;
            } else {
                result.push((region_id, fragment));
            }
        }
        result.into_iter().map(|(_, fragment)| fragment).collect()
    }

    /// Apply the kerning merge independently inside each layout region.
    /// Keeping this pre-sort pass region-scoped prevents two adjacent emission
    /// runs from different marked-content/overlay flows being fused before the
    /// ordering stage gets a chance to preserve their boundary (#482).
    fn merge_close_fragments_in_layout_regions(
        &self,
        fragments: &[TextFragment],
    ) -> Vec<TextFragment> {
        let region_ids = assign_layout_region_ids(fragments);
        let mut merged = Vec::with_capacity(fragments.len());
        let mut start = 0usize;
        while start < fragments.len() {
            let region = region_ids[start];
            let mut end = start + 1;
            while end < fragments.len() && region_ids[end] == region {
                end += 1;
            }
            merged.extend(self.merge_close_fragments(&fragments[start..end]));
            start = end;
        }
        merged
    }

    /// Sort text fragments by position and merge them appropriately
    fn sort_and_merge_fragments(&self, fragments: &mut [TextFragment], rotated_180: bool) {
        // Establish reading order (top-to-bottom, left-to-right) without ever
        // collapsing two distinct visual lines into one.
        //
        // A single `sort_by` with a threshold-based "same line" comparator is not
        // transitive (A≈B, B≈C ⇏ A≈C), which Rust's sort requires. The previous
        // implementation restored transitivity by quantizing Y into fixed bands of
        // `newline_threshold` width — but fixed bands collide two lines that
        // straddle a band boundary while sitting closer than the band width. With
        // 8pt leading under the 10pt default, y=684 → band −68 and y=676 → band
        // −68 land in the same band; the secondary X sort then interleaved the two
        // lines glyph-by-glyph, shredding any token that straddled the corruption
        // (issue #408).
        //
        // Instead, sort in two transitive phases over an index permutation. First
        // by exact Y (top-to-bottom — a real total order). Then group consecutive
        // fragments into visual lines with a jitter tolerance anchored to the
        // line's head, matching `merge_into_lines` (`height * 0.2`, which tracks
        // font size, not the paragraph-break `newline_threshold`), and order each
        // line left-to-right by X. Ties broken by original index keep it stable.
        let n = fragments.len();
        // Preserve independent emission regions before applying positional
        // ordering. A Y-up-jump means the producer finished one top-to-bottom
        // flow and started another (a new column, overlay, annotation
        // appearance, etc.). Sorting the whole page by Y discarded that
        // boundary and could splice the second flow into the first (#482).
        // `assign_row_ids` already provides this segmentation for paragraph
        // reconstruction; use the same source-order signal here so every
        // fragment reconstruction path agrees on region boundaries.
        let region_ids = assign_layout_region_ids(fragments);
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&i, &j| {
            region_ids[i]
                .cmp(&region_ids[j])
                .then(if rotated_180 {
                    fragments[i].y.total_cmp(&fragments[j].y)
                } else {
                    fragments[j].y.total_cmp(&fragments[i].y)
                })
                .then(i.cmp(&j))
        });

        let mut line_start = 0usize;
        while line_start < n {
            let head_region = region_ids[order[line_start]];
            let head_y = fragments[order[line_start]].y;
            let head_h = fragments[order[line_start]].height;
            let mut line_end = line_start + 1;
            while line_end < n {
                let frag = &fragments[order[line_end]];
                let tol = head_h.min(frag.height) * 0.2;
                // Negated `< tol` (not `>= tol`) so a non-finite Y from a
                // degenerate text matrix forces a line break instead of a
                // NaN comparison silently swallowing every remaining fragment.
                if region_ids[order[line_end]] != head_region || !((head_y - frag.y).abs() < tol) {
                    break;
                }
                line_end += 1;
            }
            order[line_start..line_end].sort_by(|&i, &j| {
                if rotated_180 {
                    fragments[j].x.total_cmp(&fragments[i].x)
                } else {
                    fragments[i].x.total_cmp(&fragments[j].x)
                }
            });
            line_start = line_end;
        }

        // Apply the permutation in place (one clone per fragment, then move back).
        let reordered: Vec<TextFragment> = order.iter().map(|&i| fragments[i].clone()).collect();
        for (slot, frag) in fragments.iter_mut().zip(reordered) {
            *slot = frag;
        }

        // Detect columns if requested. `reorder_columns` forces column detection
        // only on the flat path (`!preserve_layout`); in layout mode `detect_columns`
        // is the intended control, keeping the `reorder_columns` field flat-only as
        // documented (issue #389).
        if self.options.detect_columns
            || (self.options.reorder_columns && !self.options.preserve_layout)
        {
            let sorted_region_ids: Vec<u32> = order.iter().map(|&i| region_ids[i]).collect();
            self.detect_and_sort_columns(fragments, &sorted_region_ids);
        }
    }

    /// Detect columns and re-sort fragments accordingly
    fn detect_and_sort_columns(&self, fragments: &mut [TextFragment], region_ids: &[u32]) {
        // `fragments` arrives pre-sorted by `sort_and_merge_fragments` in reading
        // order: top-to-bottom by Y band, left-to-right by X within a band.
        //
        // Column boundaries are scoped to the row-span of the block that produced
        // them (issue #403). A page that mixes a small table with unrelated
        // full-width prose must not apply the table's column gaps to the
        // paragraph: doing so bucketed the paragraph's per-glyph fragments into
        // different "columns" by x-position and shredded any token that straddled
        // a boundary. We therefore only reorder fragments inside a *columnar
        // block* — a maximal run of consecutive lines that each exhibit an
        // internal gap wider than `column_threshold` — and leave full-width
        // "flow" lines in their natural reading order.

        // Group fragment indices into lines. Indices (not `&mut`) so we can later
        // reorder the slice by a computed permutation.
        //
        // The tolerance is anchored to the *line head* with a font-relative jitter
        // (`min(head, frag).height * 0.2`), matching `sort_and_merge_fragments` /
        // `merge_into_lines` (issue #408). A fixed `newline_threshold` band keyed
        // to the *previous* fragment accumulated drift on tight (sub-threshold)
        // leading and merged nearly a whole page into one pseudo-line, which the
        // block reorder below then reshuffled by X, shredding tokens (issue #417).
        let mut lines: Vec<Vec<usize>> = Vec::new();
        let mut current_line: Vec<usize> = Vec::new();
        let mut head_y = f64::INFINITY;
        let mut head_h = 0.0_f64;
        for (i, fragment) in fragments.iter().enumerate() {
            if !current_line.is_empty() {
                let tol = head_h.min(fragment.height) * 0.2;
                // Negated `< tol` (not `>= tol`) so a non-finite Y from a
                // degenerate text matrix forces a line break rather than swallowing
                // the whole page into one line.
                if region_ids[i] != region_ids[current_line[0]]
                    || !((head_y - fragment.y).abs() < tol)
                {
                    lines.push(std::mem::take(&mut current_line));
                }
            }
            if current_line.is_empty() {
                head_y = fragment.y;
                head_h = fragment.height;
            }
            current_line.push(i);
        }
        if !current_line.is_empty() {
            lines.push(current_line);
        }

        // A line is "columnar" when it has at least one internal gap wider than
        // `column_threshold`.
        let line_is_columnar = |line: &[usize]| -> bool {
            line.windows(2).any(|w| {
                let (a, b) = (&fragments[w[0]], &fragments[w[1]]);
                b.x - (a.x + a.width) > self.options.column_threshold
            })
        };

        // Two column boundaries within this many points are the same corridor.
        // Shared by the alignment gate (#422) and the boundary-dedup step below (#403).
        const COLUMN_ALIGN_TOL: f64 = 10.0;

        // Wide-gap boundary X positions of a line: the midpoint of each internal gap
        // wider than `column_threshold`. Non-empty iff `line_is_columnar(line)`.
        let line_boundaries = |line: &[usize]| -> Vec<f64> {
            let mut bs = Vec::new();
            for w in line.windows(2) {
                let (a, b) = (&fragments[w[0]], &fragments[w[1]]);
                let gap = b.x - (a.x + a.width);
                if gap > self.options.column_threshold {
                    bs.push(a.x + a.width + gap / 2.0);
                }
            }
            bs
        };

        // Segment lines into blocks: consecutive columnar lines share one segment
        // id (a multi-line column block); every other line is its own segment.
        // Segment ids are monotonic top-to-bottom, so a later stable sort keyed on
        // (segment, column) keeps regions in their original vertical order.
        let n = fragments.len();
        let mut segment_of = vec![0usize; n];
        let mut column_of = vec![0usize; n];

        let mut has_columnar_block = false;
        let mut seg_id = 0usize;
        let mut prev_columnar = false;
        let mut prev_y = f64::INFINITY;
        let mut prev_h = 0.0_f64;
        // Anchor corridors of the CURRENT block: the wide-gap boundaries that
        // have recurred (within COLUMN_ALIGN_TOL) on *every* line of the block
        // so far, not just the immediately preceding line.
        let mut block_boundaries: Vec<f64> = Vec::new();

        for (li, line) in lines.iter().enumerate() {
            let boundaries = line_boundaries(line);
            let columnar = !boundaries.is_empty();
            let head = &fragments[line[0]];
            // Two consecutive columnar lines share a multi-line column block only
            // when they are spaced like real table rows — at least a line height
            // apart. Tight-leading wrapped prose whose lines each happen to hold a
            // wide gap forms a common whitespace corridor and is geometrically
            // indistinguishable from a 2-column layout; merging it and reordering
            // column-major shredded the prose (#417).
            let row_spaced = (prev_y - head.y).abs() >= head.height.max(prev_h);
            // ...and only when a wide gap ALIGNS horizontally with the block's
            // running anchor. A real column is a whitespace corridor shared
            // across every row; several unrelated wide gaps at different X (a
            // label/value form with varying label lengths) are not a table.
            //
            // Alignment is checked against the whole block, not just the
            // previous line: a pairwise-only check let unrelated gaps chain
            // through accumulated drift (line N aligns with N-1, N-1 with N-2,
            // yet N shares no corridor with the anchor) into one giant block,
            // scattering a token embedded in that span across the page (#425).
            // Anchoring to the block — the way sort_and_merge_fragments anchors
            // line tolerance to the line head (#408) — removes the drift. The
            // pairwise `prev_boundaries` check that this replaces first landed
            // for #422; the anchor set subsumes it.
            let shared: Vec<f64> = block_boundaries
                .iter()
                .copied()
                .filter(|&p| boundaries.iter().any(|&c| (p - c).abs() < COLUMN_ALIGN_TOL))
                .collect();
            let same_region = li > 0 && region_ids[line[0]] == region_ids[lines[li - 1][0]];
            if same_region && columnar && prev_columnar && row_spaced && !shared.is_empty() {
                // Line joins the current block; tighten the anchor to the
                // corridors that persist, so a boundary must recur consistently
                // across the whole block to survive.
                block_boundaries = shared;
            } else {
                // Break the block: new segment, anchored to this line's own gaps.
                if li > 0 {
                    seg_id += 1;
                }
                block_boundaries = boundaries;
            }
            for &i in line {
                segment_of[i] = seg_id;
            }
            prev_columnar = columnar;
            prev_y = head.y;
            prev_h = head.height;
        }

        // For each columnar block (a segment whose lines are columnar), derive
        // boundaries from that block's lines only and assign each fragment its
        // column. Flow segments keep column 0, so the stable sort preserves their
        // left-to-right reading order untouched.
        let mut block_start = 0usize;
        while block_start < lines.len() {
            if !line_is_columnar(&lines[block_start]) {
                block_start += 1;
                continue;
            }
            let seg = segment_of[lines[block_start][0]];
            let mut block_end = block_start;
            while block_end < lines.len() && segment_of[lines[block_end][0]] == seg {
                block_end += 1;
            }

            // A real column boundary is a whitespace corridor that RECURS across
            // rows. Collect each line's wide-gap midpoints, then keep only
            // corridors seen on at least two distinct lines (within
            // COLUMN_ALIGN_TOL). A one-off gap — a single wide space inside
            // otherwise-flowing text, e.g. the space before a mid-page token —
            // is not a column; pooling it as a boundary bucketed the token into
            // a phantom column and relocated its pieces across the block (#425).
            let mut corridors: Vec<(f64, usize)> = Vec::new(); // (position, line count)
            for line in &lines[block_start..block_end] {
                // This line's wide-gap corridors, deduped within tolerance so a
                // line credits each corridor at most once.
                let mut line_bs: Vec<f64> = Vec::new();
                for w in line.windows(2) {
                    let (a, b) = (&fragments[w[0]], &fragments[w[1]]);
                    let gap = b.x - (a.x + a.width);
                    if gap > self.options.column_threshold {
                        let bpos = a.x + a.width + gap / 2.0;
                        if !line_bs.iter().any(|&c| (c - bpos).abs() < COLUMN_ALIGN_TOL) {
                            line_bs.push(bpos);
                        }
                    }
                }
                for bpos in line_bs {
                    if let Some(entry) = corridors
                        .iter_mut()
                        .find(|(c, _)| (*c - bpos).abs() < COLUMN_ALIGN_TOL)
                    {
                        entry.1 += 1;
                    } else {
                        corridors.push((bpos, 1));
                    }
                }
            }
            let mut boundaries = vec![0.0];
            for (pos, count) in &corridors {
                if *count >= 2 {
                    boundaries.push(*pos);
                }
            }
            boundaries.sort_by(|a, b| a.total_cmp(b));

            if boundaries.len() > 1 {
                has_columnar_block = true;
                for line in &lines[block_start..block_end] {
                    for &i in line {
                        // Column = index of the last boundary not exceeding x.
                        // `boundaries[0]` is 0.0; a fragment drawn off-page-left
                        // (x < 0) saturates to column 0 rather than underflowing.
                        let col = boundaries
                            .iter()
                            .position(|&boundary| fragments[i].x < boundary)
                            .map_or(boundaries.len() - 1, |p| p.saturating_sub(1));
                        column_of[i] = col;
                    }
                }
            }
            block_start = block_end;
        }

        // No columnar block → nothing to reorder; the reading-order sort stands.
        if !has_columnar_block {
            return;
        }

        // Stable permutation by (segment, column), tie-broken by original index so
        // reading order is preserved within each (segment, column) — top-to-bottom
        // then left-to-right, i.e. column-major within a block.
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&i, &j| {
            segment_of[i]
                .cmp(&segment_of[j])
                .then(column_of[i].cmp(&column_of[j]))
                .then(i.cmp(&j))
        });

        // Materialize the permuted order once (one clone per fragment), then move
        // each element back into place — avoids a second full-slice clone.
        let reordered: Vec<TextFragment> = order.iter().map(|&i| fragments[i].clone()).collect();
        for (slot, frag) in fragments.iter_mut().zip(reordered) {
            *slot = frag;
        }
    }

    /// Reconstruct text from sorted fragments
    fn reconstruct_text_from_fragments(&self, fragments: &[TextFragment]) -> String {
        // First, merge consecutive fragments that are very close together
        let merged_fragments = self.merge_close_fragments(fragments);

        let mut result = String::new();
        let mut last_y = f64::INFINITY;
        let mut line_height = 0.0_f64;
        let mut last_x = 0.0;
        let mut last_run_x = f64::NEG_INFINITY;
        let mut last_line_ended_with_hyphen = false;

        for fragment in &merged_fragments {
            // Check if we need a newline
            let y_diff = (last_y - fragment.y).abs();
            // Close form rows also reset horizontally. A raised/lowered glyph
            // continuing to the right, or a vertical glyph column, does not.
            let close_row_reset = fragment.x < last_run_x - SAME_LINE_EPS
                && y_diff > (0.2 * line_height.min(fragment.height)).max(SAME_LINE_EPS);
            let legacy_line_break = y_diff > self.options.newline_threshold;
            let new_line = legacy_line_break || close_row_reset;
            if !result.is_empty() && new_line {
                // Handle hyphenation
                if self.options.merge_hyphenated && last_line_ended_with_hyphen {
                    if let Some(prefix_len) = hyphen_wrap_prefix_len(&result) {
                        match hyphen_fusion_action(&result, &fragment.text) {
                            HyphenFusionAction::DropHyphen if legacy_line_break => {
                                result.truncate(prefix_len);
                            }
                            // A close-row reset does not establish a soft hyphen.
                            HyphenFusionAction::DropHyphen | HyphenFusionAction::KeepHyphen => {
                                result.truncate(prefix_len + 1);
                            }
                            HyphenFusionAction::NoFusion => result.push('\n'),
                        }
                    }
                } else {
                    result.push('\n');
                }
            } else if !result.is_empty() {
                // Check if we need a space
                let x_gap = fragment.x - last_x;
                if x_gap > self.options.space_threshold * fragment.font_size
                    && !result.ends_with(char::is_whitespace)
                    && !fragment.text.starts_with(char::is_whitespace)
                {
                    result.push(' ');
                }
            }

            result.push_str(&fragment.text);
            last_line_ended_with_hyphen = hyphen_wrap_prefix_len(&fragment.text).is_some();
            last_y = fragment.y;
            line_height = fragment.height;
            last_run_x = fragment.x;
            last_x = fragment.x + fragment.width;
        }

        result
    }

    /// Merge fragments that are very close together on the same line
    /// This fixes artifacts like "IN VO ICE" -> "INVOICE"
    fn merge_close_fragments(&self, fragments: &[TextFragment]) -> Vec<TextFragment> {
        if fragments.is_empty() {
            return Vec::new();
        }

        let mut merged = Vec::new();
        let mut current = fragments[0].clone();

        for fragment in &fragments[1..] {
            // Check if this fragment is on the same line and very close
            let y_diff = (current.y - fragment.y).abs();
            let x_gap = fragment.x - (current.x + current.width);

            // Y-tolerance for same-line merging.
            //
            // Legacy path (`reconstruct_paragraphs=false`): fragments arrive
            // after `sort_and_merge_fragments` which quantizes Y into 10pt bands.
            // All same-band fragments share nearly identical Y, so 1.0pt is enough.
            //
            // Reconstruct-paragraphs path (`reconstruct_paragraphs=true`): fragments
            // arrive in emission order. Inline superscripts (e.g. citation numbers
            // raised via `Td` operators) have Y deltas of 3-4pt for 10pt body text.
            // Without a wider tolerance, each superscript becomes its own fragment
            // → line proliferation (issue #265 follow-up). Use 0.5 * font_size,
            // which captures typical superscript/subscript offsets (typically
            // 0.33-0.4 * font_size from baseline) and stays below the row_id
            // threshold (also 0.5 * font_size) so adjacent rows are not collapsed.
            let y_tol = if self.options.reconstruct_paragraphs {
                // Defend against malformed PDFs that emit text before any `Tf` font
                // operator (font_size=0 in TextState initial). 0.5 * 0 = 0 would
                // prevent any merge, even at identical Y. Fall back to the legacy
                // 1.0pt threshold in that case so the path is at least as forgiving
                // as the non-reconstruct path.
                let base = 0.5 * current.font_size.min(fragment.font_size);
                if base > 0.0 {
                    base
                } else {
                    1.0
                }
            } else {
                1.0
            };

            // `x_gap >= 0.0` treats a "touching" pair (the next run starting
            // exactly where the previous one's pen advance ended, e.g. two
            // runs of the same word/sentence with no positioning operator
            // between them) as mergeable. But `current.width` and
            // `fragment.x` are usually derived from independent floating-point
            // paths (accumulated per-glyph AFM/Widths sums vs. the text
            // matrix's absolute origin) that are mathematically identical but
            // not bit-identical, so a genuinely zero gap can land a few ULPs
            // on either side of 0.0 (issue #521 follow-up). Tolerate that
            // rounding noise (see `SAME_LINE_EPS`) without loosening the check
            // enough to treat a real, visible overlap as adjacent.
            let should_merge = y_diff < y_tol
                && x_gap >= -SAME_LINE_EPS  // Fragment is to the right (within FP rounding noise)
                && x_gap < fragment.font_size * 0.5 // Gap less than 50% of font size
                && current.mcid == fragment.mcid
                && current.render_mode == fragment.render_mode;

            if should_merge {
                // Merge this fragment into current, preserving word boundaries
                // when the gap exceeds the font-anchored space threshold.
                // Skip it when either side already carries whitespace so a
                // literal space glyph is not doubled (#859).
                if x_gap > self.space_gap_threshold(fragment)
                    && !current.text.ends_with(char::is_whitespace)
                    && !fragment.text.starts_with(char::is_whitespace)
                {
                    current.text.push(' ');
                }
                current.text.push_str(&fragment.text);
                current.width = (fragment.x + fragment.width) - current.x;
            } else {
                // Start a new fragment
                merged.push(current);
                current = fragment.clone();
            }
        }

        merged.push(current);
        merged
    }

    /// Extract font resources from page
    ///
    /// Clears the per-page name cache (font names are page-local in PDF), but
    /// reuses previously parsed font objects via `font_object_cache` to avoid
    /// re-parsing the same font object across multiple pages.
    fn extract_font_resources<R: Read + Seek>(
        &mut self,
        page: &ParsedPage,
        document: &PdfDocument<R>,
    ) -> ParseResult<()> {
        // Clear per-page name mapping (font names like /F1 are page-local)
        self.font_cache.clear();
        self.implicit_space_widths.clear();

        // Try to get resources manually from page dictionary first
        // This is necessary because ParsedPage.get_resources() may not always work
        if let Some(res_ref) = page.dict.get("Resources").and_then(|o| o.as_reference()) {
            if let Ok(PdfObject::Dictionary(resources)) = document.get_object(res_ref.0, res_ref.1)
            {
                self.cache_fonts_from_resources::<R>(&resources, document)?;
            }
        } else if let Some(resources) = page.get_resources() {
            // Fallback to get_resources() if Resources is not a reference
            self.cache_fonts_from_resources::<R>(resources, document)?;
        }

        Ok(())
    }

    /// Cache every font declared in a page's `/Resources` `/Font` dictionary.
    ///
    /// `/Font` itself may be either an inline dictionary or an indirect
    /// reference (`/Font 191 0 R`); both are common in real PDFs (e.g. the
    /// ATLAS Higgs paper references it). Resolving the reference is required —
    /// otherwise the font cache stays empty, decoding loses ToUnicode, and
    /// glyph widths fall back to a flat estimate that scrambles multi-column
    /// layout (issue #302).
    fn cache_fonts_from_resources<R: Read + Seek>(
        &mut self,
        resources: &PdfDictionary,
        document: &PdfDocument<R>,
    ) -> ParseResult<()> {
        for (font_name, entry) in
            crate::text::extraction_cmap::resolve_font_entries(resources, document)
        {
            let result = match entry {
                crate::text::extraction_cmap::FontEntry::Indirect(num, gen) => {
                    self.cache_font_by_ref::<R>(&font_name, (num, gen), document)
                }
                crate::text::extraction_cmap::FontEntry::Inline(font_dict) => {
                    self.cache_inline_font::<R>(&font_name, &font_dict, document)
                }
            };
            if let Err(error) = result {
                if document.options().strict_mode {
                    return Err(error);
                }
                tracing::warn!(font = %font_name, %error, "Skipping unresolved font in lenient extraction");
            }
        }
        Ok(())
    }

    /// Cache an inline font per page; it has no stable object id.
    fn cache_inline_font<R: Read + Seek>(
        &mut self,
        font_name: &str,
        font_dict: &PdfDictionary,
        document: &PdfDocument<R>,
    ) -> ParseResult<()> {
        let font_info = Arc::new(
            CMapTextExtractor::new()
                .with_symbolic_truetype_fallback(self.symbolic_truetype_fallback)
                .extract_font_info(font_dict, document)?,
        );
        self.cache_page_font(font_name, font_info);
        Ok(())
    }

    /// Cache a font, reusing the persistent object cache when possible.
    fn cache_font_by_ref<R: Read + Seek>(
        &mut self,
        font_name: &str,
        font_ref: (u32, u16),
        document: &PdfDocument<R>,
    ) -> ParseResult<()> {
        if let Some(cached) = self.font_object_cache.get(&font_ref) {
            self.cache_page_font(font_name, cached.clone());
            return Ok(());
        }
        let object = document.get_object(font_ref.0, font_ref.1)?;
        let font_dict = object
            .as_dict()
            .ok_or_else(|| crate::parser::ParseError::SyntaxError {
                position: 0,
                message: "Font resource must be a dictionary".into(),
            })?;
        let font_info = Arc::new(
            CMapTextExtractor::new()
                .with_symbolic_truetype_fallback(self.symbolic_truetype_fallback)
                .extract_font_info(font_dict, document)?,
        );
        self.font_object_cache.insert(font_ref, font_info.clone());
        self.cache_page_font(font_name, font_info);
        Ok(())
    }

    /// Move the source text pen. Vertical metrics are CID indexed, while
    /// fragment width remains a horizontal glyph extent, not a negative advance.
    fn advance_text_pen(
        &self,
        state: &mut TextState,
        codes: &[u8],
        horizontal_width: f64,
    ) -> (f64, f64) {
        let font = state
            .font_name
            .as_ref()
            .and_then(|name| self.font_cache.get(name).map(Arc::as_ref));
        let Some(font) = font.filter(|font| is_vertical_font(font)) else {
            let origin = advance_pen(state, horizontal_width);
            state.negative_spacing_origin = if state.char_space < 0.0 && !codes.is_empty() {
                Some(text_origin_after_advance(state, -state.char_space))
            } else {
                None
            };
            return origin;
        };
        state.negative_spacing_origin = None;
        let metrics = font
            .descendant_font
            .as_deref()
            .unwrap_or(font)
            .metrics
            .cid_widths
            .as_ref();
        let default = metrics.map_or(-1000.0, |widths| widths.vertical.default_advance);
        let advance = if let Some(glyphs) = source_cids_for_codes(codes, font) {
            glyphs
                .into_iter()
                .map(|(code, cid)| {
                    metrics.map_or(default, |widths| widths.vertical.advance_for(cid)) / 1000.0
                        * state.font_size
                        + state.char_space
                        + if code == b" " { state.word_space } else { 0.0 }
                })
                .sum()
        } else {
            // Unknown named encodings retain a bounded source-unit recovery.
            // Never count Unicode scalars: a glyph may map to a whole sequence.
            codes.chunks(2).count() as f64 * (default / 1000.0 * state.font_size + state.char_space)
        };
        state.text_matrix =
            multiply_matrix(&[1.0, 0.0, 0.0, 1.0, 0.0, advance], &state.text_matrix);
        text_origin(state)
    }

    /// Cache font metrics and a bounded proxy when no space width is available.
    fn cache_page_font(&mut self, font_name: &str, font_info: Arc<FontInfo>) {
        self.implicit_space_widths.remove(font_name);
        if font_info.font_type == "Type0" || font_info.descendant_font.is_some() {
            let cid_font = font_info.descendant_font.as_deref().unwrap_or(&font_info);
            if let Some(width) = cid_font
                .metrics
                .cid_widths
                .as_ref()
                .and_then(|widths| widths.narrowest_positive_width())
            {
                self.implicit_space_widths
                    .insert(font_name.to_string(), width);
            }
        }
        if matches!(
            font_info.font_type.as_str(),
            "Type1" | "MMType1" | "TrueType" | "Type3"
        ) {
            if let Some(widths) = &font_info.metrics.widths {
                let usable: Vec<f64> = widths
                    .iter()
                    .copied()
                    .filter(|width| width.is_finite() && *width > 0.0)
                    .collect();
                if !usable.is_empty() {
                    let mean = usable
                        .iter()
                        .map(|width| width / usable.len() as f64)
                        .sum::<f64>();
                    if mean.is_finite() {
                        self.implicit_space_widths
                            .insert(font_name.to_owned(), mean * 0.5);
                    }
                }
            }
        }
        self.font_cache.insert(font_name.to_string(), font_info);
    }

    /// Suppress content that cannot be decoded reliably in a semantic figure.
    ///
    /// A `/Figure` is non-flow content. When its font lacks `/ToUnicode` and
    /// relies on a custom `/Encoding /Differences` table, glyph names are only
    /// a best-effort fallback; they are not an authoritative Unicode mapping.
    /// Emitting such runs pollutes native text with chart labels that can look
    /// plausible while being wrong. Keep normal prose and figures with a
    /// `/ToUnicode` map untouched.
    fn should_skip_text(&self, state: &TextState) -> bool {
        if skip_artifact_text(state, self.options.include_artifacts) {
            return true;
        }

        let in_figure = state.mc_stack.iter().any(|entry| entry.tag == "Figure");
        let font_is_unreliable = state
            .font_name
            .as_deref()
            .and_then(|name| self.font_cache.get(name).map(Arc::as_ref))
            .is_some_and(|font| font.to_unicode.is_none() && font.differences.is_some());

        !self.include_unreliable_figure_text
            && in_figure
            && font_is_unreliable
            && state.pending_actualtext.is_none()
    }

    /// Decode text using the current font encoding and ToUnicode mapping
    fn decode_text(&self, text: &[u8], state: &TextState) -> ParseResult<String> {
        use crate::text::encoding::TextEncoding;

        // First, try to use cached font information with ToUnicode CMap
        if let Some(ref font_name) = state.font_name {
            if let Some(font_info) = self.font_cache.get(font_name) {
                // Try CMap-based decoding first (free function — no allocation)
                if let Ok(decoded) = crate::text::extraction_cmap::decode_text_with_font_recovery(
                    text,
                    font_info,
                    self.incomplete_tounicode_encoding_fallback,
                ) {
                    // Only accept if we got meaningful text (not all null bytes
                    // or garbage). Whitespace counts as meaningful: a decode
                    // that is exactly a space is a space, not a failed decode
                    // (#438). See `decode_is_usable`.
                    let sanitized = sanitize_extracted_text_with_options(
                        &decoded,
                        self.carriage_return_handling,
                        self.normalize_non_breaking_spaces,
                    );
                    if crate::text::extraction_cmap::decode_is_usable(&sanitized)
                        || (decoded.is_empty()
                            && crate::text::extraction_cmap::collection_notdef_only(
                                text, font_info,
                            ))
                    {
                        tracing::debug!(
                            "Successfully decoded text using CMap for font {}: {:?} -> \"{}\"",
                            font_name,
                            text,
                            sanitized
                        );
                        return Ok(sanitized);
                    }
                }

                tracing::debug!(
                    "CMap decoding failed or produced garbage for font {}, falling back to encoding",
                    font_name
                );
            }
        }

        // Fall back to encoding-based decoding
        let encoding = if let Some(ref font_name) = state.font_name {
            match font_name.to_lowercase().as_str() {
                name if name.contains("macroman") => TextEncoding::MacRomanEncoding,
                name if name.contains("winansi") => TextEncoding::WinAnsiEncoding,
                name if name.contains("standard") => TextEncoding::StandardEncoding,
                name if name.contains("pdfdoc") => TextEncoding::PdfDocEncoding,
                _ => {
                    // Default based on common patterns
                    if font_name.starts_with("Times")
                        || font_name.starts_with("Helvetica")
                        || font_name.starts_with("Courier")
                    {
                        TextEncoding::WinAnsiEncoding // Most common for standard fonts
                    } else {
                        TextEncoding::PdfDocEncoding // Safe default
                    }
                }
            }
        } else {
            TextEncoding::WinAnsiEncoding // Default for most PDFs
        };

        let fallback_result = encoding.decode(text);
        // Apply sanitization to remove control characters (Issue #116)
        let sanitized = sanitize_extracted_text_with_options(
            &fallback_result,
            self.carriage_return_handling,
            self.normalize_non_breaking_spaces,
        );
        tracing::debug!(
            "Fallback encoding decoding: {:?} -> \"{}\"",
            text,
            sanitized
        );
        Ok(sanitized)
    }
}

/// Append URI action targets from a page's `/Link` annotations without
/// executing any action. Malformed annotations and unresolved references are
/// ignored so link discovery cannot turn an otherwise readable page into an
/// extraction failure.
fn append_link_annotation_uris<R: Read + Seek>(
    extracted_text: &mut String,
    document: &PdfDocument<R>,
    page_index: u32,
    max_extracted_bytes: Option<usize>,
    truncated: &mut bool,
) {
    let Ok(annotations) = document.get_page_annotations(page_index) else {
        return;
    };

    for annotation in annotations {
        if annotation
            .get("Subtype")
            .and_then(PdfObject::as_name)
            .is_none_or(|subtype| subtype.0 != "Link")
        {
            continue;
        }

        let Some(action) = annotation
            .get("A")
            .and_then(|action| resolve_annotation_dictionary(document, action))
        else {
            continue;
        };

        if action
            .get("S")
            .and_then(PdfObject::as_name)
            .is_none_or(|action_type| action_type.0 != "URI")
        {
            continue;
        }

        let Some(uri) = action.get("URI").and_then(PdfObject::as_string) else {
            continue;
        };
        let uri = uri.to_text();
        if uri.is_empty() {
            continue;
        }

        let separator = if extracted_text.is_empty() { "" } else { "\n" };
        let addition_len = separator.len() + uri.len();
        if max_extracted_bytes.is_some_and(|limit| extracted_text.len() + addition_len > limit) {
            *truncated = true;
            break;
        }
        extracted_text.push_str(separator);
        extracted_text.push_str(&uri);
    }
}

/// Resolve a direct or indirect action dictionary. The caller intentionally
/// treats errors as absent data because annotation actions are optional.
fn resolve_annotation_dictionary<R: Read + Seek>(
    document: &PdfDocument<R>,
    object: &PdfObject,
) -> Option<PdfDictionary> {
    if let Some(dictionary) = object.as_dict() {
        return Some(dictionary.clone());
    }

    let (number, generation) = object.as_reference()?;
    document
        .get_object(number, generation)
        .ok()?
        .as_dict()
        .cloned()
}

impl Default for TextExtractor {
    fn default() -> Self {
        Self::new()
    }
}

/// Emit a `TextFragment` for one decoded text-show event under `preserve_layout`.
///
/// Encapsulates the style-derivation + push sequence shared by every
/// text-show operator handler in `extract_from_page` (`Tj`, `TJ`, `'`,
/// `"`). The caller supplies the pen origin `(x, y)` already mapped to
/// user space (typically via `text_origin(&state)`); doing so avoids the
/// double `multiply_matrix + transform_point` that prior versions did
/// (handler computed it for `last_x`/`last_y`, then this fn recomputed
/// it on the same `state`).
///
/// Skips emission when an ancestor in the marked-content stack is `/Artifact`
/// and `include_artifacts` is false. When a pending ActualText run is
/// active in the current scope, accumulates the text-width contribution and
/// records the first origin instead of pushing a fragment (the run is flushed
/// once on EMC, see Task 8's EndMarkedContent handler).
///
/// `mcid` and `struct_tag` come from the innermost ancestor on the stack that
/// declared `/MCID`; non-tagged content leaves both as `None`.
/// Whether the current marked-content stack should suppress text emission.
///
/// Mirrors the gate inside [`emit_text_fragment`]: when an ancestor in the
/// stack is `/Artifact` and the caller has not opted into artifact content
/// via `include_artifacts`, neither `.text` nor `.fragments` should receive
/// the run. Used by the four show-text operator arms to keep `extracted_text`
/// and `fragments` symmetric — a page whose entire content is an
/// `/Artifact BMC … EMC` scope (the common pattern for screen-reader-skipped
/// disclaimers / footers / decorative tagged-PDF content) used to surface
/// text in `.text` while leaving `.fragments` empty, silently dropping the
/// page from `partition_with(...)` / `rag_chunks(...)` (issue #330).
fn skip_artifact_text(state: &TextState, include_artifacts: bool) -> bool {
    !include_artifacts && state.mc_stack.iter().any(|e| e.is_artifact)
}

/// Page-space scale factors `(x_scale, y_scale)` of the current text/CTM
/// combination (issue #262). Converts a text-space width/size into page space,
/// mirroring the scaling [`emit_text_fragment`] applies, so the reading-order
/// boxes and the median-font unit that judges their gaps share the page-space
/// scale of the `x`/`y` origins.
fn combined_text_scale(state: &TextState) -> (f64, f64) {
    let combined = multiply_matrix(&state.text_matrix, &state.ctm);
    let x_scale = combined[0].hypot(combined[1]);
    let y_scale = combined[2].hypot(combined[3]);
    (x_scale, y_scale)
}

/// Suppress synthesizing an artificial space before punctuation marks (issue #610).
///
/// When fragmented `Tj` or `TJ` operator runs split tokens (e.g. IP addresses like
/// `179.191.127.102` or domain extensions like `.br`), micro-spacing gaps
/// (dx < 0.7 em) before punctuation characters must not insert a synthetic space.
/// Real column separations or leading spaces in text are preserved.
fn should_suppress_space_before_punctuation(
    extracted_text: &str,
    decoded: &str,
    dx: f64,
    state: &TextState,
) -> bool {
    let (x_scale, _) = combined_text_scale(state);
    let effective_font_size = state.font_size.abs()
        * if x_scale.is_finite() && x_scale > f64::EPSILON {
            x_scale
        } else {
            1.0
        };
    decoded.chars().next().is_some_and(|c| {
        matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']')
            && !extracted_text.ends_with(' ')
            && !extracted_text.ends_with('\n')
            && dx >= 0.0
            && dx < effective_font_size * TJ_BOUNDARY_SPACE_EM
    })
}

/// Record a just-emitted glyph run into the flat-path line groups (issue #448).
///
/// Called only when `ExtractionOptions::reading_order` is on, right after a
/// successful [`append_bounded`], with `text_len` = `extracted_text.len()` after
/// the append. `width` and `font_size` must already be page-space (scaled via
/// [`combined_text_scale`]) so the box matches the page-space `x`/`y` origin. A
/// run whose separator is a newline opens a new group; anything else extends the
/// current one. The group's byte range excludes the leading newline (a group's
/// text starts at `text_len - decoded_len`, which is past the separator), so
/// rejoining slices with `'\n'` reproduces the original exactly.
#[allow(clippy::too_many_arguments)]
fn record_line_group(
    line_groups: &mut Vec<LineGroupGeom>,
    cur_group: &mut Option<LineGroupGeom>,
    text_len: usize,
    decoded_len: usize,
    separator: Option<char>,
    x: f64,
    y: f64,
    text_width: f64,
    state: &TextState,
) {
    // Convert the text-space advance and font size to page space so the box
    // matches the page-space `x`/`y` and the median-font unit is on the same
    // scale as the gaps it judges (issue #262).
    let (x_scale, y_scale) = combined_text_scale(state);
    let width = text_width * x_scale;
    let font_size = state.font_size * y_scale;
    let run_start = text_len.saturating_sub(decoded_len);
    let (rx0, rx1) = (x.min(x + width), x.max(x + width));
    let (ry0, ry1) = (y.min(y + font_size), y.max(y + font_size));
    let opens = matches!(separator, Some('\n')) || cur_group.is_none();
    if opens {
        if let Some(g) = cur_group.take() {
            line_groups.push(g);
        }
        *cur_group = Some(LineGroupGeom {
            start: run_start,
            end: text_len,
            min_x: rx0,
            max_x: rx1,
            min_y: ry0,
            max_y: ry1,
            font_size,
        });
    } else if let Some(g) = cur_group.as_mut() {
        g.end = text_len;
        g.min_x = g.min_x.min(rx0);
        g.max_x = g.max_x.max(rx1);
        g.min_y = g.min_y.min(ry0);
        g.max_y = g.max_y.max(ry1);
        g.font_size = g.font_size.max(font_size);
    }
}

/// Outcome of [`append_bounded`]: whether the run was appended, and — when it
/// was — the separator actually applied. The applied separator can differ
/// from the one the caller requested when hyphen-wrap fusion (issue #486)
/// consumes a trailing `-` instead of inserting the requested `\n`; callers
/// that feed the separator into reading-order line grouping (`record_line_group`)
/// must use `applied_separator`, not the separator they originally computed,
/// so a fused run correctly extends its line group instead of opening a new one.
struct AppendOutcome {
    appended: bool,
    applied_separator: Option<char>,
}

/// Append an optional `separator` plus `decoded` to `acc`, honouring the
/// per-page byte budget `limit` (issue #382), with optional hyphen-wrap
/// fusion (issue #486).
///
/// Returns [`AppendOutcome`] with `appended: true` when the run was appended.
/// Returns `appended: false` — appending nothing and setting `*truncated` —
/// when the combined bytes would exceed `limit`. The separator is counted
/// against the budget so the invariant `acc.len() <= limit` holds *exactly*,
/// and because whole runs are the unit of truncation a multi-byte UTF-8
/// character is never split (undershoot semantics). A `None` limit always
/// appends and never truncates, keeping the no-limit path byte-identical to
/// before. Once `*truncated` is set the helper is a no-op, so a caller that
/// keeps calling it after the budget is reached simply accumulates nothing
/// further.
///
/// Action to take when a trailing hyphen meets the next text run across a line wrap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HyphenFusionAction {
    DropHyphen,
    KeepHyphen,
    NoFusion,
}

/// Classify a hyphenated line wrap while ignoring trailing layout whitespace.
pub(crate) fn hyphen_fusion_action(before: &str, next: &str) -> HyphenFusionAction {
    let before_char = before
        .trim_end_matches([' ', '\t'])
        .strip_suffix('-')
        .and_then(|text| text.chars().next_back());
    let next_char = next.chars().next();
    match (before_char, next_char) {
        (Some(before), Some(next)) if before.is_alphabetic() && next.is_alphabetic() => {
            HyphenFusionAction::DropHyphen
        }
        (Some(before), Some(next)) if !before.is_whitespace() && !next.is_whitespace() => {
            HyphenFusionAction::KeepHyphen
        }
        _ => HyphenFusionAction::NoFusion,
    }
}

/// When `merge_hyphenated` is set and the caller requests a `'\n'` separator
/// (a genuine line wrap) while `acc` ends with `-` optionally followed by
/// horizontal whitespace, the hyphen is
/// producer noise from a hyphenated word/number wrapping across two lines,
/// not a real word boundary (issue #486: `merge_hyphenated` had no effect on
/// this flat/default extraction path, unlike `preserve_layout`'s
/// `reconstruct_text_from_fragments` and `reconstruct_paragraphs`'s
/// `merge_into_paragraphs`, both of which already apply this same rule). The
/// trailing hyphen and whitespace are removed and `decoded` is appended directly with no
/// separator, fusing the wrapped token into one word instead of splitting it
/// on a newline — e.g. `"...3016-"` + `"0900"` becomes `"...30160900"`
/// instead of `"...3016-\n0900"`. `separator` is only ever `'\n'` here when
/// `acc` is already non-empty (every call site gates on that), so the pop is
/// always into at least one existing byte.
fn append_bounded(
    acc: &mut String,
    separator: Option<char>,
    decoded: &str,
    limit: Option<usize>,
    truncated: &mut bool,
    merge_hyphenated: bool,
) -> AppendOutcome {
    if *truncated {
        return AppendOutcome {
            appended: false,
            applied_separator: None,
        };
    }

    let hyphen_fusion_prefix_len = (merge_hyphenated && separator == Some('\n'))
        .then(|| hyphen_wrap_prefix_len(acc))
        .flatten();
    let action = hyphen_fusion_prefix_len
        .map(|_| hyphen_fusion_action(acc, decoded))
        .unwrap_or(HyphenFusionAction::NoFusion);
    let separator = if action == HyphenFusionAction::NoFusion {
        separator
    } else {
        None
    };

    if let Some(max) = limit {
        // Popping the hyphen frees one byte before the new run is added, so
        // account against the post-pop length — otherwise a run that fits
        // once the hyphen is dropped could be wrongly rejected as
        // over-budget by one byte.
        let base_len = match (hyphen_fusion_prefix_len, action) {
            (Some(prefix_len), HyphenFusionAction::DropHyphen) => prefix_len,
            (Some(prefix_len), HyphenFusionAction::KeepHyphen) => prefix_len + 1,
            _ => acc.len(),
        };
        let add = separator.map_or(0, char::len_utf8) + decoded.len();
        if base_len + add > max {
            *truncated = true;
            return AppendOutcome {
                appended: false,
                applied_separator: None,
            };
        }
    }

    if let Some(prefix_len) = hyphen_fusion_prefix_len {
        match action {
            HyphenFusionAction::DropHyphen => acc.truncate(prefix_len),
            HyphenFusionAction::KeepHyphen => acc.truncate(prefix_len + 1),
            HyphenFusionAction::NoFusion => {}
        }
    }
    if let Some(sep) = separator {
        acc.push(sep);
    }
    acc.push_str(decoded);
    AppendOutcome {
        appended: true,
        applied_separator: separator,
    }
}

/// Return the byte length before a trailing hyphen and any following ASCII
/// horizontal whitespace. The prefix is always on a UTF-8 boundary because
/// the removable suffix contains only ASCII bytes.
fn hyphen_wrap_prefix_len(text: &str) -> Option<usize> {
    let trimmed = text.trim_end_matches([' ', '\t']);
    trimmed.strip_suffix('-').map(str::len)
}

/// Defensive final clamp of a page's text to the byte budget (issue #382).
///
/// The `preserve_layout` / `reorder_columns` paths rebuild `.text` from the
/// already-bounded fragment set via `reconstruct_text_from_fragments`, which
/// reorders fragments and inserts its own separators — so the reconstructed
/// length is not provably `<= limit` from the accumulation-time accounting
/// alone. This clamps the result to `limit` at a UTF-8 char boundary (never
/// splitting a character) and sets `*truncated` if it had to cut, making the
/// `text.len() <= max_extracted_bytes` invariant hold for *every* path. A no-op
/// when there is no limit or the text already fits.
fn clamp_to_budget(text: &mut String, limit: Option<usize>, truncated: &mut bool) {
    if let Some(max) = limit {
        if text.len() > max {
            let mut cut = max;
            while cut > 0 && !text.is_char_boundary(cut) {
                cut -= 1;
            }
            text.truncate(cut);
            *truncated = true;
        }
    }
}

fn validate_fragment_geometry(fragments: &[TextFragment]) -> ParseResult<()> {
    if fragments.iter().all(|f| {
        [f.x, f.y, f.width, f.height, f.font_size]
            .iter()
            .all(|v| v.is_finite())
    }) {
        Ok(())
    } else {
        Err(geometry_error())
    }
}

fn geometry_error() -> crate::parser::ParseError {
    crate::parser::ParseError::SyntaxError {
        position: 0,
        message: "Text geometry is not finite or representable".into(),
    }
}

fn emit_text_fragment(
    fragments: &mut Vec<TextFragment>,
    visual_space_thresholds: &mut Vec<f64>,
    space_threshold: f64,
    decoded: &str,
    text_width: f64,
    x: f64,
    y: f64,
    state: &mut TextState,
    include_artifacts: bool,
    skip_text: bool,
) -> ParseResult<()> {
    if decoded.is_empty() || skip_text {
        return Ok(());
    }

    // Artifact filter (default: skip emission for Artifact subtrees).
    if !include_artifacts && state.mc_stack.iter().any(|e| e.is_artifact) {
        return Ok(());
    }

    let (is_bold, is_italic) = state
        .font_name
        .as_ref()
        .map(|name| parse_font_style(name))
        .unwrap_or((false, false));

    // Issue #262: font_size, height, and width must be in page space so that
    // downstream heuristics (line/paragraph reconstruction, header/footer zone
    // detection, table detection) reason about real geometry. `x` and `y` are
    // already page-space (caller transforms via `text_origin`); we still need
    // to scale the size/width fields by the combined `text_matrix × CTM`.
    let combined = multiply_matrix(&state.text_matrix, &state.ctm);
    let x_scale = combined[0].hypot(combined[1]);
    let y_scale = combined[2].hypot(combined[3]);
    // Tz scales horizontal glyph extent independently of the text matrix.
    // A reflected scale reverses the pen direction, not the extent magnitude.
    let effective_width = text_width * (state.horizontal_scale / 100.0).abs() * x_scale;
    let effective_size = state.font_size * y_scale;

    if ![x, y, effective_width, effective_size]
        .iter()
        .all(|v| v.is_finite())
    {
        return Err(geometry_error());
    }

    // If a pending ActualText run is active in the current scope, accumulate
    // into it instead of emitting a fragment now. The run is flushed on the
    // matching EMC by the EndMarkedContent arm (Task 8).
    // Hoist font_name/fill_color reads before taking &mut on pending_actualtext
    // to avoid borrow-checker conflicts with the disjoint fields.
    let local_font_name = state.font_name.clone();
    let local_fill_color = state.fill_color;
    let local_render_mode = state.render_mode;
    if let Some(pending) = state.pending_actualtext.as_mut() {
        if !pending.populated {
            pending.space_threshold = space_threshold;
            pending.first_x = x;
            pending.first_y = y;
            pending.font_size = effective_size;
            pending.font_name = local_font_name;
            pending.is_bold = is_bold;
            pending.is_italic = is_italic;
            pending.color = local_fill_color;
            pending.render_mode = local_render_mode;
            pending.populated = true;
        }
        pending.width += effective_width;
        if !pending.width.is_finite() {
            return Err(geometry_error());
        }
        return Ok(());
    }

    let (mcid, struct_tag) = innermost_mc_tag(&state.mc_stack);

    visual_space_thresholds.push(space_threshold);
    fragments.push(TextFragment {
        text: decoded.to_owned(),
        x,
        y,
        width: effective_width,
        height: effective_size,
        font_size: effective_size,
        font_name: state.font_name.clone(),
        is_bold,
        is_italic,
        color: state.fill_color,
        render_mode: local_render_mode,
        space_decisions: Vec::new(),
        mcid,
        struct_tag,
    });
    Ok(())
}

/// Pen origin (user-space coordinates) of the next glyph in the current
/// text state.
///
/// Per ISO 32000-1 §8.3.4, the text rendering matrix is `Tm × CTM` (row-vector
/// convention). `multiply_matrix(a, b)` returns the matrix that applies `a`
/// first and then `b`, so the correct composition is
/// `multiply_matrix(text_matrix, ctm)`. Prior to issue #262 this used the
/// reverse order which gave correct results only when the CTM was an identity
/// or pure-translation matrix; non-uniform CTM scaling produced wrong origins.
fn text_origin(state: &TextState) -> (f64, f64) {
    let combined = multiply_matrix(&state.text_matrix, &state.ctm);
    // Text rise (`Ts`) shifts the glyph origin up the text-space y-axis before
    // the text/CTM transform (ISO 32000-1 §9.4.4). For an axis-aligned matrix
    // this moves the user-space y by exactly `Ts`.
    transform_point(0.0, state.text_rise, &combined)
}

/// Project an advance without changing the physical pen.
fn text_origin_after_advance(state: &TextState, width: f64) -> (f64, f64) {
    let tx = width * state.horizontal_scale / 100.0;
    let matrix = multiply_matrix(&[1.0, 0.0, 0.0, 1.0, tx, 0.0], &state.text_matrix);
    let combined = multiply_matrix(&matrix, &state.ctm);
    transform_point(0.0, state.text_rise, &combined)
}

/// Advance the text matrix by one shown glyph run of unscaled width
/// `text_width` and return the pen's new x in user space.
///
/// The advance applied to the text matrix is `text_width * Tz/100`
/// (`state.horizontal_scale`), and the resulting user-space displacement also
/// folds in the CTM's x-scale. The caller's `last_x` (used for `dx`-based
/// space decisions) must therefore come from the post-advance pen origin, not
/// from `origin_x + text_width`, which ignores both factors and trails the
/// real pen whenever `Tz != 100` or the CTM scales x (issue #386).
fn advance_pen(state: &mut TextState, text_width: f64) -> (f64, f64) {
    let tx = text_width * state.horizontal_scale / 100.0;
    state.text_matrix = multiply_matrix(&[1.0, 0.0, 0.0, 1.0, tx, 0.0], &state.text_matrix);
    text_origin(state)
}

/// Projection-noise floor for the perpendicular pen delta. Same-baseline
/// glyph runs produce a `dy` that is exactly 0 in real arithmetic but can
/// carry ~1e-13 of float rounding after the baseline projection; anything
/// below this epsilon is "the same baseline". The smallest meaningful
/// leading in real documents is orders of magnitude above it.
const SAME_LINE_EPS: f64 = 1e-6;

/// Scale-relative cut thresholds for the flat-path reading-order option
/// (issue #448), in multiples of a region's median glyph size: a horizontal gap
/// is a column gutter past `horizontal_k`, a vertical gap a section break past
/// `vertical_k`.
///
/// Validated against the opt-in differential order gate on the full `t3-stress`
/// corpus (`t3-stress-reading-order` baseline). The recorded rates are
/// per-leaf-mode: with `LeafOrder::Bands` (5.9.1 behaviour) the
/// misplaced-word rate drops 0.1538 → 0.1227 (−20.2%) versus the default flat
/// path, at identical alignment coverage — the gain is reordering, not dropped
/// text; with the default `LeafOrder::Stream` (#957 restored it as the
/// shipped default) the original #448 calibration applies, 0.2486 → 0.2255 on
/// the then-current corpus. The gate's committed baseline tracks the shipped
/// default and is re-recorded when that default moves (#899 re-record:
/// CI run 50556106777; #957 re-record accompanies this change). That clears
/// the design probe's ceiling estimate (~0.2375 on the then-current corpus),
/// so these values are kept
/// rather than sweeping for a marginal further gain. (An
/// earlier, geometrically wrong build that fed the cut un-CTM-scaled boxes
/// scored a hair better here, 0.2226, purely because the corpus is
/// identity-CTM-dominated; the correct page-space geometry is kept.)
fn reading_order_cfg(leaf: LeafOrder) -> flat_reading_order::CutConfig {
    flat_reading_order::CutConfig {
        horizontal_k: 1.0,
        vertical_k: 1.5,
        band_k: flat_reading_order::BAND_TOLERANCE_FACTOR,
        leaf,
    }
}

/// Fallback forward pen jump, in em, when font space metrics are unavailable.
/// Known font metrics take precedence (#869). Historical calibration follows.
/// This reads as a word break at the boundary
/// between two show-text operators — the first element of a `TJ` array whose
/// pen jumped forward from the previous operator (a `Tm` reposition, or the
/// prior operator's advance). Without it, two `TJ` operators drawn side by side
/// on the same line come out glued: a multi-column table cell reads as
/// `CellOneCellTwo` (issue #458), and a list bullet 0.75 em from its item text
/// reads as `vlarge` (found on preserve_027613.pdf, an IBM manual whose every
/// bullet is a separate `TJ`).
///
/// Calibrated on the full `t3-stress` corpus against poppler, with the
/// reading-order (misplaced) rate as the objective and alignment coverage as
/// the guard. Recalibrated on the Tc/Tw-corrected pen advance (#456), which
/// feeds the `dx` this threshold judges:
///
/// | em | 0.0 | 0.3 | 0.7 | 1.0 | 2.0 | 3.0 | 6.0 | off |
/// |---|---|---|---|---|---|---|---|---|
/// | misplaced rate | .2806 | .2485 | **.2486** | .2486 | .2486 | .2512 | .2702 | .2766 |
///
/// Below ~0.3 em the rule splits words a producer draws as several positioned
/// runs — the pen advance is only as accurate as the font widths, so a short
/// run inflates the apparent gap, and em=0.0 lands *worse* than not firing at
/// all. From 0.3 to 2.0 the corpus cannot discriminate (a flat plateau within
/// 1e-4 of the minimum); above 3 em the rule stops firing on genuine column
/// gaps and converges back on the un-fixed number.
///
/// 0.7 sits inside that plateau with margin on both sides: comfortably above
/// the word-splitting floor, and below 0.748 em — the narrowest real word gap
/// verified by hand (the bullet above), which the threshold must stay under to
/// keep separating. On the corrected advance the fix moves the rate .2766 →
/// .2486 (vs .2874 → .2714 before #456: an accurate advance lets the boundary
/// fire more cleanly).
const TJ_BOUNDARY_SPACE_EM: f64 = 0.7;

/// A separate boundary rule for an adjacent `Tj`/`TJ` font switch. The
/// preceding run's font distinguishes inline styling from the same-font
/// producer repositioning protected by [`TJ_BOUNDARY_SPACE_EM`] (issue #602).
/// 0.3em is the documented lower edge of the corpus-calibrated plateau.
const TJ_FONT_CHANGE_BOUNDARY_SPACE_EM: f64 = 0.3;

/// Backward-jump magnitude, in multiples of the font size, above which a
/// same-baseline (`dy == 0`) backward pen jump is a line wrap rather than a
/// glyph reposition (issue #447).
///
/// At `dy == 0` a backward jump is ambiguous: a same-line reposition
/// (justification, kerned overlay, out-of-order emission — issue #441) and a
/// real wrap whose two lines happen to land on the same content-stream Y
/// (issue #447) both produce it. They separate by MAGNITUDE: a reposition is
/// local (a word/phrase — a few em), while a wrap returns across the whole
/// text column (many em). This bound sits in that gap, scaled to font size
/// because the reposition scale is the glyph/word scale, not the fixed
/// paragraph-break `newline_threshold`. Scaled to `font_size.abs()`: `Tf`
/// accepts negative sizes (mirrored text), and the sign must not flip the
/// threshold's sense — otherwise a negative size makes every backward jump a
/// "wrap" and resurrects the #441 defect.
///
/// Accepted, documented limitation (the #417/#422 trade-off) within one text
/// object: a same-line reposition that jumps back more than this many em is
/// misread as a wrap, and a same-Y wrap shorter than this is not recognized as
/// a wrap. A new `BT`/`ET` object supplies enough evidence to separate #495's
/// runs with whitespace, but not enough to promote the separator to a newline.
/// A wrap with any nonzero leading (the common case, issue #390) is unaffected:
/// it breaks on the `dy`-aware gate.
const SAME_Y_WRAP_EM: f64 = 10.0;

/// Short headings can wrap below the fixed newline threshold (#834).
/// Require a return of more than one em and a distinct baseline beyond one
/// em; ordinary kerning, adjacent numeric runs and small rises are excluded.
fn is_compact_line_wrap(state: &TextState, dx: f64, dy: f64) -> bool {
    let m = multiply_matrix(&state.text_matrix, &state.ctm);
    let x_scale = m[0].hypot(m[1]);
    let y_scale = (m[0] * m[3] - m[1] * m[2]).abs() / x_scale;
    let height = state.font_size.abs() * y_scale;
    let width = state.font_size.abs() * x_scale * (state.horizontal_scale / 100.0).abs();
    height.is_finite()
        && width.is_finite()
        && height > f64::EPSILON
        && width > f64::EPSILON
        && dx < -width
        && dy > height
}

/// Pen movement from the previous post-advance pen point `last` to the
/// current glyph origin `cur` (both user space), measured in the frame of the
/// current text baseline (issue #443): `dx` along the baseline direction,
/// `dy` perpendicular to it (signed; callers take `.abs()` for line
/// detection).
///
/// The baseline direction is the image of the text-space x-axis under the
/// text rendering matrix `Tm × CTM`. For an axis-aligned matrix
/// (identity/translation/positive scale — the overwhelming majority of
/// content) the baseline IS the user-space x-axis and this returns exactly
/// `(Δx, Δy)`, the pre-#443 behavior. Under a rotated CTM (and any
/// similarity transform) the projection recovers the text's own line
/// geometry exactly, which raw user-space deltas conflate: a plain forward
/// advance along a rotated baseline changes the user-space y, which the
/// separator heuristics misread as a line change. Axis-aligned shear
/// (`b == 0`, `c != 0`) also projects exactly (the perpendicular reduces to
/// the y-axis); a shear COMBINED with a rotated baseline is approximated —
/// the perpendicular is built by rotating the baseline 90°, not from the
/// true image of the text-space y-axis.
///
/// A mirrored baseline (negative x-scale) measures `dx` along the text's own
/// advance direction, so a forward advance is positive `dx` — the spacing
/// and wrap gates apply as for unmirrored text (pre-#443 they saw a raw
/// negative `dx` and misfired the wrap gate on plain advances).
///
/// A degenerate baseline (zero-length or non-finite) falls back to the raw
/// user-space deltas, preserving pre-#443 behavior for malformed matrices.
fn pen_delta(state: &TextState, last: (f64, f64), cur: (f64, f64)) -> (f64, f64) {
    let dxu = cur.0 - last.0;
    let dyu = cur.1 - last.1;
    let m = multiply_matrix(&state.text_matrix, &state.ctm);
    let (bx, by) = (m[0], m[1]);
    let norm = (bx * bx + by * by).sqrt();
    if !norm.is_finite() || norm <= f64::EPSILON {
        return (dxu, dyu);
    }
    let (ux, uy) = (bx / norm, by / norm);
    (dxu * ux + dyu * uy, -dxu * uy + dyu * ux)
}

/// A certified tracking array is a single semantic run. Preserve its inferred
/// separators before geometric layout heuristics can interpret tracking as word
/// gaps again. TJ cannot change font, render mode or marked-content metadata.
/// The merged advance spans the actual glyph origins; individual glyph metrics
/// and the text pen remain unchanged. Rotations and reflections retain stream
/// order and use distance along the (constant) array baseline.
fn coalesce_tracked_array(fragments: &mut Vec<TextFragment>, start: usize) -> ParseResult<()> {
    if fragments.len().saturating_sub(start) < 2 {
        return Ok(());
    }
    let mut run = fragments[start].clone();
    for fragment in &fragments[start + 1..] {
        let extent = (fragment.x - run.x).hypot(fragment.y - run.y) + fragment.width;
        if !extent.is_finite() {
            return Err(geometry_error());
        }
        run.width = run.width.max(extent);
        run.text.push_str(&fragment.text);
    }
    fragments.truncate(start);
    fragments.push(run);
    Ok(())
}

/// Multiply two transformation matrices
fn multiply_matrix(a: &[f64; 6], b: &[f64; 6]) -> [f64; 6] {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

/// Decode a PDF string operand into Rust `String`.
///
/// A string inside marked-content properties (notably `/ActualText`) is a PDF
/// text string like any other, so this is
/// [`PdfString::to_text`](crate::parser::objects::PdfString::to_text): UTF-16BE
/// when a byte order mark is present, and PDFDocEncoding otherwise. Undefined
/// bytes and malformed UTF-16 are visible as replacement characters rather than
/// being silently discarded. Font strings use their own encoding path.
#[cfg(test)]
fn decode_pdf_string(bytes: &[u8]) -> String {
    crate::parser::objects::decode_text_string(bytes)
}

/// Build the page-local MCID -> structure-element `/ActualText` map.
///
/// The parent tree is a PDF number tree, so it may store `/Nums` directly or
/// split them across indirect `/Kids`. Every failure is deliberately reduced
/// to an empty/partial map: structure metadata must not make text extraction
/// fail. Depth, visited-reference, and node-count limits keep malformed trees
/// from causing cycles or unbounded traversal.
fn resolve_structure_actual_text<R: Read + Seek>(
    container: &crate::parser::objects::PdfDictionary,
    document: &PdfDocument<R>,
) -> StructureActualText {
    use crate::parser::objects::PdfObject;

    const MAX_NUMBER_TREE_DEPTH: usize = 32;
    const MAX_NUMBER_TREE_NODES: usize = 4096;

    fn number_tree_value<R: Read + Seek>(
        object: &PdfObject,
        key: i64,
        document: &PdfDocument<R>,
        depth: usize,
        visited: &mut std::collections::HashSet<(u32, u16)>,
        nodes: &mut usize,
    ) -> Option<PdfObject> {
        if depth > MAX_NUMBER_TREE_DEPTH || *nodes >= MAX_NUMBER_TREE_NODES {
            return None;
        }
        *nodes += 1;

        let resolved = match object {
            PdfObject::Reference(id, generation) => {
                if !visited.insert((*id, *generation)) {
                    return None;
                }
                document.get_object(*id, *generation).ok()?
            }
            other => other.clone(),
        };
        let dict = resolved.as_dict()?;

        if let Some(PdfObject::Array(nums)) = dict.get("Nums") {
            for pair in nums.0.chunks_exact(2) {
                if pair[0] == PdfObject::Integer(key) {
                    return Some(pair[1].clone());
                }
            }
        }

        let PdfObject::Array(kids) = dict.get("Kids")? else {
            return None;
        };
        for kid in &kids.0 {
            if let Some(value) = number_tree_value(kid, key, document, depth + 1, visited, nodes) {
                return Some(value);
            }
        }
        None
    }

    let Some(PdfObject::Integer(struct_parent_key)) = container.get("StructParents") else {
        return StructureActualText::default();
    };
    if *struct_parent_key < 0 {
        return StructureActualText::default();
    }

    let Ok(catalog) = document.catalog_dictionary() else {
        return StructureActualText::default();
    };
    let Some(struct_root_object) = catalog.get("StructTreeRoot") else {
        return StructureActualText::default();
    };
    let Ok(struct_root_object) = document.resolve(struct_root_object) else {
        return StructureActualText::default();
    };
    let Some(struct_root) = struct_root_object.as_dict() else {
        return StructureActualText::default();
    };
    let Some(parent_tree) = struct_root.get("ParentTree") else {
        return StructureActualText::default();
    };

    let Some(owner_array_object) = number_tree_value(
        parent_tree,
        *struct_parent_key,
        document,
        0,
        &mut std::collections::HashSet::new(),
        &mut 0,
    ) else {
        return StructureActualText::default();
    };
    let Ok(owners) = document.sparse_array(&owner_array_object) else {
        return StructureActualText::default();
    };
    StructureActualText {
        owners,
        cache: HashMap::new(),
    }
}

/// Resolve a `MarkedContentProps` to `(mcid, actual_text)`.
///
/// For `Inline` props, walk the map: `/MCID` (Integer, must fit in `u32`)
/// becomes `mcid`; `/ActualText` (String) is decoded via `decode_pdf_string`.
///
/// For `ResourceRef(name)`, look up `properties.get(name)`. If found and
/// it's a Dictionary, extract `/MCID` and `/ActualText` from there. If
/// not found (or the named entry is not a dict), return `(None, None)`
/// — a malformed reference must not abort extraction.
#[cfg(test)]
fn resolve_props(
    props: &crate::parser::content::MarkedContentProps,
    properties: Option<&crate::parser::objects::PdfDictionary>,
) -> (Option<u32>, Option<String>) {
    resolve_props_with_version(
        props,
        properties,
        &crate::parser::header::PdfVersion::new(1, 7),
    )
}
fn resolve_props_with_version(
    props: &crate::parser::content::MarkedContentProps,
    properties: Option<&crate::parser::objects::PdfDictionary>,
    version: &crate::parser::header::PdfVersion,
) -> (Option<u32>, Option<String>) {
    use crate::parser::content::{MarkedContentProps, MarkedContentValue};

    let map_mcid_actual =
        |map: &std::collections::HashMap<String, MarkedContentValue>| -> (Option<u32>, Option<String>) {
            let mcid = match map.get("MCID") {
                Some(MarkedContentValue::Integer(n)) if *n >= 0 && *n <= u32::MAX as i64 => {
                    Some(*n as u32)
                }
                _ => None,
            };
            let actual = match map.get("ActualText") {
                Some(MarkedContentValue::String(bytes)) => Some(crate::parser::objects::decode_text_string_with_version(bytes, version)),
                _ => None,
            };
            (mcid, actual)
        };

    match props {
        MarkedContentProps::Inline(map) => map_mcid_actual(map),
        MarkedContentProps::ResourceRef(name) => {
            let Some(properties) = properties else {
                return (None, None);
            };
            let Some(entry) = properties.get(name) else {
                return (None, None);
            };
            let crate::parser::objects::PdfObject::Dictionary(dict) = entry else {
                return (None, None);
            };
            let mcid = dict.get("MCID").and_then(|o| match o {
                crate::parser::objects::PdfObject::Integer(n)
                    if *n >= 0 && *n <= u32::MAX as i64 =>
                {
                    Some(*n as u32)
                }
                _ => None,
            });
            let actual_text = dict.get("ActualText").and_then(|o| match o {
                crate::parser::objects::PdfObject::String(s) => Some(
                    crate::parser::objects::decode_text_string_with_version(s.as_bytes(), version),
                ),
                _ => None,
            });
            (mcid, actual_text)
        }
    }
}

/// Walk the marked-content stack from innermost (top) outward, returning the
/// first entry's `(mcid, tag)` pair whose `mcid` is `Some`. Returns
/// `(None, None)` when no ancestor declared an MCID — typical of non-tagged
/// PDFs, in which case the `None == None` grouping-key invariant preserves
/// legacy behaviour.
fn innermost_mc_tag(stack: &[MarkedContentEntry]) -> (Option<u32>, Option<String>) {
    stack
        .iter()
        .rev()
        .find(|e| e.mcid.is_some())
        .map_or((None, None), |e| (e.mcid, Some(e.tag.clone())))
}

/// Transform a point using a transformation matrix
fn transform_point(x: f64, y: f64, matrix: &[f64; 6]) -> (f64, f64) {
    let tx = matrix[0] * x + matrix[2] * y + matrix[4];
    let ty = matrix[1] * x + matrix[3] * y + matrix[5];
    (tx, ty)
}

/// Calculate text width using actual font metrics (including kerning)
fn calculate_text_width(text: &str, font_size: f64, font_info: Option<&FontInfo>) -> f64 {
    // If we have font metrics, use them for accurate width calculation
    if let Some(font) = font_info {
        if let Some(ref widths) = font.metrics.widths {
            let first_char = font.metrics.first_char.unwrap_or(0);
            let last_char = font.metrics.last_char.unwrap_or(255);
            let missing_width = font.metrics.missing_width.unwrap_or(500.0);

            let mut total_width = 0.0;
            let mut chars = text.chars().peekable();

            while let Some(ch) = chars.next() {
                let char_code = ch as u32;

                // Get width from Widths array or use missing_width
                let width = if char_code >= first_char && char_code <= last_char {
                    let index = (char_code - first_char) as usize;
                    widths.get(index).copied().unwrap_or(missing_width)
                } else {
                    missing_width
                };

                // Convert from glyph space (1/1000 units) to user space
                total_width += width / 1000.0 * font_size;

                // Apply kerning if available (for character pairs)
                if let Some(ref kerning) = font.metrics.kerning {
                    if let Some(&next_ch) = chars.peek() {
                        let next_char = next_ch as u32;
                        if let Some(&kern_value) = kerning.get(&(char_code, next_char)) {
                            // Kerning is in FUnits (1/1000), convert to user space
                            total_width += kern_value / 1000.0 * font_size;
                        }
                    }
                }
            }

            return total_width;
        }
    }

    // Fallback to simplified calculation if no metrics available
    text.len() as f64 * font_size * 0.5
}

/// Whether the font selects vertical writing through its named or embedded CMap.
fn is_vertical_font(font: &FontInfo) -> bool {
    font.encoding
        .as_deref()
        .is_some_and(|name| name.ends_with("-V"))
        || matches!(&font.cid_encoding, Some(crate::text::encoding_cmap::CidEncoding::Cmap(map)) if map.wmode == 1)
}

/// Decode a Type0 text-showing string's raw bytes into CIDs, for CID-indexed
/// `/W` width lookup (issue #496). Mirrors the code-length/lookup rules
/// `decode_text_with_font` already uses for Unicode decoding, but stops at
/// the CID rather than continuing on to a Unicode codepoint.
///
/// Returns `None` when the code→CID relation is unavailable or vertical: in
/// those cases guessing would select unrelated `/W` entries, so the caller
/// retains the legacy fallback.
fn cids_for_codes<'a>(codes: &'a [u8], font: &FontInfo) -> Option<Vec<(&'a [u8], u32)>> {
    if is_vertical_font(font) {
        return None;
    }
    source_cids_for_codes(codes, font)
}

fn source_cids_for_codes<'a>(codes: &'a [u8], font: &FontInfo) -> Option<Vec<(&'a [u8], u32)>> {
    use crate::text::encoding_cmap::CidEncoding;
    if matches!(font.cid_encoding, Some(CidEncoding::Utf16Be)) {
        return None;
    }
    let identity = matches!(font.encoding.as_deref(), Some("Identity-H" | "Identity-V"));
    if font.cid_encoding.is_none() && !identity {
        return None;
    }

    let mut result = Vec::new();
    let mut offset = 0;
    while offset < codes.len() {
        let code_len = match &font.cid_encoding {
            Some(CidEncoding::Cmap(cmap)) => cmap.code_len_at(codes, offset),
            Some(CidEncoding::Utf16Be) => unreachable!(),
            None => 2,
        }
        .max(1)
        .min(codes.len() - offset);
        let code = &codes[offset..offset + code_len];
        let cid = match &font.cid_encoding {
            Some(CidEncoding::Cmap(cmap)) => cmap
                .map_code_to_cid(code)
                .or_else(|| cmap.map_notdef(code))
                .map(u32::from)?,
            Some(CidEncoding::Utf16Be) => unreachable!(),
            None => code
                .iter()
                .fold(0u32, |value, byte| (value << 8) | u32::from(*byte)),
        };
        result.push((code, cid));
        offset += code_len;
    }
    Some(result)
}

/// Certify one horizontal source glyph with a declared zero advance. Do not
/// turn missing widths, fallback metrics or decoded Unicode into that evidence.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum GlyphZeroWidthStatus {
    ExplicitZero,
    ExplicitNonZero,
    UnknownMetrics,
}

/// Certify one horizontal source glyph with a declared zero advance (issue #649).
/// When metrics are unavailable or unresolvable (e.g. malformed Type0 /DescendantFonts),
/// return `UnknownMetrics` so safe fallback heuristics can be evaluated (issue #663).
fn glyph_zero_width_status(codes: &[u8], font: &FontInfo) -> GlyphZeroWidthStatus {
    if font.font_type == "Type0" || font.descendant_font.is_some() {
        // Identity-H codes are exactly two bytes; cids_for_codes intentionally
        // tolerates a short tail for legacy extraction, not for this inference.
        if font.encoding.as_deref() == Some("Identity-H") && codes.len() != 2 {
            return GlyphZeroWidthStatus::ExplicitNonZero;
        }
        let Some(cids) = cids_for_codes(codes, font) else {
            return GlyphZeroWidthStatus::UnknownMetrics;
        };
        let [(_, cid)] = cids.as_slice() else {
            return GlyphZeroWidthStatus::ExplicitNonZero;
        };
        let target_font = font.descendant_font.as_deref().unwrap_or(font);
        let Some(widths) = target_font.metrics.cid_widths.as_ref() else {
            return GlyphZeroWidthStatus::UnknownMetrics;
        };
        if widths.width_for(*cid) == 0.0 {
            GlyphZeroWidthStatus::ExplicitZero
        } else {
            GlyphZeroWidthStatus::ExplicitNonZero
        }
    } else {
        let [code] = codes else {
            return GlyphZeroWidthStatus::ExplicitNonZero;
        };
        let code = u32::from(*code);
        let first = font.metrics.first_char.unwrap_or(0);
        let last = font.metrics.last_char.unwrap_or(255);
        if code < first || code > last {
            return GlyphZeroWidthStatus::UnknownMetrics;
        }
        let Some(widths) = font.metrics.widths.as_ref() else {
            return GlyphZeroWidthStatus::UnknownMetrics;
        };
        match widths.get((code - first) as usize) {
            Some(&0.0) => GlyphZeroWidthStatus::ExplicitZero,
            Some(_) => GlyphZeroWidthStatus::ExplicitNonZero,
            None => GlyphZeroWidthStatus::UnknownMetrics,
        }
    }
}

/// Compute advance width from the original character **codes**, not the decoded
/// Unicode text.
///
/// A simple font's `Widths` array is indexed by character code (`first_char..=
/// last_char`), i.e. the byte value in the content stream — not by the Unicode
/// codepoint the code decodes to. [`calculate_text_width`] indexes by the decoded
/// codepoint (`ch as u32`), which is correct only when code == codepoint (ASCII /
/// WinAnsi fonts). For custom-encoded fonts (Type1 with `Differences`, embedded
/// Computer Modern in LaTeX PDFs, ToUnicode remaps) the codepoint diverges from
/// the code, so the wrong slot — or `missing_width` — is read, desyncing glyph
/// advance and scrambling word order once fragments are sorted by position
/// (issue #302).
///
/// `decoded` is the already-decoded text for this run; it is only consulted for
/// composite (Type0) fonts, whose multi-byte codes cannot be indexed byte-wise
/// and whose width path is unchanged here to avoid regressing CJK extraction.
/// Unscaled text-space advance of a run (before `Th`), including the text-state
/// spacing parameters (ISO 32000-1 §9.4.4): the glyph displacement is
/// `w0/1000 * Tfs + Tc + Tw`, so `char_space` (`Tc`) is added once per glyph and
/// `word_space` (`Tw`) once per *single-byte* space (code 32, §9.3.3). Both are
/// unscaled text-space units, added directly (not multiplied by the font size);
/// the caller's `advance_pen` applies `Th`.
fn calculate_text_width_from_codes(
    codes: &[u8],
    decoded: &str,
    font_size: f64,
    font_info: Option<&FontInfo>,
    char_space: f64,
    word_space: f64,
) -> f64 {
    // Composite (Type0) fonts use multi-byte codes; a single byte is not a code,
    // so byte-indexed width lookup is invalid. `Tc` is added per glyph below.
    // `Tw` applies only to the single-byte code 32 (§9.3.3), which a
    // multi-byte code can never be, so it does not apply here.
    let is_composite =
        font_info.is_some_and(|f| f.font_type == "Type0" || f.descendant_font.is_some());
    if is_composite {
        // Prefer the descendant CIDFont's `/W`/`/DW` (CID-indexed, per
        // §9.7.4.3) over the decoded-Unicode-indexed fallback below: a CID
        // is an arbitrary font-internal identifier with no relationship to
        // the character it decodes to, so indexing by decoded codepoint
        // reads the wrong table slot whenever CID != codepoint (any
        // subset/reordered CID font). Without `/W`/`/DW` at all, fall back
        // to the previous decoded-text heuristic (issue #496).
        if let Some(cid_widths) = font_info
            .and_then(|f| f.descendant_font.as_deref().or(Some(f)))
            .and_then(|f| f.metrics.cid_widths.as_ref())
        {
            if let Some(font) = font_info {
                if let Some(cid_codes) = cids_for_codes(codes, font) {
                    let mut total = 0.0;
                    for (code, cid) in cid_codes {
                        total += cid_widths.width_for(cid) / 1000.0 * font_size + char_space;
                        if code.len() == 1 && code[0] == b' ' {
                            total += word_space;
                        }
                    }
                    return total;
                }
            }
        }
        let glyphs = decoded.chars().count() as f64;
        return calculate_text_width(decoded, font_size, font_info) + char_space * glyphs;
    }

    // `Tc` on every byte-code, `Tw` on every space byte. Shared by the metric
    // and no-metric branches below.
    let spacing = |codes: &[u8]| -> f64 {
        char_space * codes.len() as f64
            + word_space * codes.iter().filter(|&&b| b == b' ').count() as f64
    };

    if let Some(font) = font_info {
        if let Some(ref widths) = font.metrics.widths {
            let first_char = font.metrics.first_char.unwrap_or(0);
            let last_char = font.metrics.last_char.unwrap_or(255);
            let missing_width = font.metrics.missing_width.unwrap_or(500.0);

            let mut total_width = 0.0;
            let mut iter = codes.iter().peekable();
            while let Some(&byte) = iter.next() {
                let code = byte as u32;
                let width = if code >= first_char && code <= last_char {
                    widths
                        .get((code - first_char) as usize)
                        .copied()
                        .unwrap_or(missing_width)
                } else {
                    missing_width
                };
                total_width += width / 1000.0 * font_size;

                // Kerning is keyed by code pair, consistent with code-based widths.
                if let Some(ref kerning) = font.metrics.kerning {
                    if let Some(&next_byte) = iter.peek() {
                        if let Some(&kern_value) = kerning.get(&(code, *next_byte as u32)) {
                            total_width += kern_value / 1000.0 * font_size;
                        }
                    }
                }
            }

            return total_width + spacing(codes);
        }

        // Standard-14 simple fonts may legally omit `/Widths`. Resolve each
        // original character code through the effective base encoding and
        // `/Differences`, then look up the resulting PostScript glyph name in
        // the font's AFM metrics (#523). An unresolved code retains the legacy
        // 0.5em estimate instead of borrowing a width from the wrong encoding.
        if let Some(metrics) =
            crate::text::fonts::standard::get_standard_font_metrics_by_name(&font.name)
        {
            let total_width = codes
                .iter()
                .map(|&code| {
                    metrics
                        .encoded_char_width(
                            font.encoding.as_deref(),
                            font.differences.as_ref(),
                            code,
                        )
                        .unwrap_or(500) as f64
                        / 1000.0
                        * font_size
                })
                .sum::<f64>();
            return total_width + spacing(codes);
        }
        if let Some(width) = font.metrics.missing_width {
            return codes.len() as f64 * width / 1000.0 * font_size + spacing(codes);
        }
    }

    // No metrics: one fallback width per code (byte), the simple-font glyph count.
    codes.len() as f64 * font_size * 0.5 + spacing(codes)
}

/// Sanitize extracted text by removing or replacing control characters.
///
/// This function addresses Issue #116 where extracted text contains NUL bytes (`\0`)
/// and ETX characters (`\u{3}`) where spaces should appear.
///
/// # Behavior
///
/// - Replaces `\0\u{3}` sequences with a single space (common word separator pattern)
/// - Replaces standalone `\0` (NUL) with space
/// - Removes other ASCII control characters (0x01-0x1F) except:
///   - `\t` (0x09) - Tab
///   - `\n` (0x0A) - Line feed
/// - Normalizes `\r` and `\r\n` to `\n`
/// - Normalizes Unicode line and paragraph separators (`U+2028`, `U+2029`) to `\n`
/// - Collapses multiple consecutive spaces into a single space
///
/// # Examples
///
/// ```
/// use oxidize_pdf::text::extraction::sanitize_extracted_text;
///
/// // Issue #116 pattern: NUL+ETX as word separator
/// let dirty = "a\0\u{3}sergeant\0\u{3}and";
/// assert_eq!(sanitize_extracted_text(dirty), "a sergeant and");
///
/// // Standalone NUL becomes space
/// let with_nul = "word\0another";
/// assert_eq!(sanitize_extracted_text(with_nul), "word another");
///
/// // Clean text passes through unchanged
/// let clean = "Normal text";
/// assert_eq!(sanitize_extracted_text(clean), "Normal text");
/// ```
pub fn sanitize_extracted_text(text: &str) -> String {
    sanitize_extracted_text_with_policy(text, CarriageReturnHandling::default())
}

/// Sanitize extracted text using an explicit carriage-return policy.
pub fn sanitize_extracted_text_with_policy(
    text: &str,
    carriage_return_handling: CarriageReturnHandling,
) -> String {
    sanitize_extracted_text_with_options(text, carriage_return_handling, false)
}

/// Sanitize extracted text with explicit carriage-return and space normalization policies.
pub fn sanitize_extracted_text_with_options(
    text: &str,
    carriage_return_handling: CarriageReturnHandling,
    normalize_non_breaking_spaces: bool,
) -> String {
    if text.is_empty() {
        return String::new();
    }

    // Pre-allocate with same capacity (result will be <= input length)
    let mut result = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut last_was_space = false;

    while let Some(ch) = chars.next() {
        match ch {
            // NUL byte - check if followed by ETX for the \0\u{3} pattern
            '\0' => {
                // Peek at next char to detect \0\u{3} sequence
                if chars.peek() == Some(&'\u{3}') {
                    chars.next(); // consume the ETX
                }
                // In both cases (standalone NUL or NUL+ETX), emit space
                if !last_was_space {
                    result.push(' ');
                    last_was_space = true;
                }
            }

            // ETX alone (not preceded by NUL) - remove it
            '\u{3}' => {
                // Don't emit anything, just skip
            }

            '\r' => {
                // CRLF is unambiguously one line ending under every policy.
                // Ignore controls that sanitization would remove between the
                // pair, otherwise a first pass could create CRLF and a second
                // pass would change it again (for example `"\r\u{1}\n"`).
                let removed_controls_before_lf = chars
                    .clone()
                    .take_while(|next| {
                        next.is_ascii_control() && !matches!(next, '\0' | '\t' | '\n' | '\r')
                    })
                    .count();
                let followed_by_lf = chars.clone().nth(removed_controls_before_lf) == Some('\n');

                if followed_by_lf {
                    for _ in 0..=removed_controls_before_lf {
                        chars.next();
                    }
                    result.push('\n');
                    last_was_space = false;
                } else {
                    match carriage_return_handling {
                        CarriageReturnHandling::Remove => {}
                        CarriageReturnHandling::ReplaceWithSpace => {
                            if !last_was_space {
                                result.push(' ');
                                last_was_space = true;
                            }
                        }
                        CarriageReturnHandling::NormalizeLineEnding => {
                            // A standalone CR is valid input and is not
                            // equivalent to LF. Only the CRLF sequence above
                            // is normalized as a line ending.
                            result.push('\r');
                            last_was_space = false;
                        }
                    }
                }
            }

            // PDF ToUnicode CMaps may use Unicode line or paragraph separators
            // instead of an ASCII line feed. Normalize both so downstream text
            // consumers see one portable line-ending representation (#575).
            '\u{2028}' | '\u{2029}' => {
                result.push('\n');
                last_was_space = false;
            }

            // Preserve allowed whitespace
            '\t' | '\n' => {
                result.push(ch);
                // Reset space tracking on newlines but not tabs.
                last_was_space = ch == '\t';
            }

            // Non-breaking spaces (U+00A0, U+202F) when normalization is enabled (#687)
            '\u{00a0}' | '\u{202f}' if normalize_non_breaking_spaces => {
                if !last_was_space {
                    result.push(' ');
                    last_was_space = true;
                }
            }

            // Regular space - collapse multiples
            ' ' => {
                if !last_was_space {
                    result.push(' ');
                    last_was_space = true;
                }
            }

            // Other control characters (0x01-0x1F except tab/newline) - remove
            c if c.is_ascii_control() => {
                // Skip control characters
            }

            // Normal characters - keep them
            _ => {
                result.push(ch);
                last_was_space = false;
            }
        }
    }

    result
}

/// Assign a logical row identifier to each fragment based on Y-up-jumps in
/// emission order. Used by `merge_into_lines` to distinguish columns in
/// multi-column layouts where a single outer BDC scope makes mcid uniform.
///
/// Increments `row_id` whenever the next fragment's Y exceeds the previous
/// by more than `max(font_size * 0.5, 2.0)`. Superscripts (small positive
/// deltas) and normal line descents (negative deltas) leave `row_id`
/// unchanged. See `docs/superpowers/specs/2026-05-23-issue-265-line-interleaving-design.md`.
///
/// # Invariants
/// Returns a `Vec<u32>` with exactly `fragments.len()` elements — one
/// row id per input fragment, in input order. Callers may safely `.zip(fragments)`.
fn assign_row_ids(fragments: &[TextFragment]) -> Vec<u32> {
    let mut result = Vec::with_capacity(fragments.len());
    let mut row_id: u32 = 0;
    let mut prev_y: Option<f64> = None;
    for frag in fragments {
        if let Some(py) = prev_y {
            let delta = frag.y - py;
            // Threshold anchored to the arriving fragment's font_size; for the
            // symmetric same-font case (body→body, same font) this is equivalent
            // to anchoring to the previous fragment.
            let threshold = (frag.font_size * 0.5).max(2.0);
            if delta > threshold {
                row_id += 1;
            }
        }
        result.push(row_id);
        prev_y = Some(frag.y);
    }
    debug_assert_eq!(
        result.len(),
        fragments.len(),
        "assign_row_ids: output length must equal input length"
    );
    result
}

/// Assign stable layout-region ids in content-stream emission order.
///
/// A region ends when the geometric flow restarts (`assign_row_ids`) or when
/// marked-content ownership changes. The former covers untagged columns and
/// overlays; the latter preserves author-supplied logical structure even when
/// two regions occupy overlapping Y ranges (#482).
fn assign_layout_region_ids(fragments: &[TextFragment]) -> Vec<u32> {
    let mut regions = Vec::with_capacity(fragments.len());
    let mut region = 0u32;

    for i in 0..fragments.len() {
        if i > 0 {
            let prev = &fragments[i - 1];
            let current = &fragments[i];
            // A new flow may restart only a few points above the preceding
            // baseline (the real #482 footer/annotation gap is ~2pt), well
            // below assign_row_ids' superscript-friendly 0.5em threshold.
            // For layout ordering the relevant boundary is the same visual-line
            // tolerance used by sorting: an upward move beyond 0.2 line height
            // starts a new monotonic emission region.
            let line_tol = prev.height.min(current.height) * 0.2;
            let flow_restarted = current.y - prev.y > line_tol;
            let mcid_changed = fragments[i].mcid != fragments[i - 1].mcid
                && (fragments[i].mcid.is_some() || fragments[i - 1].mcid.is_some());
            if flow_restarted || mcid_changed {
                region = region.saturating_add(1);
            }
        }
        regions.push(region);
    }
    regions
}

/// Decide whether a single visual line should be read in emission order.
///
/// `line` holds `(emission_index, fragment)` pairs for one visual line in any
/// order. Returns `true` when, walked in emission order, the line has no
/// DISJOINT backward x-step — i.e. no fragment lands entirely to the LEFT of
/// everything emitted so far on the line. Such a left jump is the signature of
/// a genuinely scrambled stream (right-to-left / random generators), for which
/// x-order is authoritative.
///
/// The comparison is against the line's running left edge, not the immediately
/// preceding fragment: dense bodies are split into sub-word glyph runs, so a
/// run that legitimately backfills the line (a font-switched math symbol, or a
/// word whose run starts left of the previous short run — #302 symptom 1 /
/// #305) overlaps the *covered span* even when it does not overlap the single
/// fragment right before it. As long as it does not jump past the line's left
/// edge, emission order is preserved. Lines that are already x-monotone in
/// emission satisfy this trivially and decode identically under either policy.
fn line_prefers_emission_order(line: &[(usize, &TextFragment)]) -> bool {
    if line.len() < 2 {
        return true;
    }
    let mut em: Vec<&(usize, &TextFragment)> = line.iter().collect();
    em.sort_by_key(|&&(idx, _)| idx);
    let mut min_start = em[0].1.x;
    for &&(_, f) in &em[1..] {
        let end = f.x + f.width;
        // A fragment whose right edge is at or left of the leftmost glyph seen
        // so far is a true backward jump — emission order is not reading order.
        if end <= min_start {
            return false;
        }
        min_start = min_start.min(f.x);
    }
    true
}

/// Space-glyph advance width (1000-em units) for the Adobe Core-14 base fonts,
/// keyed by `/BaseFont`. Subset prefixes (`ABCDEF+`) are stripped; common
/// substitute names (Arial→Helvetica, TimesNewRoman→Times, CourierNew→Courier)
/// map to their metric-compatible base. Returns `None` for unknown fonts, which
/// leaves the caller on its fixed-fraction fallback. These fonts legitimately
/// ship no `/Widths` array, so their space metric is only available here.
fn standard_14_space_width(base_font: &str) -> Option<f64> {
    crate::text::fonts::standard::get_standard_font_metrics_by_name(base_font)
        .map(|metrics| f64::from(metrics.get_char_width(b' ')))
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── issue #443: baseline-frame pen deltas ────────────────────────────────

    fn state_with_ctm(ctm: [f64; 6]) -> TextState {
        TextState {
            ctm,
            ..Default::default()
        }
    }

    #[test]
    fn pen_delta_identity_matrix_returns_raw_deltas() {
        let state = state_with_ctm([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        let (dx, dy) = pen_delta(&state, (10.0, 20.0), (14.5, 17.0));
        assert_eq!((dx, dy), (4.5, -3.0), "axis-aligned = raw Δx/Δy exactly");
    }

    #[test]
    fn pen_delta_rotation_recovers_text_space_advance() {
        // 30° rotation; the pen advances 5 units along the rotated baseline.
        let (s30, c30) = 30f64.to_radians().sin_cos();
        let state = state_with_ctm([c30, s30, -s30, c30, 0.0, 0.0]);
        let (dx, dy) = pen_delta(&state, (0.0, 0.0), (5.0 * c30, 5.0 * s30));
        assert!((dx - 5.0).abs() < 1e-12, "advance recovered: {dx}");
        assert!(dy.abs() < 1e-12, "same baseline → dy ≈ 0: {dy}");
        assert!(
            dy.abs() < SAME_LINE_EPS,
            "noise below the same-line epsilon"
        );
    }

    #[test]
    fn pen_delta_mirrored_baseline_measures_advance_direction() {
        // Horizontal mirror: a forward text-space advance moves the pen LEFT
        // in user space. dx must still be positive (the text's own advance
        // direction), so the wrap gate does not misfire on plain advances.
        let state = state_with_ctm([-1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        let (dx, dy) = pen_delta(&state, (100.0, 50.0), (95.0, 50.0));
        assert_eq!(dx, 5.0, "forward advance is positive along the baseline");
        assert_eq!(dy.abs(), 0.0, "same baseline");
    }

    #[test]
    fn pen_delta_degenerate_matrix_falls_back_to_raw_deltas() {
        // Zero baseline (a=b=0): projection impossible → raw user-space
        // deltas, the pre-#443 behavior.
        let state = state_with_ctm([0.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        assert_eq!(pen_delta(&state, (1.0, 2.0), (4.0, 6.0)), (3.0, 4.0));
        // Non-finite baseline: same fallback.
        let nan_state = state_with_ctm([f64::NAN, 0.0, 0.0, 1.0, 0.0, 0.0]);
        assert_eq!(pen_delta(&nan_state, (1.0, 2.0), (4.0, 6.0)), (3.0, 4.0));
    }

    #[test]
    fn flat_space_threshold_uses_unscaled_fallback_for_tiny_baseline() {
        let mut state = TextState::default();
        state.font_size = 10.0;
        state.text_matrix = [f64::EPSILON, 0.0, 0.0, 1.0, 0.0, 0.0];
        let extractor = TextExtractor::new();

        assert_eq!(
            extractor.flat_space_gap_threshold(&state),
            extractor.options.space_threshold * state.font_size
        );
    }

    // ── issue #382: per-page byte-budget helper ──────────────────────────────

    #[test]
    fn test_append_bounded_no_limit_always_appends() {
        let mut s = String::new();
        let mut trunc = false;
        assert!(append_bounded(&mut s, None, "hello", None, &mut trunc, true).appended);
        assert!(append_bounded(&mut s, Some(' '), "world", None, &mut trunc, true).appended);
        assert_eq!(s, "hello world");
        assert!(!trunc, "no limit never truncates");
    }

    #[test]
    fn test_append_bounded_undershoot_counts_separator() {
        // "abcd" (4) is at budget 5; a Some('\n') + "x" would need 2 more → over.
        let mut s = String::from("abcd");
        let mut trunc = false;
        assert!(!append_bounded(&mut s, Some('\n'), "x", Some(5), &mut trunc, true).appended);
        assert_eq!(s, "abcd", "nothing appended when it would overshoot");
        assert!(trunc, "budget hit sets truncated");
        // Exactly-fits case: "e" alone (1 byte, no separator) reaches 5.
        let mut s2 = String::from("abcd");
        let mut t2 = false;
        assert!(append_bounded(&mut s2, None, "e", Some(5), &mut t2, true).appended);
        assert_eq!(s2, "abcde");
        assert!(!t2);
        assert!(s2.len() <= 5, "invariant: len <= limit exactly");
    }

    #[test]
    fn test_append_bounded_zero_limit_truncates_immediately() {
        let mut s = String::new();
        let mut trunc = false;
        assert!(!append_bounded(&mut s, None, "a", Some(0), &mut trunc, true).appended);
        assert!(s.is_empty());
        assert!(trunc);
    }

    #[test]
    fn test_append_bounded_is_noop_once_truncated() {
        let mut s = String::from("kept");
        let mut trunc = true; // already truncated
        assert!(!append_bounded(&mut s, None, "more", Some(1_000), &mut trunc, true).appended);
        assert_eq!(s, "kept", "no further accumulation after truncation");
    }

    // ── issue #486: flat-path hyphen-wrap fusion ─────────────────────────────

    #[test]
    fn test_append_bounded_fuses_hyphen_wrap_when_enabled() {
        // Real-world shape: a hyphen-wrapped phone number split across two
        // lines, e.g. "...3016-" / "0900" must reconstruct as "...30160900".
        let mut s = String::from("+55 11 3016-");
        let mut trunc = false;
        let outcome = append_bounded(&mut s, Some('\n'), "0900", None, &mut trunc, true);
        assert!(outcome.appended);
        assert_eq!(
            outcome.applied_separator, None,
            "hyphen fusion applies no separator, not the requested '\\n'"
        );
        assert_eq!(s, "+55 11 3016-0900", "hyphen preserved for numeric tokens");
    }

    #[test]
    fn test_append_bounded_fuses_hyphen_wrap_with_trailing_horizontal_whitespace() {
        let mut s = String::from("+55 11 3016- \t");
        let mut trunc = false;
        let outcome = append_bounded(&mut s, Some('\n'), "0900", None, &mut trunc, true);
        assert!(outcome.appended);
        assert_eq!(outcome.applied_separator, None);
        assert_eq!(
            s, "+55 11 3016-0900",
            "hyphen preserved and layout whitespace removed"
        );
    }

    #[test]
    fn test_append_bounded_preserves_trailing_horizontal_whitespace_without_hyphen() {
        let mut s = String::from("plain text \t");
        let mut trunc = false;
        let outcome = append_bounded(&mut s, Some('\n'), "next line", None, &mut trunc, true);
        assert!(outcome.appended);
        assert_eq!(outcome.applied_separator, Some('\n'));
        assert_eq!(s, "plain text \t\nnext line");
    }

    #[test]
    fn test_append_bounded_fusion_with_trailing_whitespace_respects_budget() {
        // The removable suffix is "- \t" (3 bytes), so the fused result fits
        // exactly in 12 bytes. Counting the layout whitespace would reject it.
        let mut s = String::from("rating- \t");
        let mut trunc = false;
        let outcome = append_bounded(&mut s, Some('\n'), "aa-exp", Some(12), &mut trunc, true);
        assert!(outcome.appended);
        assert_eq!(s, "ratingaa-exp");
        assert!(!trunc);
    }

    #[test]
    fn test_append_bounded_no_fusion_without_a_trailing_hyphen() {
        let mut s = String::from("hello world");
        let mut trunc = false;
        let outcome = append_bounded(&mut s, Some('\n'), "next line", None, &mut trunc, true);
        assert!(outcome.appended);
        assert_eq!(
            outcome.applied_separator,
            Some('\n'),
            "no trailing hyphen: requested separator applies unchanged"
        );
        assert_eq!(s, "hello world\nnext line");
    }

    #[test]
    fn test_append_bounded_does_not_fuse_when_merge_hyphenated_disabled() {
        let mut s = String::from("rating-");
        let mut trunc = false;
        let outcome = append_bounded(&mut s, Some('\n'), "aa-exp-sf", None, &mut trunc, false);
        assert!(outcome.appended);
        assert_eq!(outcome.applied_separator, Some('\n'));
        assert_eq!(s, "rating-\naa-exp-sf", "no fusion: split as requested");
    }

    #[test]
    fn test_append_bounded_does_not_fuse_a_space_separator() {
        // Only a requested '\n' is a wrap candidate; a same-line space must
        // never trigger hyphen fusion even if the accumulator ends in '-'.
        let mut s = String::from("well-");
        let mut trunc = false;
        let outcome = append_bounded(&mut s, Some(' '), "known", None, &mut trunc, true);
        assert!(outcome.appended);
        assert_eq!(outcome.applied_separator, Some(' '));
        assert_eq!(s, "well- known");
    }

    #[test]
    fn test_append_bounded_hyphen_fusion_respects_budget() {
        // "rating-" (7 bytes, trailing hyphen) minus the popped hyphen (6)
        // plus fused "aa-exp" (6 bytes, no separator) = 12.
        // Budget 12 must fit; budget 11 must not (would need to drop the
        // hyphen-adjusted run, not silently truncate mid-word).
        let mut s = String::from("rating-");
        let mut trunc = false;
        let outcome = append_bounded(&mut s, Some('\n'), "aa-exp", Some(12), &mut trunc, true);
        assert!(outcome.appended);
        assert_eq!(s, "ratingaa-exp");
        assert!(!trunc);

        let mut s2 = String::from("rating-");
        let mut trunc2 = false;
        let outcome2 = append_bounded(&mut s2, Some('\n'), "aa-exp", Some(11), &mut trunc2, true);
        assert!(!outcome2.appended);
        assert_eq!(s2, "rating-", "nothing appended when over budget");
        assert!(trunc2);
    }

    #[test]
    fn test_clamp_to_budget_no_limit_or_fits_is_noop() {
        let mut a = String::from("hello");
        let mut t = false;
        clamp_to_budget(&mut a, None, &mut t);
        assert_eq!(a, "hello");
        assert!(!t, "no limit never truncates");

        let mut b = String::from("hi");
        clamp_to_budget(&mut b, Some(10), &mut t);
        assert_eq!(b, "hi", "already fits");
        assert!(!t);
    }

    #[test]
    fn test_clamp_to_budget_cuts_and_flags() {
        let mut s = String::from("abcdefgh");
        let mut t = false;
        clamp_to_budget(&mut s, Some(3), &mut t);
        assert_eq!(s, "abc");
        assert!(t, "clamp that cut must set truncated");
    }

    #[test]
    fn test_clamp_to_budget_never_splits_utf8() {
        // "é" is 2 bytes (0xC3 0xA9). A 3-byte budget on "éé" (4 bytes) must cut
        // back to the char boundary at 2, keeping one whole "é".
        let mut s = String::from("éé");
        let mut t = false;
        clamp_to_budget(&mut s, Some(3), &mut t);
        assert_eq!(s, "é", "must retreat to a char boundary, not split 'é'");
        assert!(s.len() <= 3);
        assert!(t);
    }

    #[test]
    fn test_matrix_multiplication() {
        let identity = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        let translation = [1.0, 0.0, 0.0, 1.0, 10.0, 20.0];

        let result = multiply_matrix(&identity, &translation);
        assert_eq!(result, translation);

        let result2 = multiply_matrix(&translation, &identity);
        assert_eq!(result2, translation);
    }

    #[test]
    fn test_transform_point() {
        let translation = [1.0, 0.0, 0.0, 1.0, 10.0, 20.0];
        let (x, y) = transform_point(5.0, 5.0, &translation);
        assert_eq!(x, 15.0);
        assert_eq!(y, 25.0);
    }

    #[test]
    fn test_extraction_options_default() {
        let options = ExtractionOptions::default();
        assert!(!options.preserve_layout);
        assert_eq!(options.space_threshold, 0.3);
        assert_eq!(options.newline_threshold, 10.0);
        assert!(options.sort_by_position);
        assert!(!options.detect_columns);
        assert_eq!(options.column_threshold, 50.0);
        assert!(options.merge_hyphenated);
        assert_eq!(
            CarriageReturnHandling::default(),
            CarriageReturnHandling::Remove
        );
    }

    #[test]
    fn test_extraction_options_custom() {
        let options = ExtractionOptions {
            preserve_layout: true,
            space_threshold: 0.5,
            tj_space_threshold: 0.15,
            newline_threshold: 15.0,
            sort_by_position: false,
            detect_columns: true,
            column_threshold: 75.0,
            merge_hyphenated: false,
            track_space_decisions: false,
            reconstruct_paragraphs: false,
            include_artifacts: false,
            reorder_columns: false,
            max_extracted_bytes: None,
        };
        assert!(options.preserve_layout);
        assert_eq!(options.space_threshold, 0.5);
        assert_eq!(options.tj_space_threshold, 0.15);
        assert_eq!(options.newline_threshold, 15.0);
        assert!(!options.sort_by_position);
        assert!(options.detect_columns);
        assert_eq!(options.column_threshold, 75.0);
        assert!(!options.merge_hyphenated);
    }

    #[test]
    fn test_parse_font_style_bold() {
        // PostScript style
        assert_eq!(parse_font_style("Helvetica-Bold"), (true, false));
        assert_eq!(parse_font_style("TimesNewRoman-Bold"), (true, false));

        // TrueType style
        assert_eq!(parse_font_style("Arial Bold"), (true, false));
        assert_eq!(parse_font_style("Calibri Bold"), (true, false));

        // Short form
        assert_eq!(parse_font_style("Helvetica-B"), (true, false));
    }

    #[test]
    fn test_parse_font_style_italic() {
        // PostScript style
        assert_eq!(parse_font_style("Helvetica-Italic"), (false, true));
        assert_eq!(parse_font_style("Times-Oblique"), (false, true));

        // TrueType style
        assert_eq!(parse_font_style("Arial Italic"), (false, true));
        assert_eq!(parse_font_style("Courier Oblique"), (false, true));

        // Short form
        assert_eq!(parse_font_style("Helvetica-I"), (false, true));
    }

    #[test]
    fn test_parse_font_style_bold_italic() {
        assert_eq!(parse_font_style("Helvetica-BoldItalic"), (true, true));
        assert_eq!(parse_font_style("Times-BoldOblique"), (true, true));
        assert_eq!(parse_font_style("Arial Bold Italic"), (true, true));
    }

    #[test]
    fn test_parse_font_style_regular() {
        assert_eq!(parse_font_style("Helvetica"), (false, false));
        assert_eq!(parse_font_style("Times-Roman"), (false, false));
        assert_eq!(parse_font_style("Courier"), (false, false));
        assert_eq!(parse_font_style("Arial"), (false, false));
    }

    #[test]
    fn test_parse_font_style_edge_cases() {
        // Empty and unusual cases
        assert_eq!(parse_font_style(""), (false, false));
        assert_eq!(parse_font_style("UnknownFont"), (false, false));

        // Case insensitive
        assert_eq!(parse_font_style("HELVETICA-BOLD"), (true, false));
        assert_eq!(parse_font_style("times-ITALIC"), (false, true));
    }

    #[test]
    fn test_text_fragment() {
        let fragment = TextFragment {
            text: "Hello".to_string(),
            x: 100.0,
            y: 200.0,
            width: 50.0,
            height: 12.0,
            font_size: 10.0,
            font_name: None,
            is_bold: false,
            is_italic: false,
            color: None,
            render_mode: Default::default(),
            space_decisions: Vec::new(),
            mcid: None,
            struct_tag: None,
        };
        assert_eq!(fragment.text, "Hello");
        assert_eq!(fragment.x, 100.0);
        assert_eq!(fragment.y, 200.0);
        assert_eq!(fragment.width, 50.0);
        assert_eq!(fragment.height, 12.0);
        assert_eq!(fragment.font_size, 10.0);
    }

    #[test]
    fn test_extracted_text() {
        let fragments = vec![
            TextFragment {
                text: "Hello".to_string(),
                x: 100.0,
                y: 200.0,
                width: 50.0,
                height: 12.0,
                font_size: 10.0,
                font_name: None,
                is_bold: false,
                is_italic: false,
                color: None,
                render_mode: Default::default(),
                space_decisions: Vec::new(),
                mcid: None,
                struct_tag: None,
            },
            TextFragment {
                text: "World".to_string(),
                x: 160.0,
                y: 200.0,
                width: 50.0,
                height: 12.0,
                font_size: 10.0,
                font_name: None,
                is_bold: false,
                is_italic: false,
                color: None,
                render_mode: Default::default(),
                space_decisions: Vec::new(),
                mcid: None,
                struct_tag: None,
            },
        ];

        let extracted = ExtractedText {
            text: "Hello World".to_string(),
            fragments: fragments,
            truncated: false,
        };

        assert_eq!(extracted.text, "Hello World");
        assert_eq!(extracted.fragments.len(), 2);
        assert_eq!(extracted.fragments[0].text, "Hello");
        assert_eq!(extracted.fragments[1].text, "World");
    }

    #[test]
    fn test_text_state_default() {
        let state = TextState::default();
        assert_eq!(state.text_matrix, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        assert_eq!(state.text_line_matrix, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        assert_eq!(state.ctm, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        assert_eq!(state.leading, 0.0);
        assert_eq!(state.char_space, 0.0);
        assert_eq!(state.word_space, 0.0);
        assert_eq!(state.horizontal_scale, 100.0);
        assert_eq!(state.text_rise, 0.0);
        assert_eq!(state.font_size, 0.0);
        assert!(state.font_name.is_none());
        assert_eq!(state.render_mode, TextRenderingMode::Fill);
    }

    #[test]
    fn test_matrix_operations() {
        // Test rotation matrix
        let rotation = [0.0, 1.0, -1.0, 0.0, 0.0, 0.0]; // 90 degree rotation
        let (x, y) = transform_point(1.0, 0.0, &rotation);
        assert_eq!(x, 0.0);
        assert_eq!(y, 1.0);

        // Test scaling matrix
        let scale = [2.0, 0.0, 0.0, 3.0, 0.0, 0.0];
        let (x, y) = transform_point(5.0, 5.0, &scale);
        assert_eq!(x, 10.0);
        assert_eq!(y, 15.0);

        // Test complex transformation
        let complex = [2.0, 1.0, 1.0, 2.0, 10.0, 20.0];
        let (x, y) = transform_point(1.0, 1.0, &complex);
        assert_eq!(x, 13.0); // 2*1 + 1*1 + 10
        assert_eq!(y, 23.0); // 1*1 + 2*1 + 20
    }

    #[test]
    fn test_text_extractor_new() {
        let extractor = TextExtractor::new();
        let options = extractor.options;
        assert!(!options.preserve_layout);
        assert_eq!(options.space_threshold, 0.3);
        assert_eq!(options.newline_threshold, 10.0);
        assert!(options.sort_by_position);
        assert!(!options.detect_columns);
        assert_eq!(options.column_threshold, 50.0);
        assert!(options.merge_hyphenated);
    }

    #[test]
    fn test_text_extractor_with_options() {
        let options = ExtractionOptions {
            preserve_layout: true,
            space_threshold: 0.3,
            tj_space_threshold: 0.2,
            newline_threshold: 12.0,
            sort_by_position: false,
            detect_columns: true,
            column_threshold: 60.0,
            merge_hyphenated: false,
            track_space_decisions: false,
            reconstruct_paragraphs: false,
            include_artifacts: false,
            reorder_columns: false,
            max_extracted_bytes: None,
        };
        let extractor = TextExtractor::with_options(options.clone());
        assert_eq!(extractor.options.preserve_layout, options.preserve_layout);
        assert_eq!(extractor.options.space_threshold, options.space_threshold);
        assert_eq!(
            extractor.options.newline_threshold,
            options.newline_threshold
        );
        assert_eq!(extractor.options.sort_by_position, options.sort_by_position);
        assert_eq!(extractor.options.detect_columns, options.detect_columns);
        assert_eq!(extractor.options.column_threshold, options.column_threshold);
        assert_eq!(extractor.options.merge_hyphenated, options.merge_hyphenated);
    }

    // =========================================================================
    // RIGOROUS TESTS FOR FONT METRICS TEXT WIDTH CALCULATION
    // =========================================================================

    #[test]
    fn test_calculate_text_width_with_no_font_info() {
        // Test fallback: should use simplified calculation
        let width = calculate_text_width("Hello", 12.0, None);

        // Expected: 5 chars * 12.0 * 0.5 = 30.0
        assert_eq!(
            width, 30.0,
            "Without font info, should use simplified calculation: len * font_size * 0.5"
        );
    }

    #[test]
    fn test_calculate_text_width_with_empty_metrics() {
        use crate::text::extraction_cmap::{FontInfo, FontMetrics};

        // Font with no widths array
        let font_info = FontInfo {
            name: "TestFont".to_string(),
            font_type: "Type1".to_string(),
            encoding: None,
            to_unicode: None,
            differences: None,
            descendant_font: None,
            cid_ordering: None,
            metrics: FontMetrics {
                first_char: None,
                last_char: None,
                widths: None,
                missing_width: Some(500.0),
                kerning: None,
                cid_widths: None,
            },
            cid_encoding: None,
        };

        let width = calculate_text_width("Hello", 12.0, Some(&font_info));

        // Should fall back to simplified calculation
        assert_eq!(
            width, 30.0,
            "Without widths array, should fall back to simplified calculation"
        );
    }

    #[test]
    fn standard_14_no_widths_uses_effective_encoding_for_pen_advance() {
        use std::collections::HashMap;

        use crate::text::extraction_cmap::{FontInfo, FontMetrics};

        let font = |name: &str, encoding: Option<&str>, differences| FontInfo {
            name: name.to_string(),
            font_type: "Type1".to_string(),
            encoding: encoding.map(str::to_string),
            to_unicode: None,
            differences,
            descendant_font: None,
            cid_ordering: None,
            metrics: FontMetrics::default(),
            cid_encoding: None,
        };
        let width = |code: u8, info: &FontInfo| {
            calculate_text_width_from_codes(&[code], "", 10.0, Some(info), 0.0, 0.0)
        };
        let assert_width = |actual: f64, expected: f64| {
            assert!((actual - expected).abs() < 1e-12, "{actual} != {expected}");
        };

        assert_width(
            width(39, &font("Helvetica", Some("StandardEncoding"), None)),
            2.22,
        );
        assert_width(
            width(39, &font("Helvetica", Some("WinAnsiEncoding"), None)),
            1.91,
        );
        assert_width(
            width(0xDB, &font("Helvetica", Some("MacRomanEncoding"), None)),
            5.56,
        );

        let differences = HashMap::from([(b'A', "fi".to_string())]);
        assert_width(
            width(
                b'A',
                &font("Helvetica", Some("WinAnsiEncoding"), Some(differences)),
            ),
            5.0,
        );
        assert_width(width(b'a', &font("Symbol", None, None)), 6.31);
        assert_width(width(b'!', &font("ZapfDingbats", None, None)), 9.74);

        let unknown = HashMap::from([(b'A', "not-a-glyph".to_string())]);
        let unresolved = width(
            b'A',
            &font("Helvetica", Some("WinAnsiEncoding"), Some(unknown)),
        );
        assert!(
            (unresolved - 5.0).abs() < 1e-12,
            "unresolved glyphs retain the legacy 0.5em fallback"
        );
    }

    #[test]
    fn test_calculate_text_width_with_complete_metrics() {
        use crate::text::extraction_cmap::{FontInfo, FontMetrics};

        // Font with complete metrics for ASCII range 32-126
        // Simulate typical Helvetica widths (in 1/1000 units)
        let mut widths = vec![0.0; 95]; // 95 chars from 32 to 126

        // Set specific widths for "Hello" (H=722, e=556, l=278, o=611)
        widths[72 - 32] = 722.0; // 'H' is ASCII 72
        widths[101 - 32] = 556.0; // 'e' is ASCII 101
        widths[108 - 32] = 278.0; // 'l' is ASCII 108
        widths[111 - 32] = 611.0; // 'o' is ASCII 111

        let font_info = FontInfo {
            name: "Helvetica".to_string(),
            font_type: "Type1".to_string(),
            encoding: None,
            to_unicode: None,
            differences: None,
            descendant_font: None,
            cid_ordering: None,
            metrics: FontMetrics {
                first_char: Some(32),
                last_char: Some(126),
                widths: Some(widths),
                missing_width: Some(500.0),
                kerning: None,
                cid_widths: None,
            },
            cid_encoding: None,
        };

        let width = calculate_text_width("Hello", 12.0, Some(&font_info));

        // Expected calculation (widths in glyph space / 1000 * font_size):
        // H: 722/1000 * 12 = 8.664
        // e: 556/1000 * 12 = 6.672
        // l: 278/1000 * 12 = 3.336
        // l: 278/1000 * 12 = 3.336
        // o: 611/1000 * 12 = 7.332
        // Total: 29.34
        let expected = (722.0 + 556.0 + 278.0 + 278.0 + 611.0) / 1000.0 * 12.0;
        let tolerance = 0.0001; // Floating point tolerance
        assert!(
            (width - expected).abs() < tolerance,
            "Should calculate width using actual character metrics: expected {}, got {}, diff {}",
            expected,
            width,
            (width - expected).abs()
        );

        // Verify it's different from simplified calculation
        let simplified = 5.0 * 12.0 * 0.5; // 30.0
        assert_ne!(
            width, simplified,
            "Metrics-based calculation should differ from simplified (30.0)"
        );
    }

    #[test]
    fn width_from_codes_uses_char_code_not_decoded_unicode() {
        use crate::text::extraction_cmap::{FontInfo, FontMetrics};

        // Simple Type1 font with a code-indexed Widths array: code 1 -> 1000,
        // code 2 -> 100. A custom encoding decodes code 1 -> 'm' (U+006D) and
        // code 2 -> 'i' (U+0069), so the decoded Unicode codepoints (109, 105)
        // are far from the codes (1, 2). The advance width MUST come from the
        // codes; indexing the Widths array by the decoded Unicode codepoint
        // reads out-of-range -> missing_width, desyncing glyph advance on
        // custom-encoded fonts (issue #302, Higgs/Computer-Modern scramble).
        let font_info = FontInfo {
            name: "F1".to_string(),
            font_type: "Type1".to_string(),
            encoding: None,
            to_unicode: None,
            differences: None,
            descendant_font: None,
            cid_ordering: None,
            metrics: FontMetrics {
                first_char: Some(1),
                last_char: Some(2),
                widths: Some(vec![1000.0, 100.0]),
                missing_width: Some(500.0),
                kerning: None,
                cid_widths: None,
            },
            cid_encoding: None,
        };

        let codes = [1u8, 2u8];
        let decoded = "mi"; // what decode_text produced for these codes
        let width =
            calculate_text_width_from_codes(&codes, decoded, 10.0, Some(&font_info), 0.0, 0.0);
        let expected = (1000.0 + 100.0) / 1000.0 * 10.0; // 11.0
        assert!(
            (width - expected).abs() < 1e-6,
            "width must come from char codes: expected {expected}, got {width}"
        );

        // The decoded-Unicode-indexed path is the bug: 109 and 105 are outside
        // [1,2] so both fall back to missing_width -> (500+500)/1000*10 = 10.0.
        let buggy = calculate_text_width(decoded, 10.0, Some(&font_info));
        assert_eq!(buggy, 10.0);
        assert_ne!(
            width, buggy,
            "code-based width must differ from the Unicode-indexed bug"
        );
    }

    #[test]
    fn test_calculate_text_width_character_outside_range() {
        use crate::text::extraction_cmap::{FontInfo, FontMetrics};

        // Font with narrow range (only covers 'A'-'Z')
        let widths = vec![722.0; 26]; // All uppercase letters same width

        let font_info = FontInfo {
            name: "TestFont".to_string(),
            font_type: "Type1".to_string(),
            encoding: None,
            to_unicode: None,
            differences: None,
            descendant_font: None,
            cid_ordering: None,
            metrics: FontMetrics {
                first_char: Some(65), // 'A'
                last_char: Some(90),  // 'Z'
                widths: Some(widths),
                missing_width: Some(500.0),
                kerning: None,
                cid_widths: None,
            },
            cid_encoding: None,
        };

        // Test with character outside range
        let width = calculate_text_width("A1", 10.0, Some(&font_info));

        // Expected:
        // 'A' (65) is in range: 722/1000 * 10 = 7.22
        // '1' (49) is outside range: missing_width 500/1000 * 10 = 5.0
        // Total: 12.22
        let expected = (722.0 / 1000.0 * 10.0) + (500.0 / 1000.0 * 10.0);
        assert_eq!(
            width, expected,
            "Should use missing_width for characters outside range"
        );
    }

    #[test]
    fn test_calculate_text_width_missing_width_in_array() {
        use crate::text::extraction_cmap::{FontInfo, FontMetrics};

        // Font with incomplete widths array (some characters have 0.0)
        let mut widths = vec![500.0; 95]; // Default width
        widths[10] = 0.0; // Character at index 10 has no width defined

        let font_info = FontInfo {
            name: "TestFont".to_string(),
            font_type: "Type1".to_string(),
            encoding: None,
            to_unicode: None,
            differences: None,
            descendant_font: None,
            cid_ordering: None,
            metrics: FontMetrics {
                first_char: Some(32),
                last_char: Some(126),
                widths: Some(widths),
                missing_width: Some(600.0),
                kerning: None,
                cid_widths: None,
            },
            cid_encoding: None,
        };

        // Character 42 (index 10 from first_char 32)
        let char_code = 42u8 as char; // '*'
        let text = char_code.to_string();
        let width = calculate_text_width(&text, 10.0, Some(&font_info));

        // Character is in range but width is 0.0, should NOT fall back to missing_width
        // (0.0 is a valid width for zero-width characters)
        assert_eq!(
            width, 0.0,
            "Should use 0.0 width from array, not missing_width"
        );
    }

    #[test]
    fn test_calculate_text_width_empty_string() {
        use crate::text::extraction_cmap::{FontInfo, FontMetrics};

        let font_info = FontInfo {
            name: "TestFont".to_string(),
            font_type: "Type1".to_string(),
            encoding: None,
            to_unicode: None,
            differences: None,
            descendant_font: None,
            cid_ordering: None,
            metrics: FontMetrics {
                first_char: Some(32),
                last_char: Some(126),
                widths: Some(vec![500.0; 95]),
                missing_width: Some(500.0),
                kerning: None,
                cid_widths: None,
            },
            cid_encoding: None,
        };

        let width = calculate_text_width("", 12.0, Some(&font_info));
        assert_eq!(width, 0.0, "Empty string should have zero width");

        // Also test without font info
        let width_no_font = calculate_text_width("", 12.0, None);
        assert_eq!(
            width_no_font, 0.0,
            "Empty string should have zero width (no font)"
        );
    }

    #[test]
    fn test_calculate_text_width_unicode_characters() {
        use crate::text::extraction_cmap::{FontInfo, FontMetrics};

        // Font with limited ASCII range
        let font_info = FontInfo {
            name: "TestFont".to_string(),
            font_type: "Type1".to_string(),
            encoding: None,
            to_unicode: None,
            differences: None,
            descendant_font: None,
            cid_ordering: None,
            metrics: FontMetrics {
                first_char: Some(32),
                last_char: Some(126),
                widths: Some(vec![500.0; 95]),
                missing_width: Some(600.0),
                kerning: None,
                cid_widths: None,
            },
            cid_encoding: None,
        };

        // Test with Unicode characters outside ASCII range
        let width = calculate_text_width("Ñ", 10.0, Some(&font_info));

        // 'Ñ' (U+00D1, code 209) is outside range, should use missing_width
        // Expected: 600/1000 * 10 = 6.0
        assert_eq!(
            width, 6.0,
            "Unicode character outside range should use missing_width"
        );
    }

    #[test]
    fn test_calculate_text_width_different_font_sizes() {
        use crate::text::extraction_cmap::{FontInfo, FontMetrics};

        let font_info = FontInfo {
            name: "TestFont".to_string(),
            font_type: "Type1".to_string(),
            encoding: None,
            to_unicode: None,
            differences: None,
            descendant_font: None,
            cid_ordering: None,
            metrics: FontMetrics {
                first_char: Some(65), // 'A'
                last_char: Some(65),  // 'A'
                widths: Some(vec![722.0]),
                missing_width: Some(500.0),
                kerning: None,
                cid_widths: None,
            },
            cid_encoding: None,
        };

        // Test same character with different font sizes
        let width_10 = calculate_text_width("A", 10.0, Some(&font_info));
        let width_20 = calculate_text_width("A", 20.0, Some(&font_info));

        // Widths should scale linearly with font size
        assert_eq!(width_10, 722.0 / 1000.0 * 10.0);
        assert_eq!(width_20, 722.0 / 1000.0 * 20.0);
        assert_eq!(
            width_20,
            width_10 * 2.0,
            "Width should scale linearly with font size"
        );
    }

    #[test]
    fn test_calculate_text_width_proportional_vs_monospace() {
        use crate::text::extraction_cmap::{FontInfo, FontMetrics};

        // Simulate proportional font (different widths)
        let proportional_widths = vec![278.0, 556.0, 722.0]; // i, m, W
        let proportional_font = FontInfo {
            name: "Helvetica".to_string(),
            font_type: "Type1".to_string(),
            encoding: None,
            to_unicode: None,
            differences: None,
            descendant_font: None,
            cid_ordering: None,
            metrics: FontMetrics {
                first_char: Some(105), // 'i'
                last_char: Some(107),  // covers i, j, k
                widths: Some(proportional_widths),
                missing_width: Some(500.0),
                kerning: None,
                cid_widths: None,
            },
            cid_encoding: None,
        };

        // Simulate monospace font (same width)
        let monospace_widths = vec![600.0, 600.0, 600.0];
        let monospace_font = FontInfo {
            name: "Courier".to_string(),
            font_type: "Type1".to_string(),
            encoding: None,
            to_unicode: None,
            differences: None,
            descendant_font: None,
            cid_ordering: None,
            metrics: FontMetrics {
                first_char: Some(105),
                last_char: Some(107),
                widths: Some(monospace_widths),
                missing_width: Some(600.0),
                kerning: None,
                cid_widths: None,
            },
            cid_encoding: None,
        };

        let prop_width = calculate_text_width("i", 12.0, Some(&proportional_font));
        let mono_width = calculate_text_width("i", 12.0, Some(&monospace_font));

        // Proportional 'i' should be narrower than monospace 'i'
        assert!(
            prop_width < mono_width,
            "Proportional 'i' ({}) should be narrower than monospace 'i' ({})",
            prop_width,
            mono_width
        );
    }

    // =========================================================================
    // CRITICAL KERNING TESTS (Issue #87 - Quality Agent Required)
    // =========================================================================

    #[test]
    fn test_calculate_text_width_with_kerning() {
        use std::collections::HashMap;

        use crate::text::extraction_cmap::{FontInfo, FontMetrics};

        // Create a font with kerning pairs
        let mut widths = vec![500.0; 95]; // ASCII 32-126
        widths[65 - 32] = 722.0; // 'A'
        widths[86 - 32] = 722.0; // 'V'
        widths[87 - 32] = 944.0; // 'W'

        let mut kerning = HashMap::new();
        // Typical kerning pairs (in FUnits, 1/1000)
        kerning.insert((65, 86), -50.0); // 'A' + 'V' → tighten by 50 FUnits
        kerning.insert((65, 87), -40.0); // 'A' + 'W' → tighten by 40 FUnits

        let font_info = FontInfo {
            name: "Helvetica".to_string(),
            font_type: "Type1".to_string(),
            encoding: None,
            to_unicode: None,
            differences: None,
            descendant_font: None,
            cid_ordering: None,
            metrics: FontMetrics {
                first_char: Some(32),
                last_char: Some(126),
                widths: Some(widths),
                missing_width: Some(500.0),
                kerning: Some(kerning),
                cid_widths: None,
            },
            cid_encoding: None,
        };

        // Test "AV" with kerning
        let width_av = calculate_text_width("AV", 12.0, Some(&font_info));
        // Expected: (722 + 722)/1000 * 12 + (-50/1000 * 12)
        //         = 17.328 - 0.6 = 16.728
        let expected_av = (722.0 + 722.0) / 1000.0 * 12.0 + (-50.0 / 1000.0 * 12.0);
        let tolerance = 0.0001;
        assert!(
            (width_av - expected_av).abs() < tolerance,
            "AV with kerning: expected {}, got {}, diff {}",
            expected_av,
            width_av,
            (width_av - expected_av).abs()
        );

        // Test "AW" with different kerning value
        let width_aw = calculate_text_width("AW", 12.0, Some(&font_info));
        // Expected: (722 + 944)/1000 * 12 + (-40/1000 * 12)
        //         = 19.992 - 0.48 = 19.512
        let expected_aw = (722.0 + 944.0) / 1000.0 * 12.0 + (-40.0 / 1000.0 * 12.0);
        assert!(
            (width_aw - expected_aw).abs() < tolerance,
            "AW with kerning: expected {}, got {}, diff {}",
            expected_aw,
            width_aw,
            (width_aw - expected_aw).abs()
        );

        // Test "VA" with NO kerning (pair not in HashMap)
        let width_va = calculate_text_width("VA", 12.0, Some(&font_info));
        // Expected: (722 + 722)/1000 * 12 = 17.328 (no kerning adjustment)
        let expected_va = (722.0 + 722.0) / 1000.0 * 12.0;
        assert!(
            (width_va - expected_va).abs() < tolerance,
            "VA without kerning: expected {}, got {}, diff {}",
            expected_va,
            width_va,
            (width_va - expected_va).abs()
        );

        // Verify kerning makes a measurable difference
        assert!(
            width_av < width_va,
            "AV with kerning ({}) should be narrower than VA without kerning ({})",
            width_av,
            width_va
        );
    }

    #[test]
    fn test_parse_truetype_kern_table_minimal() {
        use crate::text::extraction_cmap::parse_truetype_kern_table;

        // Complete TrueType font with kern table (Format 0, 2 kerning pairs)
        // Structure:
        // 1. Offset table (12 bytes)
        // 2. Table directory (2 tables: 'head' and 'kern', each 16 bytes = 32 total)
        // 3. 'head' table data (54 bytes)
        // 4. 'kern' table data (30 bytes)
        // Total: 128 bytes
        let mut ttf_data = vec![
            // Offset table
            0x00, 0x01, 0x00, 0x00, // scaler type: TrueType
            0x00, 0x02, // numTables: 2
            0x00, 0x20, // searchRange: 32
            0x00, 0x01, // entrySelector: 1
            0x00, 0x00, // rangeShift: 0
        ];

        // Table directory entry 1: 'head' table
        ttf_data.extend_from_slice(b"head"); // tag
        ttf_data.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]); // checksum
        ttf_data.extend_from_slice(&[0x00, 0x00, 0x00, 0x2C]); // offset: 44 (12 + 32)
        ttf_data.extend_from_slice(&[0x00, 0x00, 0x00, 0x36]); // length: 54

        // Table directory entry 2: 'kern' table
        ttf_data.extend_from_slice(b"kern"); // tag
        ttf_data.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]); // checksum
        ttf_data.extend_from_slice(&[0x00, 0x00, 0x00, 0x62]); // offset: 98 (44 + 54)
        ttf_data.extend_from_slice(&[0x00, 0x00, 0x00, 0x1E]); // length: 30 (actual kern table size)

        // 'head' table data (54 bytes of zeros - minimal valid head table)
        ttf_data.extend_from_slice(&[0u8; 54]);

        // 'kern' table data (34 bytes)
        ttf_data.extend_from_slice(&[
            // Kern table header
            0x00, 0x00, // version: 0
            0x00, 0x01, // nTables: 1
            // Subtable header
            0x00, 0x00, // version: 0
            0x00, 0x1A, // length: 26 bytes (header 6 + nPairs data 8 + pairs 2*6=12)
            0x00, 0x00, // coverage: 0x0000 (Format 0 in lower byte, horizontal)
            0x00, 0x02, // nPairs: 2
            0x00, 0x08, // searchRange: 8
            0x00, 0x00, // entrySelector: 0
            0x00, 0x04, // rangeShift: 4
            // Kerning pair 1: A + V → -50
            0x00, 0x41, // left glyph: 65 ('A')
            0x00, 0x56, // right glyph: 86 ('V')
            0xFF, 0xCE, // value: -50 (signed 16-bit big-endian)
            // Kerning pair 2: A + W → -40
            0x00, 0x41, // left glyph: 65 ('A')
            0x00, 0x57, // right glyph: 87 ('W')
            0xFF, 0xD8, // value: -40 (signed 16-bit big-endian)
        ]);

        let result = parse_truetype_kern_table(&ttf_data);
        assert!(
            result.is_ok(),
            "Should parse minimal kern table successfully: {:?}",
            result.err()
        );

        let kerning_map = result.unwrap();
        assert_eq!(kerning_map.len(), 2, "Should extract 2 kerning pairs");

        // Verify pair 1: A + V → -50
        assert_eq!(
            kerning_map.get(&(65, 86)),
            Some(&-50.0),
            "Should have A+V kerning pair with value -50"
        );

        // Verify pair 2: A + W → -40
        assert_eq!(
            kerning_map.get(&(65, 87)),
            Some(&-40.0),
            "Should have A+W kerning pair with value -40"
        );
    }

    #[test]
    fn test_parse_kern_table_no_kern_table() {
        use crate::text::extraction_cmap::parse_truetype_kern_table;

        // TrueType font data WITHOUT a 'kern' table
        // Structure:
        // - Offset table: scaler type + numTables + searchRange + entrySelector + rangeShift
        // - Table directory: 1 entry for 'head' table (not 'kern')
        let ttf_data = vec![
            // Offset table
            0x00, 0x01, 0x00, 0x00, // scaler type: TrueType
            0x00, 0x01, // numTables: 1
            0x00, 0x10, // searchRange: 16
            0x00, 0x00, // entrySelector: 0
            0x00, 0x00, // rangeShift: 0
            // Table directory entry: 'head' table (not 'kern')
            b'h', b'e', b'a', b'd', // tag: 'head'
            0x00, 0x00, 0x00, 0x00, // checksum
            0x00, 0x00, 0x00, 0x1C, // offset: 28
            0x00, 0x00, 0x00, 0x36, // length: 54
            // Mock 'head' table data (54 bytes of zeros)
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];

        let result = parse_truetype_kern_table(&ttf_data);
        assert!(
            result.is_ok(),
            "Should gracefully handle missing kern table"
        );

        let kerning_map = result.unwrap();
        assert!(
            kerning_map.is_empty(),
            "Should return empty HashMap when no kern table exists"
        );
    }

    // Helper for paragraph-reconstruction unit tests. TextFragment has 11
    // fields so a helper keeps the test bodies focused on geometry.
    fn tf(text: &str, x: f64, y: f64, width: f64, font_size: f64) -> TextFragment {
        TextFragment {
            text: text.to_string(),
            x,
            y,
            width,
            height: font_size,
            font_size,
            font_name: None,
            is_bold: false,
            is_italic: false,
            color: None,
            render_mode: Default::default(),
            space_decisions: Vec::new(),
            mcid: None,
            struct_tag: None,
        }
    }

    #[test]
    fn merge_into_lines_groups_same_baseline_fragments() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            ..Default::default()
        });
        let input = vec![
            tf("Hello", 50.0, 400.0, 30.0, 12.0),
            tf("world", 90.0, 400.0, 30.0, 12.0),
            tf("now.", 130.0, 400.0, 25.0, 12.0),
            tf("Next", 50.0, 386.0, 30.0, 12.0),
            tf("line.", 90.0, 386.0, 25.0, 12.0),
        ];
        let lines = extractor.merge_into_lines(&input);
        assert_eq!(
            lines.len(),
            2,
            "two distinct baselines must produce two line fragments"
        );
        assert_eq!(
            lines[0].text, "Hello world now.",
            "first line concatenated with spaces"
        );
        assert_eq!(lines[1].text, "Next line.", "second line concatenated");
    }

    #[test]
    fn merge_into_lines_inserts_space_only_when_gap_exceeds_threshold() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            space_threshold: 0.3,
            ..Default::default()
        });
        // Gap of 4pt at font_size 12 = 0.33x — above threshold 0.3
        let with_gap = vec![
            tf("AB", 50.0, 400.0, 10.0, 12.0),
            tf("CD", 64.0, 400.0, 10.0, 12.0),
        ];
        let lines = extractor.merge_into_lines(&with_gap);
        assert_eq!(
            lines[0].text, "AB CD",
            "gap above threshold must insert space"
        );

        // Gap of 1pt = 0.083x — below threshold
        let tight = vec![
            tf("AB", 50.0, 400.0, 10.0, 12.0),
            tf("CD", 61.0, 400.0, 10.0, 12.0),
        ];
        let lines = extractor.merge_into_lines(&tight);
        assert_eq!(lines[0].text, "ABCD", "tight gap must NOT insert space");
    }

    #[test]
    fn standard_14_space_width_maps_base_fonts_and_substitutes() {
        // Adobe Core-14 AFM space advances, with subset prefixes stripped and
        // metric-compatible substitutes folded in (#302 symptom 2).
        assert_eq!(super::standard_14_space_width("Times-Roman"), Some(250.0));
        assert_eq!(
            super::standard_14_space_width("Times-BoldItalic"),
            Some(250.0)
        );
        assert_eq!(super::standard_14_space_width("Helvetica"), Some(278.0));
        assert_eq!(super::standard_14_space_width("Courier-Bold"), Some(600.0));
        assert_eq!(super::standard_14_space_width("Symbol"), Some(250.0));
        assert_eq!(super::standard_14_space_width("ZapfDingbats"), Some(278.0));
        // subset prefix stripped
        assert_eq!(
            super::standard_14_space_width("ABCDEF+Times-Roman"),
            Some(250.0)
        );
        // metric-compatible substitutes
        assert_eq!(super::standard_14_space_width("Arial-BoldMT"), Some(278.0));
        assert_eq!(
            super::standard_14_space_width("TimesNewRomanPSMT"),
            Some(250.0)
        );
        assert_eq!(
            super::standard_14_space_width("CourierNewPSMT"),
            Some(600.0)
        );
        // unknown / embedded fonts fall through to the caller's fallback
        assert_eq!(super::standard_14_space_width("Poppins-Regular"), None);
        assert_eq!(super::standard_14_space_width("VUNXGH+Calibri"), None);
    }

    #[test]
    fn merge_into_lines_keeps_emission_order_for_font_switch_overlap() {
        // #302 symptom 1: a font-switched glyph (e.g. the italic particle
        // symbol "Z" in "to the Z boson") is positioned by the producer with
        // an x-origin that falls INSIDE the x-span of the preceding roman run
        // ("to the"). The content stream still delivers it in correct reading
        // order. Sorting a row purely by x-origin interleaves the overlapping
        // fragment, yielding "Zto the" instead of "to theZ". When a row's only
        // backward emission steps are span overlaps (not disjoint jumps),
        // emission order is the authoritative reading order.
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            ..Default::default()
        });
        // emission order = reading order; "Z" overlaps "to t" + "he" in x.
        let row = vec![
            tf("to t", 455.5, 400.0, 12.0, 10.0), // 455.5 .. 467.5
            tf("he", 467.5, 400.0, 10.0, 10.0),   // 467.5 .. 477.5
            tf("Z", 455.3, 400.0, 23.0, 10.0),    // 455.3 .. 478.3 (overlaps both)
        ];
        let lines = extractor.merge_into_lines(&row);
        assert_eq!(lines.len(), 1);
        assert_eq!(
            lines[0].text, "to theZ",
            "overlapping font-switch fragment must keep emission (reading) order"
        );
    }

    #[test]
    fn merge_into_lines_keeps_emission_when_run_backfills_covered_span() {
        // #305: dense justified body text is split into sub-word fragments by
        // the font's arbitrary glyph runs. A later word ("described", x 492..537)
        // is emitted with a backward x-origin that lands INSIDE the span already
        // covered by the line ("...selections", 479..521), but does NOT overlap
        // the short immediately-preceding fragment ("s", 517..521). Emission is
        // still the reading order, so the line must keep it — the overlap test
        // has to consider the line's running extent, not just the previous
        // fragment. (Real case: Higgs p5 "kinematic selections described in".)
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            ..Default::default()
        });
        let row = vec![
            tf("selection", 479.0, 400.0, 38.0, 8.0), // 479..517
            tf("s", 517.0, 400.0, 4.0, 8.0),          // 517..521  short predecessor
            tf("d", 492.0, 400.0, 4.0, 8.0),          // 492..496  backfill, no overlap with "s"
            tf("escribed", 496.0, 400.0, 41.0, 8.0),  // 496..537
        ];
        let lines = extractor.merge_into_lines(&row);
        assert_eq!(
            lines[0].text, "selectionsdescribed",
            "a run that backfills the line's covered span must keep emission order"
        );
    }

    #[test]
    fn merge_into_lines_uses_x_order_for_disjoint_backward_jump() {
        // Guard: a genuinely scrambled non-tagged stream (fragments emitted
        // out of x-order at DISJOINT positions, e.g. right-to-left or random
        // generators) must still be reordered by x. Here "the" is emitted
        // after "boson" with no span overlap, so x-order is authoritative.
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            ..Default::default()
        });
        let row = vec![
            tf("boson", 100.0, 400.0, 28.0, 10.0), // 100 .. 128
            tf("the", 80.0, 400.0, 15.0, 10.0),    // 80 .. 95 (disjoint, left of boson)
        ];
        let lines = extractor.merge_into_lines(&row);
        assert_eq!(lines.len(), 1);
        assert_eq!(
            lines[0].text, "the boson",
            "disjoint backward emission jump must be reordered by x"
        );
    }

    #[test]
    fn merge_into_lines_unioned_bounding_box() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            ..Default::default()
        });
        let input = vec![
            tf("A", 50.0, 400.0, 10.0, 12.0),
            tf("B", 100.0, 400.0, 10.0, 12.0),
        ];
        let lines = extractor.merge_into_lines(&input);
        assert_eq!(lines.len(), 1);
        assert!((lines[0].x - 50.0).abs() < 0.01);
        assert!(
            (lines[0].width - 60.0).abs() < 0.01,
            "width must span 50->110"
        );
    }

    #[test]
    fn assign_row_ids_monotone_y_descending_keeps_zero() {
        let frags = vec![
            tf("A", 50.0, 400.0, 10.0, 9.0),
            tf("B", 50.0, 395.0, 10.0, 9.0),
            tf("C", 50.0, 390.0, 10.0, 9.0),
        ];
        let row_ids = super::assign_row_ids(&frags);
        assert_eq!(row_ids, vec![0u32, 0, 0]);
    }

    #[test]
    fn assign_row_ids_increments_on_y_up_jump_above_threshold() {
        // font_size=9 → threshold = max(4.5, 2.0) = 4.5
        // deltas: 395-400=-5, 420-395=+25 (>4.5)
        let frags = vec![
            tf("A", 50.0, 400.0, 10.0, 9.0),
            tf("B", 50.0, 395.0, 10.0, 9.0),
            tf("C", 50.0, 420.0, 10.0, 9.0),
        ];
        let row_ids = super::assign_row_ids(&frags);
        assert_eq!(row_ids, vec![0u32, 0, 1]);
    }

    #[test]
    fn assign_row_ids_ignores_superscript_within_threshold() {
        // font_size=9 → threshold 4.5. delta 2.5 must NOT trigger.
        let frags = vec![
            tf("A", 50.0, 400.0, 10.0, 9.0),
            tf("^2", 60.0, 402.5, 5.0, 9.0),
            tf("B", 65.0, 395.0, 10.0, 9.0),
        ];
        let row_ids = super::assign_row_ids(&frags);
        assert_eq!(row_ids, vec![0u32, 0, 0]);
    }

    #[test]
    fn assign_row_ids_floor_2pt_for_small_fonts() {
        // font_size=3 → font_size*0.5 = 1.5; floor lifts threshold to 2.0
        // delta = +2.5 > 2.0 must trigger.
        let frags = vec![
            tf("A", 50.0, 100.0, 10.0, 3.0),
            tf("B", 50.0, 102.5, 10.0, 3.0),
        ];
        let row_ids = super::assign_row_ids(&frags);
        assert_eq!(row_ids, vec![0u32, 1]);
    }

    #[test]
    fn assign_row_ids_empty_slice_returns_empty() {
        let frags: Vec<TextFragment> = vec![];
        let row_ids = super::assign_row_ids(&frags);
        assert!(row_ids.is_empty(), "empty input must yield empty output");
    }

    #[test]
    fn merge_into_lines_splits_two_columns_emitted_sequentially() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            ..Default::default()
        });
        // Emission order: col1.l1, col1.l2 (Y monotone down), then col2.l1
        // (Y jumps UP by 10 > threshold 5 for font 10pt), col2.l2.
        let input = vec![
            tf("col1-top", 50.0, 400.0, 80.0, 10.0),
            tf("col1-bot", 50.0, 395.0, 80.0, 10.0),
            tf("col2-top", 200.0, 405.0, 80.0, 10.0),
            tf("col2-bot", 200.0, 400.0, 80.0, 10.0),
        ];
        let lines = extractor.merge_into_lines(&input);
        assert_eq!(
            lines.len(),
            4,
            "two columns at near-identical Y must split into 4 lines"
        );
        // row_id=0 batch first (col1), then row_id=1 (col2). Within each batch, Y desc.
        assert_eq!(lines[0].text, "col1-top");
        assert_eq!(lines[0].y, 400.0);
        assert_eq!(lines[1].text, "col1-bot");
        assert_eq!(lines[1].y, 395.0);
        assert_eq!(lines[2].text, "col2-top");
        assert_eq!(lines[2].y, 405.0);
        assert_eq!(lines[3].text, "col2-bot");
        assert_eq!(lines[3].y, 400.0);
    }

    #[test]
    fn merge_into_lines_preserves_single_column_continuation() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            ..Default::default()
        });
        // Single column: same Y continuation (X grows), then next line down.
        let input = vec![
            tf("Hello", 50.0, 400.0, 30.0, 10.0),
            tf("world", 90.0, 400.0, 30.0, 10.0),
            tf("next-line", 50.0, 395.0, 70.0, 10.0),
        ];
        let lines = extractor.merge_into_lines(&input);
        assert_eq!(
            lines.len(),
            2,
            "single column continuation must collapse to 2 lines"
        );
        assert!(lines[0].text.contains("Hello"));
        assert!(lines[0].text.contains("world"));
        assert_eq!(lines[1].text, "next-line");
    }

    #[test]
    fn merge_into_lines_splits_columns_with_uniform_mcid() {
        // Regression guard for #265 root cause: NCSC page 12 has a single
        // outer BDC, so every fragment has mcid=Some(0). Column separation
        // must come from row_id alone, not from mcid.
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            ..Default::default()
        });
        let mut frags = vec![
            tf("col1-top", 50.0, 400.0, 80.0, 10.0),
            tf("col1-bot", 50.0, 395.0, 80.0, 10.0),
            tf("col2-top", 200.0, 405.0, 80.0, 10.0),
            tf("col2-bot", 200.0, 400.0, 80.0, 10.0),
        ];
        for f in &mut frags {
            f.mcid = Some(0);
        }
        let lines = extractor.merge_into_lines(&frags);
        assert_eq!(
            lines.len(),
            4,
            "uniform mcid must not prevent row_id-based column split (NCSC root cause)"
        );
        assert_eq!(lines[0].text, "col1-top");
        assert_eq!(lines[1].text, "col1-bot");
        assert_eq!(lines[2].text, "col2-top");
        assert_eq!(lines[3].text, "col2-bot");
    }

    #[test]
    fn merge_close_fragments_superscript_merges_when_reconstruct_paragraphs() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            ..Default::default()
        });
        // Citation superscript: body text at y=400, raised digit at y=403.5
        // (3.5pt above baseline for 10pt font). y_tol = 0.5 * 10 = 5.0 > 3.5
        // and x_gap = 4pt < 10*0.5 = 5pt, so the superscript must merge into
        // the body fragment.
        let frags = vec![
            tf("body-text", 50.0, 400.0, 25.0, 10.0),
            tf("1", 79.0, 403.5, 4.0, 10.0),
        ];
        let merged = extractor.merge_close_fragments(&frags);
        assert_eq!(
            merged.len(),
            1,
            "superscript within 5pt of baseline must merge in reconstruct path"
        );
        assert!(merged[0].text.contains("body-text"));
        assert!(merged[0].text.contains("1"));
    }

    #[test]
    fn merge_close_fragments_superscript_does_not_merge_in_legacy_path() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: false,
            ..Default::default()
        });
        // Legacy path: y_tol=1.0 fixed. A 3.5pt delta must NOT merge.
        let frags = vec![
            tf("body-text", 50.0, 400.0, 25.0, 10.0),
            tf("1", 79.0, 403.5, 4.0, 10.0),
        ];
        let merged = extractor.merge_close_fragments(&frags);
        assert_eq!(
            merged.len(),
            2,
            "3.5pt Y delta exceeds legacy 1.0pt threshold; superscript stays separate"
        );
    }

    #[test]
    fn merge_close_fragments_preserves_render_mode_boundaries() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            ..Default::default()
        });
        let visible = tf("visible", 50.0, 400.0, 25.0, 10.0);
        let mut hidden = tf("hidden", 75.0, 400.0, 20.0, 10.0);
        hidden.render_mode = TextRenderingMode::Invisible;

        let merged = extractor.merge_close_fragments(&[visible, hidden]);

        assert_eq!(merged.len(), 2, "close runs with different Tr must split");
    }

    #[test]
    fn merge_into_lines_preserves_render_mode_boundaries() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            ..Default::default()
        });
        let visible = tf("visible", 50.0, 400.0, 25.0, 10.0);
        let mut hidden = tf("hidden", 80.0, 400.0, 20.0, 10.0);
        hidden.render_mode = TextRenderingMode::Invisible;

        let lines = extractor.merge_into_lines(&[visible, hidden]);

        assert_eq!(
            lines.len(),
            2,
            "same-baseline runs with different Tr must split"
        );
    }

    #[test]
    fn merge_into_paragraphs_groups_consecutive_lines() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            ..Default::default()
        });
        // Three lines, 14pt leading (line height 12pt, gap 2pt)
        let lines = vec![
            tf("Line one.", 50.0, 400.0, 60.0, 12.0),
            tf("Line two.", 50.0, 386.0, 60.0, 12.0),
            tf("Line three.", 50.0, 372.0, 70.0, 12.0),
        ];
        let paragraphs = extractor.merge_into_paragraphs(&lines);
        assert_eq!(paragraphs.len(), 1);
        assert_eq!(paragraphs[0].text, "Line one.\nLine two.\nLine three.");
    }

    #[test]
    fn merge_into_paragraphs_splits_on_large_vertical_gap() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            ..Default::default()
        });
        let lines = vec![
            tf("P1L1.", 50.0, 400.0, 40.0, 12.0),
            tf("P1L2.", 50.0, 386.0, 40.0, 12.0),
            tf("P2L1.", 50.0, 300.0, 40.0, 12.0),
        ];
        let paragraphs = extractor.merge_into_paragraphs(&lines);
        assert_eq!(paragraphs.len(), 2);
        assert_eq!(paragraphs[0].text, "P1L1.\nP1L2.");
        assert_eq!(paragraphs[1].text, "P2L1.");
    }

    /// A heading is a different block from the body that follows it, even when
    /// the vertical gap is small enough to look like line spacing. Merging them
    /// destroys the two signals `partition` uses to classify a `Title`
    /// (font-size ratio and bold-short), so the heading text is never
    /// recoverable downstream (issue #436).
    #[test]
    fn merge_into_paragraphs_splits_on_font_size_change() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            ..Default::default()
        });
        // 20pt title at y=760, 10pt body line 40pt below: gap = 30pt, which is
        // exactly the 1.5 * median(20, 10) = 30pt vertical threshold, so only
        // the style change can separate them.
        let lines = vec![
            tf("Section Heading", 72.0, 760.0, 120.0, 20.0),
            tf("Body text of this section.", 72.0, 720.0, 150.0, 10.0),
        ];
        let paragraphs = extractor.merge_into_paragraphs(&lines);
        assert_eq!(
            paragraphs.len(),
            2,
            "font-size change must end the paragraph"
        );
        assert_eq!(paragraphs[0].text, "Section Heading");
        assert_eq!(paragraphs[0].font_size, 20.0);
        assert_eq!(paragraphs[1].text, "Body text of this section.");
    }

    /// Same size, different weight: the classic run-in bold heading. `partition`
    /// classifies it through `bold_short_title`, which needs the heading to
    /// survive extraction as its own fragment (issue #436).
    #[test]
    fn merge_into_paragraphs_splits_on_weight_change() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            ..Default::default()
        });
        let mut heading = tf("Overview", 72.0, 400.0, 60.0, 12.0);
        heading.is_bold = true;
        let lines = vec![heading, tf("Body line.", 72.0, 386.0, 60.0, 12.0)];
        let paragraphs = extractor.merge_into_paragraphs(&lines);
        assert_eq!(paragraphs.len(), 2, "weight change must end the paragraph");
        assert_eq!(paragraphs[0].text, "Overview");
        assert!(paragraphs[0].is_bold);
        assert_eq!(paragraphs[1].text, "Body line.");
    }

    #[test]
    fn merge_into_paragraphs_preserves_render_mode_boundaries() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            ..Default::default()
        });
        let visible = tf("Visible line.", 50.0, 400.0, 70.0, 12.0);
        let mut hidden = tf("Hidden line.", 50.0, 386.0, 70.0, 12.0);
        hidden.render_mode = TextRenderingMode::Invisible;

        let paragraphs = extractor.merge_into_paragraphs(&[visible, hidden]);

        assert_eq!(
            paragraphs.len(),
            2,
            "consecutive lines with different Tr must split"
        );
    }

    #[test]
    fn hyphen_wrap_fusion_preserves_render_mode_boundaries() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            merge_hyphenated: true,
            ..Default::default()
        });
        let visible = tf("visi-", 50.0, 400.0, 25.0, 10.0);
        let mut hidden = tf("ble", 50.0, 385.0, 15.0, 10.0);
        hidden.render_mode = TextRenderingMode::Invisible;

        let merged = extractor.merge_hyphenated_line_wraps_in_emission_order(vec![visible, hidden]);

        assert_eq!(merged.len(), 2, "hyphen wraps with different Tr must split");
        assert_eq!(merged[0].text, "visi-");
        assert_eq!(merged[1].text, "ble");
    }

    #[test]
    fn hyphen_wrap_fusion_drops_trailing_horizontal_whitespace() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            merge_hyphenated: true,
            ..Default::default()
        });
        let merged = extractor.merge_hyphenated_line_wraps_in_emission_order(vec![
            tf("visi- \t", 50.0, 400.0, 25.0, 10.0),
            tf("ble", 50.0, 385.0, 15.0, 10.0),
        ]);

        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].text, "visible");
    }

    #[test]
    fn reconstruct_text_from_fragments_drops_hyphen_trailing_horizontal_whitespace() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            merge_hyphenated: true,
            ..Default::default()
        });
        let text = extractor.reconstruct_text_from_fragments(&[
            tf("visi- \t", 50.0, 400.0, 25.0, 10.0),
            tf("ble", 50.0, 385.0, 15.0, 10.0),
        ]);

        assert_eq!(text, "visible");
    }

    /// Sub-point rounding (11.96pt vs 12pt from a scaled text matrix) is not a
    /// style change: the paragraph must stay whole.
    #[test]
    fn merge_into_paragraphs_tolerates_subpoint_font_size_jitter() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            ..Default::default()
        });
        let lines = vec![
            tf("Line one.", 50.0, 400.0, 60.0, 12.0),
            tf("Line two.", 50.0, 386.0, 60.0, 11.96),
        ];
        let paragraphs = extractor.merge_into_paragraphs(&lines);
        assert_eq!(
            paragraphs.len(),
            1,
            "0.3% size jitter is not a style change"
        );
        assert_eq!(paragraphs[0].text, "Line one.\nLine two.");
    }

    #[test]
    fn merge_into_paragraphs_drops_hyphen_when_merge_hyphenated() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            merge_hyphenated: true,
            ..Default::default()
        });
        let lines = vec![
            tf("Kryp-", 50.0, 400.0, 30.0, 12.0),
            tf("tographie", 50.0, 386.0, 60.0, 12.0),
        ];
        let paragraphs = extractor.merge_into_paragraphs(&lines);
        assert_eq!(paragraphs.len(), 1);
        assert_eq!(
            paragraphs[0].text, "Kryptographie",
            "hyphen elided, no newline inserted"
        );
    }

    #[test]
    fn merge_into_paragraphs_drops_hyphen_trailing_horizontal_whitespace() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            reconstruct_paragraphs: true,
            merge_hyphenated: true,
            ..Default::default()
        });
        let lines = vec![
            tf("Kryp- \t", 50.0, 400.0, 30.0, 12.0),
            tf("tographie", 50.0, 386.0, 60.0, 12.0),
        ];
        let paragraphs = extractor.merge_into_paragraphs(&lines);

        assert_eq!(paragraphs.len(), 1);
        assert_eq!(paragraphs[0].text, "Kryptographie");
    }

    #[test]
    fn decode_pdf_string_utf16be_bom_decodes_fi_ligature() {
        let bytes = [0xFE, 0xFF, 0x00, 0x66, 0x00, 0x69];
        assert_eq!(super::decode_pdf_string(&bytes), "fi");
    }

    #[test]
    fn decode_pdf_string_ascii_pdfdocencoding_passthrough() {
        let bytes = b"page 12";
        assert_eq!(super::decode_pdf_string(bytes), "page 12");
    }

    #[test]
    fn decode_pdf_string_empty_input_returns_empty() {
        assert_eq!(super::decode_pdf_string(&[]), "");
    }

    #[test]
    fn decode_pdf_string_lone_bom_returns_empty() {
        // BOM only, no code units after.
        assert_eq!(super::decode_pdf_string(&[0xFE, 0xFF]), "");
    }

    #[test]
    fn resolve_props_extracts_integer_mcid() {
        use std::collections::HashMap;

        use crate::parser::content::{MarkedContentProps, MarkedContentValue};
        let mut map = HashMap::new();
        map.insert("MCID".to_string(), MarkedContentValue::Integer(7));
        let props = MarkedContentProps::Inline(map);

        let (mcid, actual) = super::resolve_props(&props, None);
        assert_eq!(mcid, Some(7));
        assert_eq!(actual, None);
    }

    #[test]
    fn resolve_props_decodes_utf16be_actualtext() {
        use std::collections::HashMap;

        use crate::parser::content::{MarkedContentProps, MarkedContentValue};
        let mut map = HashMap::new();
        map.insert(
            "ActualText".to_string(),
            MarkedContentValue::String(vec![0xFE, 0xFF, 0x00, 0x66, 0x00, 0x69]),
        );
        let props = MarkedContentProps::Inline(map);

        let (mcid, actual) = super::resolve_props(&props, None);
        assert_eq!(mcid, None);
        assert_eq!(actual.as_deref(), Some("fi"));
    }

    #[test]
    fn resolve_props_returns_none_for_unresolvable_resource_ref() {
        use crate::parser::content::MarkedContentProps;
        let props = MarkedContentProps::ResourceRef("PropsName".to_string());
        let (mcid, actual) = super::resolve_props(&props, None);
        assert_eq!((mcid, actual), (None, None));
    }

    #[test]
    fn resolve_props_negative_mcid_rejected() {
        use std::collections::HashMap;

        use crate::parser::content::{MarkedContentProps, MarkedContentValue};
        // MCID is unsigned per ISO 32000-1; negative integer is malformed.
        let mut map = HashMap::new();
        map.insert("MCID".to_string(), MarkedContentValue::Integer(-1));
        let props = MarkedContentProps::Inline(map);

        let (mcid, _) = super::resolve_props(&props, None);
        assert_eq!(mcid, None);
    }

    #[test]
    fn resolve_props_resource_ref_overflow_mcid_rejected() {
        // ISO 32000-1 §14.7.4: MCID is an unsigned 32-bit integer. A
        // PdfObject::Integer holds an i64, so a malformed PDF can carry an
        // out-of-range MCID. The ResourceRef path must reject those rather
        // than wrap silently via `as u32`. Mirrors the Inline-path guard
        // already covered by `resolve_props_negative_mcid_rejected`.
        use crate::parser::content::MarkedContentProps;
        use crate::parser::objects::{PdfDictionary, PdfObject};

        let mut inner = PdfDictionary::new();
        inner.insert("MCID".to_string(), PdfObject::Integer(i64::MAX));

        let mut properties = PdfDictionary::new();
        properties.insert("PropsName".to_string(), PdfObject::Dictionary(inner));

        let props = MarkedContentProps::ResourceRef("PropsName".to_string());
        let (mcid, _) = super::resolve_props(&props, Some(&properties));
        assert_eq!(mcid, None);
    }

    #[test]
    fn sort_and_merge_fragments_nan_y_does_not_swallow_other_lines() {
        // A fragment with a non-finite Y (reachable from a degenerate text
        // matrix in a malformed PDF) must not chain every remaining fragment
        // into one pseudo-line. The tolerance filter compares with `< tol`; a
        // `>= tol` phrasing would let a NaN anchor never terminate the line,
        // collapsing the whole page into a single X-sorted "line".
        let extractor = TextExtractor::with_options(ExtractionOptions::default());

        // Four well-separated lines whose X order is the reverse of their Y
        // (reading) order: if the NaN anchor swallows the rest, they get
        // re-sorted purely by X into D,C,B,A instead of the reading order.
        let mut fragments = vec![
            tf("A", 400.0, f64::NAN, 10.0, 12.0),
            tf("B", 300.0, 500.0, 10.0, 12.0),
            tf("C", 200.0, 300.0, 10.0, 12.0),
            tf("D", 100.0, 100.0, 10.0, 12.0),
        ];
        extractor.sort_and_merge_fragments(&mut fragments, false);

        let order: Vec<&str> = fragments.iter().map(|f| f.text.as_str()).collect();
        assert_eq!(
            order,
            vec!["A", "B", "C", "D"],
            "NaN-Y fragment must stay its own line; the finite lines keep \
             top-to-bottom reading order instead of collapsing to X order"
        );
    }

    #[test]
    fn sort_and_merge_fragments_keeps_emission_regions_atomic() {
        let extractor = TextExtractor::with_options(ExtractionOptions::default());

        // Region 0 is a normal top-to-bottom footer. Region 1 is an overlay
        // emitted later: its first line jumps back up the page, while its
        // second line falls numerically between the footer's two lines. A
        // page-wide Y-sort would produce body-1, overlay-1, overlay-2, body-2.
        let mut fragments = vec![
            tf("body-1", 50.0, 45.0, 40.0, 10.0),
            tf("body-2", 50.0, 30.0, 40.0, 10.0),
            tf("overlay-1", 250.0, 50.0, 60.0, 10.0),
            tf("overlay-2", 250.0, 35.0, 60.0, 10.0),
        ];

        extractor.sort_and_merge_fragments(&mut fragments, false);

        let order: Vec<&str> = fragments.iter().map(|f| f.text.as_str()).collect();
        assert_eq!(
            order,
            vec!["body-1", "body-2", "overlay-1", "overlay-2"],
            "positional sorting must not interleave independent emission regions"
        );
    }

    #[test]
    fn sort_and_merge_fragments_uses_mcid_as_a_region_boundary() {
        let extractor = TextExtractor::with_options(ExtractionOptions::default());
        let mut fragments = vec![
            tf("body-1", 50.0, 45.0, 40.0, 10.0),
            tf("body-2", 50.0, 30.0, 40.0, 10.0),
            // The small Y increase is below assign_row_ids' reset threshold;
            // MCID ownership must still keep this overlay independent.
            tf("overlay", 250.0, 33.0, 60.0, 10.0),
        ];
        fragments[0].mcid = Some(7);
        fragments[1].mcid = Some(7);
        fragments[2].mcid = Some(8);

        extractor.sort_and_merge_fragments(&mut fragments, false);

        let order: Vec<&str> = fragments.iter().map(|f| f.text.as_str()).collect();
        assert_eq!(order, vec!["body-1", "body-2", "overlay"]);
    }

    #[test]
    fn column_detection_does_not_join_independent_layout_regions() {
        let extractor = TextExtractor::with_options(ExtractionOptions {
            detect_columns: true,
            ..Default::default()
        });
        let mut fragments = vec![
            tf("a1", 0.0, 100.0, 10.0, 10.0),
            tf("b1", 100.0, 100.0, 10.0, 10.0),
            tf("a2", 0.0, 80.0, 10.0, 10.0),
            tf("b2", 100.0, 80.0, 10.0, 10.0),
            // A later overlay repeats the same column corridor and overlaps
            // the first region's Y span. Column detection must not combine
            // both into one column-major block.
            tf("c1", 0.0, 103.0, 10.0, 10.0),
            tf("d1", 100.0, 103.0, 10.0, 10.0),
            tf("c2", 0.0, 83.0, 10.0, 10.0),
            tf("d2", 100.0, 83.0, 10.0, 10.0),
        ];

        extractor.sort_and_merge_fragments(&mut fragments, false);

        let order: Vec<&str> = fragments.iter().map(|f| f.text.as_str()).collect();
        assert_eq!(order, vec!["a1", "a2", "b1", "b2", "c1", "c2", "d1", "d2"]);
    }
}
