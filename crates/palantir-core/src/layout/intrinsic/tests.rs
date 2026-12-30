use crate::internals::layout_rig::{LayoutRig, NodeRecorder, TextRun};
use crate::layout::intrinsic::intrinsic_pass::IntrinsicPass;
use crate::layout::intrinsic::intrinsic_query::IntrinsicQuery;
use crate::layout::intrinsic::intrinsic_range::IntrinsicRange;
use crate::layout::plane_input::PlaneInput;
use crate::panels::layers::Layers;
use crate::panels::layout::Layout;
use crate::panels::measure_ctx::MeasureCtx;
use crate::panels::place_ctx::PlaceCtx;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::len_req::LenReq;
use crate::primitives::layout::measured::Measured;
use crate::primitives::layout::room::Room;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::scene::plane::Plane;
use crate::scene::tree::node_id::NodeId;
use crate::text::wrap::TextWrap;
use crate::widget_core::configure::Configure;
use crate::widget_core::widget::Widget;
use bytemuck::NoUninit;
use glam::BVec2;

const SURFACE: Size = Size::new(400.0, 300.0);

/// The children side by side, each asked for its least width before it measures.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct Row;

impl Layout for Row {
    type List = ();
    type Kept = ();
    type Work = ();

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let children = ctx.children;
        let mut size = Size::ZERO;
        for idx in 0..children.count() {
            let least = children.min_content(idx, Axis::X);
            let child = children.measure(idx, Room::ALL, Room::ALL).size;
            size.w += child.w.max(least);
            size.h = size.h.max(child.h);
        }
        size.into()
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let children = ctx.children;
        let mut slot = Rect::new(0.0, 0.0, 0.0, ctx.size.h);
        for idx in 0..children.count() {
            slot.size.w = children.measured(idx).size.w;
            children.place(idx, slot);
            slot.min.x += slot.size.w;
        }
    }
}

/// A [`Row`] that fills around a Fill leaf `message`, which wraps `text` in the 16 px mono face,
/// 8 px a char.
fn wrapping_row(rig: &mut LayoutRig, text: &str) {
    rig.run(SURFACE, |rec| {
        rec.node("row", Widget::new().size(SizeSpec::FILL_W), Row, |rec| {
            rec.text_leaf(
                "message",
                Widget::new().size(SizeSpec::FILL_W),
                TextRun::new(text, 16.0, TextWrap::WrapWithOverflow),
            );
        });
    });
}

/// A layout that asks its children for a content size during `run` populates the per-node cache.
#[test]
fn intrinsic_cache_populated_after_run() {
    let mut rig = LayoutRig::new();
    wrapping_row(&mut rig, "lorem ipsum dolor sit amet");
    // Mono's 8 px a char: the widest unbreakable word is five chars, 40.
    assert_eq!(
        rig.engine().scratch.measure.intrinsics[rig.node("message").idx()]
            .get(Axis::X, LenReq::MinContent),
        40.0,
        "MinContent X for the Fill+wrap child must be cached after run"
    );
}

/// `IntrinsicPass::query` short-circuits on a cache hit: a sentinel in the slot must come back.
#[test]
fn intrinsic_query_short_circuits_on_cache_hit() {
    const SENTINEL: f32 = 1234.5;

    let mut rig = LayoutRig::new();
    wrapping_row(&mut rig, "hello world");
    let child = rig.node("message");
    rig.parts().engine.scratch.measure.intrinsics[child.idx()].set(
        Axis::X,
        LenReq::MinContent,
        SENTINEL,
    );

    let v = rig.intrinsic("message", Axis::X, LenReq::MinContent);
    assert_eq!(
        v, SENTINEL,
        "cache hit must return the stored value verbatim, not recompute"
    );

    let expected_max = rig.intrinsic("message", Axis::X, LenReq::MaxContent);
    let parts = rig.parts();
    parts.engine.scratch.measure.intrinsics[child.idx()].set(Axis::X, LenReq::MaxContent, f32::NAN);
    parts.engine.scratch.counters.reset_intrinsic_computes();
    let interned_text = parts.forest.record_store.text.interned();
    let input = PlaneInput {
        tree: &parts.forest.trees[Plane::MAIN],
        interned_text: &interned_text,
    };
    let range = IntrinsicPass::new(parts.engine, input).range(child, Axis::X);
    assert_eq!(
        range,
        IntrinsicRange {
            min: SENTINEL,
            max: expected_max,
        },
        "a partially cached range must preserve the populated side",
    );
    assert_eq!(
        parts.engine.scratch.counters.intrinsic_computes(),
        1,
        "only the missing max-content side should compute",
    );
}

/// Recursive intrinsic queries populate descendant slots too.
#[test]
fn parent_intrinsic_query_populates_descendant_cache() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node("row", Widget::new(), Row, |rec| {
            for (id, text) in [("a", "abc"), ("b", "defgh")] {
                rec.text_leaf(
                    id,
                    Widget::new(),
                    TextRun::new(text, 16.0, TextWrap::SingleLine),
                );
            }
        });
    });
    // Drop measure-cache snapshots so the root query takes the recursive compute path.
    let engine = rig.parts().engine;
    engine.cache.forget_all();
    for entry in &mut engine.scratch.measure.intrinsics {
        entry.set(Axis::X, LenReq::MaxContent, f32::NAN);
    }

    rig.intrinsic("row", Axis::X, LenReq::MaxContent);

    // Mono's 8 px a char: "abc" is 24, "defgh" 40, side by side 64.
    let cached = |id| {
        rig.engine().scratch.measure.intrinsics[rig.node(id).idx()].get(Axis::X, LenReq::MaxContent)
    };
    assert_eq!(cached("row"), 64.0, "root slot must be cached");
    assert_eq!(
        [cached("a"), cached("b")],
        [24.0, 40.0],
        "each child slot must be cached after the parent query",
    );
}

#[test]
fn intrinsic_range_exactly_matches_separate_queries_for_every_driver() {
    fn fixed(rec: &mut NodeRecorder<'_>, id: &str, size: (f32, f32)) {
        rec.leaf(id, Widget::new().size(size));
    }

    let mut rig = LayoutRig::new();
    rig.run(Size::new(1200.0, 900.0), |rec| {
        rec.node("range-root", Widget::new(), Row, |rec| {
            let wrap = TextWrap::WrapWithOverflow;
            rec.text_leaf(
                "range-leaf",
                Widget::new(),
                TextRun::new("leaf alpha-beta", 16.0, wrap),
            );
            rec.node("range-row", Widget::new(), Row, |rec| {
                fixed(rec, "range-row-child", (20.0, 10.0));
            });
            rec.node("range-zstack", Widget::new(), Layers::new(), |rec| {
                fixed(rec, "range-zstack-child", (22.0, 18.0));
            });
            let size = SizeSpec::new(Sizing::fixed(100.0), Sizing::fixed(60.0));
            let scroll = Widget::new().pans(BVec2::new(false, true)).size(size);
            rec.node("range-scroll", scroll, Row, |rec| {
                fixed(rec, "range-scroll-child", (70.0, 90.0));
            });
        });
    });
    let parts = rig.parts();
    parts.engine.cache.forget_all();

    let tree = &parts.forest.trees[Plane::MAIN];
    let interned_text = parts.forest.record_store.text.interned();
    let input = PlaneInput {
        tree,
        interned_text: &interned_text,
    };
    let layout = parts.engine;
    for idx in 0..tree.records.len() {
        let node = NodeId(u32::try_from(idx).unwrap());
        let id = tree.records.widget_id()[idx];
        for axis in [Axis::X, Axis::Y] {
            layout.forget_intrinsics();
            let mut pass = IntrinsicPass::new(layout, input);
            let min = pass.single(node, axis, LenReq::MinContent);
            let max = pass.single(node, axis, LenReq::MaxContent);
            let separate_computes = layout.scratch.counters.intrinsic_computes();

            layout.forget_intrinsics();
            let range = IntrinsicPass::new(layout, input).range(node, axis);
            let range_computes = layout.scratch.counters.intrinsic_computes();

            assert_eq!(range.min, min, "{id:?} {axis:?} min-content");
            assert_eq!(range.max, max, "{id:?} {axis:?} max-content");
            assert_eq!(
                separate_computes,
                range_computes * 2,
                "{id:?} {axis:?} must visit every computed node once per requested metric",
            );
        }
    }
}

/// One walk over a text leaf answers both axes and records the axis not asked about, else a row that
/// asks for a width ahead of the measure, which asks for both axes, shapes twice. Both lanes are
/// pinned to hand-computed values: mono at 16 px has 8-wide glyphs and 16-tall lines; the longest
/// word is `lorem` on X:
/// - X: `5 * 8 + 2 * 3` padding `+ 2 * 1` margin = 48
/// - Y: `16 + 2 * 5` padding `+ 2 * 2` margin = 30
#[test]
fn a_leaf_intrinsic_walk_records_the_axis_it_was_not_asked_about() {
    const EXPECT_X: f32 = 48.0;
    const EXPECT_Y: f32 = 30.0;

    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        rec.node("row", Widget::new().size(SizeSpec::FILL_W), Row, |rec| {
            let leaf = Widget::new().padding((3.0, 5.0)).margin((1.0, 2.0));
            rec.text_leaf(
                "message",
                leaf,
                TextRun::new(
                    "lorem ipsum dolor sit amet",
                    16.0,
                    TextWrap::WrapWithOverflow,
                ),
            );
        });
    });
    let leaf = rig.node("message");
    let slots = |rig: &LayoutRig| rig.engine().scratch.measure.intrinsics[leaf.idx()];

    rig.parts().engine.forget_intrinsics();
    let x = rig.intrinsic("message", Axis::X, LenReq::MinContent);
    assert_eq!(
        x, EXPECT_X,
        "min-content X is the longest word plus the box"
    );

    assert_eq!(
        slots(&rig).get(Axis::Y, LenReq::MinContent),
        EXPECT_Y,
        "the X walk must record Y's outer min-content, padding and margin folded in",
    );
    assert!(
        slots(&rig).get(Axis::Y, LenReq::MaxContent).is_nan(),
        "a min-content query may record only the half it asked for",
    );

    let y = rig.intrinsic("message", Axis::Y, LenReq::MinContent);
    assert_eq!(y, EXPECT_Y, "the recorded lane is Y's own min-content");
    assert_eq!(
        rig.engine().scratch.counters.intrinsic_computes(),
        1,
        "the second axis must read the recorded lane, not shape the runs again",
    );
}

/// A leaf panned along X takes nothing of it at its least, as it shrinks under its text, also where
/// the walk was for its height; along Y it takes its line. `aaaa bbbb` is 72 by 16 on one line.
#[test]
fn a_panned_leaf_keeps_its_least_along_the_other_axis_alone() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        for (id, pans) in [("plain", BVec2::FALSE), ("panned", BVec2::new(true, false))] {
            let run = TextRun::new("aaaa bbbb", 16.0, TextWrap::WrapWithOverflow);
            rec.text_leaf(id, Widget::new().pans(pans), run);
        }
    });
    rig.parts().engine.forget_intrinsics();
    for (id, least) in [("plain", 32.0), ("panned", 0.0)] {
        assert_eq!(rig.intrinsic(id, Axis::Y, LenReq::MinContent), 16.0, "{id}");
        assert_eq!(
            rig.intrinsic(id, Axis::X, LenReq::MinContent),
            least,
            "{id}"
        );
        assert_eq!(rig.intrinsic(id, Axis::X, LenReq::MaxContent), 72.0, "{id}");
    }
}

/// A query may ask for the most along one axis and the least along the other, and a leaf of a fixed
/// width still finds each size it records: `aaaa bbbb` is 16 high at its least and its most, and 50
/// wide as set.
#[test]
fn a_leaf_answers_a_query_of_unlike_sizes() {
    let mut rig = LayoutRig::new();
    rig.run(SURFACE, |rec| {
        let run = TextRun::new("aaaa bbbb", 16.0, TextWrap::WrapWithOverflow);
        let leaf = Widget::new().size((50.0, Sizing::HUG));
        rec.text_leaf("leaf", leaf, run);
    });
    let node = rig.node("leaf");
    let parts = rig.parts();
    parts.engine.forget_intrinsics();
    let interned_text = parts.forest.record_store.text.interned();
    let input = PlaneInput {
        tree: &parts.forest.trees[Plane::MAIN],
        interned_text: &interned_text,
    };
    let most_x_least_y = IntrinsicQuery::range(Axis::X)
        .on_both_axes()
        .retain(|axis, req| (axis == Axis::X) == (req == LenReq::MaxContent))
        .unwrap();
    let mut pass = IntrinsicPass::new(parts.engine, input);
    let sizes = *pass.query(node, most_x_least_y);
    for (axis, want) in [(Axis::X, 50.0), (Axis::Y, 16.0)] {
        for req in [LenReq::MinContent, LenReq::MaxContent] {
            assert_eq!(sizes.get(axis, req), want, "{axis:?} {req:?}");
        }
    }
}
