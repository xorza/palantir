use crate::internals::layout_rig::{GridTracks, LayoutRig, NodeRecorder, TextRun};
use crate::internals::panic_probe;
use crate::internals::seeded_rng::SeededRng;
use crate::internals::waterfall::Waterfall;
use crate::panels::canvas::Canvas;
use crate::panels::layers::Layers;
use crate::panels::layout::Layout;
use crate::panels::measured_children::MeasuredChildren;
use crate::panels::placed_children::PlacedChildren;
use crate::panels::stack::Stack;
use crate::panels::wrap_stack::WrapStack;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::layout::align::{Align, HAlign, VAlign};
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::gaps::Gaps;
use crate::primitives::layout::grid_cell::GridCell;
use crate::primitives::layout::justify::Justify;
use crate::primitives::layout::layout_child::LayoutChild;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::room::Room;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::layout::track::Track;
use crate::primitives::layout::visibility::Visibility;
use crate::text::wrap::TextWrap;
use crate::widget_core::configure::Configure;
use crate::widget_core::widget::Widget;
use bytemuck::{Pod, Zeroable};
use glam::Vec2;
use std::fmt::Debug;

const SURFACE: Size = Size::new(400.0, 300.0);

/// How often a layout of [`LayoutRig::run`]'s placed widgets ran in `run`.
fn calls_in(rig: &mut LayoutRig, run: impl FnOnce(&mut NodeRecorder<'_>)) -> u32 {
    let before = rig.engine().scratch.counters.place_calls();
    rig.run(SURFACE, run);
    rig.engine().scratch.counters.place_calls() - before
}

/// Every child but the last, one after another from the left, each so wide and as high as the
/// widget.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Columns(f32);

impl Layout for Columns {
    type Work = ();

    fn place(&self, (): &mut (), children: &mut PlacedChildren<'_>) {
        let height = children.size.h;
        let mut x = 0.0;
        for idx in 0..children.count() - 1 {
            children.place(idx, Rect::new(x, 0.0, self.0, height));
            x += self.0;
        }
    }
}

/// [`Columns`] turned: one below another, each so high.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Rows(f32);

impl Layout for Rows {
    type Work = ();

    fn place(&self, (): &mut (), children: &mut PlacedChildren<'_>) {
        let width = children.size.w;
        let mut y = 0.0;
        for idx in 0..children.count() - 1 {
            children.place(idx, Rect::new(0.0, y, width, self.0));
            y += self.0;
        }
    }
}

/// A widget in a panel at `x` of a canvas, 200 x 100 with a padding of 10, over three
/// leaves by [`Columns`] of `width`.
fn three(rec: &mut NodeRecorder<'_>, x: f32, width: f32) {
    rec.node("canvas", Widget::canvas().size(SizeSpec::FILL), |rec| {
        rec.node("panel", Widget::zstack().at((x, 0.0)), |rec| {
            let placed = Widget::placed().size((200.0, 100.0)).padding(10.0);
            let placed = rec.place_by(placed, None, Columns(width));
            rec.node("placed", placed, |rec| {
                rec.leaf("a", Widget::leaf().size((5.0, 5.0)));
                rec.leaf("b", Widget::leaf().margin(4.0));
                rec.leaf("c", Widget::leaf().size((30.0, 30.0)));
            });
        });
    });
}

/// The inner box is 180 x 80 at (10, 10), so columns of 50 stand at 10 and 60, 80 high, whatever
/// their own size says; a margin comes off the rect. The child left out has no size at the inner
/// corner. The rects follow the widget and the layout.
#[test]
fn children_go_where_the_layout_puts_them() {
    let mut rig = LayoutRig::new();
    for (x, width) in [(0.0, 50.0), (0.0, 50.0), (30.0, 50.0), (30.0, 60.0)] {
        rig.run(SURFACE, |rec| three(rec, x, width));
        let label = format!("at {x}, columns of {width}");
        assert_eq!(
            rig.rect("a"),
            Rect::new(x + 10.0, 10.0, width, 80.0),
            "{label}"
        );
        let b = Rect::new(x + 10.0 + width + 4.0, 14.0, width - 8.0, 72.0);
        assert_eq!(rig.rect("b"), b, "{label}");
        assert_eq!(
            rig.rect("c"),
            Rect::new(x + 10.0, 10.0, 0.0, 0.0),
            "{label}"
        );
    }
}

/// A leaf of 30 x 30 makes no Hug widget of it larger than its padding, in either content size.
#[test]
fn the_children_add_nothing_to_the_size() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node("row", Widget::hstack(), |rec| {
            let placed = rec.place_by(Widget::placed().padding(3.0), None, Columns(9.0));
            rec.node("placed", placed, |rec| {
                rec.leaf("a", Widget::leaf().size((30.0, 30.0)));
            });
        });
    });
    assert_eq!(rig.rect("placed"), Rect::new(0.0, 0.0, 6.0, 6.0));
    assert_eq!(rig.rect("row").size, Size::new(6.0, 6.0));
}

/// A widget of 40 x 40 at the corner, over two leaves by `layout`.
fn two(rec: &mut NodeRecorder<'_>, layout: impl Layout) {
    let placed = rec.place_by(Widget::placed().size(40.0), None, layout);
    rec.node("placed", placed, |rec| {
        rec.leaf("a", Widget::leaf());
        rec.leaf("b", Widget::leaf());
    });
}

/// A layout runs again only where a rect may move: not for the same widget elsewhere, but for other
/// bytes and for another type over the same ones.
#[test]
fn a_layout_runs_again_for_what_it_reads() {
    let mut rig = LayoutRig::new();
    for (x, width, want, label) in [
        (0.0, 50.0, 1, "the first layout"),
        (0.0, 50.0, 0, "nothing changed"),
        (30.0, 50.0, 0, "moved"),
        (30.0, 60.0, 1, "other bytes"),
    ] {
        let calls = calls_in(&mut rig, |rec| three(rec, x, width));
        assert_eq!(calls, want, "{label}");
    }

    assert_eq!(calls_in(&mut rig, |rec| two(rec, Columns(20.0))), 1);
    assert_eq!(rig.rect("a"), Rect::new(0.0, 0.0, 20.0, 40.0));
    assert_eq!(calls_in(&mut rig, |rec| two(rec, Rows(20.0))), 1);
    assert_eq!(rig.rect("a"), Rect::new(0.0, 0.0, 40.0, 20.0));
}

/// Each child as wide as the number of runs that shared its work.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Runs(u32);

impl Layout for Runs {
    type Work = Vec<u32>;

    fn place(&self, runs: &mut Vec<u32>, children: &mut PlacedChildren<'_>) {
        runs.push(self.0);
        for idx in 0..children.count() {
            children.place(idx, Rect::new(0.0, 0.0, runs.len() as f32, 1.0));
        }
    }
}

/// A run gets the work an earlier one left, in the next frame and in the next widget: the first two
/// widgets are the runs 1 and 2, and once their bytes change, 3 and 4.
#[test]
fn a_work_comes_as_the_last_run_left_it() {
    let mut rig = LayoutRig::new();
    for (bytes, want) in [(0, [1.0, 2.0]), (1, [3.0, 4.0])] {
        rig.run(SURFACE, |rec| {
            rec.node("panel", Widget::zstack(), |rec| {
                for (id, child) in [("first", "a"), ("second", "b")] {
                    let placed = rec.place_by(Widget::placed().size(40.0), None, Runs(bytes));
                    rec.node(id, placed, |rec| rec.leaf(child, Widget::leaf()));
                }
            });
        });
        assert_eq!(["a", "b"].map(|id| rig.rect(id).size.w), want);
    }
}

/// The share of the viewport's content the widget is high, as its one child's height.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct ViewShare;

impl Layout for ViewShare {
    type Work = ();

    fn place(&self, (): &mut (), children: &mut PlacedChildren<'_>) {
        let content = children.content.expect("the widget names a viewport");
        let size = children.size;
        let height = size.h * size.h / content.h;
        children.place(0, Rect::new(0.0, 0.0, size.w, height));
    }
}

/// Its one child in the rect it holds.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct At(Rect);

impl Layout for At {
    type Work = ();

    fn place(&self, (): &mut (), children: &mut PlacedChildren<'_>) {
        children.place(0, self.0);
    }
}

/// Beside a viewport 100 high over content of `height`, and a leaf `beside` high.
fn beside_viewport(rec: &mut NodeRecorder<'_>, height: f32, beside: f32) {
    rec.node("frame", Widget::zstack().size((60.0, 100.0)), |rec| {
        let view = Widget::scroll(Axis::Y).size(SizeSpec::FILL);
        rec.node("view", view, |rec| {
            rec.leaf("content", Widget::leaf().size((50.0, height)));
        });
        let placed = Widget::placed().size(SizeSpec::FILL);
        let placed = rec.place_by(placed, Some("view"), ViewShare);
        rec.node("placed", placed, |rec| rec.leaf("a", Widget::leaf()));
        rec.leaf("beside", Widget::leaf().size(beside));
    });
}

/// Of 400 content, 100 shows, so the child is 100 * 100 / 400 = 25 high, and 50 over 200, with
/// nothing changed in the widget itself. One that names a viewport runs in each layout of the
/// parent it shares with it.
#[test]
fn a_viewports_content_places_the_children_beside_it() {
    let mut rig = LayoutRig::new();
    for (height, beside, want, ran) in [
        (400.0, 5.0, 25.0, 1),
        (400.0, 5.0, 25.0, 0),
        (200.0, 5.0, 50.0, 1),
        (200.0, 6.0, 50.0, 1),
    ] {
        let calls = calls_in(&mut rig, |rec| beside_viewport(rec, height, beside));
        assert_eq!(rig.rect("a"), Rect::new(0.0, 0.0, 60.0, want), "{height}");
        assert_eq!(calls, ran, "{height}, {beside}");
    }
}

/// A placed widget in a placed one keeps rects of its own: the outer puts its two columns of 100 at
/// 0 and 100 also with the inner's three rects taken between them.
#[test]
fn a_placed_widget_in_another_keeps_its_own_rects() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let outer = rec.place_by(Widget::placed().size((250.0, 60.0)), None, Columns(100.0));
        rec.node("outer", outer, |rec| {
            let inner = rec.place_by(Widget::placed(), None, Rows(10.0));
            rec.node("inner", inner, |rec| {
                for leaf in ["a", "b", "c"] {
                    rec.leaf(leaf, Widget::leaf());
                }
            });
            rec.leaf("second", Widget::leaf());
            rec.leaf("last", Widget::leaf());
        });
    });
    assert_eq!(rig.rect("inner"), Rect::new(0.0, 0.0, 100.0, 60.0));
    assert_eq!(rig.rect("a"), Rect::new(0.0, 0.0, 100.0, 10.0));
    assert_eq!(rig.rect("b"), Rect::new(0.0, 10.0, 100.0, 10.0));
    assert_eq!(rig.rect("c"), Rect::ZERO);
    assert_eq!(rig.rect("second"), Rect::new(100.0, 0.0, 100.0, 60.0));
    assert_eq!(rig.rect("last"), Rect::ZERO);
}

/// Each child in the slot it holds, by its own settings.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct FitIn(Rect);

impl Layout for FitIn {
    type Work = ();

    fn place(&self, (): &mut (), children: &mut PlacedChildren<'_>) {
        for idx in 0..children.count() {
            children.place(idx, children.fit(idx, self.0));
        }
    }
}

/// `(label, child, rect in a slot of 100 x 60 at (10, 20))`, each leaf measured in 200 x 100. A
/// centered 30 x 20 stands (100 - 30) / 2 = 35 and (60 - 20) / 2 = 20 in; at the far corner 70 and
/// 40. A margin of 5 makes it 40 x 30 to place, at 60 and 30, and comes off the rect again. One of
/// -5 leaves a 4 x 4 less than nothing to place, -6 each way, and pulls it out by 5.
fn fitted() -> [(&'static str, Widget, Rect); 15] {
    let rect = Rect::new;
    let small = || Widget::leaf().size((30.0, 20.0));
    let hug = || Widget::leaf().min_size((40.0, 10.0));
    let fill = || Widget::leaf().size(SizeSpec::FILL);
    let whole = rect(10.0, 20.0, 100.0, 60.0);
    [
        ("fixed", small(), rect(10.0, 20.0, 30.0, 20.0)),
        (
            "fixed centered",
            small().align(Align::CENTER),
            rect(45.0, 40.0, 30.0, 20.0),
        ),
        (
            "fixed at the far corner",
            small().align(Align::BOTTOM_RIGHT),
            rect(80.0, 60.0, 30.0, 20.0),
        ),
        (
            "fixed stretched keeps its size",
            small().align(Align::STRETCH),
            rect(10.0, 20.0, 30.0, 20.0),
        ),
        (
            "fixed with a margin at the far corner",
            small().margin(5.0).align(Align::BOTTOM_RIGHT),
            rect(75.0, 55.0, 30.0, 20.0),
        ),
        (
            "fixed past the slot starts at its corner",
            Widget::leaf().size((150.0, 80.0)).align(Align::CENTER),
            rect(10.0, 20.0, 150.0, 80.0),
        ),
        ("fill", fill(), whole),
        (
            "fill with a margin",
            fill().margin(5.0),
            rect(15.0, 25.0, 90.0, 50.0),
        ),
        (
            "fill to its maximum, centered",
            fill().max_size((50.0, 40.0)).align(Align::CENTER),
            rect(35.0, 30.0, 50.0, 40.0),
        ),
        (
            "fill along one axis",
            Widget::leaf().size((SizeSpec::FILL.w(), 20.0)),
            rect(10.0, 20.0, 100.0, 20.0),
        ),
        ("hug at its minimum", hug(), rect(10.0, 20.0, 40.0, 10.0)),
        ("hug stretched", hug().align(Align::STRETCH), whole),
        (
            "hug stretched along one axis, last along the other",
            hug().align((HAlign::Stretch, VAlign::Bottom)),
            rect(10.0, 70.0, 100.0, 10.0),
        ),
        (
            "minimum past the slot",
            Widget::leaf().min_size((120.0, 10.0)),
            rect(10.0, 20.0, 120.0, 10.0),
        ),
        (
            "pulled out past its own size",
            Widget::leaf().size(4.0).margin(-5.0),
            rect(5.0, 15.0, 4.0, 4.0),
        ),
    ]
}

/// `fit` puts a child where its own settings say, and where a `zstack` of the slot's size puts it.
#[test]
fn a_child_fits_a_slot_by_its_settings() {
    let mut rig = LayoutRig::new();
    let slot = Rect::new(10.0, 20.0, 100.0, 60.0);
    for ((label, child, want), (_, twin, _)) in fitted().into_iter().zip(fitted()) {
        rig.run(SURFACE, |rec| {
            rec.node("canvas", Widget::canvas(), |rec| {
                let placed = Widget::placed().size((200.0, 100.0));
                let placed = rec.place_by(placed, None, FitIn(slot));
                rec.node("placed", placed, |rec| rec.leaf("child", child));
                let layers = Widget::zstack().size((100.0, 60.0)).at((10.0, 20.0));
                rec.node("layers", layers, |rec| rec.leaf("twin", twin));
            });
        });
        assert_eq!(rig.rect("child"), want, "{label}");
        assert_eq!(rig.rect("twin"), want, "{label}, in a zstack");
    }
}

/// The widget's `child_align` serves an axis the child leaves `Auto`: 30 x 20 in 100 x 60 stands 35
/// and 20 in when centered and 70 and 40 at the far corner, and with `Right` of its own always 70
/// across.
#[test]
fn a_fit_falls_back_to_the_alignment_of_the_widget() {
    let mut rig = LayoutRig::new();
    for (child_align, auto, right) in [
        (Align::CENTER, (35.0, 20.0), (70.0, 20.0)),
        (Align::BOTTOM_RIGHT, (70.0, 40.0), (70.0, 40.0)),
        (Align::default(), (0.0, 0.0), (70.0, 0.0)),
    ] {
        rig.run(SURFACE, |rec| {
            let placed = Widget::placed().size(200.0).child_align(child_align);
            let slot = Rect::new(0.0, 0.0, 100.0, 60.0);
            let placed = rec.place_by(placed, None, FitIn(slot));
            rec.node("placed", placed, |rec| {
                let small = || Widget::leaf().size((30.0, 20.0));
                rec.leaf("auto", small());
                rec.leaf("right", small().align(HAlign::Right));
            });
        });
        for (id, (x, y)) in [("auto", auto), ("right", right)] {
            assert_eq!(rig.rect(id), Rect::new(x, y, 30.0, 20.0), "{child_align:?}");
        }
    }
}

/// Offered 100 of height, a scroll over 300 and a column of 20 with that scroll below it each take
/// the 100. In a slot of 60 both give way to it; in one of 10 the scroll alone does, as the column
/// keeps the 20 that cannot shrink; one of a fixed 80 keeps it.
#[test]
fn a_child_gives_way_to_its_floor() {
    let mut rig = LayoutRig::new();
    for (slot, scroll, column) in [(60.0, 60.0, 60.0), (10.0, 10.0, 20.0)] {
        rig.run(SURFACE, |rec| {
            let placed = Widget::placed().size((200.0, 100.0));
            let slot = Rect::new(0.0, 0.0, 100.0, slot);
            let placed = rec.place_by(placed, None, FitIn(slot));
            rec.node("placed", placed, |rec| {
                rec.node("scroll", Widget::scroll(Axis::Y), |rec| {
                    rec.leaf("tall", Widget::leaf().size((30.0, 300.0)));
                });
                rec.node("column", Widget::vstack(), |rec| {
                    rec.leaf("head", Widget::leaf().size((30.0, 20.0)));
                    rec.node("inner", Widget::scroll(Axis::Y), |rec| {
                        rec.leaf("inner tall", Widget::leaf().size((30.0, 300.0)));
                    });
                });
                let fixed = Widget::scroll(Axis::Y).size((30.0, 80.0));
                rec.leaf("fixed", fixed);
            });
        });
        assert_eq!(rig.rect("scroll"), Rect::new(0.0, 0.0, 30.0, scroll));
        assert_eq!(rig.rect("column"), Rect::new(0.0, 0.0, 30.0, column));
        assert_eq!(rig.rect("fixed"), Rect::new(0.0, 0.0, 30.0, 80.0));
    }
}

/// One child below another, each as it measured, with 10 between.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Column;

impl Layout for Column {
    type Work = ();

    fn place(&self, (): &mut (), children: &mut PlacedChildren<'_>) {
        let mut y = 0.0;
        for idx in 0..children.count() {
            let child = children.measured(idx);
            assert_eq!(child.floor.w, child.size.w, "a width has no give");
            children.place(idx, Rect::new(0.0, y, child.size.w, child.size.h));
            y += child.size.h + 10.0;
        }
    }
}

/// A 30 x 20 with a margin of 5 measures 40 x 30, so the next stands at 30 + 10 = 40. A collapsed
/// child between them takes neither a rect nor a gap, and stands at the inner corner with no size;
/// a hidden one keeps its place, so the next stands at 40 + 20 + 10 = 70.
#[test]
fn a_collapsed_child_is_not_among_the_children() {
    let mut rig = LayoutRig::new();
    for (visibility, last) in [
        (Visibility::Collapsed, 40.0),
        (Visibility::Hidden, 70.0),
        (Visibility::Visible, 70.0),
    ] {
        rig.run(SURFACE, |rec| {
            let placed = Widget::placed().size(200.0).padding(3.0);
            let placed = rec.place_by(placed, None, Column);
            rec.node("placed", placed, |rec| {
                let leaf = || Widget::leaf().size((30.0, 20.0));
                rec.leaf("first", leaf().margin(5.0));
                rec.leaf("between", leaf().visibility(visibility));
                rec.leaf("last", leaf());
            });
        });
        let label = format!("{visibility:?}");
        let first = Rect::new(8.0, 8.0, 30.0, 20.0);
        assert_eq!(rig.rect("first"), first, "{label}");
        let third = Rect::new(3.0, 3.0 + last, 30.0, 20.0);
        assert_eq!(rig.rect("last"), third, "{label}");
        let between = if visibility.is_collapsed() {
            Rect::new(3.0, 3.0, 0.0, 0.0)
        } else {
            Rect::new(3.0, 43.0, 30.0, 20.0)
        };
        assert_eq!(rig.rect("between"), between, "{label}");
    }
}

/// Holds its one child to the settings [`a_layout_reads_what_a_child_was_set_to`] gave it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Reads;

impl Layout for Reads {
    type Work = ();

    fn place(&self, (): &mut (), children: &mut PlacedChildren<'_>) {
        let set = LayoutChild {
            size: SizeSpec::from((Sizing::fill(2.0), 20.0)),
            max_size: Size::new(70.0, 80.0),
            margin: Spacing::all(5.0),
            align: Align::from(VAlign::Bottom),
            pos: Vec2::new(11.0, 12.0),
            grid_cell: GridCell::at(3, 4),
        };
        assert_eq!(children.child(0), set);
        let unset = LayoutChild {
            size: SizeSpec::HUG,
            max_size: Size::INF,
            margin: Spacing::ZERO,
            align: Align::default(),
            pos: Vec2::ZERO,
            grid_cell: GridCell::at(0, 0),
        };
        assert_eq!(children.child(1), unset);
    }
}

#[test]
fn a_layout_reads_what_a_child_was_set_to() {
    let mut rig = LayoutRig::new();
    let calls = calls_in(&mut rig, |rec| {
        let placed = rec.place_by(Widget::placed().size(100.0), None, Reads);
        rec.node("placed", placed, |rec| {
            let set = Widget::leaf()
                .size((Sizing::fill(2.0), 20.0))
                .max_size((70.0, 80.0))
                .margin(5.0)
                .align(VAlign::Bottom)
                .at((11.0, 12.0))
                .grid_cell((3, 4));
            rec.leaf("set", set);
            rec.leaf("unset", Widget::leaf());
        });
    });
    assert_eq!(calls, 1);
}

const fn two_columns(gap: f32) -> Waterfall {
    Waterfall { columns: 2, gap }
}

/// Two words of 4 chars, 8 px a char: 72 x 16 on one line, 32 wide and 32 high on two.
fn words(rec: &mut NodeRecorder<'_>, id: &str) {
    let run = TextRun::new("aaaa bbbb", 16.0, TextWrap::WrapWithOverflow);
    rec.text_leaf(id, Widget::leaf(), run);
}

/// Of 30 x 20, 40 x 30 and 20 x 10, the first two open the columns and the third goes under the
/// first at 20 + 10 = 30, so they end at 40 and 30. The widest is 40, so the panel hugs
/// 2 * 40 + 10 = 90 by 40 and its padding of 5 around. Filling 400 leaves 390 inside and columns of
/// (390 - 10) / 2 = 190, the second at 5 + 190 + 10 = 205.
#[test]
fn a_panel_is_as_large_as_its_layout_measures() {
    let mut rig = LayoutRig::new();
    for (size, width, second) in [
        (SizeSpec::HUG, 100.0, 55.0),
        (SizeSpec::FILL_W, 400.0, 205.0),
    ] {
        rig.run(SURFACE, |rec| {
            let panel = Widget::placed().size(size).padding(5.0);
            let panel = rec.place_by(panel, None, two_columns(10.0));
            rec.node("panel", panel, |rec| {
                rec.leaf("a", Widget::leaf().size((30.0, 20.0)));
                rec.leaf("b", Widget::leaf().size((40.0, 30.0)));
                rec.leaf("c", Widget::leaf().size((20.0, 10.0)));
            });
        });
        assert_eq!(rig.rect("panel"), Rect::new(0.0, 0.0, width, 50.0));
        assert_eq!(rig.rect("a"), Rect::new(5.0, 5.0, 30.0, 20.0));
        assert_eq!(rig.rect("b"), Rect::new(second, 5.0, 40.0, 30.0));
        assert_eq!(rig.rect("c"), Rect::new(5.0, 35.0, 20.0, 10.0));
    }
}

/// In a column of 50 the words take two lines, 32 high, so a third child goes under them there and
/// not under the 40 beside them. In all the 100 they would take one line of 16.
#[test]
fn text_breaks_in_the_column_it_is_measured_in() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let panel = rec.place_by(Widget::placed().size((100.0, 90.0)), None, two_columns(0.0));
        rec.node("panel", panel, |rec| {
            words(rec, "text");
            rec.leaf("b", Widget::leaf().size((10.0, 40.0)));
            rec.leaf("c", Widget::leaf().size((10.0, 5.0)));
        });
    });
    assert_eq!(rig.rect("text").size.h, 32.0);
    assert_eq!(rig.rect("c"), Rect::new(0.0, 32.0, 10.0, 5.0));
}

/// Two columns of words with a gap of 10: at least 2 * 32 + 10 = 74 wide, and 2 * 72 + 10 = 154 on
/// one line each.
fn worded(rec: &mut NodeRecorder<'_>, cell: (u16, u16)) {
    let panel = Widget::placed().grid_cell(cell);
    let panel = rec.place_by(panel, None, two_columns(10.0));
    rec.node("panel", panel, |rec| {
        words(rec, "a");
        words(rec, "b");
    });
}

/// A `Hug` column of a grid and a scroll along X give the 154 of one line each. A row squeezes the
/// panel beside a fixed 30: of 300 it takes its 154, of 120 it is offered 90, in which the words
/// take two lines and the panel 74, and of 60 no less than that.
#[test]
fn a_panel_takes_its_width_where_its_parent_asks_for_one() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let tracks = GridTracks {
            rows: &[Track::HUG],
            cols: &[Track::HUG, Track::FILL],
        };
        rec.grid(
            "grid",
            Widget::grid().size(SizeSpec::FILL_W),
            tracks,
            |rec| {
                worded(rec, (0, 0));
                let rest = Widget::leaf().size(SizeSpec::FILL).grid_cell((0, 1));
                rec.leaf("rest", rest);
            },
        );
    });
    assert_eq!(rig.rect("panel"), Rect::new(0.0, 0.0, 154.0, 16.0));
    assert_eq!(rig.rect("rest"), Rect::new(154.0, 0.0, 246.0, 16.0));

    rig.run(SURFACE, |rec| {
        rec.node("view", Widget::scroll(Axis::X).size(50.0), |rec| {
            worded(rec, (0, 0));
        });
    });
    assert_eq!(rig.rect("panel").size, Size::new(154.0, 16.0));

    for (row, width, height) in [
        (300.0, 154.0, 16.0),
        (120.0, 74.0, 32.0),
        (60.0, 74.0, 32.0),
    ] {
        rig.run(SURFACE, |rec| {
            rec.node("row", Widget::hstack().size((row, 50.0)), |rec| {
                worded(rec, (0, 0));
                rec.leaf("beside", Widget::leaf().size(30.0));
            });
        });
        let panel = Rect::new(0.0, 0.0, width, height);
        assert_eq!(rig.rect("panel"), panel, "in {row}");
        assert_eq!(rig.rect("beside").min.x, width, "in {row}");
    }
}

/// Twice as wide as high and at most 100 wide, giving way to no height.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Half;

impl Layout for Half {
    type Work = ();

    fn measure(&self, (): &mut (), children: &mut MeasuredChildren<'_>) -> Measured {
        let width = children.offer(Axis::X).min(100.0);
        Measured {
            size: Size::new(width, width / 2.0),
            floor: Size::new(width, 0.0),
        }
    }

    fn place(&self, (): &mut (), _: &mut PlacedChildren<'_>) {}
}

/// The least is the floor answered with no room along the axis, the most the size with no bound.
/// So the worded columns are 74 to 154 wide, and a line of 16 high either way, as nothing bounds
/// their width there. A box of a fixed ratio is 0 to 100 wide, and 0 to 50 high by its floor of no
/// height.
#[test]
fn a_content_size_is_what_the_layout_measures() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node("canvas", Widget::canvas(), |rec| {
            worded(rec, (0, 0));
            let half = rec.place_by(Widget::placed(), None, Half);
            rec.leaf("half", half);
        });
    });
    for (id, axis, least, most) in [
        ("panel", Axis::X, 74.0, 154.0),
        ("panel", Axis::Y, 16.0, 16.0),
        ("half", Axis::X, 0.0, 100.0),
        ("half", Axis::Y, 0.0, 50.0),
    ] {
        let sizes =
            [LenReq::MinContent, LenReq::MaxContent].map(|req| rig.intrinsic(id, axis, req));
        assert_eq!(sizes, [least, most], "{id} along {axis:?}");
    }
}

/// As wide as its one child is high, and as high as it is wide.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Turned;

impl Layout for Turned {
    type Work = ();

    fn measure(&self, (): &mut (), children: &mut MeasuredChildren<'_>) -> Measured {
        let child = children.measure(0, Room::ALL, Room::ALL).size;
        Size::new(child.h, child.w).into()
    }

    fn place(&self, (): &mut (), _: &mut PlacedChildren<'_>) {}
}

/// A content size along one axis may follow from the children's along the other: there too a child
/// answers its least for the least, a word of 32, and its line of 72 for the most.
#[test]
fn a_child_answers_a_content_size_alike_on_both_axes() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let turned = rec.place_by(Widget::placed(), None, Turned);
        rec.node("turned", turned, |rec| words(rec, "text"));
    });
    for (axis, least, most) in [(Axis::X, 16.0, 16.0), (Axis::Y, 32.0, 72.0)] {
        let sizes = [LenReq::MinContent, LenReq::MaxContent];
        let sizes = sizes.map(|req| rig.intrinsic("turned", axis, req));
        assert_eq!(sizes, [least, most], "along {axis:?}");
    }
}

/// A layout that leaves its content sizes to its measure.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct ByMeasure<L>(L);

impl<L: Layout> Layout for ByMeasure<L> {
    type Work = L::Work;

    fn measure(&self, work: &mut L::Work, children: &mut MeasuredChildren<'_>) -> Measured {
        self.0.measure(work, children)
    }

    fn place(&self, work: &mut L::Work, children: &mut PlacedChildren<'_>) {
        self.0.place(work, children);
    }
}

/// A few children of any kind, whole px each, so that a sum is exact in any order.
fn any_children(rec: &mut NodeRecorder<'_>, rng: &mut SeededRng) {
    for idx in 0..rng.within(0, 5) {
        let id = format!("child {idx}");
        let mut px = |most: u16| f32::from(rng.within(0, most));
        let mut child = Widget::leaf().at((px(40) - 10.0, px(40) - 10.0)).margin((
            px(9) - 4.0,
            px(9),
            px(9),
            px(9) - 4.0,
        ));
        let box_size = (px(60), px(60));
        match rng.within(0, 4) {
            0 => rec.leaf(&id, child.size(box_size)),
            1 => rec.leaf(&id, child.size(SizeSpec::FILL).min_size(box_size)),
            2 => {
                child = child
                    .size((Sizing::FILL, Sizing::HUG))
                    .max_size((50.0, 200.0));
                let run = TextRun::new("aaaa bbbb cc", 16.0, TextWrap::WrapWithOverflow);
                rec.text_leaf(&id, child, run);
            }
            3 => rec.leaf(&id, child.size(box_size).visibility(Visibility::Collapsed)),
            _ => words(rec, &id),
        }
    }
}

/// The content sizes palantir's panels answer from their children's are the ones their measure
/// finds, for each axis and both sizes.
#[test]
fn a_panel_answers_the_content_size_it_measures() {
    fn check<L: Layout + Debug>(rig: &mut LayoutRig, layout: L, seed: u64) {
        rig.run(SURFACE, |rec| {
            rec.node("root", Widget::zstack(), |rec| {
                let answers = rec.place_by(Widget::placed(), None, layout);
                rec.node("answers", answers, |rec| {
                    any_children(rec, &mut SeededRng::new(seed));
                });
            });
        });
        let sizes = |rig: &mut LayoutRig, id: &str| {
            [Axis::X, Axis::Y].map(|axis| {
                [LenReq::MinContent, LenReq::MaxContent].map(|req| rig.intrinsic(id, axis, req))
            })
        };
        let answered = sizes(rig, "answers");
        rig.run(SURFACE, |rec| {
            rec.node("root", Widget::zstack(), |rec| {
                let measures = rec.place_by(Widget::placed(), None, ByMeasure(layout));
                rec.node("measures", measures, |rec| {
                    any_children(rec, &mut SeededRng::new(seed));
                });
            });
        });
        assert_eq!(answered, sizes(rig, "measures"), "seed {seed}, {layout:?}");
    }

    let mut rig = LayoutRig::new();
    for seed in 1..=300 {
        for axis in [Axis::X, Axis::Y] {
            check(&mut rig, Stack::new(axis, 3.0, Justify::Start), seed);
            let wraps = WrapStack::new(axis, Gaps::new(3.0, 5.0), Justify::Start, 200.0);
            check(&mut rig, wraps, seed);
        }
        check(&mut rig, Layers, seed);
        for size in [SizeSpec::HUG, SizeSpec::FILL, SizeSpec::FILL_W] {
            check(&mut rig, Canvas::new(size), seed);
        }
    }
}

/// A row of a fixed width asks its child for both content sizes at once, and each is a run of the
/// child's measure of its own: 32 for the longest word and 72 for the line. The row of 200 has room
/// for the line, and in the row of 40 it breaks into its words.
#[test]
fn a_layout_measures_once_for_each_content_size() {
    for (room, width) in [(200.0, 72.0), (40.0, 32.0)] {
        let mut rig = LayoutRig::new();
        rig.run(SURFACE, |rec| {
            rec.node("row", Widget::hstack().size((room, 50.0)), |rec| {
                let widget = rec.place_by(Widget::placed(), None, ByMeasure(Layers));
                rec.node("widget", widget, |rec| words(rec, "words"));
            });
        });
        assert_eq!(rig.rect("widget").size.w, width, "in {room}");
        for (req, want) in [(LenReq::MinContent, 32.0), (LenReq::MaxContent, 72.0)] {
            assert_eq!(rig.intrinsic("widget", Axis::X, req), want, "{req:?}");
        }
    }
}

/// Of a layout that writes no content size, a node is walked once an axis for both sizes. That is 5
/// walks: the outer widget along x, the inner along x and y, the text for both axes at once, and
/// the outer along y for its least height. The root takes one more for its least size on both axes,
/// and the row of a fixed size, which reaches no child, another.
#[test]
fn both_content_sizes_of_a_layout_take_one_walk_an_axis() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node("row", Widget::hstack().size((200.0, 50.0)), |rec| {
            let outer = rec.place_by(Widget::placed(), None, ByMeasure(Layers));
            rec.node("outer", outer, |rec| {
                let inner = rec.place_by(Widget::placed(), None, ByMeasure(Layers));
                rec.node("inner", inner, |rec| words(rec, "words"));
            });
        });
    });
    assert_eq!(rig.engine().scratch.counters.intrinsic_computes(), 2 + 5);
}

/// Measures to 10 x 10, and answers `least` along x for the least, or leaves it to the measure
/// where that is under zero.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Answers {
    least: f32,
}

impl Layout for Answers {
    type Work = ();

    fn measure(&self, (): &mut (), _: &mut MeasuredChildren<'_>) -> Measured {
        Size::new(10.0, 10.0).into()
    }

    fn content_size(&self, _: &mut MeasuredChildren<'_>, axis: Axis, req: LenReq) -> Option<f32> {
        (self.least >= 0.0 && axis == Axis::X && req == LenReq::MinContent).then_some(self.least)
    }

    fn place(&self, (): &mut (), _: &mut PlacedChildren<'_>) {}
}

/// One answered size stands in for the measure's 10, and each of the rest is still that.
#[test]
fn a_layout_answers_the_content_sizes_it_writes_and_no_others() {
    for (answer, least) in [(4.0, 4.0), (-1.0, 10.0)] {
        let mut rig = LayoutRig::new();
        rig.run(SURFACE, |rec| {
            let layout = Answers { least: answer };
            let widget = rec.place_by(Widget::placed(), None, layout);
            rec.leaf("widget", widget);
        });
        for (axis, req, want) in [
            (Axis::X, LenReq::MinContent, least),
            (Axis::X, LenReq::MaxContent, 10.0),
            (Axis::Y, LenReq::MinContent, 10.0),
            (Axis::Y, LenReq::MaxContent, 10.0),
        ] {
            assert_eq!(rig.intrinsic("widget", axis, req), want, "{axis:?} {req:?}");
        }
    }
    panic_probe::assert_panics_with("a layout answers inf for its MinContent along X", || {
        LayoutRig::new().run(SURFACE, |rec| {
            let layout = Answers {
                least: f32::INFINITY,
            };
            let widget = rec.place_by(Widget::placed(), None, layout);
            rec.leaf("widget", widget);
        });
    });
}

/// Answers its content sizes from a measure of its one child, but for the least along y, which it
/// leaves to its own measure having measured the child already.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct MeasuresToAnswer;

impl Layout for MeasuresToAnswer {
    type Work = ();

    fn measure(&self, (): &mut (), children: &mut MeasuredChildren<'_>) -> Measured {
        children.measure(0, Room::ALL, Room::ALL)
    }

    fn content_size(
        &self,
        children: &mut MeasuredChildren<'_>,
        axis: Axis,
        req: LenReq,
    ) -> Option<f32> {
        let child = children.measure(0, Room::ALL, Room::ALL).size;
        (axis == Axis::X || req == LenReq::MaxContent).then_some(axis.main(child))
    }

    fn place(&self, (): &mut (), _: &mut PlacedChildren<'_>) {}
}

/// Each content size asked for is a run of its own, and so is the measure one is left to: a child
/// is measured once in each, however many sizes one walk finds. The words are 32 to 72 wide and a
/// line of 16 high.
#[test]
fn a_child_is_measured_once_for_each_content_size() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node("row", Widget::hstack().size((200.0, 50.0)), |rec| {
            let widget = rec.place_by(Widget::placed(), None, MeasuresToAnswer);
            rec.node("widget", widget, |rec| words(rec, "words"));
        });
    });
    for (axis, least, most) in [(Axis::X, 32.0, 72.0), (Axis::Y, 16.0, 16.0)] {
        let sizes = [LenReq::MinContent, LenReq::MaxContent];
        let sizes = sizes.map(|req| rig.intrinsic("widget", axis, req));
        assert_eq!(sizes, [least, most], "along {axis:?}");
    }
}

/// What a [`Reader`] does with its room.
const TAKES_ALL_BUT: u32 = 0;
const TAKES_EXACTLY: u32 = 1;
const ASKS_WHETHER_FITS: u32 = 2;
const READS_THE_OFFER: u32 = 3;

/// Reads its room along one axis, 1 for Y, by `what` and `extent`, and measures nothing.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Reader {
    what: u32,
    axis: u32,
    extent: f32,
}

impl Layout for Reader {
    type Work = ();

    fn measure(&self, (): &mut (), children: &mut MeasuredChildren<'_>) -> Measured {
        let axis = if self.axis == 0 { Axis::X } else { Axis::Y };
        let room = match self.what {
            ASKS_WHETHER_FITS => {
                children.fits(axis, self.extent);
                return Measured::ZERO;
            }
            READS_THE_OFFER => {
                children.offer(axis);
                return Measured::ZERO;
            }
            TAKES_EXACTLY => Room::Exact(self.extent),
            _ => Room::AllBut(self.extent),
        };
        match axis {
            Axis::X => children.measure(0, room, 0.0),
            Axis::Y => children.measure(0, 0.0, room),
        };
        Measured::ZERO
    }

    fn place(&self, (): &mut (), _: &mut PlacedChildren<'_>) {}
}

/// Measured at 100, a panel measures again at `to` only where an answer it read may have changed.
/// Its one child, a panel too, asks whether 50 fits, so it holds from 50, and in all the room but
/// 20 from 70. A room of exactly 30 holds at any offer, a need of 50 that fits from 50, and one of
/// 150 that does not, as the offer read, at 100 alone. Two runs are the panel's and the child's.
#[test]
fn a_measure_holds_as_far_as_what_the_layout_read() {
    for (what, extent, to, ran) in [
        (TAKES_ALL_BUT, 20.0, 200.0, 0),
        (TAKES_ALL_BUT, 20.0, 70.0, 0),
        (TAKES_ALL_BUT, 20.0, 69.0, 2),
        (TAKES_EXACTLY, 30.0, 200.0, 0),
        (TAKES_EXACTLY, 30.0, 1.0, 0),
        (ASKS_WHETHER_FITS, 50.0, 200.0, 0),
        (ASKS_WHETHER_FITS, 50.0, 50.0, 0),
        (ASKS_WHETHER_FITS, 50.0, 49.0, 1),
        (ASKS_WHETHER_FITS, 150.0, 101.0, 1),
        (ASKS_WHETHER_FITS, 150.0, 99.0, 1),
        (READS_THE_OFFER, 0.0, 101.0, 1),
        (READS_THE_OFFER, 0.0, 99.0, 1),
    ] {
        for axis in [0, 1] {
            let mut rig = LayoutRig::new();
            let mut runs_at = |extent_along: f32| {
                let before = rig.engine().scratch.counters.measure_calls();
                rig.run(SURFACE, |rec| {
                    let room = if axis == 0 {
                        (extent_along, 100.0)
                    } else {
                        (100.0, extent_along)
                    };
                    rec.node("room", Widget::zstack().size(room), |rec| {
                        let reader = Reader { what, axis, extent };
                        let panel = Widget::placed().size(SizeSpec::FILL);
                        let panel = rec.place_by(panel, None, reader);
                        let takes_child = matches!(what, TAKES_ALL_BUT | TAKES_EXACTLY);
                        rec.node("panel", panel, |rec| {
                            if takes_child {
                                let asks = Reader {
                                    what: ASKS_WHETHER_FITS,
                                    axis,
                                    extent: 50.0,
                                };
                                let child = rec.place_by(Widget::placed(), None, asks);
                                rec.leaf("child", child);
                            }
                        });
                    });
                });
                rig.engine().scratch.counters.measure_calls() - before
            };
            runs_at(100.0);
            assert_eq!(runs_at(to), ran, "{what} {extent} to {to}, axis {axis}");
        }
    }
}

/// Measures its first child in a room 5 less than nothing, and no other.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct FirstAlone;

impl Layout for FirstAlone {
    type Work = ();

    fn measure(&self, (): &mut (), children: &mut MeasuredChildren<'_>) -> Measured {
        assert_eq!(children.count(), 2);
        assert_eq!(children.child(1).max_size, Size::new(60.0, 70.0));
        assert_eq!(children.min_content(0, Axis::X), 32.0);
        assert_eq!(children.max_content(0, Axis::X), 72.0);
        assert_eq!(children.max_content(0, Axis::Y), 16.0);
        children.measure(0, -5.0, Room::ALL)
    }

    fn place(&self, (): &mut (), children: &mut PlacedChildren<'_>) {
        assert_eq!(children.count(), 2);
        assert_eq!(children.measured(0).size.h, 32.0);
        assert_eq!(children.measured(1).size.h, 32.0);
    }
}

/// The first child gets no room and breaks each word, 32 x 32, which is the panel's size. The
/// second, left out, is measured in all the 50 there are, on two lines too, and adds nothing. A
/// collapsed one between them is not counted.
#[test]
fn a_child_left_unmeasured_is_measured_in_all_the_room() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node("room", Widget::zstack().size((50.0, 100.0)), |rec| {
            let panel = rec.place_by(Widget::placed(), None, FirstAlone);
            rec.node("panel", panel, |rec| {
                words(rec, "first");
                rec.leaf("gone", Widget::leaf().visibility(Visibility::Collapsed));
                let run = TextRun::new("aaaa bbbb", 16.0, TextWrap::WrapWithOverflow);
                rec.text_leaf("second", Widget::leaf().max_size((60.0, 70.0)), run);
            });
        });
    });
    assert_eq!(rig.rect("panel"), Rect::new(0.0, 0.0, 32.0, 32.0));
}

/// A waterfall in a waterfall works in a list of its own. The outer has columns of 100: the inner
/// takes the first with its 20 x 10, 20 x 30 and 20 x 10, 40 x 30 in all, a 10 x 20 the second, and
/// a 10 x 5 goes under the 20.
#[test]
fn a_layout_in_its_like_keeps_a_work_of_its_own() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let outer = Widget::placed().size((200.0, 90.0));
        let outer = rec.place_by(outer, None, two_columns(0.0));
        rec.node("outer", outer, |rec| {
            let inner = rec.place_by(Widget::placed(), None, two_columns(0.0));
            rec.node("inner", inner, |rec| {
                for (id, height) in [("a", 10.0), ("b", 30.0), ("c", 10.0)] {
                    rec.leaf(id, Widget::leaf().size((20.0, height)));
                }
            });
            rec.leaf("second", Widget::leaf().size((10.0, 20.0)));
            rec.leaf("third", Widget::leaf().size((10.0, 5.0)));
        });
    });
    assert_eq!(rig.rect("inner"), Rect::new(0.0, 0.0, 40.0, 30.0));
    assert_eq!(rig.rect("b"), Rect::new(20.0, 0.0, 20.0, 30.0));
    assert_eq!(rig.rect("c"), Rect::new(0.0, 10.0, 20.0, 10.0));
    assert_eq!(rig.rect("second"), Rect::new(100.0, 0.0, 10.0, 20.0));
    assert_eq!(rig.rect("third"), Rect::new(100.0, 20.0, 10.0, 5.0));
}

/// Breaks the rule of the measure its number names, in [`a_measure_refuses_what_breaks_it`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Breaks(u32);

impl Layout for Breaks {
    type Work = ();

    fn measure(&self, (): &mut (), children: &mut MeasuredChildren<'_>) -> Measured {
        let square = |extent| Size::new(extent, extent);
        match self.0 {
            0 => {
                children.measure(0, Room::ALL, Room::ALL);
                children.measure(0, Room::ALL, Room::ALL)
            }
            1 => children.measure(0, f32::NAN, Room::ALL),
            2 => children.measure(0, Room::ALL, Room::AllBut(f32::NAN)),
            3 => children.measure(0, Room::AllBut(f32::INFINITY), Room::ALL),
            4 => {
                children.fits(Axis::X, f32::NAN);
                Measured::ZERO
            }
            5 => children.measure(1, Room::ALL, Room::ALL),
            6 => square(f32::INFINITY).into(),
            7 => Measured {
                size: square(10.0),
                floor: Size::new(11.0, 0.0),
            },
            _ => Measured {
                size: square(10.0),
                floor: Size::new(0.0, 11.0),
            },
        }
    }

    fn place(&self, (): &mut (), _: &mut PlacedChildren<'_>) {}
}

/// Each contract of the measure names itself, and the line of the layout where a call broke it; a
/// rig a layout panicked in lays out again.
#[test]
fn a_measure_refuses_what_breaks_it() {
    let mut rig = LayoutRig::new();
    for (rule, panics) in [
        (0, "a layout measures child 0 a second time"),
        (1, "a child is measured in a room of NaN"),
        (2, "in all the room but NaN"),
        (3, "in all the room but inf"),
        (4, "a layout asks whether NaN fits"),
        (5, "a layout asks for child 1 of 1"),
        (6, "not a finite size"),
        (7, "narrower than its floor of"),
        (8, "lower than its floor of"),
    ] {
        let site = panic_probe::panic_site(panics, || {
            rig.run(SURFACE, |rec| {
                let placed = rec.place_by(Widget::placed().size(10.0), None, Breaks(rule));
                rec.node("placed", placed, |rec| rec.leaf("a", Widget::leaf()));
            });
        });
        let by_a_call = rule < 6;
        assert_eq!(site.starts_with(file!()), by_a_call, "{panics}, at {site}");
    }
    rig.run(SURFACE, |rec| three(rec, 0.0, 50.0));
    assert_eq!(rig.rect("a"), Rect::new(10.0, 10.0, 50.0, 80.0));
}

/// Asks past the last child: 0 for its settings, 1 for its fit, 2 for its measure, and 3 puts it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct AsksPast(u32);

impl Layout for AsksPast {
    type Work = ();

    fn place(&self, (): &mut (), children: &mut PlacedChildren<'_>) {
        let past = children.count();
        match self.0 {
            0 => {
                let _ = children.child(past);
            }
            1 => {
                let _ = children.fit(past, Rect::ZERO);
            }
            2 => {
                let _ = children.measured(past);
            }
            _ => children.place(past, Rect::ZERO),
        }
    }
}

/// Each contract the caller breaks names itself; a rig a layout panicked in lays out again.
#[test]
fn a_placed_widget_refuses_what_it_cannot_place() {
    let mut rig = LayoutRig::new();
    for (margin, rect, panics) in [
        (0.0, Rect::new(f32::NAN, 0.0, 1.0, 1.0), "not a finite rect"),
        (
            0.0,
            Rect::new(0.0, f32::INFINITY, 1.0, 1.0),
            "not a finite rect",
        ),
        (
            0.0,
            Rect::new(0.0, 0.0, f32::INFINITY, 1.0),
            "not a finite rect",
        ),
        (
            0.0,
            Rect::new(0.0, 0.0, 1.0, f32::INFINITY),
            "not a finite rect",
        ),
        (0.0, Rect::new(0.0, 0.0, -1.0, 1.0), "narrower than 0"),
        (0.0, Rect::new(0.0, 0.0, 1.0, -1.0), "lower than 0"),
        (-5.0, Rect::new(0.0, 0.0, -11.0, 1.0), "narrower than -10"),
        (-5.0, Rect::new(0.0, 0.0, 1.0, -11.0), "lower than -10"),
    ] {
        panic_probe::assert_panics_with(panics, || {
            rig.run(SURFACE, |rec| {
                let placed = Widget::placed().size(10.0);
                let placed = rec.place_by(placed, None, At(rect));
                let leaf = Widget::leaf().margin(margin);
                rec.node("placed", placed, |rec| rec.leaf("a", leaf));
            });
        });
    }
    for ask in 0..4 {
        let site = panic_probe::panic_site("the len is 1 but the index is 1", || {
            rig.run(SURFACE, |rec| {
                let placed = rec.place_by(Widget::placed().size(10.0), None, AsksPast(ask));
                rec.node("placed", placed, |rec| rec.leaf("a", Widget::leaf()));
            });
        });
        assert!(site.starts_with(file!()), "{ask} names {site}");
    }
    rig.run(SURFACE, |rec| three(rec, 0.0, 50.0));
    assert_eq!(rig.rect("a"), Rect::new(10.0, 10.0, 50.0, 80.0));

    for (named, panics) in [
        ("later", "not recorded earlier this frame"),
        ("leaf", "a Leaf and no viewport"),
    ] {
        panic_probe::assert_panics_with(panics, || {
            LayoutRig::new().run(SURFACE, |rec| {
                rec.leaf("leaf", Widget::leaf());
                let _ = rec.place_by(Widget::placed(), Some(named), ViewShare);
            });
        });
    }

    panic_probe::assert_panics_with("in no parent of the viewport it names", || {
        LayoutRig::new().run(SURFACE, |rec| {
            rec.leaf("view", Widget::scroll(Axis::Y));
            rec.node("panel", Widget::zstack(), |rec| {
                let placed = rec.place_by(Widget::placed(), Some("view"), ViewShare);
                rec.leaf("placed", placed);
            });
        });
    });
}

/// A layout that panics as a grid asks for its content size leaves nothing in the lists of either
/// once the next run starts.
#[test]
fn a_run_drops_what_a_panicked_layout_left() {
    fn run(rig: &mut LayoutRig, least: f32) {
        rig.run(SURFACE, |rec| {
            let tracks = GridTracks {
                rows: &[Track::HUG],
                cols: &[Track::HUG],
            };
            rec.grid("grid", Widget::grid(), tracks, |rec| {
                let widget = rec.place_by(Widget::placed(), None, Answers { least });
                rec.leaf("widget", widget);
            });
        });
    }
    let mut rig = LayoutRig::new();
    panic_probe::assert_panics_with("a layout answers inf", || run(&mut rig, f32::INFINITY));
    run(&mut rig, 4.0);
    let scratch = &rig.engine().scratch;
    assert_eq!(scratch.grid.track_aggregator.len(), 0);
    assert_eq!(scratch.placing.offered.len(), 0);
}
