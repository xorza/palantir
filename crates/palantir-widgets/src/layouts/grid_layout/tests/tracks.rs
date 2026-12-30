//! How a track resolves: fixed, fill weights, hug, and the floors under each.

use crate::axis;
use crate::layouts::grid_cell::GridCell;
use crate::layouts::grid_layout::GridLayout;
use crate::layouts::grid_layout::grid_axis::{GridAxis, TrackRanges, TrackShares};
use crate::layouts::stack::Stack;
use crate::layouts::track::Track;
use glam::BVec2;
use palantir_core::suite_internals::{LayoutRig, TextRun};
use palantir_core::widget::{LenReq, Widget};
use palantir_core::{Axis, Configure, Rect, Size, SizeSpec, Sizing, Span, TextWrap};
use std::num::NonZeroU16;

/// A bare cell: its id, its cell and its size.
type Cell = (&'static str, (u16, u16), (Sizing, Sizing));

/// A Fill grid of `rows` and `cols` on `surface`, one bare cell per entry of `cells`.
fn fill_grid(surface: Size, rows: &[Track], cols: &[Track], cells: &[Cell]) -> LayoutRig {
    let mut rig = LayoutRig::new();
    rig.run(surface, |rec| {
        let grid = Widget::new().size(SizeSpec::FILL);
        rec.node("grid", grid, GridLayout::new().tracks(rows, cols), |rec| {
            for &(id, cell, size) in cells {
                rec.with_child_data(GridCell::from(cell), |rec| {
                    rec.leaf(id, Widget::new().size(size));
                });
            }
        });
    });
    rig
}

const HUG: (Sizing, Sizing) = (Sizing::HUG, Sizing::HUG);

#[test]
fn grid_fixed_and_fill_columns_split_remainder() {
    let rig = fill_grid(
        Size::new(400.0, 200.0),
        &[Track::FILL],
        &[Track::fixed(120.0), Track::FILL],
        &[("left", (0, 0), HUG), ("right", (0, 1), HUG)],
    );
    assert_eq!(rig.rect("left"), Rect::new(0.0, 0.0, 120.0, 200.0));
    assert_eq!(rig.rect("right"), Rect::new(120.0, 0.0, 280.0, 200.0));
}

/// A Hug column takes its widest span-1 cell: "hello!!" is 7 × 8 = 56 in the 16 px mono face, so
/// the Fill column past it starts at 56 and takes the 344 left of 400.
#[test]
fn grid_hug_column_takes_max_span1_child_intrinsic() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(400.0, 200.0), |rec| {
        let grid = Widget::new().size((Sizing::FILL, 100.0));
        rec.node(
            "grid",
            grid,
            GridLayout::new().tracks(&[Track::HUG, Track::HUG], &[Track::HUG, Track::FILL]),
            |rec| {
                for (id, text, row) in [("short", "ok", 0), ("long", "hello!!", 1)] {
                    rec.with_child_data(GridCell::at(row, 0), |rec| {
                        rec.text_leaf(
                            id,
                            Widget::new(),
                            TextRun::new(text, 16.0, TextWrap::SingleLine),
                        );
                    });
                }
                rec.with_child_data(
                    GridCell::at(0, 1).with_span(NonZeroU16::new(2).unwrap(), NonZeroU16::MIN),
                    |rec| rec.leaf("body", Widget::new()),
                );
            },
        );
    });
    let cached = |id| rig.engine().scratch.measure.intrinsics[rig.node(id).idx()];
    for id in ["short", "long"] {
        assert!(
            !cached(id).get(Axis::X, LenReq::MinContent).is_nan()
                && !cached(id).get(Axis::X, LenReq::MaxContent).is_nan(),
            "a Hug cell must populate both intrinsic slots in one query",
        );
    }
    assert!(!cached("body").get(Axis::X, LenReq::MinContent).is_nan());
    assert!(
        cached("body").get(Axis::X, LenReq::MaxContent).is_nan(),
        "a Fill cell keeps Stack's single min-content path",
    );
    let body = rig.rect("body");
    assert_eq!(body.min.x, 56.0);
    assert_eq!(body.size.w, 344.0);
    assert_eq!(rig.rect("short").min.x, 0.0);
    assert_eq!(rig.rect("long").min.x, 0.0);
}

#[test]
fn hug_column_stretches_fill_cells_to_widest_content() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(400.0, 200.0), |rec| {
        rec.node(
            "grid",
            Widget::new(),
            GridLayout::new().tracks(&[Track::HUG, Track::HUG], &[Track::HUG]),
            |rec| {
                for (id, row, w) in [("a", 0, 120.0), ("b", 1, 60.0)] {
                    let cell = Widget::new().size(SizeSpec::FILL_W);
                    rec.with_child_data(GridCell::at(row, 0), |rec| {
                        rec.node(id, cell, Stack::row(), |rec| {
                            rec.leaf(&format!("f{id}"), Widget::new().size((w, 20.0)));
                        });
                    });
                }
            },
        );
    });
    assert_eq!(
        rig.rect("a").size.w,
        120.0,
        "column hugs to the widest cell's content"
    );
    assert_eq!(
        rig.rect("b").size.w,
        120.0,
        "the narrow FILL cell stretched to match"
    );
}

/// A `.max()` on a `Hug` column caps the track: shrinkable content follows, Fixed content
/// keeps its exact extent and overflows.
#[test]
fn hug_column_max_caps_shrinkable_and_rigid_content() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(600.0, 200.0), |rec| {
        rec.node(
            "grid",
            Widget::new(),
            GridLayout::new().tracks(&[Track::HUG], &[Track::HUG.with_max(150.0)]),
            |rec| {
                let cell = Widget::new().size(SizeSpec::FILL_W);
                rec.with_child_data(GridCell::at(0, 0), |rec| {
                    rec.text_leaf(
                        "label",
                        cell,
                        TextRun::new("a_very_long_value_label_here", 16.0, TextWrap::Ellipsis),
                    );
                });
            },
        );
    });
    assert_eq!(
        rig.rect("label").size.w,
        150.0,
        "hug column capped at its max"
    );

    let rigid = rigid_first_col(Track::HUG.with_max(150.0), 100.0);
    assert_eq!(
        rigid.rect("rigid").size.w,
        200.0,
        "Fixed child remains exact"
    );
    assert_eq!(
        rigid.rect("flex").min.x,
        150.0,
        "the next track starts after the capped Hug track",
    );
}

#[test]
fn grid_fill_weights_and_clamps() {
    type Case = (
        &'static str,
        Track,
        Track,
        f32, // expected col 0 w
        f32, // expected col 1 w
    );
    let cases: &[Case] = &[
        (
            "weights_split_proportionally",
            Track::fill(1.0),
            Track::fill(3.0),
            100.0,
            300.0,
        ),
        (
            "min_clamp_steals_from_other_stars",
            Track::fill(1.0).with_min(200.0),
            Track::fill(3.0),
            200.0,
            200.0,
        ),
        (
            "max_clamp_donates_to_other_stars",
            Track::fill(3.0).with_max(150.0),
            Track::fill(1.0),
            150.0,
            250.0,
        ),
        (
            "maximum_finite_weights",
            Track::fill(f32::MAX),
            Track::fill(f32::MAX),
            200.0,
            200.0,
        ),
    ];
    for (label, c0, c1, want0, want1) in cases {
        let rig = fill_grid(
            Size::new(400.0, 100.0),
            &[Track::FILL],
            &[*c0, *c1],
            &[("a", (0, 0), HUG), ("b", (0, 1), HUG)],
        );
        assert_eq!(rig.rect("a").size.w, *want0, "case: {label} col0");
        assert_eq!(rig.rect("b").size.w, *want1, "case: {label} col1");
    }

    // Weights are exact however small, warm as cold: 2 to 6 of 400 px, then swapped.
    let mut rig = LayoutRig::new();
    for (weights, want) in [
        ([2e-5, 6e-5], [100.0, 300.0]),
        ([6e-5, 2e-5], [300.0, 100.0]),
    ] {
        rig.run(Size::new(400.0, 100.0), |rec| {
            rec.node(
                "grid",
                Widget::new().size(SizeSpec::FILL),
                GridLayout::new().tracks(&[Track::FILL], &weights.map(Track::fill)),
                |rec| {
                    for (col, id) in [(0, "a"), (1, "b")] {
                        let cell = Widget::new().size(SizeSpec::FILL);
                        rec.with_child_data(GridCell::at(0, col), |rec| rec.leaf(id, cell));
                    }
                },
            );
        });
        assert_eq!(["a", "b"].map(|id| rig.rect(id).size.w), want);
    }

    // Col 0 caps at 100px and donates 300px to col 1; its Fixed(200) child overflows without changing the tracks.
    let rigid = rigid_first_col(Track::FILL.with_max(100.0), 400.0);
    assert_eq!(
        rigid.rect("rigid").size.w,
        200.0,
        "Fixed child remains exact"
    );
    assert_eq!(
        rigid.rect("flex").min.x,
        100.0,
        "col 0 track is capped at 100px"
    );
    assert_eq!(rigid.rect("flex").size.w, 300.0, "col 1 receives 400 - 100");
}

#[test]
fn grid_fill_col_floors_at_descendant_min_content() {
    // Two Fill cols in 300px; col 0 holds a Fixed 200 frame, its MinContent floor: without it they split
    // 150/150 and the frame overflows; with it col 0 clamps to 200, col 1 takes 100.
    let rig = fill_grid(
        Size::new(300.0, 100.0),
        &[Track::FILL],
        &[Track::FILL, Track::FILL],
        &[
            ("rigid", (0, 0), (Sizing::fixed(200.0), Sizing::FILL)),
            ("flex", (0, 1), HUG),
        ],
    );
    assert_eq!(
        rig.rect("rigid").size.w,
        200.0,
        "rigid cell floors at descendant min-content"
    );
    assert_eq!(
        rig.rect("flex").size.w,
        100.0,
        "flex cell takes the remainder"
    );
}

#[test]
fn grid_fill_row_floors_at_descendant_min_content() {
    // Y twin: two Fill rows in 100px, row 0 holding a Fixed 60 frame; its Y min-content (the row range measure
    // writes) floors row 0 at 60, leaving 40 for row 1, instead of a 50/50 split.
    let rig = fill_grid(
        Size::new(100.0, 100.0),
        &[Track::FILL, Track::FILL],
        &[Track::FILL],
        &[
            ("rigid", (0, 0), (Sizing::FILL, Sizing::fixed(60.0))),
            ("flex", (1, 0), HUG),
        ],
    );
    assert_eq!(
        rig.rect("rigid").size.h,
        60.0,
        "rigid row floors at descendant min-content"
    );
    assert_eq!(
        rig.rect("flex").size.h,
        40.0,
        "flex row takes the remainder"
    );
}

#[test]
fn grid_hug_rows_floor_at_their_measured_height_when_cramped() {
    // Two Hug rows of Fixed 60 frames in a 100px grid: each range is `[60, 60]`, `sum_hug_min` 120 > 100,
    // so the cramped arm keeps both at 60 and the grid overflows by 20 (an unwritten min gave 50 per row).
    let mut rig = LayoutRig::new();
    rig.run(Size::new(100.0, 100.0), |rec| {
        let grid = Widget::new().size((Sizing::FILL, 100.0));
        rec.node(
            "grid",
            grid,
            GridLayout::new().tracks(&[Track::HUG, Track::HUG], &[Track::FILL]),
            |rec| {
                for (id, row) in [("top", 0), ("bottom", 1)] {
                    let cell = Widget::new().size((Sizing::FILL, 60.0));
                    rec.with_child_data(GridCell::at(row, 0), |rec| rec.leaf(id, cell));
                }
            },
        );
    });
    assert_eq!(
        rig.rect("top").size.h,
        60.0,
        "row 0 keeps its measured height"
    );
    let bottom = rig.rect("bottom");
    assert_eq!(
        bottom.min.y, 60.0,
        "row 1 starts past row 0's full height, so the grid overflows"
    );
    assert_eq!(bottom.size.h, 60.0, "row 1 keeps its measured height");
}

/// 200 less the 50 of the Fixed track leaves 150: the Hug takes its 30 and the Fill the other 120.
/// In 70 there are 20 for a Hug of 10 to 30, and the Fill has none.
#[test]
fn a_line_is_shared_by_its_fixed_then_hug_then_fill_tracks() {
    let tracks = [Track::fixed(50.0), Track::HUG, Track::FILL];
    let axis = GridAxis {
        tracks: &tracks,
        gap: 0.0,
    };
    let ranges = TrackRanges {
        least: &[50.0, 10.0, 0.0],
        most: &[50.0, 30.0, 0.0],
    };
    let mut sizes = Vec::new();
    for (total, want) in [(200.0, [50.0, 30.0, 120.0]), (70.0, [50.0, 20.0, 0.0])] {
        axis.solve(ranges, total, &mut sizes, &mut TrackShares::default());
        assert_eq!(sizes, want, "in {total}");
    }
}

/// Before its cells measure, a row has a size where it is Fixed and gives none of it back: 40 and
/// the gap of 5 before the next 60. A cell over any other has no bound.
#[test]
fn a_track_is_known_ahead_where_it_is_fixed() {
    let tracks = [
        Track::fixed(40.0),
        Track::fixed(60.0),
        Track::fixed(60.0).with_min(10.0),
        Track::HUG,
        Track::FILL,
    ];
    let axis = GridAxis {
        tracks: &tracks,
        gap: 5.0,
    };
    let mut sizes = Vec::new();
    axis.known_sizes(&mut sizes);
    let known = [(0, 1, 40.0), (0, 2, 105.0)];
    let unknown = [(0, 3), (2, 1), (3, 1), (4, 1)].map(|(at, len)| (at, len, f32::INFINITY));
    for (at, len, want) in known.into_iter().chain(unknown) {
        assert_eq!(
            axis.span_size(Span::new(at, len), &sizes),
            want,
            "{at}, {len}"
        );
    }
}

/// A span holds each track it crosses at the extent its caller gives, a Fixed track's included:
/// over `fixed(300) ≥ 100` and a Fill track, a 400 span grows the Fill by `400 − 200 = 200` where
/// the Fixed track was solved to 200, and by `400 − 300 = 100` where it holds its size.
#[test]
fn a_span_holds_a_fixed_track_at_the_extent_given() {
    let tracks = [Track::fixed(300.0).with_min(100.0), Track::FILL];
    let axis = GridAxis {
        tracks: &tracks,
        gap: 0.0,
    };
    for (fixed, fill) in [(200.0, 200.0), (300.0, 100.0)] {
        let mut extents = [fixed, 0.0];
        axis.distribute_span(Span::new(0, 2), 400.0, &mut extents, &mut Vec::new());
        assert_eq!(extents, [fixed, fill]);
    }
}

/// The Fill tracks a span crosses hold it at one fraction, each at least the extent it has: over
/// weights 3 and 1 a 200 span is 50 a weight.
///
/// - Nothing held, or 40 in the second, under its 50: 150 and 50 either way.
/// - 100 in the second, past its 50: it stays, and the first takes the other 100.
/// - A `max` of 60 on the first: it stops there, and the second takes 140.
/// - A 20 Hug track between them and gaps of 5 leave 170: 127.5 and 42.5.
/// - A span its tracks hold already moves none.
#[test]
fn a_span_shares_its_fill_tracks_at_one_fraction() {
    struct Case<'a> {
        label: &'static str,
        tracks: &'a [Track],
        gap: f32,
        from: &'a [f32],
        want: &'a [f32],
    }
    let (three, one) = (Track::fill(3.0), Track::fill(1.0));
    let two = [three, one];
    let bare = Case {
        label: "bare",
        tracks: &two,
        gap: 0.0,
        from: &[0.0, 0.0],
        want: &[150.0, 50.0],
    };
    let cases = [
        Case {
            label: "under",
            from: &[0.0, 40.0],
            ..bare
        },
        Case {
            label: "past",
            from: &[0.0, 100.0],
            want: &[100.0, 100.0],
            ..bare
        },
        Case {
            label: "capped",
            tracks: &[three.with_max(60.0), one],
            want: &[60.0, 140.0],
            ..bare
        },
        Case {
            label: "around a hug",
            tracks: &[three, Track::HUG, one],
            gap: 5.0,
            from: &[0.0, 20.0, 0.0],
            want: &[127.5, 20.0, 42.5],
        },
        Case {
            label: "held",
            from: &[90.0, 120.0],
            want: &[90.0, 120.0],
            ..bare
        },
        bare,
    ];
    for case in cases {
        let Case {
            label,
            tracks,
            gap,
            from,
            want,
        } = case;
        let axis = GridAxis { tracks, gap };
        let mut extents = from.to_vec();
        let span = Span::new(0, tracks.len() as u32);
        axis.distribute_span(span, 200.0, &mut extents, &mut Vec::new());
        assert_eq!(extents, want, "{label}");
    }
}

/// Each Hug row resolves to its own cells' max desired height, independent of other rows.
#[test]
fn grid_multi_row_hug_heights_resolve_independently() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(400.0, 400.0), |rec| {
        rec.node(
            "row",
            Widget::new().size(SizeSpec::FILL),
            Stack::row(),
            |rec| {
                rec.node(
                    "multi-row",
                    Widget::new(),
                    GridLayout::new().tracks(&[Track::HUG; 3], &[Track::fixed(50.0)]),
                    |rec| {
                        for (id, row, h) in
                            [("short", 0, 10.0), ("tall", 1, 80.0), ("med", 2, 30.0)]
                        {
                            rec.with_child_data(GridCell::at(row, 0), |rec| {
                                rec.leaf(id, Widget::new().size((50.0, h)));
                            });
                        }
                    },
                );
            },
        );
    });
    assert_eq!(rig.rect("short").size.h, 10.0);
    assert_eq!(rig.rect("tall").size.h, 80.0);
    assert_eq!(rig.rect("med").size.h, 30.0);
    assert_eq!(rig.rect("multi-row").size.h, 120.0);
}

/// A Fill grid of `first` and a Fill column, on a surface `surface_w` wide: a Fixed 200 cell
/// `rigid` in `first`, a bare cell `flex` past it.
fn rigid_first_col(first: Track, surface_w: f32) -> LayoutRig {
    fill_grid(
        Size::new(surface_w, 100.0),
        &[Track::FILL],
        &[first, Track::FILL],
        &[
            ("rigid", (0, 0), (Sizing::fixed(200.0), Sizing::FILL)),
            ("flex", (0, 1), HUG),
        ],
    )
}

/// A Fixed track with a `min` below its size keeps its size while the line holds it and the Fill
/// track's floor, and gives way toward its `min` past that, in the same pass; one with no `min`
/// stays exact and the line overflows. Columns `fixed(300) ≥ 100`, `fill ≥ 200`:
/// - 800 wide: 300 and the 500 left.
/// - 400 wide: the Fill floor takes 200, the fixed track the 200 left.
/// - 250 wide: the fixed track at its 100, the Fill at its 200, 50 over.
/// - 400 wide with a plain `fixed(300)`: 300, then the Fill at its 200 from 300, 100 over.
///
/// Along rows, which measure resolves after the cells, the same widths land the same heights.
#[test]
fn a_fixed_track_with_a_floor_gives_way_toward_it() {
    let yielding = [
        Track::fixed(300.0).with_min(100.0),
        Track::FILL.with_min(200.0),
    ];
    let exact = [Track::fixed(300.0), Track::FILL.with_min(200.0)];
    let cells: &[Cell] = &[("a", (0, 0), HUG), ("b", (0, 1), HUG)];
    for (cols, width, a, b) in [
        (&yielding, 800.0, (0.0, 300.0), (300.0, 500.0)),
        (&yielding, 400.0, (0.0, 200.0), (200.0, 200.0)),
        (&yielding, 250.0, (0.0, 100.0), (100.0, 200.0)),
        (&exact, 400.0, (0.0, 300.0), (300.0, 200.0)),
    ] {
        let rig = fill_grid(Size::new(width, 50.0), &[Track::FILL], cols, cells);
        assert_eq!(
            rig.rect("a"),
            Rect::new(a.0, 0.0, a.1, 50.0),
            "{width}: {cols:?}"
        );
        assert_eq!(
            rig.rect("b"),
            Rect::new(b.0, 0.0, b.1, 50.0),
            "{width}: {cols:?}"
        );
    }

    let cells: &[Cell] = &[("a", (0, 0), HUG), ("b", (1, 0), HUG)];
    for (height, a, b) in [
        (800.0, 300.0, 500.0),
        (400.0, 200.0, 200.0),
        (250.0, 100.0, 200.0),
    ] {
        let rig = fill_grid(Size::new(50.0, height), &yielding, &[Track::FILL], cells);
        assert_eq!(rig.rect("a"), Rect::new(0.0, 0.0, 50.0, a), "{height}");
        assert_eq!(rig.rect("b"), Rect::new(0.0, a, 50.0, b), "{height}");
    }
}

/// A grid holding a yielding Fixed track asks its `min` at min-content and its size at
/// max-content: `fixed(300) ≥ 100` beside `fixed(40)` reads 100 + 40 = 140 at its least and
/// 300 + 40 = 340 at its most. A Fixed track's `min` starts at its size, so a plain one reads its
/// size at both.
#[test]
fn a_yielding_fixed_track_reads_its_min_at_min_content() {
    assert_eq!(Track::fixed(300.0).min(), 300.0);
    assert!(!Track::fixed(300.0).yields());
    assert!(Track::fixed(300.0).with_min(100.0).yields());
    let mut rig = LayoutRig::new();
    rig.run(Size::new(1000.0, 100.0), |rec| {
        rec.node(
            "grid",
            Widget::new().size(SizeSpec::HUG),
            GridLayout::new().tracks(
                &[Track::FILL],
                &[Track::fixed(300.0).with_min(100.0), Track::fixed(40.0)],
            ),
            |rec| {
                rec.with_child_data(GridCell::at(0, 0), |rec| rec.leaf("a", Widget::new()));
                rec.with_child_data(GridCell::at(0, 1), |rec| rec.leaf("b", Widget::new()));
            },
        );
    });
    assert_eq!(rig.intrinsic("grid", Axis::X, LenReq::MinContent), 140.0);
    assert_eq!(rig.intrinsic("grid", Axis::X, LenReq::MaxContent), 340.0);
}

/// A grid with no room holds its content on a Fill row as on a Hug one. The column is 50 wide and
/// the text five words of 4 × 8 = 32, one a line as two take 72, so 5 × 16 = 80 high over a 60
/// high leaf, in a stack of 100.
#[test]
fn a_cramped_grid_keeps_the_content_of_its_fill_rows() {
    for row in [Track::FILL, Track::HUG] {
        let mut rig = LayoutRig::new();
        rig.run(Size::new(400.0, 400.0), |rec| {
            let stack = Widget::new().size((50.0, 100.0));
            rec.node("stack", stack, Stack::col(), |rec| {
                rec.node(
                    "grid",
                    Widget::new().size(SizeSpec::FILL_W),
                    GridLayout::new().tracks(&[row], &[Track::FILL]),
                    |rec| {
                        rec.with_child_data(GridCell::at(0, 0), |rec| {
                            rec.text_leaf(
                                "text",
                                Widget::new(),
                                TextRun::new(
                                    "aaaa bbbb cccc dddd eeee",
                                    16.0,
                                    TextWrap::WrapWithOverflow,
                                ),
                            );
                        });
                    },
                );
                rec.leaf("leaf", Widget::new().size((Sizing::FILL, 60.0)));
            });
        });
        let text = rig.shaped_text("text").extent.size.h;
        assert_eq!(text, 80.0);
        assert_eq!(rig.rect("grid"), Rect::new(0.0, 0.0, 50.0, text), "{row:?}");
        assert_eq!(
            rig.rect("leaf"),
            Rect::new(0.0, text, 50.0, 60.0),
            "{row:?}"
        );
    }
}

/// Fixed 232.4, Hug content 763.2 and a Fill minimum of 5.2 fill 1000.8 exactly, and their f32 sum
/// comes back a step past it: the grid still holds from its own offer.
#[test]
fn tracks_that_fill_the_offer_exactly_hold_at_it() {
    let rig = fill_grid(
        Size::new(100.0, 1000.8),
        &[Track::fixed(232.4), Track::HUG, Track::FILL.with_min(5.2)],
        &[Track::FILL],
        &[("hug", (1, 0), (Sizing::FILL, Sizing::fixed(763.2)))],
    );
    assert_eq!(rig.rect("hug").min.y, 232.4);
    assert_eq!(rig.rect("hug").size.h, 763.2);
}

/// A Fill row's content comes back through its weight, 31 / 7 · 7, an f32 step under the 31 the row
/// holds at least, and the floor is no more than the extent.
#[test]
fn a_fill_rows_floor_is_no_more_than_its_extent() {
    assert_eq!((31.0_f32 / 7.0 * 7.0).to_bits() + 1, 31.0_f32.to_bits());
    let mut rig = LayoutRig::new();
    rig.run(Size::new(400.0, 400.0), |rec| {
        rec.node("stack", Widget::new(), Stack::col(), |rec| {
            rec.node(
                "grid",
                Widget::new(),
                GridLayout::new().tracks(&[Track::fill(7.0)], &[Track::fill(7.0)]),
                |rec| {
                    rec.leaf("cell", Widget::new().size((31.0, 31.0)));
                },
            );
        });
    });
    assert_eq!(rig.rect("cell").size, Size::new(31.0, 31.0));
}

/// A Hug row of 40 over a Fill row with a scroll of 30 that gives all of it up, so the grid comes to
/// 70, which holds from that offer up. Offered 50 it is capped there, by its Fill row's 10 left or as
/// it hugs, and holds for that offer alone.
#[test]
fn a_fill_row_holds_only_where_no_offer_can_cap_it() {
    for (sizing, offer, height, holds_from) in [
        (Sizing::HUG, 100.0, 70.0, 70.0),
        (Sizing::HUG, 50.0, 50.0, f32::INFINITY),
        (Sizing::FILL, 100.0, 70.0, 70.0),
        (Sizing::FILL, 70.0, 70.0, 70.0),
        (Sizing::FILL, 50.0, 50.0, f32::INFINITY),
    ] {
        let mut rig = LayoutRig::new();
        rig.run(Size::new(100.0, offer), |rec| {
            let grid = Widget::new().size((Sizing::HUG, sizing));
            rec.node(
                "grid",
                grid,
                GridLayout::new().tracks(&[Track::HUG, Track::FILL], &[Track::fixed(10.0)]),
                |rec| {
                    rec.leaf("hug", Widget::new().size((10.0, 40.0)));
                    let scroll = Widget::new().pans(BVec2::new(false, true));
                    rec.with_child_data(GridCell::at(1, 0), |rec| {
                        rec.node("scroll", scroll, Stack::col(), |rec| {
                            rec.leaf("content", Widget::new().size((10.0, 30.0)));
                        });
                    });
                },
            );
        });
        assert_eq!(
            (rig.desired("grid").h, rig.stable_from("grid").h),
            (height, holds_from),
            "{sizing:?} at {offer}"
        );
    }
}

/// Fill columns of weights 1 and 3, capped at 20 and 30, the first over content of 20: held at one
/// fraction they are 20 + 60 = 80 wide, and no offer gives them more than their caps, 50. A grid
/// that hugs is as wide as they hold, and one that fills its parent asks for what they take.
#[test]
fn a_hug_grid_holds_its_fill_columns_past_their_caps() {
    for (sizing, width) in [(Sizing::HUG, 80.0), (Sizing::FILL, 50.0)] {
        let mut rig = LayoutRig::new();
        rig.run(Size::new(200.0, 100.0), |rec| {
            let grid = Widget::new().size((sizing, Sizing::HUG));
            rec.node(
                "grid",
                grid,
                GridLayout::new().tracks(
                    &[Track::HUG],
                    &[Track::FILL.with_max(20.0), Track::fill(3.0).with_max(30.0)],
                ),
                |rec| {
                    rec.leaf("cell", Widget::new().size((20.0, 10.0)));
                },
            );
        });
        assert_eq!(rig.desired("grid").w, width, "{sizing:?}");
    }
}

/// A cell a capped track cannot hold leaves its rest to the tracks a span crosses with it: 300 of
/// its own in a track of 150 at most, and a span of 300 over it and the next, which takes the other
/// 150, so the third starts at 300.
#[test]
fn a_capped_track_counts_no_more_than_its_max() {
    let tracks = [Track::HUG.with_max(150.0), Track::HUG, Track::HUG];
    let two = NonZeroU16::new(2).unwrap();
    for axis in [Axis::X, Axis::Y] {
        let cross = [Track::HUG; 2];
        let ((rows, cols), own, span, last) = match axis {
            Axis::X => (
                (&cross[..], &tracks[..]),
                GridCell::at(0, 0),
                GridCell::at(1, 0).with_span(NonZeroU16::MIN, two),
                GridCell::at(0, 2),
            ),
            Axis::Y => (
                (&tracks[..], &cross[..]),
                GridCell::at(0, 0),
                GridCell::at(0, 1).with_span(two, NonZeroU16::MIN),
                GridCell::at(2, 0),
            ),
        };
        let mut rig = LayoutRig::new();
        rig.run(Size::new(1000.0, 1000.0), |rec| {
            rec.node(
                "grid",
                Widget::new(),
                GridLayout::new().tracks(rows, cols),
                |rec| {
                    let long = axis::compose_size(axis, 300.0, 10.0);
                    for (id, cell) in [("own", own), ("span", span)] {
                        rec.with_child_data(cell, |rec| {
                            rec.leaf(id, Widget::new().size(long));
                        });
                    }
                    rec.with_child_data(last, |rec| {
                        rec.leaf("last", Widget::new().size((10.0, 10.0)));
                    });
                },
            );
        });
        assert_eq!(axis::main_v(axis, rig.rect("last").min), 300.0, "{axis:?}");
    }
}

/// A Fill column of 100 at most counts 100 of its 200 wide cell, so what follows the grid in a row
/// stands at 100.
#[test]
fn a_capped_fill_column_counts_no_more_than_its_max() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(300.0, 100.0), |rec| {
        rec.node("row", Widget::new(), Stack::row(), |rec| {
            rec.node(
                "grid",
                Widget::new(),
                GridLayout::new().tracks(&[Track::HUG], &[Track::FILL.with_max(100.0)]),
                |rec| {
                    let cell = Widget::new().size((200.0, 10.0));
                    rec.with_child_data(GridCell::at(0, 0), |rec| rec.leaf("cell", cell));
                },
            );
            rec.leaf("beside", Widget::new().size((10.0, 10.0)));
        });
    });
    assert_eq!(rig.rect("grid").size.w, 100.0);
    assert_eq!(rig.rect("beside").min.x, 100.0);
}

/// A Fill column of 32 at most has that width under an endless offer too, so its text wraps in it:
/// "aaaa bbbb cccc" at 8 px a character takes 3 lines of 32, the next column starts at 32, and the
/// grid is 32 + 20 wide.
#[test]
fn a_capped_fill_column_wraps_its_text_under_an_endless_offer() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(400.0, 200.0), |rec| {
        rec.node(
            "pan",
            Widget::new().pans(BVec2::new(true, false)),
            Stack::row(),
            |rec| {
                rec.node(
                    "grid",
                    Widget::new(),
                    GridLayout::new().tracks(
                        &[Track::HUG],
                        &[Track::FILL.with_max(32.0), Track::fixed(20.0)],
                    ),
                    |rec| {
                        let text = TextRun::new("aaaa bbbb cccc", 16.0, TextWrap::Wrap);
                        rec.with_child_data(GridCell::at(0, 0), |rec| {
                            rec.text_leaf("text", Widget::new(), text);
                        });
                        let mark = Widget::new().size((10.0, 10.0));
                        rec.with_child_data(GridCell::at(0, 1), |rec| rec.leaf("mark", mark));
                    },
                );
            },
        );
    });
    assert_eq!(rig.shaped_text("text").extent.size, Size::new(32.0, 48.0));
    assert_eq!(rig.rect("mark").min.x - rig.rect("grid").min.x, 32.0);
    assert_eq!(rig.rect("grid").size.w, 52.0);
}
