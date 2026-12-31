//! One widget lays its children out as the two it stands for do: one that pans as a viewport over a
//! panel, one behind a frame as without.

use glam::{BVec2, Vec2};
use palantir_core::internals::{SeededRng, Waterfall};
use palantir_core::suite_internals::{LayoutRig, NodeRecorder, TextRun};
use palantir_core::widget::{LenReq, Widget, WidgetLayout};
use palantir_core::{
    Align, Axis, Configure, HAlign, Layers, Rect, Size, SizeSpec, Sizing, TextWrap, VAlign,
    WidgetId,
};
use palantir_widgets::{CanvasLayout, GridCell, GridLayout, Stack, Track, WrapStack};

const SURFACE: Size = Size::new(150.0, 150.0);
const SEEDS: u64 = 200;
const PAD: f32 = 5.0;

/// Up to five children of any kind, each in a cell or at a point, whole px each, so that a sum is
/// exact in any order.
fn any_children(rec: &mut NodeRecorder<'_>, seed: u64) {
    let mut rng = SeededRng::new(seed);
    for idx in 0..rng.within(0, 5) {
        let id = format!("child {idx}");
        let mut px = |most: u16| f32::from(rng.within(0, most));
        let pos = Vec2::new(px(80) - 10.0, px(80) - 10.0);
        let child = Widget::new().margin((px(4), px(4), px(4), px(4)));
        let size = (px(120), px(90));
        let cell = GridCell::at(rng.within(0, 1), rng.within(0, 2));
        let child = child.align(any_align(&mut rng));
        let has_cell = rng.within(0, 1) == 0;
        let record = |rec: &mut NodeRecorder<'_>| match rng.within(0, 4) {
            0 => rec.leaf(&id, child.size(size)),
            1 => rec.leaf(&id, child.size(Sizing::FILL).min_size(size)),
            2 => rec.leaf(&id, child.size((Sizing::FILL, size.1))),
            3 => {
                let along = if rng.within(0, 1) == 0 {
                    Sizing::FILL
                } else {
                    Sizing::HUG
                };
                let scroll = child.pans(BVec2::TRUE).size((along, along));
                rec.node(&id, scroll, Layers::new(), |rec| {
                    rec.leaf(&format!("{id} inside"), Widget::new().size(size));
                });
            }
            _ => {
                let run = TextRun::new("aaaa bbbb cc", 16.0, TextWrap::WrapWithOverflow);
                rec.text_leaf(&id, child, run);
            }
        };
        if has_cell {
            rec.with_child_data(cell, record);
        } else {
            rec.with_child_data(pos, record);
        }
    }
}

/// How a child is aligned, or its parent aligns it: at the start, the middle or the end, over the
/// whole, or left to the other.
fn any_align(rng: &mut SeededRng) -> Align {
    const H: [HAlign; 5] = [
        HAlign::Auto,
        HAlign::Left,
        HAlign::Center,
        HAlign::Right,
        HAlign::Stretch,
    ];
    const V: [VAlign; 5] = [
        VAlign::Auto,
        VAlign::Top,
        VAlign::Center,
        VAlign::Bottom,
        VAlign::Stretch,
    ];
    let mut pick = || usize::from(rng.within(0, 4));
    Align::new(H[pick()], V[pick()])
}

/// What a test compares: the rects of the widget and of the children in it, and the content sizes
/// it answers.
#[derive(Debug, PartialEq)]
struct Shown {
    own: Rect,
    children: Vec<Rect>,
    content_sizes: [f32; 4],
}

impl Shown {
    /// Of the widget `outer`, whose children are in `inner`.
    fn of(rig: &mut LayoutRig, outer: &str, inner: &str) -> Self {
        let content = |(axis, req)| rig.intrinsic(outer, axis, req);
        let content_sizes = [
            (Axis::X, LenReq::MinContent),
            (Axis::X, LenReq::MaxContent),
            (Axis::Y, LenReq::MinContent),
            (Axis::Y, LenReq::MaxContent),
        ]
        .map(content);
        Self {
            own: rig.rect(outer),
            children: rig.child_rects(inner),
            content_sizes,
        }
    }
}

fn grid(align: Align) -> impl WidgetLayout {
    let rows = &[Track::HUG, Track::FILL];
    let cols = &[Track::HUG, Track::FILL, Track::HUG];
    let grid = GridLayout::new().gap(3.0).line_gap(5.0);
    grid.child_align(align).tracks(rows, cols)
}

const WATERFALL: Waterfall = Waterfall {
    columns: 2,
    gap: 3.0,
};

/// A widget that pans its inside puts the children where a viewport over a panel does that is as
/// large as its content, and as the viewport where that is more. So its layout has the room to
/// place in that it measured with, whatever the viewport shows: the lines of a wrap stack stay
/// whole, the columns of a grid as wide as their cells, and a canvas reaches as far as its
/// children. From the cache and measured afresh alike.
#[test]
fn a_widget_that_pans_is_a_viewport_over_a_panel() {
    fn check<L: WidgetLayout>(layout: impl Fn(Align) -> L) {
        let mut one = LayoutRig::new();
        let mut two = LayoutRig::new();
        for seed in 1..=SEEDS {
            let align = any_align(&mut SeededRng::new(seed + SEEDS));
            let layout = || layout(align);
            for (x, y) in [(true, false), (false, true), (true, true)] {
                let pans = BVec2::new(x, y);
                for (w, h, hugs) in [
                    (100.0, 80.0, false),
                    (130.0, 60.0, false),
                    (90.0, 70.0, true),
                ] {
                    let view = Size::new(w, h);
                    let shown = |pans, most| {
                        if pans && hugs {
                            Sizing::HUG
                        } else {
                            Sizing::fixed(most)
                        }
                    };
                    let size = SizeSpec::new(shown(x, w), shown(y, h));
                    let viewport = || {
                        Widget::new()
                            .pans(pans)
                            .size(size)
                            .max_size(view)
                            .padding(PAD)
                    };
                    one.run(SURFACE, |rec| {
                        rec.node("one", viewport(), layout(), |rec| any_children(rec, seed));
                    });
                    two.run(SURFACE, |rec| {
                        rec.node("two", viewport(), Layers::new(), |rec| {
                            let along = |pans, view| {
                                if pans {
                                    Sizing::HUG
                                } else {
                                    Sizing::fixed(view)
                                }
                            };
                            let (w, h) = (w - 2.0 * PAD, h - 2.0 * PAD);
                            let least = |pans, view| if pans { view } else { 0.0 };
                            let least = (least(x, w), least(y, h));
                            let panel = Widget::new().size((along(x, w), along(y, h)));
                            let panel = if hugs { panel } else { panel.min_size(least) };
                            rec.node("panel", panel, layout(), |rec| any_children(rec, seed));
                        });
                    });
                    let want = Shown::of(&mut two, "two", "panel");
                    let case = format!("seed {seed}, {pans:?}, {size:?} in {view:?}");
                    assert_eq!(Shown::of(&mut one, "one", "one"), want, "{case}");
                    one.forget();
                    one.run(SURFACE, |rec| {
                        rec.node("one", viewport(), layout(), |rec| any_children(rec, seed));
                    });
                    assert_eq!(Shown::of(&mut one, "one", "one"), want, "{case}, afresh");
                }
            }
        }
    }
    check(|align| Layers::new().child_align(align));
    check(|align| Stack::row().gap(3.0).child_align(align));
    check(|align| Stack::col().gap(3.0).child_align(align));
    check(|align| WrapStack::row().gap(3.0).line_gap(5.0).child_align(align));
    check(|align| WrapStack::col().gap(3.0).line_gap(5.0).child_align(align));
    check(|_| CanvasLayout);
    check(grid);
    check(|_| WATERFALL);
}

/// A panel behind a frame puts its children where it does without, in a frame as large as it: its
/// layout reads the size the widget was set to, and it overflows the frame no more than itself.
#[test]
fn a_panel_behind_a_frame_is_the_panel() {
    fn check<L: WidgetLayout>(layout: impl Fn(Align) -> L) {
        let mut one = LayoutRig::new();
        let mut two = LayoutRig::new();
        let fixed = SizeSpec::new(Sizing::fixed(80.0), Sizing::HUG);
        for seed in 1..=SEEDS {
            let align = any_align(&mut SeededRng::new(seed + SEEDS));
            let layout = || layout(align);
            for (size, min, max) in [
                (SizeSpec::default(), Size::ZERO, Size::INF),
                (SizeSpec::default(), Size::ZERO, Size::new(90.0, 70.0)),
                (SizeSpec::default(), Size::new(120.0, 100.0), Size::INF),
                (
                    SizeSpec::from(Sizing::FILL),
                    Size::ZERO,
                    Size::new(90.0, 70.0),
                ),
                (
                    SizeSpec::new(Sizing::FILL, Sizing::HUG),
                    Size::ZERO,
                    Size::INF,
                ),
                (fixed, Size::ZERO, Size::INF),
                (fixed, Size::ZERO, Size::new(60.0, 70.0)),
                (fixed, Size::new(95.0, 0.0), Size::INF),
            ] {
                let panel = || {
                    let panel = Widget::new().size(size).min_size(min).max_size(max);
                    panel.padding(PAD).margin(2.0)
                };
                one.run(SURFACE, |rec| {
                    rec.node("one", panel(), layout(), |rec| any_children(rec, seed));
                });
                two.run(SURFACE, |rec| {
                    let mut body = panel();
                    let frame = body.split_frame(WidgetId::from_hash("frame"));
                    rec.node("two", frame, Layers::new(), |rec| {
                        rec.node("body", body, layout(), |rec| any_children(rec, seed));
                    });
                });
                let whole = Shown::of(&mut one, "one", "one");
                let framed = Shown::of(&mut two, "two", "body");
                let case = format!("seed {seed}, {size:?} from {min:?} to {max:?}");
                assert_eq!(framed, whole, "{case}");
                assert_eq!(two.rect("body"), whole.own, "{case}");
            }
        }
    }
    check(|align| Layers::new().child_align(align));
    check(|align| Stack::row().gap(3.0).child_align(align));
    check(|align| Stack::col().gap(3.0).child_align(align));
    check(|align| WrapStack::row().gap(3.0).line_gap(5.0).child_align(align));
    check(|align| WrapStack::col().gap(3.0).line_gap(5.0).child_align(align));
    check(|_| CanvasLayout);
    check(grid);
    check(|_| WATERFALL);
}
