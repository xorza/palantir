//! A cell covering several tracks, and the internal gaps it measures against.

use crate::internals::axis;
use crate::layouts::grid_cell::GridCell;
use crate::layouts::grid_layout::GridLayout;
use crate::layouts::stack::Stack;
use crate::layouts::track::Track;
use crate::layouts::wrap_stack::WrapStack;
use palantir_core::suite_internals::{LayoutRig, NodeRecorder, TextRun};
use palantir_core::widget::{LenReq, Widget};
use palantir_core::{Axis, Configure, Size, SizeSpec, Sizing, TextWrap};
use std::num::NonZeroU16;

/// Rows and columns each measure against their own setter's gap (`line_gap` vs `gap`).
#[test]
fn grid_span_covers_multiple_tracks_with_gap() {
    // 3 fixed tracks of 100 with gap 10: spanning all = 320; a body in track (1,1) sits at 110 primary, 50 secondary.
    for axis in [Axis::X, Axis::Y] {
        let primary = [Track::fixed(100.0); 3];
        let secondary = [Track::fixed(40.0); 2];
        let (rows, cols) = match axis {
            Axis::X => (&secondary[..], &primary[..]),
            Axis::Y => (&primary[..], &secondary[..]),
        };
        let span = match axis {
            Axis::X => GridCell::at(0, 0).with_span(NonZeroU16::MIN, NonZeroU16::new(3).unwrap()),
            Axis::Y => GridCell::at(0, 0).with_span(NonZeroU16::new(3).unwrap(), NonZeroU16::MIN),
        };
        let mut rig = LayoutRig::new();
        rig.run(axis::compose_size(axis, 400.0, 200.0), |rec| {
            let grid = Widget::new();
            rec.node(
                "grid",
                grid,
                GridLayout::new()
                    .line_gap(10.0)
                    .gap(10.0)
                    .tracks(rows, cols),
                |rec| {
                    rec.with_child_data(span, |rec| {
                        rec.leaf("header", Widget::new());
                    });
                    rec.with_child_data(GridCell::at(1, 1), |rec| rec.leaf("body", Widget::new()));
                },
            );
        });
        let header = rig.rect("header");
        let body = rig.rect("body");
        assert_eq!(
            axis::main_v(axis, header.min),
            0.0,
            "{axis:?} header main min"
        );
        assert_eq!(
            header.size,
            axis::compose_size(axis, 320.0, 40.0),
            "{axis:?} header"
        );
        assert_eq!(
            axis::main_v(axis, body.min),
            110.0,
            "{axis:?} body main min"
        );
        assert_eq!(
            axis::cross_v(axis, body.min),
            50.0,
            "{axis:?} body cross min"
        );
        assert_eq!(
            body.size,
            axis::compose_size(axis, 100.0, 40.0),
            "{axis:?} body"
        );
    }
}

#[test]
fn spanned_text_measures_against_track_sizes_plus_internal_column_gaps() {
    for case in KNOWN_SPAN_CASES {
        let mut rig = LayoutRig::new();
        rig.run(Size::new(400.0, 200.0), |rec| {
            let cols = fixed_tracks(case);
            rec.node(
                "grid",
                Widget::new(),
                GridLayout::new().gap(case.gap).tracks(&[Track::HUG], &cols),
                |rec| {
                    let cell = Widget::new();
                    rec.with_child_data(
                        GridCell::at(0, 0)
                            .with_span(NonZeroU16::MIN, NonZeroU16::new(case.span).unwrap()),
                        |rec| {
                            rec.text_leaf(
                                "text",
                                cell,
                                TextRun::new(case.text, 16.0, TextWrap::WrapWithOverflow),
                            );
                        },
                    );
                },
            );
        });
        // The 16 px mono face: 8 px a character, 16 px a line.
        assert_eq!(
            rig.desired("text"),
            Size::new(case.text.len() as f32 * 8.0, 16.0),
            "{} measured text",
            case.label,
        );
        assert_eq!(
            rig.rect("text").size,
            Size::new(case.slot, 16.0),
            "{} arranged text",
            case.label,
        );
        assert_eq!(
            rig.rect("grid").size,
            Size::new(case.slot, 16.0),
            "{} grid extent",
            case.label,
        );
    }
}

#[test]
fn spanned_nested_wrap_measures_against_internal_gaps_on_both_axes() {
    for axis in [Axis::X, Axis::Y] {
        for case in KNOWN_SPAN_CASES {
            let mut rig = LayoutRig::new();
            rig.run(Size::new(400.0, 400.0), |rec| {
                let primary = fixed_tracks(case);
                let secondary = [Track::HUG];
                let (layout, cell) = match axis {
                    Axis::X => (
                        GridLayout::new().gap(case.gap).tracks(&secondary, &primary),
                        GridCell::at(0, 0)
                            .with_span(NonZeroU16::MIN, NonZeroU16::new(case.span).unwrap()),
                    ),
                    Axis::Y => (
                        GridLayout::new()
                            .line_gap(case.gap)
                            .tracks(&primary, &secondary),
                        GridCell::at(0, 0)
                            .with_span(NonZeroU16::new(case.span).unwrap(), NonZeroU16::MIN),
                    ),
                };
                rec.node("grid", Widget::new(), layout, |rec| {
                    let panel = Widget::new();
                    rec.with_child_data(cell, |rec| {
                        rec.node("panel", panel, WrapStack::along(axis), |rec| {
                            for id in ["first", "second"] {
                                let child = Widget::new().size(axis::compose_size(
                                    axis,
                                    case.child_main,
                                    20.0,
                                ));
                                rec.leaf(id, child);
                            }
                        });
                    });
                });
            });

            assert_eq!(
                rig.desired("panel"),
                axis::compose_size(axis, case.child_main * 2.0, 20.0),
                "{axis:?} {} measured panel",
                case.label,
            );
            assert_eq!(
                rig.rect("panel").size,
                axis::compose_size(axis, case.slot, 20.0),
                "{axis:?} {} arranged panel",
                case.label,
            );
            let second = rig.rect("second");
            assert_eq!(
                axis::main_v(axis, second.min),
                case.child_main,
                "{axis:?} {} second child main offset",
                case.label,
            );
            assert_eq!(
                axis::cross_v(axis, second.min),
                0.0,
                "{axis:?} {} second child cross offset",
                case.label,
            );
            assert_eq!(
                second.size,
                axis::compose_size(axis, case.child_main, 20.0),
                "{axis:?} {} second child extent",
                case.label,
            );
        }
    }
}

#[test]
fn grid_cell_with_2d_span_covers_track_union_with_gaps() {
    // 3×3 of fixed-50 cells with gap=10. 2×2 cell at (0,0): w/h = 110.
    let mut rig = LayoutRig::new();
    rig.run(Size::new(400.0, 400.0), |rec| {
        rec.node(
            "grid",
            Widget::new(),
            GridLayout::new()
                .line_gap(10.0)
                .gap(10.0)
                .tracks(&[Track::fixed(50.0); 3], &[Track::fixed(50.0); 3]),
            |rec| {
                rec.with_child_data(
                    GridCell::at(0, 0)
                        .with_span(NonZeroU16::new(2).unwrap(), NonZeroU16::new(2).unwrap()),
                    |rec| rec.leaf("big", Widget::new()),
                );
                rec.with_child_data(GridCell::at(2, 2), |rec| rec.leaf("corner", Widget::new()));
            },
        );
    });
    let big = rig.rect("big");
    let corner = rig.rect("corner");
    assert_eq!((big.min.x, big.min.y), (0.0, 0.0));
    assert_eq!((big.size.w, big.size.h), (110.0, 110.0));
    assert_eq!((corner.min.x, corner.min.y), (120.0, 120.0));
    assert_eq!((corner.size.w, corner.size.h), (50.0, 50.0));
}

#[derive(Clone, Copy, Debug)]
struct KnownSpanCase {
    label: &'static str,
    span: u16,
    track: f32,
    gap: f32,
    text: &'static str,
    child_main: f32,
    slot: f32,
}

const KNOWN_SPAN_CASES: [KnownSpanCase; 2] = [
    KnownSpanCase {
        label: "two_tracks",
        span: 2,
        track: 40.0,
        gap: 10.0,
        text: "12345 67890",
        child_main: 44.0,
        slot: 90.0,
    },
    KnownSpanCase {
        label: "three_tracks",
        span: 3,
        track: 30.0,
        gap: 5.0,
        text: "12345 678901",
        child_main: 48.0,
        slot: 100.0,
    },
];

fn fixed_tracks(case: KnownSpanCase) -> Vec<Track> {
    (0..case.span).map(|_| Track::fixed(case.track)).collect()
}

fn block(rec: &mut NodeRecorder<'_>, id: &str, cell: impl Into<GridCell>, size: (f32, f32)) {
    let cell: GridCell = cell.into();
    rec.with_child_data(cell, |rec| rec.leaf(id, Widget::new().size(size)));
}

/// A spanning cell grows the Hug tracks it crosses by what their span-1 cells leave short,
/// split evenly (CSS Grid §12.5.1). Columns: 30 and 50 hold `30 + 10 + 50 = 90` of a 200 header,
/// so each takes `110 / 2 = 55`, to 85 and 105. Rows: 20 and 30 hold 50 of a 100 side, to 45 and
/// 55. The grid then holds the spanning cell.
#[test]
fn a_spanning_cell_grows_the_hug_tracks_it_crosses() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(400.0, 400.0), |rec| {
        rec.node("column", Widget::new(), Stack::col(), |rec| {
            rec.node(
                "cols",
                Widget::new(),
                GridLayout::new()
                    .gap(10.0)
                    .tracks(&[Track::HUG; 2], &[Track::HUG; 2]),
                |rec| {
                    block(
                        rec,
                        "header",
                        GridCell::at(0, 0).with_span(NonZeroU16::MIN, NonZeroU16::new(2).unwrap()),
                        (200.0, 10.0),
                    );
                    block(rec, "cell0", (1, 0), (30.0, 10.0));
                    block(rec, "cell1", (1, 1), (50.0, 10.0));
                },
            );
            rec.node(
                "rows",
                Widget::new(),
                GridLayout::new().tracks(&[Track::HUG; 2], &[Track::HUG; 2]),
                |rec| {
                    block(
                        rec,
                        "side",
                        GridCell::at(0, 0).with_span(NonZeroU16::new(2).unwrap(), NonZeroU16::MIN),
                        (10.0, 100.0),
                    );
                    block(rec, "row0", (0, 1), (10.0, 20.0));
                    block(rec, "row1", (1, 1), (10.0, 30.0));
                },
            );
        });
    });
    let cols = rig.rect("cols");
    assert_eq!(cols.size.w, 200.0);
    assert_eq!(
        rig.rect("cell1").min.x - cols.min.x,
        85.0 + 10.0,
        "column 0 is 85 wide"
    );
    let rows = rig.rect("rows");
    assert_eq!(rows.size.h, 100.0);
    assert_eq!(
        rig.rect("row1").min.y - rows.min.y,
        45.0,
        "row 0 is 45 high"
    );
}

/// A spanning cell's share stops at a Hug track's `max`, as the track solve holds it, and the rest
/// goes to the other tracks: of the `110 / 2 = 55` each, the first column takes 10, to its 40, and
/// the second the other 100, to 150, so the grid still holds the 200 header.
#[test]
fn a_spanning_share_stops_at_the_track_max() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(400.0, 200.0), |rec| {
        rec.node("column", Widget::new(), Stack::col(), |rec| {
            rec.node(
                "grid",
                Widget::new(),
                GridLayout::new()
                    .gap(10.0)
                    .tracks(&[Track::HUG; 2], &[Track::HUG.with_max(40.0), Track::HUG]),
                |rec| {
                    block(
                        rec,
                        "header",
                        GridCell::at(0, 0).with_span(NonZeroU16::MIN, NonZeroU16::new(2).unwrap()),
                        (200.0, 10.0),
                    );
                    block(rec, "cell0", (1, 0), (30.0, 10.0));
                    block(rec, "cell1", (1, 1), (50.0, 10.0));
                },
            );
        });
    });
    let grid = rig.rect("grid");
    assert_eq!(
        rig.rect("cell1").min.x - grid.min.x,
        40.0 + 10.0,
        "column 0 holds at its max"
    );
    assert_eq!(grid.size.w, 200.0, "column 1 takes the rest, to 150");
}

/// A grid that hugs is no wider than the cell that spans its Fill columns asks for, whatever a
/// narrower cell holds in one of them: 200 over weights 3 and 1 is 50 a weight, which holds the 40
/// cell too. A 60 cell asks 60 a weight, and makes the grid 240.
#[test]
fn a_cell_in_one_fill_column_widens_a_spanned_grid_only_past_its_share() {
    for (cell, want) in [(0.0, 200.0), (40.0, 200.0), (60.0, 240.0)] {
        let mut rig = LayoutRig::new();
        rig.run(Size::new(600.0, 100.0), |rec| {
            rec.node("row", Widget::new(), Stack::row(), |rec| {
                rec.node(
                    "grid",
                    Widget::new(),
                    GridLayout::new()
                        .tracks(&[Track::HUG; 2], &[Track::fill(3.0), Track::fill(1.0)]),
                    |rec| {
                        let header = GridCell::at(0, 0)
                            .with_span(NonZeroU16::MIN, NonZeroU16::new(2).unwrap());
                        block(rec, "header", header, (200.0, 10.0));
                        block(rec, "cell", (1, 1), (cell, 10.0));
                    },
                );
            });
        });
        assert_eq!(rig.rect("grid").size.w, want, "a cell of {cell}");
        let most = rig.intrinsic("grid", Axis::X, LenReq::MaxContent);
        assert_eq!(most, want, "a cell of {cell}");
        assert_eq!(rig.rect("cell").min.x, want * 0.75, "a cell of {cell}");
    }
}

/// A spanning cell that crosses a Fill column grows only its Fill columns, by weight, and holds the
/// Hug ones at their own content (CSS Grid §12.5 step 4); such spans grow after every span that
/// crosses no Fill column (steps 3, then 4). Each case: the columns, the spans `(first, count,
/// width)` in record order, a fixed-width cell per column on the second row, and where each column
/// starts. No gaps.
///
/// - `[Hug, Fill, Hug]`, a 300 span over 40 and 40: the Fill takes `300 − 80 = 220`, so the
///   columns start at 0, 40, 260.
/// - `[Fill 1, Hug, Fill 3]`, a 400 span over the 40 middle: `360` splits 1:3, 90 and 270, so
///   the columns start at 0, 90, 130.
/// - `[Hug, Fill max 100, Hug]`, the first case's span: the Fill stops at its 100 and the rest
///   overflows, so the columns start at 0, 40, 140.
/// - `[Hug, Hug, Fill]`, a 150 span over all three recorded before a 100 span over the Hug
///   two: the Hug two take 50 each first, so the Fill takes the 50 left, and the columns start at
///   0, 50, 100. Taken in record order, the Fill would take all 150.
#[test]
fn a_span_over_a_fill_column_grows_only_its_fill_columns() {
    struct Case {
        what: &'static str,
        cols: [Track; 3],
        spans: &'static [(u16, u16, f32)],
        cells: [f32; 3],
        starts: [f32; 3],
    }
    let cases = [
        Case {
            what: "hug fill hug",
            cols: [Track::HUG, Track::FILL, Track::HUG],
            spans: &[(0, 3, 300.0)],
            cells: [40.0, 0.0, 40.0],
            starts: [0.0, 40.0, 260.0],
        },
        Case {
            what: "weighted fills",
            cols: [Track::fill(1.0), Track::HUG, Track::fill(3.0)],
            spans: &[(0, 3, 400.0)],
            cells: [0.0, 40.0, 0.0],
            starts: [0.0, 90.0, 130.0],
        },
        Case {
            what: "fill at its max",
            cols: [Track::HUG, Track::FILL.with_max(100.0), Track::HUG],
            spans: &[(0, 3, 300.0)],
            cells: [40.0, 0.0, 40.0],
            starts: [0.0, 40.0, 140.0],
        },
        Case {
            what: "hug spans first",
            cols: [Track::HUG, Track::HUG, Track::FILL],
            spans: &[(0, 3, 150.0), (0, 2, 100.0)],
            cells: [0.0, 0.0, 0.0],
            starts: [0.0, 50.0, 100.0],
        },
    ];
    for case in cases {
        let mut rig = LayoutRig::new();
        rig.run(Size::new(600.0, 200.0), |rec| {
            rec.node("column", Widget::new(), Stack::col(), |rec| {
                rec.node(
                    "grid",
                    Widget::new(),
                    GridLayout::new().tracks(&[Track::HUG; 2], &case.cols),
                    |rec| {
                        for (i, &(first, count, w)) in case.spans.iter().enumerate() {
                            let cell = GridCell::at(0, first)
                                .with_span(NonZeroU16::MIN, NonZeroU16::new(count).unwrap());
                            block(rec, &format!("span{i}"), cell, (w, 10.0));
                        }
                        for (col, w) in (0u16..).zip(case.cells) {
                            block(rec, &format!("cell{col}"), (1, col), (w, 10.0));
                        }
                    },
                );
            });
        });
        let grid = rig.rect("grid");
        let starts = [0, 1, 2].map(|col| rig.rect(&format!("cell{col}")).min.x - grid.min.x);
        assert_eq!(starts, case.starts, "{}", case.what);
    }
}

/// A spanning cell holds a Fixed track it crosses at what the track gives way to, its `min`, and
/// grows the rest by what that leaves short: in a 200 line, `fixed(300) ≥ 100` beside a Hug or a
/// Fill track under a 250 span lands at 100 and `250 − 100 = 150`, 50 over, on columns and on rows
/// alike. A plain `fixed(300)` holds the span alone, so the other track stays at 0. Any track
/// starts at its `min`, as CSS Grid starts a base size (§12.4): a Hug track `≥ 100` beside a bare
/// one leaves `150` short, so each takes 75, to 175 and 75. A Hug grid of
/// the yielding pair reads `100 + 150 = 250` at its least and `300 + 150` at its most, which it takes
/// on a wide line, as a track's most is never under its least; of the plain one, 300 at both.
#[test]
fn a_span_starts_each_track_it_crosses_at_its_min() {
    let yielding = Track::fixed(300.0).with_min(100.0);
    let two = NonZeroU16::new(2).unwrap();
    for (what, tracks, widths) in [
        (
            "yielding beside hug",
            [yielding, Track::HUG],
            [100.0, 150.0],
        ),
        (
            "yielding beside fill",
            [yielding, Track::FILL],
            [100.0, 150.0],
        ),
        (
            "exact beside hug",
            [Track::fixed(300.0), Track::HUG],
            [300.0, 0.0],
        ),
        (
            "hug with a min beside hug",
            [Track::HUG.with_min(100.0), Track::HUG],
            [175.0, 75.0],
        ),
    ] {
        for axis in [Axis::X, Axis::Y] {
            let cross = [Track::FILL; 2];
            let ((rows, cols), span, size, cells) = match axis {
                Axis::X => (
                    (&cross[..], &tracks[..]),
                    GridCell::at(0, 0).with_span(NonZeroU16::MIN, two),
                    (250.0, 10.0),
                    [(1, 0), (1, 1)],
                ),
                Axis::Y => (
                    (&tracks[..], &cross[..]),
                    GridCell::at(0, 0).with_span(two, NonZeroU16::MIN),
                    (10.0, 250.0),
                    [(0, 1), (1, 1)],
                ),
            };
            let mut rig = LayoutRig::new();
            rig.run(Size::new(200.0, 200.0), |rec| {
                let grid = Widget::new().size(SizeSpec::FILL);
                rec.node("grid", grid, GridLayout::new().tracks(rows, cols), |rec| {
                    block(rec, "span", span, size);
                    for (i, cell) in cells.into_iter().enumerate() {
                        let leaf = Widget::new().size(SizeSpec::FILL);
                        rec.with_child_data(GridCell::from(cell), |rec| {
                            rec.leaf(&format!("cell{i}"), leaf);
                        });
                    }
                });
            });
            let got = [0, 1].map(|i| axis::main(axis, rig.rect(&format!("cell{i}")).size));
            assert_eq!(got, widths, "{what} along {axis:?}");
        }
    }

    for (cols, least, most) in [
        ([yielding, Track::HUG], 250.0, 450.0),
        ([Track::fixed(300.0), Track::HUG], 300.0, 300.0),
    ] {
        let mut rig = LayoutRig::new();
        rig.run(Size::new(1000.0, 100.0), |rec| {
            rec.node(
                "grid",
                Widget::new().size(SizeSpec::HUG),
                GridLayout::new().tracks(&[Track::FILL], &cols),
                |rec| {
                    block(
                        rec,
                        "span",
                        GridCell::at(0, 0).with_span(NonZeroU16::MIN, two),
                        (250.0, 10.0),
                    );
                },
            );
        });
        assert_eq!(
            rig.intrinsic("grid", Axis::X, LenReq::MinContent),
            least,
            "{cols:?}"
        );
        assert_eq!(
            rig.intrinsic("grid", Axis::X, LenReq::MaxContent),
            most,
            "{cols:?}"
        );
        assert_eq!(rig.desired("grid").w, most, "{cols:?} takes its most");
    }
}

/// A Hug grid holds a Fill column's min-content, by which arrange shares its width. In 200, a
/// fixed 150 across a Hug column of 32 at least and an empty Fill column sets the Fill floor to 118,
/// so the Hug column measures its text at 82 and keeps 82, with the Fill column after it.
#[test]
fn a_hug_grid_holds_the_floor_a_span_gives_its_fill_column() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(200.0, 100.0), |rec| {
        rec.node(
            "grid",
            Widget::new(),
            GridLayout::new().tracks(&[Track::HUG; 2], &[Track::HUG, Track::FILL]),
            |rec| {
                let text = TextRun::new("aaaa aaaa aaaa", 16.0, TextWrap::WrapWithOverflow);
                rec.with_child_data(GridCell::at(0, 0), |rec| {
                    rec.text_leaf("text", Widget::new(), text);
                });
                let mark = Widget::new().size((10.0, 10.0));
                rec.with_child_data(GridCell::at(0, 1), |rec| rec.leaf("mark", mark));
                let both =
                    GridCell::at(1, 0).with_span(NonZeroU16::MIN, NonZeroU16::new(2).unwrap());
                rec.with_child_data(both, |rec| {
                    rec.leaf("across", Widget::new().size((150.0, 10.0)));
                });
            },
        );
    });
    assert_eq!(rig.shaped_text("text").extent.size, Size::new(72.0, 32.0));
    assert_eq!(rig.rect("mark").min.x, 82.0);
    assert_eq!(rig.rect("grid").size.w, 200.0);
}

/// What a grid takes and what it says it takes at most are one number. A span of 100 over a column
/// that yields from 100 to 0 and a Hug one: at the least the Hug column holds all of it, and as its
/// most is no less, the most is 100 + 100. In a row of 400 the text after the grid has 200 left, and
/// its 29 characters of 8 px, 232, break on two lines of 16.
#[test]
fn a_grid_takes_no_more_than_its_max_content() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(400.0, 100.0), |rec| {
        let row = Widget::new().size((Sizing::FILL, Sizing::HUG));
        rec.node("row", row, Stack::row(), |rec| {
            rec.node(
                "grid",
                Widget::new(),
                GridLayout::new().tracks(
                    &[Track::HUG],
                    &[Track::fixed(100.0).with_min(0.0), Track::HUG],
                ),
                |rec| {
                    let both =
                        GridCell::at(0, 0).with_span(NonZeroU16::MIN, NonZeroU16::new(2).unwrap());
                    block(rec, "span", both, (100.0, 10.0));
                },
            );
            let rest = Widget::new().size((Sizing::FILL, Sizing::HUG));
            let text = "aaaa bbbb cccc dddd eeee ffff";
            rec.text_leaf("rest", rest, TextRun::new(text, 16.0, TextWrap::Wrap));
        });
    });
    assert_eq!(rig.intrinsic("grid", Axis::X, LenReq::MinContent), 100.0);
    assert_eq!(rig.intrinsic("grid", Axis::X, LenReq::MaxContent), 200.0);
    assert_eq!(rig.rect("grid").size.w, 200.0);
    assert_eq!(rig.rect("rest").size, Size::new(200.0, 32.0));
}
