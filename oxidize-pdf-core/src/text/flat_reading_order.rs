//! Flat-path reading order (issue #448).
//!
//! The default `.text` flat path emits fragments in content-stream order,
//! which transposes multi-column and out-of-order layouts. This module is the
//! isolated ordering primitive: a pure function from line-group boxes to a
//! permutation of their indices. It is deliberately decoupled from
//! `extraction.rs` — the wiring into the show-text arms is a separate, later
//! step (design doc §5.8) that rebases onto #456.
//!
//! Two properties set it apart from the pre-existing
//! [`crate::pipeline::reading_order::XYCutReadingOrder`], which serves the
//! partition/Element pipeline and is unsuitable here:
//!
//! - **Scale-relative significance** (§5.4). A gap counts as a column gutter or
//!   a section break only when it exceeds a multiple of the region's median
//!   glyph size, never an absolute point threshold. The absolute `min_gap` of
//!   the existing cut is the exact bug family that motivated #448.
//! - **Configurable leaf** (§5.4, issues #899/#957). A region the cut cannot
//!   split is ordered per [`CutConfig::leaf`] ([`LeafOrder`]): `Stream` emits
//!   it in content-stream order (behaviour through 5.9.0, the shipped default
//!   since #957); `Bands` divides it into horizontal bands (boxes whose
//!   vertical intervals overlap within tolerance) ordered top-to-bottom, with
//!   content-stream order preserved within each band — the #899 recovery of a
//!   shuffled single-column stream. The two orders are equally *plausible* on
//!   real corpora and no ground-truth-free signal picks between them: on the
//!   sealed OmniDocBench v1.0 run banding improved 90 pages and regressed 112,
//!   with overlapping violation-rate signatures (`docs/benchmarks/
//!   bracketing-5.9.1/README.md`). That measurement is why the default is
//!   `Stream` and why there is no `Auto`.
//!   `Bands` diverges from the stream only between vertically stacked bands,
//!   never inside a shared band, and the #899 probe preferred it to a fully
//!   geometric leaf (−17% vs −13% misplaced rate; figures recorded in
//!   `research/issue-899-reading-order` at `b6df72e7`).

use crate::text::extraction::LeafOrder;

/// A box the flat-path orderer permutes: one per line group (§5.1).
///
/// Coordinates are page space with `/Rotate` already applied by the caller
/// (§5.3), so the orderer never looks at rotation itself. PDF convention: `y`
/// grows upward, `min_y` is the bottom edge and `max_y` the top edge.
///
/// Caller shape: `record_line_group` builds each text run as a font-sized
/// interval `[y, y + font_size]` and the group box is the union of its runs'
/// intervals, so a single-run (or single-baseline) group is font-sized while a
/// merged group can be taller. The band tolerance in [`leaf_bands`] reads
/// against the smaller of the two joining heights, i.e. "a fifth of a line"
/// holds exactly for the uniform case.
///
/// A well-formed box has `min_x <= max_x` and `min_y <= max_y`. An inverted box
/// (e.g. from a negative-scale CTM upstream) is not rejected: the orderer
/// degrades any region it cannot actually divide to stream order, so inverted
/// input yields a valid permutation rather than a panic or a hang.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OrderBox {
    /// Left edge.
    pub min_x: f64,
    /// Right edge.
    pub max_x: f64,
    /// Bottom edge (PDF space: smaller y is lower on the page).
    pub min_y: f64,
    /// Top edge.
    pub max_y: f64,
    /// Representative glyph size of the group; the unit for the gutter and the
    /// line-break scale in [`CutConfig`].
    pub font_size: f64,
}

/// Scale-relative cut thresholds (§5.4). A gap must exceed `k ×` the region's
/// median [`OrderBox::font_size`] to be taken as a significant cut. One
/// constant per axis, calibrated against the order gate — the calibration is
/// deferred until #456/#458 land, so these stay parameters, not constants.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CutConfig {
    /// Horizontal gutter significance, in multiples of the median glyph size.
    pub horizontal_k: f64,
    /// Vertical section-break significance, in multiples of the median glyph
    /// size.
    pub vertical_k: f64,
    /// Band join tolerance, in multiples of the smaller box height (the leaf
    /// rule of §5.4, #899). Same calibration-deferral policy as the two cut
    /// thresholds; [`BAND_TOLERANCE_FACTOR`] is the calibrated default.
    /// Ignored under [`LeafOrder::Stream`].
    pub band_k: f64,
    /// How an unsplittable leaf is ordered (issue #957): stream order, or the
    /// #899 top-to-bottom band reading. See [`LeafOrder`].
    pub leaf: LeafOrder,
}

/// Order line-group boxes and return a permutation of `0..boxes.len()`.
///
/// The recursion cuts on whichever axis carries the widest scale-relative gap;
/// a region with no significant gap is a leaf, ordered per `cfg.leaf` (see
/// [`LeafOrder`]). With [`LeafOrder::Stream`] a leaf comes back in
/// content-stream order; with [`LeafOrder::Bands`] it is emitted band-by-band,
/// top-to-bottom, with stream order inside each band. A stream already emitted
/// in visual, line-by-line order therefore returns the identity permutation.
pub(crate) fn reading_order(boxes: &[OrderBox], cfg: &CutConfig) -> Vec<usize> {
    let mut order = Vec::with_capacity(boxes.len());
    let indices: Vec<usize> = (0..boxes.len()).collect();
    cut_recursive(boxes, &indices, cfg, &mut order);
    order
}

/// The scale unit for a region: the median glyph size of its boxes. Returns
/// `None` for an empty region or a non-positive median (degenerate input),
/// which forces the region to be treated as a leaf rather than dividing by a
/// meaningless scale (§5.5 guard 6).
fn median_font_size(boxes: &[OrderBox], indices: &[usize]) -> Option<f64> {
    if indices.is_empty() {
        return None;
    }
    let mut sizes: Vec<f64> = indices.iter().map(|&i| boxes[i].font_size).collect();
    sizes.sort_by(|a, b| a.total_cmp(b));
    let median = sizes[sizes.len() / 2];
    (median.is_finite() && median > 0.0).then_some(median)
}

/// Recursively cut `indices` and append the resulting reading order to `order`.
fn cut_recursive(boxes: &[OrderBox], indices: &[usize], cfg: &CutConfig, order: &mut Vec<usize>) {
    if indices.len() <= 1 {
        order.extend_from_slice(indices);
        return;
    }
    let Some(scale) = median_font_size(boxes, indices) else {
        emit_leaf(boxes, indices, cfg, order);
        return;
    };

    // A column gutter (gap along X) is judged against `horizontal_k`; a section
    // break (gap along Y) against `vertical_k`. Take whichever significant cut
    // carries the wider scale-relative gap (§5.4, "hueco más ancho").
    let column = find_column_gap(boxes, indices).filter(|c| c.ratio(scale) >= cfg.horizontal_k);
    let section = find_section_gap(boxes, indices).filter(|c| c.ratio(scale) >= cfg.vertical_k);

    let choose_column = match (&column, &section) {
        (Some(c), Some(s)) => c.ratio(scale) >= s.ratio(scale),
        (Some(_), None) => true,
        (None, Some(_)) => false,
        (None, None) => {
            emit_leaf(boxes, indices, cfg, order);
            return;
        }
    };

    if choose_column {
        let (left, right) = partition_x(boxes, indices, column.unwrap().split);
        // A gap can exist yet fail to divide the region when a box center lands
        // on the far side of the split — an inverted box (min > max, from a
        // negative-scale CTM upstream) puts its center outside [min, max]. Then
        // one half equals `indices` and the recursion never shrinks, so degrade
        // to a leaf. This makes termination unconditional, independent of any
        // geometric precondition on untrusted input.
        if left.is_empty() || right.is_empty() {
            emit_leaf(boxes, indices, cfg, order);
            return;
        }
        // Left column before right column.
        cut_recursive(boxes, &left, cfg, order);
        cut_recursive(boxes, &right, cfg, order);
    } else {
        let (top, bottom) = partition_y(boxes, indices, section.unwrap().split);
        if top.is_empty() || bottom.is_empty() {
            emit_leaf(boxes, indices, cfg, order);
            return;
        }
        // Higher-on-the-page section before lower.
        cut_recursive(boxes, &top, cfg, order);
        cut_recursive(boxes, &bottom, cfg, order);
    }
}

/// Band join tolerance, as a factor of the smaller box height: the calibrated
/// default for [`CutConfig::band_k`]. The number is borrowed from the
/// positioned path's line-grouping tolerance (`merge_into_lines` in
/// `extraction.rs`): the same `0.2` factor, a different comparison shape. The
/// band join widens a one-sided interval-overlap test against a growing band
/// top; the positioned path anchors to the line head and compares absolute
/// baseline distance. Recalibrating one does not move the other, and neither
/// is tested by the other's suite. For equal-size groups the join threshold
/// follows directly: consecutive bands appear only when the bottom-edge pitch
/// exceeds 1.2x the box height.
pub(crate) const BAND_TOLERANCE_FACTOR: f64 = 0.2;

/// One horizontal band of a leaf: the merged vertical interval and the
/// indices of the boxes that joined it, in sweep order.
struct Band {
    bottom: f64,
    top: f64,
    members: Vec<usize>,
}

/// Group a leaf's boxes into horizontal bands, bottom band first, or return
/// `None` when any box lacks a finite, non-inverted Y interval (the guards of
/// §5.5: a degenerate leaf must fall back to pure stream order). The ascending
/// sweep merges touching or overlapping intervals: box `b` joins the current
/// band when `b.min_y` reaches the band top within [`CutConfig::band_k`] of
/// the smaller height; band tops grow as boxes join.
fn leaf_bands(boxes: &[OrderBox], indices: &[usize], cfg: &CutConfig) -> Option<Vec<Band>> {
    if indices.iter().any(|&i| {
        let b = &boxes[i];
        !(b.min_y.is_finite() && b.max_y.is_finite() && b.min_y <= b.max_y)
    }) {
        return None;
    }
    let mut by_bottom = indices.to_vec();
    by_bottom.sort_by(|&a, &b| boxes[a].min_y.total_cmp(&boxes[b].min_y));
    let mut bands: Vec<Band> = Vec::new();
    for i in by_bottom {
        let b = &boxes[i];
        if let Some(band) = bands.last_mut().filter(|band| {
            let tol = cfg.band_k * (b.max_y - b.min_y).min(band.top - band.bottom);
            b.min_y <= band.top + tol
        }) {
            band.top = band.top.max(b.max_y);
            band.members.push(i);
        } else {
            bands.push(Band {
                bottom: b.min_y,
                top: b.max_y,
                members: vec![i],
            });
        }
    }
    Some(bands)
}

/// A leaf region: no significant cut. Under [`LeafOrder::Stream`] the boxes
/// come back in content-stream order (§5.4, the contract through 5.9.0,
/// restored as the default by #957). Under [`LeafOrder::Bands`] they are
/// grouped into horizontal bands (see [`leaf_bands`]) and the bands are
/// emitted top-to-bottom, stream order within each band; degenerate leaves
/// (a non-finite or inverted Y interval) fall back to pure stream order so
/// the guards of §5.5 keep holding.
fn emit_leaf(boxes: &[OrderBox], indices: &[usize], cfg: &CutConfig, order: &mut Vec<usize>) {
    if matches!(cfg.leaf, LeafOrder::Stream) {
        let mut leaf = indices.to_vec();
        leaf.sort_unstable();
        order.extend(leaf);
        return;
    }
    let Some(bands) = leaf_bands(boxes, indices, cfg) else {
        let mut leaf = indices.to_vec();
        leaf.sort_unstable();
        order.extend(leaf);
        return;
    };
    // Bands were built bottom-to-top; reading goes top-to-bottom. The in-band
    // sort is load-bearing: the sweep visits boxes by bottom edge, which is
    // not index order whenever two boxes of one band swap vertical position
    // relative to their stream order.
    for mut band in bands.into_iter().rev() {
        band.members.sort_unstable(); // stream order within the band
        order.append(&mut band.members);
    }
}

/// A candidate cut: the absolute gap width and the coordinate to split at.
struct Gap {
    width: f64,
    split: f64,
}

impl Gap {
    fn ratio(&self, scale: f64) -> f64 {
        self.width / scale
    }
}

/// Largest whitespace gap along X (a column gutter). Sweeps left to right
/// tracking the running maximum right edge, so a short box nested inside a tall
/// column does not open a spurious gap.
fn find_column_gap(boxes: &[OrderBox], indices: &[usize]) -> Option<Gap> {
    let mut edges: Vec<(f64, f64)> = indices
        .iter()
        .map(|&i| (boxes[i].min_x, boxes[i].max_x))
        .collect();
    edges.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut max_gap = 0.0f64;
    let mut split = 0.0f64;
    let mut max_right = edges[0].1;
    for window in edges.windows(2) {
        let next_left = window[1].0;
        let gap = next_left - max_right;
        if gap > max_gap {
            max_gap = gap;
            split = max_right + gap / 2.0;
        }
        max_right = max_right.max(window[1].1);
    }
    (max_gap > 0.0).then_some(Gap {
        width: max_gap,
        split,
    })
}

/// Largest whitespace gap along Y (a section break). PDF space is y-up, so the
/// sweep runs top (large y) to bottom, tracking the running minimum bottom edge.
fn find_section_gap(boxes: &[OrderBox], indices: &[usize]) -> Option<Gap> {
    let mut edges: Vec<(f64, f64)> = indices
        .iter()
        .map(|&i| (boxes[i].min_y, boxes[i].max_y))
        .collect();
    // Sort by top edge descending (topmost first).
    edges.sort_by(|a, b| b.1.total_cmp(&a.1));

    let mut max_gap = 0.0f64;
    let mut split = 0.0f64;
    let mut min_bottom = edges[0].0;
    for window in edges.windows(2) {
        let next_top = window[1].1;
        let gap = min_bottom - next_top;
        if gap > max_gap {
            max_gap = gap;
            split = next_top + gap / 2.0;
        }
        min_bottom = min_bottom.min(window[1].0);
    }
    (max_gap > 0.0).then_some(Gap {
        width: max_gap,
        split,
    })
}

/// Split a region into (left, right) by box-center X against `split`. Both
/// partitions preserve the input order of `indices`.
fn partition_x(boxes: &[OrderBox], indices: &[usize], split: f64) -> (Vec<usize>, Vec<usize>) {
    indices
        .iter()
        .partition(|&&i| (boxes[i].min_x + boxes[i].max_x) / 2.0 < split)
}

/// Split a region into (top, bottom) by box-center Y against `split`. Top is the
/// higher-on-the-page half (larger y). Both partitions preserve input order.
fn partition_y(boxes: &[OrderBox], indices: &[usize], split: f64) -> (Vec<usize>, Vec<usize>) {
    indices
        .iter()
        .partition(|&&i| (boxes[i].min_y + boxes[i].max_y) / 2.0 >= split)
}
