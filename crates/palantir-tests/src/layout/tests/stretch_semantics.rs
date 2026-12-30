//! Pin: `Sizing::fill` is a WPF Stretch: content size at measure, fills its slot at arrange.

use glam::Vec2;
use palantir_core::suite_internals::{LayoutRig, TextRun};
use palantir_core::widget::{LenReq, Widget};
use palantir_core::{Axis, Configure, Size, SizeSpec, Sizing, TextWrap};
use palantir_widgets::{CanvasLayout, Stack};

/// "Hi" at 16 px, 2 × 8 = 16 wide.
const HI: TextRun<'static> = TextRun::new("Hi", 16.0, TextWrap::SingleLine);

/// A Hug container holding Fill children sizes to its content, not the grandparent's allocation.
#[test]
fn hug_parent_with_fill_children_hugs_to_content() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(800.0, 600.0), |rec| {
        rec.node("hug-parent", Widget::new(), Stack::col(), |rec| {
            rec.text_leaf("label", Widget::new().size(SizeSpec::FILL_W), HI);
        });
    });
    let content = rig.intrinsic("label", Axis::X, LenReq::MaxContent);
    assert_eq!(content, 16.0);
    assert_eq!(
        rig.rect("hug-parent").size.w,
        content,
        "Hug parent must hug to its Fill child's content, not balloon to the 800 px surface",
    );
    assert_eq!(
        rig.rect("label").size.w,
        content,
        "Fill child arranges to fill parent's inner"
    );
}

/// **Pin:** a Fill child inside a Fixed-width parent stretches to the full inner width at arrange.
#[test]
fn fill_child_stretches_to_fixed_parent() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(800.0, 600.0), |rec| {
        let col = Widget::new().size((400.0, Sizing::HUG));
        rec.node("column", col, Stack::col(), |rec| {
            rec.leaf("child", Widget::new().size((Sizing::FILL, 20.0)));
        });
    });
    assert_eq!(rig.rect("child").size.w, 400.0);
}

/// Two equal-weight Fill siblings in a Fixed-width HStack each get half the inner width at arrange.
#[test]
fn equal_weight_fill_siblings_split_fixed_parent_equally() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(800.0, 600.0), |rec| {
        let row = Widget::new().size((400.0, Sizing::HUG));
        rec.node("row", row, Stack::row(), |rec| {
            for id in ["a", "b"] {
                rec.leaf(id, Widget::new().size((Sizing::FILL, 20.0)));
            }
        });
    });
    assert_eq!([rig.rect("a").size.w, rig.rect("b").size.w], [200.0; 2]);
}

/// A Hug VStack in a Fill canvas hugs its content, even with an internal Fill row, which arranges to the hugged width.
#[test]
fn hug_node_in_canvas_fill_children_arrange_to_hug_width() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(1600.0, 800.0), |rec| {
        rec.node(
            "canvas",
            Widget::new().size(SizeSpec::FILL),
            CanvasLayout,
            |rec| {
                rec.with_child_data(Vec2::new(40.0, 40.0), |rec| {
                    rec.node("node", Widget::new(), Stack::col(), |rec| {
                        rec.node(
                            "row",
                            Widget::new().size(SizeSpec::FILL_W),
                            Stack::row(),
                            |rec| {
                                rec.leaf("block", Widget::new().size((50.0, 20.0)));
                            },
                        );
                    });
                });
            },
        );
    });
    assert_eq!(
        rig.rect("node").size.w,
        50.0,
        "Hug node must hug to content"
    );
    assert_eq!(rig.rect("row").size.w, 50.0);
}

/// A Hug HStack with a Hug label and a Fill spacer sizes to the label only: the spacer has zero leftover.
#[test]
fn hug_hstack_with_fill_spacer_hugs_to_label() {
    let mut rig = LayoutRig::new();
    rig.run(Size::new(400.0, 100.0), |rec| {
        rec.node("root", Widget::new(), Stack::row(), |rec| {
            rec.text_leaf("label", Widget::new(), HI);
            rec.leaf("spacer", Widget::new().size(SizeSpec::FILL_W));
        });
    });
    assert_eq!(rig.rect("root").size.w, 16.0);
    assert_eq!(rig.rect("label").size.w, 16.0);
    assert_eq!(rig.rect("spacer").size.w, 0.0);
}
