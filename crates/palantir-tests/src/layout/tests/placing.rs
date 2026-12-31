use bytemuck::NoUninit;
use glam::{BVec2, Vec2};
use palantir_core::internals::{SeededRng, Waterfall};
use palantir_core::suite_internals::{ByMeasure, LayoutRig, NodeRecorder, TextRun, panic_probe};
use palantir_core::widget::{
    Layout, LayoutChild, LenReq, MeasureCtx, Measured, PlaceCtx, Room, Widget, WidgetLayout,
};
use palantir_core::{
    Align, Axis, Configure, HAlign, Layer, Layers, Rect, Size, SizeSpec, Sizing, Spacing, TextWrap,
    VAlign, Visibility, WidgetId,
};
use palantir_widgets::{CanvasLayout, GridCell, GridLayout, Stack, Track, WrapStack};
use std::fmt::Debug;
use std::num::NonZeroU16;

const SURFACE: Size = Size::new(400.0, 300.0);

/// How often the layouts of some widgets ran in one run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Calls {
    measured: usize,
    placed: usize,
}

/// How often the layouts of the widgets `ids` ran in `run`.
fn calls_in(rig: &mut LayoutRig, ids: &[&str], run: impl FnOnce(&mut NodeRecorder<'_>)) -> Calls {
    rig.run(SURFACE, run);
    let counters = &rig.engine().scratch.counters;
    let ids = ids.iter().map(WidgetId::from_hash);
    Calls {
        measured: ids.clone().map(|id| counters.measure_calls(id)).sum(),
        placed: ids.map(|id| counters.place_calls(id)).sum(),
    }
}

/// Every child but the last, one after another from the left, each so wide and as high as the
/// widget.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct Columns(f32);

impl Layout for Columns {
    type List = ();
    type Kept = ();
    type Work = ();

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let children = ctx.children;
        let height = ctx.size.h;
        let mut x = 0.0;
        for idx in 0..children.count() - 1 {
            children.place(idx, Rect::new(x, 0.0, self.0, height));
            x += self.0;
        }
    }
}

/// [`Columns`] turned: one below another, each so high.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct Rows(f32);

impl Layout for Rows {
    type List = ();
    type Kept = ();
    type Work = ();

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let children = ctx.children;
        let width = ctx.size.w;
        let mut y = 0.0;
        for idx in 0..children.count() - 1 {
            children.place(idx, Rect::new(0.0, y, width, self.0));
            y += self.0;
        }
    }
}

/// A widget in a panel at `x` of a canvas, 200 x 100 with a padding of 10, over three
/// children by [`Columns`] of `width`: two leaves, and a row over one.
fn three(rec: &mut NodeRecorder<'_>, x: f32, width: f32) {
    rec.node(
        "canvas",
        Widget::new().size(Sizing::FILL),
        CanvasLayout,
        |rec| {
            rec.with_child_data(Vec2::new(x, 0.0), |rec| {
                rec.node("panel", Widget::new(), Layers::new(), |rec| {
                    let placed = Widget::new().size((200.0, 100.0)).padding(10.0);

                    rec.node("placed", placed, Columns(width), |rec| {
                        rec.leaf("a", Widget::new().size((5.0, 5.0)));
                        rec.leaf("b", Widget::new().margin(4.0));
                        rec.node("c", Widget::new().size((30.0, 30.0)), Stack::row(), |rec| {
                            rec.leaf("in c", Widget::new().size((30.0, 20.0)));
                        });
                    });
                });
            });
        },
    );
}

/// The inner box is 180 x 80 at (10, 10), so columns of 50 stand at 10 and 60, 80 high, whatever
/// their own size says; a margin comes off the rect. The child left out has no size at the inner
/// corner, nor has what is in it. The rects follow the widget and the layout.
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
        for id in ["c", "in c"] {
            let gone = Rect::new(x + 10.0, 10.0, 0.0, 0.0);
            assert_eq!(rig.rect(id), gone, "{label}: {id}");
        }
    }
}

/// A leaf of 30 x 30 makes no Hug widget of it larger than its padding, in either content size.
#[test]
fn the_children_add_nothing_to_the_size() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node("row", Widget::new(), Stack::row(), |rec| {
            let placed = Widget::new().padding(3.0);
            rec.node("placed", placed, Columns(9.0), |rec| {
                rec.leaf("a", Widget::new().size((30.0, 30.0)));
            });
        });
    });
    assert_eq!(rig.rect("placed"), Rect::new(0.0, 0.0, 6.0, 6.0));
    assert_eq!(rig.rect("row").size, Size::new(6.0, 6.0));
}

/// A widget of 40 x 40 at the corner, over two leaves by `layout`.
fn two(rec: &mut NodeRecorder<'_>, layout: impl Layout<List = ()>) {
    let placed = Widget::new().size(40.0);
    rec.node("placed", placed, layout, |rec| {
        rec.leaf("a", Widget::new());
        rec.leaf("b", Widget::new());
    });
}

/// A layout runs again only where a rect may move: not for the same widget elsewhere, but for other
/// bytes and for another type over the same ones.
#[test]
fn a_layout_runs_again_for_what_it_reads() {
    fn placed(rig: &mut LayoutRig, layout: impl Layout<List = ()>) -> usize {
        calls_in(rig, &["placed"], |rec| two(rec, layout)).placed
    }

    let mut rig = LayoutRig::new();
    for (x, width, want, label) in [
        (0.0, 50.0, 1, "the first layout"),
        (0.0, 50.0, 0, "nothing changed"),
        (30.0, 50.0, 0, "moved"),
        (30.0, 60.0, 1, "other bytes"),
    ] {
        let calls = calls_in(&mut rig, &["placed"], |rec| three(rec, x, width)).placed;
        assert_eq!(calls, want, "{label}");
    }

    assert_eq!(placed(&mut rig, Columns(20.0)), 1);
    assert_eq!(rig.rect("a"), Rect::new(0.0, 0.0, 20.0, 40.0));
    assert_eq!(placed(&mut rig, Rows(20.0)), 1);
    assert_eq!(rig.rect("a"), Rect::new(0.0, 0.0, 40.0, 20.0));

    let track = Track::fixed(20.0);
    for (track, axis, trailing, want, rect) in [
        (track, Axis::X, false, 1, Rect::new(0.0, 0.0, 20.0, 40.0)),
        (track, Axis::X, false, 0, Rect::new(0.0, 0.0, 20.0, 40.0)),
        (track, Axis::Y, false, 1, Rect::new(0.0, 0.0, 40.0, 20.0)),
        (track, Axis::Y, true, 1, Rect::new(0.0, 20.0, 40.0, 20.0)),
        (
            Track::FILL,
            Axis::Y,
            true,
            1,
            Rect::new(0.0, 0.0, 40.0, 40.0),
        ),
    ] {
        let strip = Strip {
            track,
            axis,
            trailing,
            _pad: [0; 2],
        };
        assert_eq!(placed(&mut rig, strip), want, "{strip:?}");
        assert_eq!(rig.rect("a"), rect, "{strip:?}");
    }
}

/// The first child in a strip of `track` along `axis`, at its far end if `trailing`.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct Strip {
    track: Track,
    axis: Axis,
    trailing: bool,
    _pad: [u8; 2],
}

impl Layout for Strip {
    type List = ();
    type Kept = ();
    type Work = ();

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let children = ctx.children;
        let all = self.axis.main(ctx.size);
        let extent = self.track.sizing().fixed_value().unwrap_or(all);
        let at = if self.trailing { all - extent } else { 0.0 };
        let cross = self.axis.cross(ctx.size);
        let rect = match self.axis {
            Axis::X => Rect::new(at, 0.0, extent, cross),
            Axis::Y => Rect::new(0.0, at, cross, extent),
        };
        children.place(0, rect);
    }
}

/// Each child as wide as the number of runs that shared its work.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct Runs(u32);

impl Layout for Runs {
    type List = ();
    type Kept = ();
    type Work = Vec<u32>;

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let PlaceCtx {
            work: runs,
            children,
            ..
        } = ctx;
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
            rec.node("panel", Widget::new(), Layers::new(), |rec| {
                for (id, child) in [("first", "a"), ("second", "b")] {
                    let placed = Widget::new().size(40.0);
                    rec.node(id, placed, Runs(bytes), |rec| {
                        rec.leaf(child, Widget::new());
                    });
                }
            });
        });
        assert_eq!(["a", "b"].map(|id| rig.rect(id).size.w), want);
    }
}

/// Its children in a row, `gap` apart, each at a share of the width there is by what it measured to.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct Shares {
    gap: f32,
}

impl Layout for Shares {
    type List = ();
    type Kept = Vec<f32>;
    type Work = ();

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let MeasureCtx {
            kept: widths,
            children,
            ..
        } = ctx;
        let mut all = Size::ZERO;
        for idx in 0..children.count() {
            let Size { w, h } = children.measure(idx, Room::ALL, Room::ALL).size;
            widths.push(w);
            all = Size::new(all.w + w, all.h.max(h));
        }
        all.into()
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let PlaceCtx {
            size,
            kept: widths,
            children,
            ..
        } = ctx;
        assert_eq!(widths.len(), children.count());
        let Size { w, h } = size;
        let share = (w - self.gap * (widths.len() - 1) as f32) / widths.iter().sum::<f32>();
        let mut x = 0.0;
        for (idx, width) in widths.iter().enumerate() {
            children.place(idx, Rect::new(x, 0.0, width * share, h));
            x += width * share + self.gap;
        }
    }
}

/// A panel puts its children by what it kept of them, in the frame that measured them and in later
/// ones that only gave it another width, and so does the one inside it. The outer keeps 10, 40 and
/// 30, and the inner 10 and 30: at a width of 160 each is twice as wide. Another gap measures the
/// outer again, and the inner keeps what it had.
#[test]
fn a_layout_places_by_what_its_last_measure_kept() {
    let mut rig = LayoutRig::new();
    for (width, gap, measures, places, want) in [
        (
            160.0,
            0.0,
            2,
            2,
            [(0.0, 20.0), (20.0, 20.0), (40.0, 60.0), (100.0, 60.0)],
        ),
        (
            320.0,
            0.0,
            0,
            2,
            [(0.0, 40.0), (40.0, 40.0), (80.0, 120.0), (200.0, 120.0)],
        ),
        (
            80.0,
            0.0,
            0,
            2,
            [(0.0, 10.0), (10.0, 10.0), (20.0, 30.0), (50.0, 30.0)],
        ),
        (
            180.0,
            10.0,
            1,
            2,
            [(0.0, 20.0), (30.0, 20.0), (50.0, 60.0), (120.0, 60.0)],
        ),
        (
            340.0,
            10.0,
            0,
            2,
            [(0.0, 40.0), (50.0, 40.0), (90.0, 120.0), (220.0, 120.0)],
        ),
    ] {
        let calls = calls_in(&mut rig, &["outer", "inner"], |rec| {
            rec.node(
                "room",
                Widget::new().size((width, 100.0)),
                Layers::new(),
                |rec| {
                    let outer = Widget::new().size(Sizing::FILL);

                    rec.node("outer", outer, Shares { gap }, |rec| {
                        rec.leaf("a", Widget::new().size(10.0));
                        let inner = Widget::new();
                        rec.node("inner", inner, Shares { gap: 0.0 }, |rec| {
                            rec.leaf("b", Widget::new().size(10.0));
                            rec.leaf("c", Widget::new().size(30.0));
                        });
                        rec.leaf("d", Widget::new().size(30.0));
                    });
                },
            );
        });
        let want_calls = Calls {
            measured: measures,
            placed: places,
        };
        assert_eq!(calls, want_calls, "{width}, {gap} apart");
        let rects = ["a", "b", "c", "d"].map(|id| rig.rect(id));
        let want = want.map(|(x, w)| Rect::new(x, 0.0, w, 100.0));
        assert_eq!(rects, want, "{width}, {gap} apart");
    }
}

/// Its children one after another in columns as wide as the list says, one entry each.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct ColumnsOf {
    height: f32,
}

impl Layout for ColumnsOf {
    type List = [f32];
    type Kept = ();
    type Work = ();

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let widths = ctx.list;
        Size::new(widths.iter().sum(), self.height).into()
    }

    fn content_size(&self, ctx: MeasureCtx<'_, '_, Self>, axis: Axis, _: LenReq) -> Option<f32> {
        let widths = ctx.list;
        (axis == Axis::X).then(|| widths.iter().sum())
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let PlaceCtx {
            list: widths,
            children,
            ..
        } = ctx;
        let mut x = 0.0;
        for (idx, &width) in widths.iter().enumerate() {
            children.place(idx, Rect::new(x, 0.0, width, self.height));
            x += width;
        }
    }
}

/// Two panels of one type stand in a row, each by its own list, which its measure, its content
/// size and its place all read. Equal lists run nothing; one changed entry, or one that moves from
/// a list to the other, runs the panels it touches. Each has three children, and one past the end
/// of the list goes nowhere.
#[test]
fn each_layout_reads_the_list_it_was_given() {
    let mut rig = LayoutRig::new();
    for (a, b, calls, a_xs, b_xs) in [
        (
            &[10.0, 20.0][..],
            &[5.0, 15.0][..],
            2,
            &[0.0, 10.0][..],
            &[30.0, 35.0][..],
        ),
        (&[10.0, 20.0], &[5.0, 15.0], 0, &[0.0, 10.0], &[30.0, 35.0]),
        (&[10.0, 20.0], &[5.0, 40.0], 1, &[0.0, 10.0], &[30.0, 35.0]),
        (&[20.0, 10.0], &[5.0, 40.0], 1, &[0.0, 20.0], &[30.0, 35.0]),
        (&[20.0], &[10.0, 5.0, 40.0], 2, &[0.0], &[20.0, 30.0, 35.0]),
        (&[], &[10.0, 5.0, 40.0], 1, &[], &[0.0, 10.0, 15.0]),
    ] {
        let ran = calls_in(&mut rig, &["a", "b"], |rec| {
            rec.node("row", Widget::new(), Stack::row(), |rec| {
                for (id, widths) in [("a", a), ("b", b)] {
                    let layout = ColumnsOf { height: 5.0 };
                    let widget = Widget::new();
                    rec.node(
                        id,
                        widget,
                        layout.with_list(widths.iter().copied()),
                        |rec| {
                            for idx in 0..3 {
                                rec.leaf(&format!("{id}{idx}"), Widget::new());
                            }
                        },
                    );
                }
            });
        });
        let want = Calls {
            measured: calls,
            placed: calls,
        };
        assert_eq!(ran, want, "{a:?} and {b:?}");
        for (id, widths, xs) in [("a", a, a_xs), ("b", b, b_xs)] {
            let rects: Vec<_> = xs
                .iter()
                .zip(widths)
                .map(|(&x, &w)| Rect::new(x, 0.0, w, 5.0))
                .collect();
            assert_eq!(rig.child_rects(id)[..widths.len()], rects, "{widths:?}");
            let sum = widths.iter().sum();
            assert_eq!(rig.rect(id).size, Size::new(sum, 5.0), "{widths:?}");
            assert_eq!(
                rig.intrinsic(id, Axis::X, LenReq::MinContent),
                sum,
                "{widths:?}"
            );
        }
    }
}

/// 10 px for each entry of its list, which holds nothing.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct Counted;

impl Layout for Counted {
    type List = [()];
    type Kept = ();
    type Work = ();

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        Size::new(10.0 * ctx.list.len() as f32, 10.0).into()
    }

    fn place(&self, _: PlaceCtx<'_, '_, Self>) {}
}

/// A list whose entries hold no byte is told from another by its length.
#[test]
fn a_list_of_empty_entries_is_read_by_its_length() {
    let mut rig = LayoutRig::new();
    for (count, width) in [(2, 20.0), (3, 30.0), (0, 0.0)] {
        rig.run(SURFACE, |rec| {
            rec.node("root", Widget::new(), Layers::new(), |rec| {
                let widget = Widget::new();
                rec.node(
                    "counted",
                    widget,
                    Counted.with_list(vec![(); count].iter().copied()),
                    |_| {},
                );
            });
        });
        assert_eq!(rig.rect("counted").size, Size::new(width, 10.0), "{count}");
    }
}

/// 10 x 10, with its child as large as the room it was measured in.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct KeepsRoom;

impl Layout for KeepsRoom {
    type List = ();
    type Kept = Vec<Size>;
    type Work = ();

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let MeasureCtx {
            kept: room,
            children,
            ..
        } = ctx;
        room.push(Size::new(children.offer(Axis::X), children.offer(Axis::Y)));
        Size::new(10.0, 10.0).into()
    }

    fn content_size(&self, ctx: MeasureCtx<'_, '_, Self>, _: Axis, _: LenReq) -> Option<f32> {
        assert_eq!(ctx.kept.as_slice(), []);
        ctx.kept.push(Size::ZERO);
        None
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let PlaceCtx {
            kept: room,
            children,
            ..
        } = ctx;
        let &[size] = room.as_slice() else {
            panic!("{room:?} is not what one measure keeps");
        };
        children.place(0, Rect::new(0.0, 0.0, size.w, size.h));
    }
}

/// A row asks for the content width ahead of the measure, by a run with no bound, and only the
/// measure in the 200 x 50 there are keeps its room.
#[test]
fn a_run_for_a_content_size_keeps_nothing() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node(
            "row",
            Widget::new().size((200.0, 50.0)),
            Stack::row(),
            |rec| {
                let widget = Widget::new();
                rec.node("widget", widget, KeepsRoom, |rec| {
                    rec.leaf("a", Widget::new());
                });
            },
        );
    });
    assert!(rig.engine().scratch.counters.intrinsic_computes() > 0);
    assert_eq!(rig.rect("a"), Rect::new(0.0, 0.0, 200.0, 50.0));
}

/// The main plane keeps 10 and 30, and a popup over it 60 and 20. Each gets its own back in the
/// frames that only change how wide they are.
#[test]
fn each_plane_gets_back_what_it_kept() {
    fn shares(rec: &mut NodeRecorder<'_>, width: f32, ids: [&str; 4], widths: [f32; 2]) {
        let [room, panel, first, second] = ids;
        rec.node(
            room,
            Widget::new().size((width, 100.0)),
            Layers::new(),
            |rec| {
                let widget = Widget::new().size(Sizing::FILL);

                rec.node(panel, widget, Shares { gap: 0.0 }, |rec| {
                    rec.leaf(first, Widget::new().size(widths[0]));
                    rec.leaf(second, Widget::new().size(widths[1]));
                });
            },
        );
    }
    let mut rig = LayoutRig::new();
    for (width, over, measures, want) in [
        (
            80.0,
            80.0,
            2,
            [(0.0, 20.0), (20.0, 60.0), (5.0, 60.0), (65.0, 20.0)],
        ),
        (
            160.0,
            120.0,
            0,
            [(0.0, 40.0), (40.0, 120.0), (5.0, 90.0), (95.0, 30.0)],
        ),
        (
            120.0,
            160.0,
            0,
            [(0.0, 30.0), (30.0, 90.0), (5.0, 120.0), (125.0, 40.0)],
        ),
    ] {
        let calls = calls_in(&mut rig, &["under", "above"], |rec| {
            shares(rec, width, ["main", "under", "a", "b"], [10.0, 30.0]);
            rec.layer(Layer::Popup, Vec2::new(5.0, 7.0), |rec| {
                shares(rec, over, ["popup", "above", "c", "d"], [60.0, 20.0]);
            });
        });
        assert_eq!(calls.measured, measures, "{width} under {over}");
        let rects = ["a", "b", "c", "d"].map(|id| rig.rect(id));
        let [a, b, c, d] = want;
        let want =
            [(a, 0.0), (b, 0.0), (c, 7.0), (d, 7.0)].map(|((x, w), y)| Rect::new(x, y, w, 100.0));
        assert_eq!(rects, want, "{width} under {over}");
    }
}

/// The share of the viewport's content the widget is high, as its one child's height.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct ViewShare;

impl Layout for ViewShare {
    type List = ();
    type Kept = ();
    type Work = ();

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let children = ctx.children;
        let content = ctx.content.expect("the widget names a viewport");
        let size = ctx.size;
        let height = size.h * size.h / content.h;
        children.place(0, Rect::new(0.0, 0.0, size.w, height));
    }
}

/// Its one child in the rect it holds.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct At(Rect);

impl Layout for At {
    type List = ();
    type Kept = ();
    type Work = ();

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let children = ctx.children;
        children.place(0, self.0);
    }
}

/// Beside a viewport 100 high over content of `height`, and a leaf `beside` high.
fn beside_viewport(rec: &mut NodeRecorder<'_>, height: f32, beside: f32) {
    rec.node(
        "frame",
        Widget::new().size((60.0, 100.0)),
        Layers::new(),
        |rec| {
            let view = Widget::new()
                .pans(BVec2::new(false, true))
                .size(Sizing::FILL);
            rec.node("view", view, Stack::col(), |rec| {
                rec.leaf("content", Widget::new().size((50.0, height)));
            });
            let placed = Widget::new().size(Sizing::FILL);

            rec.node(
                "placed",
                placed,
                ViewShare.beside(WidgetId::from_hash("view")),
                |rec| rec.leaf("a", Widget::new()),
            );
            rec.leaf("beside", Widget::new().size(beside));
        },
    );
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
        let calls = calls_in(&mut rig, &["placed"], |rec| {
            beside_viewport(rec, height, beside);
        });
        assert_eq!(rig.rect("a"), Rect::new(0.0, 0.0, 60.0, want), "{height}");
        assert_eq!(calls.placed, ran, "{height}, {beside}");
    }
}

/// A placed widget in a placed one keeps rects of its own: the outer puts its two columns of 100 at
/// 0 and 100 also with the inner's three rects taken between them.
#[test]
fn a_placed_widget_in_another_keeps_its_own_rects() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let outer = Widget::new().size((250.0, 60.0));
        rec.node("outer", outer, Columns(100.0), |rec| {
            let inner = Widget::new();
            rec.node("inner", inner, Rows(10.0), |rec| {
                for leaf in ["a", "b", "c"] {
                    rec.leaf(leaf, Widget::new());
                }
            });
            rec.leaf("second", Widget::new());
            rec.leaf("last", Widget::new());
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
#[derive(Clone, Copy, Debug, NoUninit)]
struct FitIn {
    slot: Rect,
    child_align: Align,
    _pad: [u8; 3],
}

impl FitIn {
    fn new(slot: Rect) -> Self {
        Self::aligned(slot, Align::default())
    }

    const fn aligned(slot: Rect, child_align: Align) -> Self {
        Self {
            slot,
            child_align,
            _pad: [0; 3],
        }
    }
}

impl Layout for FitIn {
    type List = ();
    type Kept = ();
    type Work = ();

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let children = ctx.children;
        for idx in 0..children.count() {
            children.place(idx, children.fit(idx, self.slot, self.child_align));
        }
    }
}

/// `(label, child, rect in a slot of 100 x 60 at (10, 20))`, each leaf measured in 200 x 100. A
/// centered 30 x 20 stands (100 - 30) / 2 = 35 and (60 - 20) / 2 = 20 in; at the far corner 70 and
/// 40. A margin of 5 makes it 40 x 30 to place, at 60 and 30, and comes off the rect again. One of
/// -5 leaves a 4 x 4 less than nothing to place, -6 each way, and pulls it out by 5.
fn fitted() -> [(&'static str, Widget, Rect); 15] {
    let rect = Rect::new;
    let small = || Widget::new().size((30.0, 20.0));
    let hug = || Widget::new().min_size((40.0, 10.0));
    let fill = || Widget::new().size(Sizing::FILL);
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
            Widget::new().size((150.0, 80.0)).align(Align::CENTER),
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
            Widget::new().size((Sizing::FILL, 20.0)),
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
            Widget::new().min_size((120.0, 10.0)),
            rect(10.0, 20.0, 120.0, 10.0),
        ),
        (
            "pulled out past its own size",
            Widget::new().size(4.0).margin(-5.0),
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
            rec.node("canvas", Widget::new(), CanvasLayout, |rec| {
                let placed = Widget::new().size((200.0, 100.0));

                rec.node("placed", placed, FitIn::new(slot), |rec| {
                    rec.leaf("child", child);
                });
                let layers = Widget::new().size((100.0, 60.0));
                rec.with_child_data(Vec2::new(10.0, 20.0), |rec| {
                    rec.node("layers", layers, Layers::new(), |rec| {
                        rec.leaf("twin", twin);
                    });
                });
            });
        });
        assert_eq!(rig.rect("child"), want, "{label}");
        assert_eq!(rig.rect("twin"), want, "{label}, in a zstack");
    }
}

/// The `child_align` a layout fits by serves an axis the child leaves `Auto`: 30 x 20 in 100 x 60
/// stands 35 and 20 in when centered and 70 and 40 at the far corner, and with `Right` of its own
/// always 70 across.
#[test]
fn a_fit_falls_back_to_the_alignment_of_the_layout() {
    let mut rig = LayoutRig::new();
    for (child_align, auto, right) in [
        (Align::CENTER, (35.0, 20.0), (70.0, 20.0)),
        (Align::BOTTOM_RIGHT, (70.0, 40.0), (70.0, 40.0)),
        (Align::default(), (0.0, 0.0), (70.0, 0.0)),
    ] {
        rig.run(SURFACE, |rec| {
            let placed = Widget::new().size(200.0);
            let slot = Rect::new(0.0, 0.0, 100.0, 60.0);

            rec.node("placed", placed, FitIn::aligned(slot, child_align), |rec| {
                let small = || Widget::new().size((30.0, 20.0));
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
            let placed = Widget::new().size((200.0, 100.0));
            let slot = Rect::new(0.0, 0.0, 100.0, slot);

            rec.node("placed", placed, FitIn::new(slot), |rec| {
                rec.node(
                    "scroll",
                    Widget::new().pans(BVec2::new(false, true)),
                    Stack::col(),
                    |rec| {
                        rec.leaf("tall", Widget::new().size((30.0, 300.0)));
                    },
                );
                rec.node("column", Widget::new(), Stack::col(), |rec| {
                    rec.leaf("head", Widget::new().size((30.0, 20.0)));
                    rec.node(
                        "inner",
                        Widget::new().pans(BVec2::new(false, true)),
                        Stack::col(),
                        |rec| {
                            rec.leaf("inner tall", Widget::new().size((30.0, 300.0)));
                        },
                    );
                });
                let fixed = Widget::new()
                    .pans(BVec2::new(false, true))
                    .size((30.0, 80.0));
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
#[derive(Clone, Copy, Debug, NoUninit)]
struct Column;

impl Layout for Column {
    type List = ();
    type Kept = ();
    type Work = ();

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let children = ctx.children;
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
            let placed = Widget::new().size(200.0).padding(3.0);

            rec.node("placed", placed, Column, |rec| {
                let leaf = || Widget::new().size((30.0, 20.0));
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
#[derive(Clone, Copy, Debug, NoUninit)]
struct Reads;

impl Layout for Reads {
    type List = ();
    type Kept = ();
    type Work = ();

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let children = ctx.children;
        let set = LayoutChild {
            size: SizeSpec::from((Sizing::fill(2.0), 20.0)),
            max_size: Size::new(70.0, 80.0),
            margin: Spacing::all(5.0),
            align: Align::from(VAlign::Bottom),
        };
        assert_eq!(children.child(0), set);
        let unset = LayoutChild {
            size: SizeSpec::default(),
            max_size: Size::INF,
            margin: Spacing::ZERO,
            align: Align::default(),
        };
        assert_eq!(children.child(1), unset);
        assert_eq!(children.data(0), Some(Vec2::new(11.0, 12.0)));
        assert_eq!(children.data::<GridCell>(0), None);
        assert_eq!(children.data::<Vec2>(1), None);
    }
}

#[test]
fn a_layout_reads_what_a_child_was_set_to() {
    let mut rig = LayoutRig::new();
    let calls = calls_in(&mut rig, &["placed"], |rec| {
        let placed = Widget::new().size(100.0);
        rec.node("placed", placed, Reads, |rec| {
            let set = Widget::new()
                .size((Sizing::fill(2.0), 20.0))
                .max_size((70.0, 80.0))
                .margin(5.0)
                .align(VAlign::Bottom);
            rec.with_child_data(Vec2::new(11.0, 12.0), |rec| rec.leaf("set", set));
            rec.leaf("unset", Widget::new());
        });
    });
    assert_eq!(calls.placed, 1);
}

const fn two_columns(gap: f32) -> Waterfall {
    Waterfall { columns: 2, gap }
}

/// Two words of 4 chars, 8 px a char: 72 x 16 on one line, 32 wide and 32 high on two.
fn words(rec: &mut NodeRecorder<'_>, id: &str) {
    let run = TextRun::new("aaaa bbbb", 16.0, TextWrap::WrapWithOverflow);
    rec.text_leaf(id, Widget::new(), run);
}

/// Of 30 x 20, 40 x 30 and 20 x 10, the first two open the columns and the third goes under the
/// first at 20 + 10 = 30, so they end at 40 and 30. The widest is 40, so the panel hugs
/// 2 * 40 + 10 = 90 by 40 and its padding of 5 around. Filling 400 leaves 390 inside and columns of
/// (390 - 10) / 2 = 190, the second at 5 + 190 + 10 = 205.
#[test]
fn a_panel_is_as_large_as_its_layout_measures() {
    let mut rig = LayoutRig::new();
    for (size, width, second) in [
        (SizeSpec::default(), 100.0, 55.0),
        (SizeSpec::new(Sizing::FILL, Sizing::HUG), 400.0, 205.0),
    ] {
        rig.run(SURFACE, |rec| {
            let panel = Widget::new().size(size).padding(5.0);

            rec.node("panel", panel, two_columns(10.0), |rec| {
                rec.leaf("a", Widget::new().size((30.0, 20.0)));
                rec.leaf("b", Widget::new().size((40.0, 30.0)));
                rec.leaf("c", Widget::new().size((20.0, 10.0)));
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
        let panel = Widget::new().size((100.0, 90.0));
        rec.node("panel", panel, two_columns(0.0), |rec| {
            words(rec, "text");
            rec.leaf("b", Widget::new().size((10.0, 40.0)));
            rec.leaf("c", Widget::new().size((10.0, 5.0)));
        });
    });
    assert_eq!(rig.rect("text").size.h, 32.0);
    assert_eq!(rig.rect("c"), Rect::new(0.0, 32.0, 10.0, 5.0));
}

/// Two columns of words with a gap of 10: at least 2 * 32 + 10 = 74 wide, and 2 * 72 + 10 = 154 on
/// one line each.
fn worded(rec: &mut NodeRecorder<'_>, cell: (u16, u16)) {
    let panel = Widget::new();

    rec.with_child_data(GridCell::from(cell), |rec| {
        rec.node("panel", panel, two_columns(10.0), |rec| {
            words(rec, "a");
            words(rec, "b");
        });
    });
}

/// A `Hug` column of a grid and a scroll along X give the 154 of one line each. A row squeezes the
/// panel beside a fixed 30: of 300 it takes its 154, of 120 it is offered 90, in which the words
/// take two lines and the panel 74, and of 60 no less than that.
#[test]
fn a_panel_takes_its_width_where_its_parent_asks_for_one() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node(
            "grid",
            Widget::new().width(Sizing::FILL),
            GridLayout::new().tracks(&[Track::HUG], &[Track::HUG, Track::FILL]),
            |rec| {
                worded(rec, (0, 0));
                let rest = Widget::new().size(Sizing::FILL);
                rec.with_child_data(GridCell::at(0, 1), |rec| rec.leaf("rest", rest));
            },
        );
    });
    assert_eq!(rig.rect("panel"), Rect::new(0.0, 0.0, 154.0, 16.0));
    assert_eq!(rig.rect("rest"), Rect::new(154.0, 0.0, 246.0, 16.0));

    rig.run(SURFACE, |rec| {
        rec.node(
            "view",
            Widget::new().pans(BVec2::new(true, false)).size(50.0),
            Stack::row(),
            |rec| {
                worded(rec, (0, 0));
            },
        );
    });
    assert_eq!(rig.rect("panel").size, Size::new(154.0, 16.0));

    for (row, width, height) in [
        (300.0, 154.0, 16.0),
        (120.0, 74.0, 32.0),
        (60.0, 74.0, 32.0),
    ] {
        rig.run(SURFACE, |rec| {
            rec.node(
                "row",
                Widget::new().size((row, 50.0)),
                Stack::row(),
                |rec| {
                    worded(rec, (0, 0));
                    rec.leaf("beside", Widget::new().size(30.0));
                },
            );
        });
        let panel = Rect::new(0.0, 0.0, width, height);
        assert_eq!(rig.rect("panel"), panel, "in {row}");
        assert_eq!(rig.rect("beside").min.x, width, "in {row}");
    }
}

/// Twice as wide as high and at most 100 wide, giving way to no height.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct Half;

impl Layout for Half {
    type List = ();
    type Kept = ();
    type Work = ();

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let children = ctx.children;
        let width = children.offer(Axis::X).min(100.0);
        Measured {
            size: Size::new(width, width / 2.0),
            floor: Size::new(width, 0.0),
        }
    }

    fn place(&self, _: PlaceCtx<'_, '_, Self>) {}
}

/// The least is the floor answered with no room along the axis, the most the size with no bound.
/// So the worded columns are 74 to 154 wide, and a line of 16 high either way, as nothing bounds
/// their width there. A box of a fixed ratio is 0 to 100 wide, and 0 to 50 high by its floor of no
/// height.
#[test]
fn a_content_size_is_what_the_layout_measures() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node("canvas", Widget::new(), CanvasLayout, |rec| {
            worded(rec, (0, 0));
            rec.node("half", Widget::new(), Half, |_| {});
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
#[derive(Clone, Copy, Debug, NoUninit)]
struct Turned;

impl Layout for Turned {
    type List = ();
    type Kept = ();
    type Work = ();

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let children = ctx.children;
        let child = children.measure(0, Room::ALL, Room::ALL).size;
        Size::new(child.h, child.w).into()
    }

    fn place(&self, _: PlaceCtx<'_, '_, Self>) {}
}

/// A content size along one axis may follow from the children's along the other: there too a child
/// answers its least for the least, a word of 32, and its line of 72 for the most.
#[test]
fn a_child_answers_a_content_size_alike_on_both_axes() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let turned = Widget::new();
        rec.node("turned", turned, Turned, |rec| words(rec, "text"));
    });
    for (axis, least, most) in [(Axis::X, 16.0, 16.0), (Axis::Y, 32.0, 72.0)] {
        let sizes = [LenReq::MinContent, LenReq::MaxContent];
        let sizes = sizes.map(|req| rig.intrinsic("turned", axis, req));
        assert_eq!(sizes, [least, most], "along {axis:?}");
    }
}

/// [`Layers`] by the public API, its content sizes left to its measure.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct OwnLayers;

impl Layout for OwnLayers {
    type List = ();
    type Kept = ();
    type Work = ();

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let children = ctx.children;
        let mut all = Measured::ZERO;
        for idx in 0..children.count() {
            let child = children.measure(idx, Room::ALL, Room::ALL);
            all.size = all.size.max(child.size);
            all.floor = all.floor.max(child.floor);
        }
        all
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let children = ctx.children;
        let slot = Rect {
            min: Vec2::ZERO,
            size: ctx.size,
        };
        for idx in 0..children.count() {
            children.place(idx, children.fit(idx, slot, Align::default()));
        }
    }
}

/// A few children of any kind, whole px each, so that a sum is exact in any order.
fn any_children(rec: &mut NodeRecorder<'_>, rng: &mut SeededRng) {
    for idx in 0..rng.within(0, 5) {
        let id = format!("child {idx}");
        let mut px = |most: u16| f32::from(rng.within(0, most));
        let pos = Vec2::new(px(40) - 10.0, px(40) - 10.0);
        let mut child = Widget::new().margin((px(9) - 4.0, px(9), px(9), px(9) - 4.0));
        let box_size = (px(60), px(60));
        rec.with_child_data(pos, |rec| match rng.within(0, 4) {
            0 => rec.leaf(&id, child.size(box_size)),
            1 => rec.leaf(&id, child.size(Sizing::FILL).min_size(box_size)),
            2 => {
                child = child.width(Sizing::FILL).max_size((50.0, 200.0));
                let run = TextRun::new("aaaa bbbb cc", 16.0, TextWrap::WrapWithOverflow);
                rec.text_leaf(&id, child, run);
            }
            3 => rec.leaf(&id, child.size(box_size).visibility(Visibility::Collapsed)),
            _ => words(rec, &id),
        });
    }
}

/// The least and the most of `id` along x, then along y.
fn content_sizes(rig: &mut LayoutRig, id: &str) -> [[f32; 2]; 2] {
    [Axis::X, Axis::Y].map(|axis| {
        [LenReq::MinContent, LenReq::MaxContent].map(|req| rig.intrinsic(id, axis, req))
    })
}

/// The content sizes palantir's panels answer from their children's are the ones their measure
/// finds, for each axis and both sizes.
#[test]
fn a_panel_answers_the_content_size_it_measures() {
    fn check<L: WidgetLayout + Copy + Debug>(
        rig: &mut LayoutRig,
        (size, most): (SizeSpec, Size),
        layout: L,
        by_measure: impl WidgetLayout,
        seed: u64,
    ) {
        let widget = || Widget::new().size(size).max_size(most);
        rig.run(SURFACE, |rec| {
            rec.node("root", Widget::new(), Layers::new(), |rec| {
                rec.node("answers", widget(), layout, |rec| {
                    any_children(rec, &mut SeededRng::new(seed));
                });
            });
        });
        let answered = content_sizes(rig, "answers");
        rig.run(SURFACE, |rec| {
            rec.node("root", Widget::new(), Layers::new(), |rec| {
                rec.node("measures", widget(), by_measure, |rec| {
                    any_children(rec, &mut SeededRng::new(seed));
                });
            });
        });
        assert_eq!(
            answered,
            content_sizes(rig, "measures"),
            "seed {seed}, {layout:?}, {size:?} to {most:?}"
        );
    }

    let mut rig = LayoutRig::new();
    let free = (SizeSpec::default(), Size::INF);
    for seed in 1..=300 {
        for axis in [Axis::X, Axis::Y] {
            let stack = Stack::along(axis).gap(3.0);
            check(&mut rig, free, stack, ByMeasure(stack), seed);
            let wraps = WrapStack::along(axis).gap(3.0).line_gap(5.0);
            for most in [Size::INF, Size::new(200.0, 200.0)] {
                check(
                    &mut rig,
                    (SizeSpec::default(), most),
                    wraps,
                    ByMeasure(wraps),
                    seed,
                );
            }
        }
        check(&mut rig, free, Layers::new(), OwnLayers, seed);
        for size in [
            SizeSpec::default(),
            SizeSpec::from(Sizing::FILL),
            SizeSpec::new(Sizing::FILL, Sizing::HUG),
        ] {
            check(
                &mut rig,
                (size, Size::INF),
                CanvasLayout,
                ByMeasure(CanvasLayout),
                seed,
            );
        }
    }
}

/// A grid too, of any tracks and cells, but for the rounding of what a span gives each track.
#[test]
fn a_grid_answers_the_content_size_it_measures() {
    /// A few f32 steps at the 250 px the tracks come to, summed in another order.
    const ROUNDING: f32 = 1e-4;

    fn any_cells(rec: &mut NodeRecorder<'_>, rng: &mut SeededRng) {
        for idx in 0..rng.within(0, 5) {
            let (row, col) = (rng.within(0, 1), rng.within(0, 2));
            let mut span = |most: u16| NonZeroU16::new(rng.within(1, most)).unwrap();
            let cell = GridCell::at(row, col).with_span(span(2), span(3));
            let id = format!("child {idx}");
            if rng.below(2) == 0 {
                let size = (f32::from(rng.within(0, 60)), f32::from(rng.within(0, 60)));
                rec.with_child_data(cell, |rec| {
                    rec.leaf(&id, Widget::new().size(size));
                });
            } else {
                let run = TextRun::new("aaaa bbbb cc", 16.0, TextWrap::WrapWithOverflow);
                rec.with_child_data(cell, |rec| {
                    rec.text_leaf(&id, Widget::new(), run);
                });
            }
        }
    }
    fn any_track(rng: &mut SeededRng) -> Track {
        let mut px = || f32::from(rng.within(0, 60));
        let (first, second) = (px(), px());
        match rng.below(6) {
            0 => Track::fixed(first),
            1 => Track::fixed(first).with_min(first / 2.0),
            2 => Track::HUG.with_min(first).with_max(second),
            3 => Track::fill(2.0).with_min(first),
            4 => Track::FILL,
            _ => Track::HUG,
        }
    }

    let mut rig = LayoutRig::new();
    for seed in 1..=1000 {
        let mut rng = SeededRng::new(seed);
        let tracks = [(); 5].map(|()| any_track(&mut rng));
        let (rows, cols) = tracks.split_at(2);
        for size in [SizeSpec::default(), SizeSpec::from(Sizing::FILL)] {
            let grid = || GridLayout::new().gap(3.0).line_gap(5.0).tracks(rows, cols);
            rig.run(SURFACE, |rec| {
                rec.node("root", Widget::new(), Layers::new(), |rec| {
                    let answers = Widget::new().size(size);
                    rec.node("answers", answers, grid(), |rec| {
                        any_cells(rec, &mut SeededRng::new(seed));
                    });
                });
            });
            let answered = content_sizes(&mut rig, "answers");
            rig.run(SURFACE, |rec| {
                rec.node("root", Widget::new(), Layers::new(), |rec| {
                    let measures = Widget::new().size(size);
                    rec.node("measures", measures, ByMeasure::over(grid()), |rec| {
                        any_cells(rec, &mut SeededRng::new(seed));
                    });
                });
            });
            let measured = content_sizes(&mut rig, "measures");
            let answers = answered.as_flattened().iter();
            for (answer, size) in answers.zip(measured.as_flattened()) {
                assert!(
                    (answer - size).abs() <= ROUNDING,
                    "seed {seed}, {answered:?}, {measured:?}, {tracks:?}"
                );
            }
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
            rec.node(
                "row",
                Widget::new().size((room, 50.0)),
                Stack::row(),
                |rec| {
                    let widget = Widget::new();
                    rec.node("widget", widget, OwnLayers, |rec| {
                        words(rec, "words");
                    });
                },
            );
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
        rec.node(
            "row",
            Widget::new().size((200.0, 50.0)),
            Stack::row(),
            |rec| {
                let outer = Widget::new();
                rec.node("outer", outer, OwnLayers, |rec| {
                    let inner = Widget::new();
                    rec.node("inner", inner, OwnLayers, |rec| {
                        words(rec, "words");
                    });
                });
            },
        );
    });
    assert_eq!(rig.engine().scratch.counters.intrinsic_computes(), 2 + 5);
}

/// Measures to 10 x 10, and answers `least` along x for the least, or leaves it to the measure
/// where that is under zero.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct Answers {
    least: f32,
}

impl Layout for Answers {
    type List = ();
    type Kept = ();
    type Work = ();

    fn measure(&self, _: MeasureCtx<'_, '_, Self>) -> Measured {
        Size::new(10.0, 10.0).into()
    }

    fn content_size(&self, _: MeasureCtx<'_, '_, Self>, axis: Axis, req: LenReq) -> Option<f32> {
        (self.least >= 0.0 && axis == Axis::X && req == LenReq::MinContent).then_some(self.least)
    }

    fn place(&self, _: PlaceCtx<'_, '_, Self>) {}
}

/// One answered size stands in for the measure's 10, and each of the rest is still that.
#[test]
fn a_layout_answers_the_content_sizes_it_writes_and_no_others() {
    for (answer, least) in [(4.0, 4.0), (-1.0, 10.0)] {
        let mut rig = LayoutRig::new();
        rig.run(SURFACE, |rec| {
            let layout = Answers { least: answer };
            rec.node("widget", Widget::new(), layout, |_| {});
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
            rec.node("widget", Widget::new(), layout, |_| {});
        });
    });
}

/// As long as its children in all along each axis, summed over a list of them.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct Listed;

impl Layout for Listed {
    type List = ();
    type Kept = ();
    type Work = Vec<f32>;

    fn content_size(&self, ctx: MeasureCtx<'_, '_, Self>, axis: Axis, _: LenReq) -> Option<f32> {
        let MeasureCtx {
            work: sizes,
            children,
            ..
        } = ctx;
        sizes.clear();
        for idx in 0..children.count() {
            sizes.push(children.max_content(idx, axis));
        }
        Some(sizes.iter().sum())
    }

    fn place(&self, _: PlaceCtx<'_, '_, Self>) {}
}

/// A panel inside its like works out its content size in a list of its own: 10 + (20 + 30) + 40.
#[test]
fn a_content_size_has_a_work_of_its_own() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let outer = Widget::new();
        rec.node("outer", outer, Listed, |rec| {
            rec.leaf("first", Widget::new().size(10.0));
            let inner = Widget::new();
            rec.node("inner", inner, Listed, |rec| {
                rec.leaf("second", Widget::new().size(20.0));
                rec.leaf("third", Widget::new().size(30.0));
            });
            rec.leaf("fourth", Widget::new().size(40.0));
        });
    });
    for axis in [Axis::X, Axis::Y] {
        assert_eq!(rig.intrinsic("outer", axis, LenReq::MaxContent), 100.0);
        assert_eq!(rig.intrinsic("inner", axis, LenReq::MaxContent), 50.0);
    }
}

/// Answers its content sizes from a measure of its one child, but for the least along y, which it
/// leaves to its own measure having measured the child already.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct MeasuresToAnswer;

impl Layout for MeasuresToAnswer {
    type List = ();
    type Kept = ();
    type Work = ();

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let children = ctx.children;
        children.measure(0, Room::ALL, Room::ALL)
    }

    fn content_size(&self, ctx: MeasureCtx<'_, '_, Self>, axis: Axis, req: LenReq) -> Option<f32> {
        let children = ctx.children;
        let child = children.measure(0, Room::ALL, Room::ALL).size;
        (axis == Axis::X || req == LenReq::MaxContent).then_some(axis.main(child))
    }

    fn place(&self, _: PlaceCtx<'_, '_, Self>) {}
}

/// Each content size asked for is a run of its own, and so is the measure one is left to: a child
/// is measured once in each, however many sizes one walk finds. The words are 32 to 72 wide and a
/// line of 16 high.
#[test]
fn a_child_is_measured_once_for_each_content_size() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node(
            "row",
            Widget::new().size((200.0, 50.0)),
            Stack::row(),
            |rec| {
                let widget = Widget::new();
                rec.node("widget", widget, MeasuresToAnswer, |rec| {
                    words(rec, "words");
                });
            },
        );
    });
    for (axis, least, most) in [(Axis::X, 32.0, 72.0), (Axis::Y, 16.0, 16.0)] {
        let sizes = [LenReq::MinContent, LenReq::MaxContent];
        let sizes = sizes.map(|req| rig.intrinsic("widget", axis, req));
        assert_eq!(sizes, [least, most], "along {axis:?}");
    }
}

/// What a [`Reader`] does with its room.
#[repr(u8)]
#[derive(Clone, Copy, Debug, NoUninit)]
enum ReaderAct {
    TakesAllBut,
    TakesExactly,
    AsksWhetherFits,
    ReadsTheOffer,
}

/// Reads its room along `axis`, by `what` and `extent`, and measures nothing.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct Reader {
    extent: f32,
    what: ReaderAct,
    axis: Axis,
    _pad: [u8; 2],
}

impl Reader {
    const fn new(what: ReaderAct, axis: Axis, extent: f32) -> Self {
        Self {
            extent,
            what,
            axis,
            _pad: [0; 2],
        }
    }
}

impl Layout for Reader {
    type List = ();
    type Kept = ();
    type Work = ();

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let children = ctx.children;
        let axis = self.axis;
        let room = match self.what {
            ReaderAct::AsksWhetherFits => {
                children.fits(axis, self.extent);
                return Measured::ZERO;
            }
            ReaderAct::ReadsTheOffer => {
                children.offer(axis);
                return Measured::ZERO;
            }
            ReaderAct::TakesExactly => Room::Exact(self.extent),
            ReaderAct::TakesAllBut => Room::AllBut(self.extent),
        };
        match axis {
            Axis::X => children.measure(0, room, 0.0),
            Axis::Y => children.measure(0, 0.0, room),
        };
        Measured::ZERO
    }

    fn place(&self, _: PlaceCtx<'_, '_, Self>) {}
}

/// Measured at 100, a panel measures again at `to` only where an answer it read may have changed.
/// Its one child, a panel too, asks whether 50 fits, so it holds from 50, and in all the room but
/// 20 from 70. A room of exactly 30 holds at any offer, a need of 50 that fits from 50, and one of
/// 150 that does not, as the offer read, at 100 alone. Two runs are the panel's and the child's.
#[test]
fn a_measure_holds_as_far_as_what_the_layout_read() {
    for (what, extent, to, ran) in [
        (ReaderAct::TakesAllBut, 20.0, 200.0, 0),
        (ReaderAct::TakesAllBut, 20.0, 70.0, 0),
        (ReaderAct::TakesAllBut, 20.0, 69.0, 2),
        (ReaderAct::TakesExactly, 30.0, 200.0, 0),
        (ReaderAct::TakesExactly, 30.0, 1.0, 0),
        (ReaderAct::AsksWhetherFits, 50.0, 200.0, 0),
        (ReaderAct::AsksWhetherFits, 50.0, 50.0, 0),
        (ReaderAct::AsksWhetherFits, 50.0, 49.0, 1),
        (ReaderAct::AsksWhetherFits, 150.0, 101.0, 1),
        (ReaderAct::AsksWhetherFits, 150.0, 99.0, 1),
        (ReaderAct::ReadsTheOffer, 0.0, 101.0, 1),
        (ReaderAct::ReadsTheOffer, 0.0, 99.0, 1),
    ] {
        for axis in [Axis::X, Axis::Y] {
            let mut rig = LayoutRig::new();
            let mut runs_at = |extent_along: f32| {
                calls_in(&mut rig, &["panel", "child"], |rec| {
                    let room = axis.compose_size(extent_along, 100.0);
                    rec.node("room", Widget::new().size(room), Layers::new(), |rec| {
                        let reader = Reader::new(what, axis, extent);
                        let panel = Widget::new().size(Sizing::FILL);

                        let takes_child =
                            matches!(what, ReaderAct::TakesAllBut | ReaderAct::TakesExactly);
                        rec.node("panel", panel, reader, |rec| {
                            if takes_child {
                                let asks = Reader::new(ReaderAct::AsksWhetherFits, axis, 50.0);
                                rec.node("child", Widget::new(), asks, |_| {});
                            }
                        });
                    });
                })
                .measured
            };
            runs_at(100.0);
            assert_eq!(runs_at(to), ran, "{what:?} {extent} to {to}, {axis:?}");
        }
    }
}

/// Measures its first child in a room 5 less than nothing, and no other.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct FirstAlone;

impl Layout for FirstAlone {
    type List = ();
    type Kept = ();
    type Work = ();

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let children = ctx.children;
        assert_eq!(children.count(), 2);
        assert_eq!(children.child(1).max_size, Size::new(60.0, 70.0));
        assert_eq!(children.min_content(0, Axis::X), 32.0);
        assert_eq!(children.max_content(0, Axis::X), 72.0);
        assert_eq!(children.max_content(0, Axis::Y), 16.0);
        children.measure(0, -5.0, Room::ALL)
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let children = ctx.children;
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
        rec.node(
            "room",
            Widget::new().size((50.0, 100.0)),
            Layers::new(),
            |rec| {
                let panel = Widget::new();
                rec.node("panel", panel, FirstAlone, |rec| {
                    words(rec, "first");
                    rec.leaf("gone", Widget::new().visibility(Visibility::Collapsed));
                    let run = TextRun::new("aaaa bbbb", 16.0, TextWrap::WrapWithOverflow);
                    rec.text_leaf("second", Widget::new().max_size((60.0, 70.0)), run);
                });
            },
        );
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
        let outer = Widget::new().size((200.0, 90.0));

        rec.node("outer", outer, two_columns(0.0), |rec| {
            let inner = Widget::new();
            rec.node("inner", inner, two_columns(0.0), |rec| {
                for (id, height) in [("a", 10.0), ("b", 30.0), ("c", 10.0)] {
                    rec.leaf(id, Widget::new().size((20.0, height)));
                }
            });
            rec.leaf("second", Widget::new().size((10.0, 20.0)));
            rec.leaf("third", Widget::new().size((10.0, 5.0)));
        });
    });
    assert_eq!(rig.rect("inner"), Rect::new(0.0, 0.0, 40.0, 30.0));
    assert_eq!(rig.rect("b"), Rect::new(20.0, 0.0, 20.0, 30.0));
    assert_eq!(rig.rect("c"), Rect::new(0.0, 10.0, 20.0, 10.0));
    assert_eq!(rig.rect("second"), Rect::new(100.0, 0.0, 10.0, 20.0));
    assert_eq!(rig.rect("third"), Rect::new(100.0, 20.0, 10.0, 5.0));
}

/// Breaks the rule of the measure it names, in [`a_measure_refuses_what_breaks_it`].
#[repr(u8)]
#[derive(Clone, Copy, Debug, NoUninit)]
enum Breaks {
    MeasuresTwice,
    WidthOfNan,
    AllButNan,
    AllButInfinity,
    AsksWhetherNanFits,
    ChildPastTheLast,
    InfiniteSize,
    WideFloor,
    HighFloor,
}

impl Layout for Breaks {
    type List = ();
    type Kept = ();
    type Work = ();

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let children = ctx.children;
        let square = |extent| Size::new(extent, extent);
        match self {
            Self::MeasuresTwice => {
                children.measure(0, Room::ALL, Room::ALL);
                children.measure(0, Room::ALL, Room::ALL)
            }
            Self::WidthOfNan => children.measure(0, f32::NAN, Room::ALL),
            Self::AllButNan => children.measure(0, Room::ALL, Room::AllBut(f32::NAN)),
            Self::AllButInfinity => children.measure(0, Room::AllBut(f32::INFINITY), Room::ALL),
            Self::AsksWhetherNanFits => {
                children.fits(Axis::X, f32::NAN);
                Measured::ZERO
            }
            Self::ChildPastTheLast => children.measure(1, Room::ALL, Room::ALL),
            Self::InfiniteSize => square(f32::INFINITY).into(),
            Self::WideFloor => Measured {
                size: square(10.0),
                floor: Size::new(11.0, 0.0),
            },
            Self::HighFloor => Measured {
                size: square(10.0),
                floor: Size::new(0.0, 11.0),
            },
        }
    }

    fn place(&self, _: PlaceCtx<'_, '_, Self>) {}
}

/// Each contract of the measure names itself, and the line of the layout where a call broke it; a
/// rig a layout panicked in lays out again.
#[test]
fn a_measure_refuses_what_breaks_it() {
    let mut rig = LayoutRig::new();
    for (breaks, by_a_call, panics) in [
        (
            Breaks::MeasuresTwice,
            true,
            "a layout measures child 0 a second time",
        ),
        (
            Breaks::WidthOfNan,
            true,
            "a child is measured in a room of NaN",
        ),
        (Breaks::AllButNan, true, "in all the room but NaN"),
        (Breaks::AllButInfinity, true, "in all the room but inf"),
        (
            Breaks::AsksWhetherNanFits,
            true,
            "a layout asks whether NaN fits",
        ),
        (
            Breaks::ChildPastTheLast,
            true,
            "a layout asks for child 1 of 1",
        ),
        (Breaks::InfiniteSize, false, "not a finite size"),
        (Breaks::WideFloor, false, "narrower than its floor of"),
        (Breaks::HighFloor, false, "lower than its floor of"),
    ] {
        let site = panic_probe::panic_site(panics, || {
            rig.run(SURFACE, |rec| {
                let placed = Widget::new().size(10.0);
                rec.node("placed", placed, breaks, |rec| rec.leaf("a", Widget::new()));
            });
        });
        assert_eq!(site.starts_with(file!()), by_a_call, "{panics}, at {site}");
    }
    rig.run(SURFACE, |rec| three(rec, 0.0, 50.0));
    assert_eq!(rig.rect("a"), Rect::new(10.0, 10.0, 50.0, 80.0));
}

/// Asks for a child past the last.
#[repr(u8)]
#[derive(Clone, Copy, Debug, NoUninit)]
enum AsksPast {
    Settings,
    Fit,
    Measured,
    Place,
}

impl Layout for AsksPast {
    type List = ();
    type Kept = ();
    type Work = ();

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let children = ctx.children;
        let past = children.count();
        match self {
            Self::Settings => {
                let _ = children.child(past);
            }
            Self::Fit => {
                let _ = children.fit(past, Rect::ZERO, Align::default());
            }
            Self::Measured => {
                let _ = children.measured(past);
            }
            Self::Place => children.place(past, Rect::ZERO),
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
                let placed = Widget::new().size(10.0);

                let leaf = Widget::new().margin(margin);
                rec.node("placed", placed, At(rect), |rec| rec.leaf("a", leaf));
            });
        });
    }
    for asks in [
        AsksPast::Settings,
        AsksPast::Fit,
        AsksPast::Measured,
        AsksPast::Place,
    ] {
        let site = panic_probe::panic_site("the len is 1 but the index is 1", || {
            rig.run(SURFACE, |rec| {
                let placed = Widget::new().size(10.0);
                rec.node("placed", placed, asks, |rec| rec.leaf("a", Widget::new()));
            });
        });
        assert!(site.starts_with(file!()), "{asks:?} names {site}");
    }
    rig.run(SURFACE, |rec| three(rec, 0.0, 50.0));
    assert_eq!(rig.rect("a"), Rect::new(10.0, 10.0, 50.0, 80.0));

    for (named, panics) in [
        ("later", "not recorded earlier this frame"),
        ("leaf", "pans no axis and is no viewport"),
    ] {
        panic_probe::assert_panics_with(panics, || {
            LayoutRig::new().run(SURFACE, |rec| {
                rec.leaf("leaf", Widget::new());
                let layout = ViewShare.beside(WidgetId::from_hash(named));
                rec.node("placed", Widget::new(), layout, |_| {});
            });
        });
    }

    panic_probe::assert_panics_with("beside a viewport is recorded in no parent of it", || {
        LayoutRig::new().run(SURFACE, |rec| {
            rec.leaf("view", Widget::new().pans(BVec2::new(false, true)));
            rec.node("panel", Widget::new(), Layers::new(), |rec| {
                let layout = ViewShare.beside(WidgetId::from_hash("view"));
                rec.node("placed", Widget::new(), layout, |_| {});
            });
        });
    });
}

/// A layout that panics as a grid asks for its content size leaves nothing in their lists once the
/// next run starts.
#[test]
fn a_run_drops_what_a_panicked_layout_left() {
    fn run(rig: &mut LayoutRig, least: f32) {
        rig.run(SURFACE, |rec| {
            rec.node(
                "grid",
                Widget::new(),
                GridLayout::new().tracks(&[Track::HUG], &[Track::HUG]),
                |rec| {
                    rec.node("widget", Widget::new(), Answers { least }, |_| {});
                },
            );
        });
    }
    let mut rig = LayoutRig::new();
    panic_probe::assert_panics_with("a layout answers inf", || run(&mut rig, f32::INFINITY));
    run(&mut rig, 4.0);
    assert_eq!(
        rig.free_list_lens(),
        [0; 3],
        "a list for each of three panels nested"
    );
}
