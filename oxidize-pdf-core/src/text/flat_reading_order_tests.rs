//! Guards for the flat-path reading-order primitive (issue #448, design §5.5).
//! Every test constructs synthetic line-group boxes so the expected permutation
//! is unambiguous and the orderer is exercised as the pure function it is.

use super::flat_reading_order::{reading_order, CutConfig, OrderBox};
use crate::text::extraction::LeafOrder;

/// A single-line box `font_size` tall at the given left/bottom corner.
fn line(min_x: f64, bottom_y: f64, width: f64, font_size: f64) -> OrderBox {
    OrderBox {
        min_x,
        max_x: min_x + width,
        min_y: bottom_y,
        max_y: bottom_y + font_size,
        font_size,
    }
}

fn cfg() -> CutConfig {
    CutConfig {
        horizontal_k: 1.0,
        vertical_k: 1.5,
        band_k: super::flat_reading_order::BAND_TOLERANCE_FACTOR,
        leaf: LeafOrder::Bands,
    }
}

/// #957: the shipped default leaf order restores the through-5.9.0 contract.
/// The same stacked-leaf input that [`cfg`] reorders top-to-bottom must come
/// back strictly in content-stream order under `LeafOrder::Stream`, as a
/// valid permutation with an identical multiset (reordering, never corruption).
#[test]
fn stream_leaf_keeps_content_stream_order_and_only_permutes() {
    // A stacked single column the cut cannot split: consecutive bottom-edge
    // pitch 13pt is under vertical_k (1.5x10=15) so no section break fires,
    // yet it exceeds the 1.2x-height band join threshold, so #899 banding
    // would reorder it. Stream order here is bottom-to-top emission.
    let boxes = vec![
        line(50.0, 100.0, 200.0, 10.0), // stream 0, lowest
        line(50.0, 113.0, 200.0, 10.0), // stream 1
        line(50.0, 126.0, 200.0, 10.0), // stream 2
        line(50.0, 139.0, 200.0, 10.0), // stream 3, highest
    ];
    let stream_cfg = CutConfig {
        leaf: LeafOrder::Stream,
        ..cfg()
    };
    assert_eq!(
        reading_order(&boxes, &stream_cfg),
        vec![0, 1, 2, 3],
        "Stream leaf must not move a stacked region the cut cannot split"
    );
    let banded = reading_order(&boxes, &cfg());
    assert_eq!(banded.len(), boxes.len(), "both modes emit a permutation");
    assert_eq!(
        banded,
        vec![3, 2, 1, 0],
        "Bands still reorders this leaf top-to-bottom"
    );
}

/// §5.5 guard 4: two columns whose lines are drawn right-column-first must come
/// out left-column-first. Ablation teeth: with the stub identity permutation
/// this fails, proving the ordering is what fixes it.
#[test]
fn two_columns_drawn_right_first_come_out_left_first() {
    // font 10, gutter = 350 - 150 = 200 pt = 20x the glyph size.
    let boxes = vec![
        line(350.0, 700.0, 100.0, 10.0), // right col, top    (stream 0)
        line(350.0, 680.0, 100.0, 10.0), // right col, bottom (stream 1)
        line(50.0, 700.0, 100.0, 10.0),  // left col,  top    (stream 2)
        line(50.0, 680.0, 100.0, 10.0),  // left col,  bottom (stream 3)
    ];
    assert_eq!(reading_order(&boxes, &cfg()), vec![2, 3, 0, 1]);
}

/// A section break (gap along Y) drawn bottom-block-first must come out
/// top-block-first. Drives the horizontal cut; without it this stays [0,1,2,3].
#[test]
fn stacked_sections_drawn_bottom_first_come_out_top_first() {
    // Two single-column blocks. Bottom block near y=100, top block near y=700;
    // the 570 pt gap is 57x the glyph size. Stream lists the bottom one first.
    let boxes = vec![
        line(50.0, 100.0, 200.0, 10.0), // bottom block, upper line (stream 0)
        line(50.0, 80.0, 200.0, 10.0),  // bottom block, lower line (stream 1)
        line(50.0, 700.0, 200.0, 10.0), // top block, upper line    (stream 2)
        line(50.0, 680.0, 200.0, 10.0), // top block, lower line    (stream 3)
    ];
    assert_eq!(reading_order(&boxes, &cfg()), vec![2, 3, 0, 1]);
}

/// §5.5 guard 1: the output is always a permutation of the input indices — no
/// box created, dropped or duplicated — whatever the layout.
#[test]
fn output_is_always_a_permutation() {
    // A two-column page with a section break inside each column: exercises both
    // axes and the recursion.
    let boxes = vec![
        line(350.0, 700.0, 100.0, 10.0),
        line(350.0, 300.0, 100.0, 10.0),
        line(50.0, 700.0, 100.0, 10.0),
        line(50.0, 300.0, 100.0, 10.0),
        line(50.0, 690.0, 100.0, 10.0),
    ];
    let order = reading_order(&boxes, &cfg());
    let mut sorted = order.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, (0..boxes.len()).collect::<Vec<_>>());
}

/// §5.2 precondition: a single column already in top-to-bottom stream order is
/// returned unchanged (identity), which is what lets the caller emit verbatim.
#[test]
fn single_column_in_reading_order_is_the_identity_permutation() {
    let boxes = vec![
        line(50.0, 700.0, 200.0, 10.0),
        line(50.0, 686.0, 200.0, 10.0),
        line(50.0, 672.0, 200.0, 10.0),
        line(50.0, 658.0, 200.0, 10.0),
    ];
    assert_eq!(reading_order(&boxes, &cfg()), vec![0, 1, 2, 3]);
}

/// §5.5 guard 5: the gutter threshold has teeth on both sides. The same
/// reversed two-column input splits when `horizontal_k` is small and does NOT
/// split (stays in stream order) when it is large enough that the gutter no
/// longer clears the bar.
#[test]
fn horizontal_threshold_degrades_on_both_sides() {
    // Gutter (right edge of left box to left edge of right box) = 190 - 170
    // = 20 pt = 2x the glyph size.
    let boxes = vec![
        line(190.0, 700.0, 20.0, 10.0), // right col, x in [190,210] (stream 0)
        line(150.0, 700.0, 20.0, 10.0), // left col,  x in [150,170] (stream 1)
    ];
    let split = cfg();
    let no_split = CutConfig {
        horizontal_k: 3.0,
        ..cfg()
    };
    assert_eq!(
        reading_order(&boxes, &split),
        vec![1, 0],
        "gutter 2x median glyph clears horizontal_k=1.0, so the columns split"
    );
    assert_eq!(
        reading_order(&boxes, &no_split),
        vec![0, 1],
        "gutter 2x median glyph is below horizontal_k=3.0, so stream order stands"
    );
}

/// §5.5 guard 5, vertical axis, superseded by #899: `vertical_k` no longer
/// restores stream order inside a leaf — a stacked leaf comes out top-to-
/// bottom regardless of the threshold, which is exactly the defect this fixes.
/// The threshold still decides whether the cut splits (and which axis wins).
#[test]
fn stacked_leaf_orders_top_to_bottom_regardless_of_vertical_k() {
    // Vertical gap between the two blocks = 700 - 660 = 40 pt = 4x glyph size.
    // Stream order lists the lower block first.
    let boxes = vec![
        line(50.0, 640.0, 200.0, 10.0), // lower block, upper line (stream 0)
        line(50.0, 620.0, 200.0, 10.0), // lower block, lower line (stream 1)
        line(50.0, 700.0, 200.0, 10.0), // upper block            (stream 2)
    ];
    let split = cfg();
    let no_split = CutConfig {
        vertical_k: 6.0,
        ..cfg()
    };
    assert_eq!(
        reading_order(&boxes, &split),
        vec![2, 0, 1],
        "section gap 4x median glyph clears vertical_k=1.5, so the blocks split"
    );
    assert_eq!(
        reading_order(&boxes, &no_split),
        vec![2, 0, 1],
        "below vertical_k=6.0 the leaf still reads top-to-bottom in bands (#899)"
    );
}

/// #899: band ordering never re-sorts within a band; two fragments sharing one
/// vertical interval keep their emission order even when the band as a whole
/// moves.
#[test]
fn band_ordering_preserves_stream_order_within_a_band() {
    // Box 3 (644) sits inside B_low's grown top (650): the raw overlap joins
    // it, the tolerance plays no role in this fixture.
    let boxes = vec![
        line(50.0, 640.0, 200.0, 10.0), // band B_low, first emitted   (0)
        line(150.0, 640.0, 50.0, 10.0), // band B_low, continuation    (1)
        line(50.0, 700.0, 200.0, 10.0), // band B_top                  (2)
        line(50.0, 644.0, 200.0, 10.0), // inside B_low outright       (3)
    ];
    let order = reading_order(&boxes, &cfg());
    assert_eq!(order, vec![2, 0, 1, 3], "top band first; B_low keeps 0,1,3");
}

/// #899 review finding 5: the in-band sort is load-bearing, not decoration.
/// The sweep visits boxes by bottom edge, so when stream order does not follow
/// vertical order inside one band, the band members must still be re-sorted to
/// stream order before emission. Deleting that sort emits the sweep order
/// [1, 0, 2] for the lower band instead of [0, 1, 2]. (Boxes with equal
/// `min_y` cannot pin this: the stable sweep already keeps them in input,
/// hence index, order.)
#[test]
fn band_members_sort_to_stream_order_not_sweep_order() {
    let boxes = vec![
        line(50.0, 642.0, 200.0, 10.0), // lower band, second from below (0)
        line(50.0, 640.0, 200.0, 10.0), // lower band, lowest            (1)
        line(50.0, 644.0, 200.0, 10.0), // lower band, highest           (2)
        line(50.0, 700.0, 200.0, 10.0), // separate band above, last     (3)
    ];
    // The 46 pt gap (4.6x glyph) is a section break, so {3} and {0,1,2} are
    // separate regions; the lower region is one indivisible leaf band.
    assert_eq!(reading_order(&boxes, &cfg()), vec![3, 0, 1, 2]);
}

/// #899 review finding 6: bracket the [`CutConfig::band_k`] window with
/// two boxes 10 pt tall (default band_k 0.2, tol 2.0 pt). The join test is
/// inclusive, so the pair pins the surviving factor window to [0.15, 0.45):
/// a 1.5 pt gap joins only for band_k >= 0.15 (shrinking below fails here),
/// and a 4.5 pt gap splits only for band_k < 0.45 (reaching 0.45 already
/// joins, failing the split assert). Both gaps (ratios 0.15 / 0.45) stay
/// under `vertical_k`, so neither fixture takes the cut path and both
/// exercise the band join directly.
#[test]
fn band_tolerance_window_brackets_join_and_split() {
    let joins = vec![
        line(50.0, 640.0, 200.0, 10.0), // (0) below (1) by a 1.5 pt gap
        line(50.0, 651.5, 200.0, 10.0), // (1) joins within tol 2
    ];
    assert_eq!(
        reading_order(&joins, &cfg()),
        vec![0, 1],
        "gap 1.5 <= tol 2: one band, stream order stands"
    );

    let splits = vec![
        line(50.0, 640.0, 200.0, 10.0), // (0) below (1) by a 4.5 pt gap
        line(50.0, 654.5, 200.0, 10.0), // (1) beyond tol 2: its own band
    ];
    assert_eq!(
        reading_order(&splits, &cfg()),
        vec![1, 0],
        "gap 4.5 > tol 2: two bands, top band first"
    );
}

/// #899 QR2 finding 5: the band tolerance is a calibration knob, not a welded
/// constant. The 4.5 pt split above is decided by the default `band_k` (0.2,
/// tol 2.0); raising the knob to 0.5 (tol 5.0) must join the pair into one
/// band and keep stream order. Same region, no cut fires (ratio 0.45 <
/// `vertical_k`), so the only thing that changed is the knob.
#[test]
fn band_knob_moves_the_window() {
    let boxes = vec![
        line(50.0, 640.0, 200.0, 10.0), // lower box (0)
        line(50.0, 654.5, 200.0, 10.0), // 4.5 pt above (1): default splits
    ];
    let infl = CutConfig {
        band_k: 0.5,
        ..cfg()
    };
    assert_eq!(reading_order(&boxes, &cfg()), vec![1, 0]);
    assert_eq!(reading_order(&boxes, &infl), vec![0, 1]);
}

/// #899 review finding 10: the Y-cut keeps teeth independent of the band
/// fallback. A stacked two-column page (two sections, each a left/right pair)
/// must read section-major: the section cut (59x glyph) wins over the column
/// cut (20x glyph), then each section cuts by column. Stubbing
/// `find_section_gap` to `None` cascades column-first and interleaves the
/// sections ([1, 0, 3, 2]), which this fixture rejects.
#[test]
fn stacked_two_column_page_reads_section_major() {
    let boxes = vec![
        line(50.0, 100.0, 100.0, 10.0),  // bottom-left  (0), emitted first
        line(50.0, 700.0, 100.0, 10.0),  // top-left     (1)
        line(350.0, 100.0, 100.0, 10.0), // bottom-right (2)
        line(350.0, 700.0, 100.0, 10.0), // top-right    (3)
    ];
    assert_eq!(reading_order(&boxes, &cfg()), vec![1, 3, 0, 2]);
}

/// QR of #936 finding 1: the degenerate-leaf guard is load-bearing. The sweep
/// visits boxes by `min_y`, so an inverted box (min_y 654 > max_y 646, a
/// negative-scale CTM upstream) would otherwise sit in its own top band above
/// the (0,1) group (bottom 640, top 655: the inverted box fails the join at
/// any tolerance because its own height is negative), and the leaf would read
/// [2, 0, 1]. The guard instead degrades the whole leaf to stream order.
/// Deleting the guard keeps every other test green (verified by mutation in
/// the QR); this fixture is the one that must fail.
#[test]
fn degenerate_leaf_falls_back_to_stream_order() {
    let boxes = vec![
        line(50.0, 640.0, 200.0, 10.0), // (0) 640..650
        line(50.0, 645.0, 200.0, 10.0), // (1) 645..655, overlaps (0)
        OrderBox {
            min_x: 50.0,
            max_x: 250.0,
            min_y: 654.0,
            max_y: 646.0,
            font_size: 10.0,
        }, // (2) inverted Y interval
    ];
    // No cut fires (identical X extents, no positive Y gap), so this is the
    // leaf path end to end.
    assert_eq!(reading_order(&boxes, &cfg()), vec![0, 1, 2]);
}

/// §5.5 guard 6 (adversarial): degenerate inputs must not panic and must still
/// return a valid permutation.
#[test]
fn adversarial_inputs_do_not_panic() {
    // Empty.
    assert_eq!(reading_order(&[], &cfg()), Vec::<usize>::new());
    // Single box.
    assert_eq!(
        reading_order(&[line(0.0, 0.0, 10.0, 10.0)], &cfg()),
        vec![0]
    );
    // All boxes at the same position (no gap on either axis) -> stream order.
    let coincident = vec![
        line(10.0, 10.0, 5.0, 10.0),
        line(10.0, 10.0, 5.0, 10.0),
        line(10.0, 10.0, 5.0, 10.0),
    ];
    assert_eq!(reading_order(&coincident, &cfg()), vec![0, 1, 2]);
    // Non-positive font size (degenerate scale) -> leaf, no division by it.
    let zero_font = vec![
        OrderBox {
            min_x: 300.0,
            max_x: 400.0,
            min_y: 0.0,
            max_y: 0.0,
            font_size: 0.0,
        },
        OrderBox {
            min_x: 0.0,
            max_x: 100.0,
            min_y: 0.0,
            max_y: 0.0,
            font_size: 0.0,
        },
    ];
    assert_eq!(reading_order(&zero_font, &cfg()), vec![0, 1]);
    // Overlapping boxes.
    let overlap = vec![line(0.0, 100.0, 300.0, 10.0), line(50.0, 98.0, 300.0, 10.0)];
    let order = reading_order(&overlap, &cfg());
    let mut sorted = order.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, vec![0, 1]);
    // NaN coordinates (a degenerate CTM upstream) must not panic; total_cmp
    // orders NaN deterministically, so the result is still a permutation.
    let nan = vec![
        OrderBox {
            min_x: f64::NAN,
            max_x: f64::NAN,
            min_y: 0.0,
            max_y: 10.0,
            font_size: 10.0,
        },
        line(0.0, 0.0, 10.0, 10.0),
    ];
    let order = reading_order(&nan, &cfg());
    let mut sorted = order.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, vec![0, 1]);
}

/// §5.5 guard 6: a box with `min > max` (a negative-scale CTM upstream) must not
/// send the recursion into an infinite loop. The gap/split are computed from
/// `min`/`max` separately but the partition uses the box center, which for an
/// inverted box falls outside `[min, max]` — so a naive cut can put every box on
/// one side and recurse on the same set forever. The orderer must degrade such a
/// region to a leaf and terminate with a valid permutation.
#[test]
fn inverted_boxes_do_not_recurse_forever() {
    let inverted_x = vec![
        line(0.0, 0.0, 10.0, 10.0),
        OrderBox {
            min_x: 1000.0,
            max_x: -1000.0,
            min_y: 0.0,
            max_y: 10.0,
            font_size: 10.0,
        },
    ];
    let mut sorted = reading_order(&inverted_x, &cfg());
    sorted.sort_unstable();
    assert_eq!(sorted, vec![0, 1]);

    let inverted_y = vec![
        line(0.0, 0.0, 10.0, 10.0),
        OrderBox {
            min_x: 0.0,
            max_x: 10.0,
            min_y: 1000.0,
            max_y: -1000.0,
            font_size: 10.0,
        },
    ];
    let mut sorted = reading_order(&inverted_y, &cfg());
    sorted.sort_unstable();
    assert_eq!(sorted, vec![0, 1]);
}
