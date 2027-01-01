//! When the engine keeps a measure, and what it asks ahead of one: read from its cache and scratch,
//! which nothing published shows.

use glam::{BVec2, Vec2};
use palantir_core::suite_internals::{LayoutRig, TextRun};
use palantir_core::widget::{LenReq, Widget};
use palantir_core::{Axis, Configure, Layer, Layers, Size, Sizing, TextWrap};
use palantir_widgets::{CanvasLayout, GridCell, GridLayout, Stack, Track, WrapStack};

const SURFACE: Size = Size::new(400.0, 400.0);

/// Whether the last run took the measure of the node under `id` from the run before.
fn is_kept(rig: &LayoutRig, id: &str) -> bool {
    let id = rig.tree(Layer::Main).cur.nodes.widget_id()[rig.node(id).idx()];
    rig.engine().scratch.counters.cache_hits().contains(&id)
}

/// A line of 60 and 30 with a gap of 10 keeps its measure while its 100 fit, and measures again at
/// the first room under it. Children on two lines measure again in any other room, and one alone in
/// none, as the room is never under its own length.
#[test]
fn a_wrap_holds_while_its_one_line_fits() {
    let pair: &[f32] = &[60.0, 30.0];
    for (extents, from, to, kept) in [
        (pair, 150.0, 200.0, true),
        (pair, 150.0, 100.0, true),
        (pair, 150.0, 99.0, false),
        (pair, 80.0, 81.0, false),
        (&[60.0], 50.0, 40.0, true),
        (&[60.0], 50.0, 200.0, true),
    ] {
        for axis in [Axis::X, Axis::Y] {
            let mut rig = LayoutRig::new();
            for along in [from, to] {
                rig.run(SURFACE, |rec| {
                    let room = axis.compose_size(along, 100.0);
                    rec.node("room", Widget::new().size(room), Layers::new(), |rec| {
                        let wrap = Widget::new().size(Sizing::FILL);
                        rec.node("wrap", wrap, WrapStack::along(axis).gap(10.0), |rec| {
                            for (idx, &extent) in extents.iter().enumerate() {
                                let cell = Widget::new().size(axis.compose_size(extent, 20.0));
                                rec.leaf(&format!("{idx}"), cell);
                            }
                        });
                    });
                });
            }
            assert_eq!(is_kept(&rig, "wrap"), kept, "{extents:?} {from} to {to}");
        }
    }
}

/// A canvas of a bounded side keeps its measure while its child of 60 fits, whatever the position
/// of 10, and measures again at the first offer under that.
#[test]
fn a_bounded_canvas_holds_while_its_largest_child_fits() {
    for axis in [Axis::X, Axis::Y] {
        for (to, kept) in [(200.0, true), (60.0, true), (59.0, false)] {
            let mut rig = LayoutRig::new();
            for along in [100.0, to] {
                rig.run(SURFACE, |rec| {
                    let room = axis.compose_size(along, 100.0);
                    rec.node(
                        "room",
                        Widget::new().size((room.w, room.h)),
                        Layers::new(),
                        |rec| {
                            rec.node(
                                "canvas",
                                Widget::new().size(Sizing::FILL),
                                CanvasLayout,
                                |rec| {
                                    let child = axis.compose_size(60.0, 20.0);
                                    let child = Widget::new().size((child.w, child.h));
                                    rec.with_child_data(Vec2::new(10.0, 10.0), |rec| {
                                        rec.leaf("child", child);
                                    });
                                },
                            );
                        },
                    );
                });
            }
            assert_eq!(is_kept(&rig, "canvas"), kept, "to {to} along {axis:?}");
        }
    }
}

/// A row that fills keeps its measure while the 9 * 8 = 72 of its text on one line, the box of 30
/// and the gap of 10 fit, and measures again at the first offer under their 112.
#[test]
fn a_row_holds_while_its_children_fit() {
    for (to, kept) in [(200.0, true), (112.0, true), (111.0, false)] {
        let mut rig = LayoutRig::new();
        for width in [150.0, to] {
            rig.run(Size::new(400.0, 300.0), |rec| {
                rec.node(
                    "room",
                    Widget::new().size((width, 50.0)),
                    Layers::new(),
                    |rec| {
                        let row = Widget::new().size(Sizing::FILL);
                        rec.node("row", row, Stack::row().gap(10.0), |rec| {
                            let run = TextRun::new("aaaa bbbb", 16.0, TextWrap::Ellipsis);
                            rec.text_leaf("text", Widget::new(), run);
                            rec.leaf("box", Widget::new().size((30.0, 20.0)));
                        });
                    },
                );
            });
        }
        assert_eq!(is_kept(&rig, "row"), kept, "to {to}");
    }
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
            let grid = Widget::new().height(sizing);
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

/// A Hug track asks a cell for its least and its most in one query, and a Fill one for the least
/// alone, as a stack does.
#[test]
fn a_track_asks_a_cell_for_the_content_sizes_it_reads() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let grid = Widget::new().size((Sizing::FILL, 100.0));
        let tracks = GridLayout::new().tracks(&[Track::HUG], &[Track::HUG, Track::FILL]);
        rec.node("grid", grid, tracks, |rec| {
            for (col, id) in ["hug", "fill"].into_iter().enumerate() {
                let cell = Widget::new().size((50.0, 20.0));
                rec.with_child_data(GridCell::at(0, col as u16), |rec| rec.leaf(id, cell));
            }
        });
    });
    let asked = |id| {
        let content = rig.engine().scratch.measure.intrinsics[rig.node(id).idx()];
        [LenReq::MinContent, LenReq::MaxContent].map(|req| !content.get(Axis::X, req).is_nan())
    };
    assert_eq!(asked("hug"), [true, true]);
    assert_eq!(asked("fill"), [true, false]);
}
