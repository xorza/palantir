use crate::internals::layout_rig::{LayoutRig, NodeRecorder};
use crate::internals::panic_probe;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::placed_children::{Place, PlacedChildren};
use crate::primitives::layout::sizing::SizeSpec;
use crate::widget_core::configure::Configure;
use crate::widget_core::widget::Widget;

const SURFACE: Size = Size::new(400.0, 300.0);

/// How often a fn of [`LayoutRig::run`]'s placed widgets ran in `run`.
fn calls_in(rig: &mut LayoutRig, run: impl FnOnce(&mut NodeRecorder<'_>)) -> u32 {
    let before = rig.engine().scratch.counters.place_calls();
    rig.run(SURFACE, run);
    rig.engine().scratch.counters.place_calls() - before
}

/// Every child but the last, one after another from the left, each `width` wide and as high as the
/// widget.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "a `Place` borrows its props, whatever their size"
)]
fn columns(&width: &f32, children: &mut PlacedChildren<'_>) {
    let height = children.size.h;
    let count = children.rects.len() - 1;
    let mut x = 0.0;
    for rect in &mut children.rects[..count] {
        *rect = Rect::new(x, 0.0, width, height);
        x += width;
    }
}

/// [`columns`] turned: one below another, each `height` high.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "a `Place` borrows its props, whatever their size"
)]
fn rows(&height: &f32, children: &mut PlacedChildren<'_>) {
    let width = children.size.w;
    let count = children.rects.len() - 1;
    let mut y = 0.0;
    for rect in &mut children.rects[..count] {
        *rect = Rect::new(0.0, y, width, height);
        y += height;
    }
}

/// A widget in a panel at `x` of a canvas, 200 x 100 with a padding of 10, over three
/// leaves by [`columns`] of `width`.
fn three(rec: &mut NodeRecorder<'_>, x: f32, width: f32) {
    rec.node("canvas", Widget::canvas().size(SizeSpec::FILL), |rec| {
        rec.node("panel", Widget::zstack().at((x, 0.0)), |rec| {
            let placed = Widget::placed().size((200.0, 100.0)).padding(10.0);
            let placed = rec.place_by(placed, None, width, columns);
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
/// corner. The rects follow the widget and the props.
#[test]
fn children_go_where_the_fn_puts_them() {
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
            let placed = rec.place_by(Widget::placed().padding(3.0), None, 9.0, columns);
            rec.node("placed", placed, |rec| {
                rec.leaf("a", Widget::leaf().size((30.0, 30.0)));
            });
        });
    });
    assert_eq!(rig.rect("placed"), Rect::new(0.0, 0.0, 6.0, 6.0));
    assert_eq!(rig.rect("row").size, Size::new(6.0, 6.0));
}

/// The fn runs again only where a rect may move: not for the same widget elsewhere, but for other
/// props and for another fn over the same ones.
#[test]
fn a_fn_runs_again_for_what_it_reads() {
    let mut rig = LayoutRig::new();
    for (x, width, want, label) in [
        (0.0, 50.0, 1, "the first layout"),
        (0.0, 50.0, 0, "nothing changed"),
        (30.0, 50.0, 0, "moved"),
        (30.0, 60.0, 1, "other props"),
    ] {
        let calls = calls_in(&mut rig, |rec| three(rec, x, width));
        assert_eq!(calls, want, "{label}");
    }

    let turned: [(Place<f32>, Rect); 2] = [
        (columns, Rect::new(0.0, 0.0, 20.0, 40.0)),
        (rows, Rect::new(0.0, 0.0, 40.0, 20.0)),
    ];
    for (place, want) in turned {
        let calls = calls_in(&mut rig, |rec| {
            let placed = rec.place_by(Widget::placed().size(40.0), None, 20.0, place);
            rec.node("placed", placed, |rec| {
                rec.leaf("a", Widget::leaf());
                rec.leaf("b", Widget::leaf());
            });
        });
        assert_eq!(calls, 1);
        assert_eq!(rig.rect("a"), want);
    }
}

/// The share of the viewport's content the widget is high, as its one child's height.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "a `Place` borrows its props, whatever their size"
)]
fn share((): &(), children: &mut PlacedChildren<'_>) {
    let content = children.content.expect("the widget names a viewport");
    let size = children.size;
    children.rects[0] = Rect::new(0.0, 0.0, size.w, size.h * size.h / content.h);
}

/// Beside a viewport 100 high over content of `height`, and a leaf `beside` high.
fn beside_viewport(rec: &mut NodeRecorder<'_>, height: f32, beside: f32) {
    rec.node("frame", Widget::zstack().size((60.0, 100.0)), |rec| {
        let view = Widget::scroll(Axis::Y).size(SizeSpec::FILL);
        rec.node("view", view, |rec| {
            rec.leaf("content", Widget::leaf().size((50.0, height)));
        });
        let placed = Widget::placed().size(SizeSpec::FILL);
        let placed = rec.place_by(placed, Some("view"), (), share);
        rec.node("placed", placed, |rec| rec.leaf("a", Widget::leaf()));
        rec.leaf("beside", Widget::leaf().size(beside));
    });
}

/// Of 400 content, 100 shows, so the child is 100 * 100 / 400 = 25 high, and 50 over 200, with
/// nothing changed in the widget itself. One that names a viewport runs its fn in each layout of the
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
        let outer = rec.place_by(Widget::placed().size((250.0, 60.0)), None, 100.0, columns);
        rec.node("outer", outer, |rec| {
            let inner = rec.place_by(Widget::placed(), None, 10.0, rows);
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

/// Each contract the caller breaks names itself; a rig a fn panicked in lays out again.
#[test]
fn a_placed_widget_refuses_what_it_cannot_place() {
    let mut rig = LayoutRig::new();
    for rect in [
        Rect::new(f32::NAN, 0.0, 1.0, 1.0),
        Rect::new(0.0, f32::INFINITY, 1.0, 1.0),
        Rect::new(0.0, 0.0, f32::INFINITY, 1.0),
        Rect::new(0.0, 0.0, -1.0, 1.0),
        Rect::new(0.0, 0.0, 1.0, -1.0),
    ] {
        panic_probe::assert_panics_with("a placed widget put its child 0 at", || {
            rig.run(SURFACE, |rec| {
                let placed = Widget::placed().size(10.0);
                let placed = rec.place_by(placed, None, rect, |rect, children| {
                    children.rects[0] = *rect;
                });
                rec.node("placed", placed, |rec| rec.leaf("a", Widget::leaf()));
            });
        });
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
                let _ = rec.place_by(Widget::placed(), Some(named), (), share);
            });
        });
    }

    panic_probe::assert_panics_with("in no parent of the viewport it names", || {
        LayoutRig::new().run(SURFACE, |rec| {
            rec.leaf("view", Widget::scroll(Axis::Y));
            rec.node("panel", Widget::zstack(), |rec| {
                let placed = rec.place_by(Widget::placed(), Some("view"), (), share);
                rec.leaf("placed", placed);
            });
        });
    });
}
