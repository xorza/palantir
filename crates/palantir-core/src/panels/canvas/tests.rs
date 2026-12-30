use crate::internals::layout_rig::{GridTracks, LayoutRig, NodeRecorder, TextRun};
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::align::{HAlign, VAlign};
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::layout::track::Track;
use crate::scene::layer::Layer;
use crate::text::wrap::TextWrap;
use crate::widget_core::configure::Configure;
use crate::widget_core::widget::Widget;

const SURFACE: Size = Size::new(400.0, 400.0);

#[test]
fn canvas_places_child_at_position_within_inner_rect() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node("panel", Widget::canvas().size(200.0).padding(10.0), |rec| {
            rec.leaf("a", Widget::leaf().at((30.0, 40.0)).size((20.0, 20.0)));
        });
    });
    assert_eq!(rig.rect("a"), Rect::new(40.0, 50.0, 20.0, 20.0));
}

#[test]
fn canvas_hugs_to_bounding_box_of_placed_children() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node("panel", Widget::canvas(), |rec| {
            rec.leaf("a", Widget::leaf().at((10.0, 5.0)).size((30.0, 15.0)));
            rec.leaf("b", Widget::leaf().at((50.0, 60.0)).size((20.0, 20.0)));
        });
    });
    assert_eq!(rig.rect("panel").size, Size::new(70.0, 80.0));
}

/// Sister pin: a Fill canvas with a child positioned past its available width must not grow to wrap it, or it overflows its parent and the chrome paint rect shift flickers `Damage::Full` while dragging. Hug is unchanged.
#[test]
fn canvas_fill_canvas_positioned_overflow_does_not_grow_bbox() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(200.0, 200.0), |rec| {
        rec.node("panel", Widget::canvas().size(SizeSpec::FILL), |rec| {
            rec.leaf(
                "overhang",
                Widget::leaf().at((700.0, 100.0)).size((160.0, 80.0)),
            );
        });
    });
    // Fill canvas on a 200×200 surface stays 200×200 regardless of the child's position.
    assert_eq!(
        rig.rect("panel"),
        Rect::new(0.0, 0.0, 200.0, 200.0),
        "FILL canvas must not grow past available"
    );
    // The child still arranges at its declared position and overflows.
    assert_eq!(rig.rect("overhang"), Rect::new(700.0, 100.0, 160.0, 80.0));
}

/// A Fill canvas below a 50-tall header in a 200-tall column gets the 150 left, though its child is
/// 300 tall: a bounded axis has no floor, so the child overflows instead of pushing the column past
/// the window, as a floor of the child's height would, to 350. So too inside a Hug stack, which is
/// measured in all the 200 and gives 50 of them back.
#[test]
fn canvas_fill_axis_has_no_floor() {
    for nested in [false, true] {
        let mut rig = LayoutRig::new();
        rig.run(Size::new(200.0, 200.0), |rec| {
            rec.node("column", Widget::vstack().size(SizeSpec::FILL), |rec| {
                rec.leaf("header", Widget::leaf().size((Sizing::FILL, 50.0)));
                let canvas = |rec: &mut NodeRecorder<'_>| {
                    rec.node("canvas", Widget::canvas().size(SizeSpec::FILL), |rec| {
                        rec.leaf("tall", Widget::leaf().at((10.0, 20.0)).size((50.0, 300.0)));
                    });
                };
                if nested {
                    rec.node("stack", Widget::vstack().size(SizeSpec::FILL_W), canvas);
                } else {
                    canvas(rec);
                }
            });
        });
        assert_eq!(rig.rect("column").size.h, 200.0, "nested {nested}");
        let canvas = rig.rect("canvas");
        let along = (canvas.min.y, canvas.size.h);
        assert_eq!(along, (50.0, 150.0), "nested {nested}");
        let tall = rig.rect("tall");
        assert_eq!((tall.min.y, tall.size.h), (70.0, 300.0), "nested {nested}");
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
                    rec.node("room", Widget::zstack().size((room.w, room.h)), |rec| {
                        rec.node("canvas", Widget::canvas().size(SizeSpec::FILL), |rec| {
                            let child = axis.compose_size(60.0, 20.0);
                            let child = Widget::leaf().size((child.w, child.h));
                            rec.leaf("child", child.at((10.0, 10.0)));
                        });
                    });
                });
            }
            let canvas = rig.tree(Layer::Main).records.widget_id()[rig.node("canvas").idx()];
            let hits = rig.engine().scratch.counters.cache_hits();
            assert_eq!(hits.contains(&canvas), kept, "to {to} along {axis:?}");
        }
    }
}

/// A Fill canvas beside a panel of 50 in a row of 200 takes the 150 left, though its child is 300
/// wide, in the row itself and inside a Hug stack there. The narrower child of 100 leaves it as is.
/// One rig runs both widths of the row, so a kept measure of the wide canvas is not served to the
/// narrow one: 400 less 50 is 350.
#[test]
fn a_wide_child_does_not_widen_a_fill_canvas() {
    for nested in [false, true] {
        for child in [300.0, 100.0] {
            let mut rig = LayoutRig::new();
            for row in [200.0, 400.0, 200.0] {
                rig.run(SURFACE, |rec| {
                    let sized = Widget::hstack().size((row, Sizing::HUG));
                    rec.node("row", sized, |rec| {
                        let canvas = |rec: &mut NodeRecorder<'_>| {
                            rec.node("canvas", Widget::canvas().size(SizeSpec::FILL_W), |rec| {
                                rec.leaf("wide", Widget::leaf().size((child, 20.0)));
                            });
                        };
                        if nested {
                            rec.node("stack", Widget::vstack().size(SizeSpec::FILL_W), canvas);
                        } else {
                            canvas(rec);
                        }
                        rec.leaf("panel", Widget::leaf().size((50.0, 20.0)));
                    });
                });
                let label = format!("nested {nested}, child {child}, row {row}");
                assert_eq!(rig.rect("canvas").size.w, row - 50.0, "{label}");
                assert_eq!(rig.rect("panel").min.x, row - 50.0, "{label}");
                assert_eq!(rig.rect("wide").size.w, child, "{label}");
            }
        }
    }
}

#[test]
fn canvas_negative_position_does_not_extend_bbox() {
    // Canvas measures `max(pos + desired)` from zero, so negative coords bleed past the top-left instead of growing it.
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node("panel", Widget::canvas(), |rec| {
            rec.leaf("neg", Widget::leaf().at((-5.0, -5.0)).size((20.0, 20.0)));
        });
    });
    assert_eq!(rig.rect("panel").size, Size::new(15.0, 15.0));
    assert_eq!(rig.rect("neg"), Rect::new(-5.0, -5.0, 20.0, 20.0));
}

/// Beside a box of 100, a Fill child at 10 gets the 90 past its position in a canvas set to 100,
/// and in one that hugs the box its content, nothing: what it filled would hold the canvas open.
#[test]
fn canvas_fill_child_fills_the_room_past_its_position() {
    let cases: &[(&str, Option<f32>, f32)] = &[
        ("fixed_canvas_passes_the_room_left", Some(100.0), 90.0),
        ("hug_canvas_falls_back_to_intrinsic", None, 0.0),
    ];
    for (label, fixed_size, expected) in cases {
        let mut rig = LayoutRig::new();
        rig.run(SURFACE, |rec| {
            let mut canvas = Widget::canvas();
            if let Some(s) = *fixed_size {
                canvas = canvas.size(s);
            }
            rec.node("panel", canvas, |rec| {
                rec.leaf("box", Widget::leaf().size(100.0));
                rec.leaf(
                    "filler",
                    Widget::leaf().at((10.0, 10.0)).size(SizeSpec::FILL),
                );
            });
        });
        let f = rig.rect("filler");
        assert_eq!(f.size, Size::new(*expected, *expected), "case: {label}");
        if let Some(size) = *fixed_size {
            assert_eq!(
                f.size.w + 10.0,
                size,
                "case: {label} — the child ends on the canvas's inner edge",
            );
        }
    }
}

/// Pin: a bounded canvas measures a child against the room it will arrange into. A wrapping child at x = 100 in a 200-wide canvas must match the same child at x = 0 in a 100-wide one; x = 0 in the 200-wide canvas is the control (fits on one line).
#[test]
fn canvas_measures_a_child_against_the_room_past_its_position() {
    let sized = |canvas_w: f32, at_x: f32| {
        let mut rig = LayoutRig::new();
        rig.run(SURFACE, |rec| {
            rec.node("panel", Widget::canvas().size((canvas_w, 200.0)), |rec| {
                rec.text_leaf(
                    "wrapping",
                    Widget::leaf().at((at_x, 0.0)),
                    TextRun::new("aaaa bbbb cccc", 16.0, TextWrap::WrapWithOverflow),
                );
            });
        });
        rig.rect("wrapping").size
    };
    let offset_in_wide = sized(200.0, 100.0);
    assert_eq!(
        offset_in_wide,
        sized(100.0, 0.0),
        "the room past x = 100 in a 200-wide canvas is a 100-wide canvas",
    );
    assert_ne!(
        offset_in_wide,
        sized(200.0, 0.0),
        "the same text unwrapped is a different size, or this proves nothing",
    );
}

/// The room past a position outside the canvas is under zero, and a negative margin gives it back:
/// at x = 50 in a canvas of 40, a child pulled out by 30 has `40 - 50 + 30 = 20`, so a text is cut
/// to it and a canvas that hugs is no wider than its 40 box. In a canvas that fills, a `Fill` child
/// arranges at the 20, and one that nothing pulls out at none.
#[test]
fn a_child_pulled_back_into_a_canvas_has_the_room_inside_it() {
    for sizing in [Sizing::HUG, Sizing::FILL] {
        let mut rig = LayoutRig::new();
        rig.run(Size::new(40.0, 50.0), |rec| {
            let canvas = Widget::canvas().size((sizing, 50.0));
            rec.node("canvas", canvas, |rec| {
                rec.leaf("box", Widget::leaf().size((40.0, 16.0)));
                let out = Widget::leaf()
                    .at((50.0, 0.0))
                    .margin((-30.0, 0.0, 0.0, 0.0));
                let run = TextRun::new("aaaaaaaa", 16.0, TextWrap::Ellipsis);
                rec.text_leaf("text", out, run);
            });
        });
        assert_eq!(rig.desired("canvas").w, 40.0, "{sizing:?}");
        let text = rig.rect("text");
        assert_eq!((text.min.x, text.size.w), (20.0, 20.0), "{sizing:?}");
    }

    let mut rig = LayoutRig::new();
    rig.run(Size::new(40.0, 50.0), |rec| {
        rec.node("canvas", Widget::canvas().size(Sizing::FILL), |rec| {
            let fill = || Widget::leaf().at((50.0, 0.0)).size(Sizing::FILL);
            rec.leaf("out", fill().margin((-30.0, 0.0, 0.0, 0.0)));
            rec.leaf("past", fill());
        });
    });
    let out = rig.rect("out");
    assert_eq!((out.min.x, out.size.w), (20.0, 20.0));
    assert_eq!(rig.rect("past").size.w, 0.0);
}

/// Stretched, by its own align or by the canvas's for its children, a child of 50 keeps its size at
/// its position, on a side the canvas bounds at 200 and on one that hugs.
#[test]
fn canvas_ignores_stretch() {
    let stretch = (HAlign::Stretch, VAlign::Stretch);
    for own in [true, false] {
        for height in [Sizing::fixed(200.0), Sizing::HUG] {
            let mut rig = LayoutRig::new();
            rig.run(SURFACE, |rec| {
                let mut canvas = Widget::canvas().size((200.0, height));
                let mut child = Widget::hstack().at((30.0, 40.0));
                if own {
                    child = child.align(stretch);
                } else {
                    canvas = canvas.child_align(stretch);
                }
                rec.node("panel", canvas, |rec| {
                    rec.node("child", child, |rec| {
                        rec.leaf("box", Widget::leaf().size(50.0));
                    });
                });
            });
            let want = Rect::new(30.0, 40.0, 50.0, 50.0);
            assert_eq!(rig.rect("child"), want, "own {own}, height {height:?}");
        }
    }
}

/// A child stands at its position whatever its align, one smaller than the room it fills too.
#[test]
fn canvas_ignores_child_align() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node("panel", Widget::canvas().size(200.0), |rec| {
            rec.leaf(
                "aligned",
                Widget::leaf()
                    .at((30.0, 40.0))
                    .size((50.0, 50.0))
                    .align((HAlign::Right, VAlign::Bottom)),
            );
            rec.leaf(
                "filler",
                Widget::leaf()
                    .at((10.0, 20.0))
                    .size(SizeSpec::FILL)
                    .max_size((60.0, 70.0))
                    .align((HAlign::Right, VAlign::Bottom)),
            );
        });
    });
    assert_eq!(rig.rect("aligned"), Rect::new(30.0, 40.0, 50.0, 50.0));
    assert_eq!(rig.rect("filler"), Rect::new(10.0, 20.0, 60.0, 70.0));
}

/// A Fill-height grid above a canvas is offered 979 + 841.3 and holds from there, and that less the
/// 841.3 comes back an f32 step past 979: the canvas still holds from its own offer.
#[test]
fn a_child_above_a_canvas_holds_the_offer_it_was_measured_at() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(200.0, 979.0), |rec| {
        rec.node("canvas", Widget::canvas().size(SizeSpec::FILL), |rec| {
            let tracks = GridTracks {
                rows: &[Track::FILL],
                cols: &[Track::FILL],
            };
            let grid = Widget::grid().size((20.0, Sizing::FILL)).at((0.0, -841.3));
            rec.grid("grid", grid, tracks, |_| {});
        });
    });
    assert_eq!(rig.rect("grid").min.y, -841.3);
}
