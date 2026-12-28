//! The layout drivers, one module a container kind, and what a pass asks of them: [`measure`],
//! [`arrange`], [`intrinsic`] and [`outside_input`], each a match over [`LayoutMode`] with no `_`
//! arm, so a new mode answers all four. A driver's value holds its node and the config off the
//! mode. Refused: a trait of the four with a visitor to write the match once, an op type a pass.

mod canvas;
pub(crate) mod grid;
mod per_axis_hug;
mod scroll;
mod scrollbars;
pub(crate) mod stack;
pub(crate) mod wrapstack;
mod zstack;

use crate::layout::drivers::canvas::Canvas;
use crate::layout::drivers::grid::Grid;
use crate::layout::drivers::scroll::Scroll;
use crate::layout::drivers::scrollbars::Scrollbars;
use crate::layout::drivers::stack::Stack;
use crate::layout::drivers::wrapstack::WrapStack;
use crate::layout::drivers::zstack::ZStack;
use crate::layout::intrinsic::intrinsic_pass::IntrinsicPass;
use crate::layout::intrinsic::intrinsic_query::IntrinsicQuery;
use crate::layout::intrinsic::intrinsic_range::IntrinsicRange;
use crate::layout::intrinsic::intrinsic_walk::IntrinsicWalk;
use crate::layout::measured::ContentMeasure;
use crate::layout::pass::LayoutPass;
use crate::layout::plane_layout::PlaneLayout;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::layout_mode::LayoutMode;
use crate::scene::tree::Tree;
use crate::scene::tree::node_id::NodeId;

/// Bottom-up, `node` as the driver `mode` names. Recurses through `pass.measure(..)` and returns
/// the content size and floor, before padding, margin and clamping (which [`LayoutPass::measure`]
/// folds in); see [`ContentMeasure`]. Called once per measure: a `Fill` axis growing past
/// `inner_avail` needs no re-measure (`NodeSlot::resolve` carries the reason).
pub(super) fn measure(
    pass: &mut LayoutPass<'_>,
    node: NodeId,
    mode: LayoutMode,
    inner_avail: Size,
) -> ContentMeasure {
    match mode {
        LayoutMode::Leaf => pass.measure_leaf(node, inner_avail),
        LayoutMode::Stack(axis) => Stack::new(node, axis).measure(pass, inner_avail),
        LayoutMode::WrapStack(axis) => WrapStack::new(node, axis).measure(pass, inner_avail),
        LayoutMode::ZStack => ZStack::new(node).measure(pass, inner_avail),
        LayoutMode::Canvas => Canvas::new(node).measure(pass, inner_avail),
        LayoutMode::Grid(def) => Grid::new(node, def).measure(pass, inner_avail),
        LayoutMode::Scroll(axes) => Scroll::new(node, axes).measure(pass, inner_avail),
        LayoutMode::Scrollbars(def) => Scrollbars::new(node, def).measure(pass, inner_avail),
    }
}

/// Top-down. Assigns each child a final rect and recurses through `pass.arrange(..)`.
/// **Local coordinates:** `inner` is the node's inner box size and children are placed in that
/// box's coordinates; `LayoutPass::arrange` moves each onto the page with a single add, so a moved
/// subtree is rebuilt exactly (see `LayoutPass::replay_arranged`).
pub(super) fn arrange(pass: &mut LayoutPass<'_>, node: NodeId, mode: LayoutMode, inner: Size) {
    match mode {
        LayoutMode::Leaf => {}
        LayoutMode::Stack(axis) => Stack::new(node, axis).arrange(pass, inner),
        LayoutMode::WrapStack(axis) => WrapStack::new(node, axis).arrange(pass, inner),
        LayoutMode::ZStack => ZStack::new(node).arrange(pass, inner),
        LayoutMode::Canvas => Canvas::new(node).arrange(pass, inner),
        LayoutMode::Grid(def) => Grid::new(node, def).arrange(pass, inner),
        LayoutMode::Scroll(axes) => Scroll::new(node, axes).arrange(pass, inner),
        LayoutMode::Scrollbars(def) => Scrollbars::new(node, def).arrange(pass, inner),
    }
}

/// What `node` asks for on [`IntrinsicQuery::axis`], the one step taking an [`IntrinsicPass`]: it
/// must not reach the frame's text shapes. A driver whose answer depends on its pack axis compares
/// it with the query's.
pub(super) fn intrinsic(
    pass: &mut IntrinsicPass<'_>,
    node: NodeId,
    mode: LayoutMode,
    query: IntrinsicQuery,
) -> IntrinsicWalk {
    IntrinsicWalk::one_axis(match mode {
        LayoutMode::Leaf => return pass.leaf(node, query),
        LayoutMode::Stack(axis) => Stack::new(node, axis).intrinsic(pass, query),
        LayoutMode::WrapStack(axis) => WrapStack::new(node, axis).intrinsic(pass, query),
        LayoutMode::ZStack => ZStack::new(node).intrinsic(pass, query),
        LayoutMode::Canvas => Canvas::new(node).intrinsic(pass, query),
        LayoutMode::Grid(def) => Grid::new(node, def).intrinsic(pass, query),
        LayoutMode::Scroll(axes) => Scroll::new(node, axes).intrinsic(pass, query),
        // Bars are absolutely placed in a reserved gutter and never floor their scroll.
        LayoutMode::Scrollbars(_) => IntrinsicRange::ZERO,
    })
}

/// The extent [`arrange`] read from outside `node`'s subtree, on which its rects depend beside its
/// slot; `None` for a driver whose arrange is a pure function of its slot.
///
/// The cascade folds it into the node's input, so damage sees a subtree whose rects moved with no
/// change of its own. `LayoutPass::replay_arranged` copies a measure-hit subtree's rects forward
/// only for `None`; a driver that reads outside its subtree would replay stale rects with no panic.
/// So each mode is named, and a new one answers.
pub(crate) fn outside_input(
    tree: &Tree,
    layout: &PlaneLayout,
    node: NodeId,
    mode: LayoutMode,
) -> Option<Size> {
    match mode {
        LayoutMode::Scrollbars(def) => {
            Some(Scrollbars::new(node, def).viewport_content(tree, layout))
        }
        LayoutMode::Leaf
        | LayoutMode::Stack(_)
        | LayoutMode::WrapStack(_)
        | LayoutMode::ZStack
        | LayoutMode::Canvas
        | LayoutMode::Grid(_)
        | LayoutMode::Scroll(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::layout::drivers;
    use crate::layout::plane_layout::PlaneLayout;
    use crate::primitives::geometry::size::Size;
    use crate::primitives::geometry::spacing::Spacing;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::layout::axis::Axis;
    use crate::primitives::layout::layout_mode::{GridDefId, LayoutMode};
    use crate::primitives::layout::scroll_axes::ScrollAxes;
    use crate::scene::scrollbars_def::ScrollbarsDef;
    use crate::scene::tree::Tree;
    use crate::scene::tree::node_id::NodeId;
    use crate::scene::tree::resolved_scrollbars_def::ResolvedScrollbarsDef;
    use glam::Vec2;

    /// `Scrollbars` is the sole driver reading outside its subtree: it answers its viewport's
    /// content, node 1's here, and so never replays. Every other driver answers `None`.
    #[test]
    fn only_scrollbars_reads_outside_its_subtree() {
        let mut tree = Tree::default();
        let def = tree.push_scrollbars_def(ResolvedScrollbarsDef {
            def: ScrollbarsDef {
                content: WidgetId::from_hash("viewport"),
                offset: Vec2::ZERO,
                zoom: 1.0,
                axes: ScrollAxes::BOTH,
                reserve: Spacing::ZERO,
                padding: Spacing::ZERO,
                bar_thickness: 4.0,
                min_thumb: 8.0,
            },
            content: NodeId(1),
        });
        let content = Size::new(30.0, 70.0);
        let mut layout = PlaneLayout::default();
        layout.scroll_content = vec![Size::ZERO, content];
        let outside = |mode| drivers::outside_input(&tree, &layout, NodeId(0), mode);
        let slot_pure = [
            LayoutMode::Leaf,
            LayoutMode::Stack(Axis::X),
            LayoutMode::Stack(Axis::Y),
            LayoutMode::WrapStack(Axis::X),
            LayoutMode::WrapStack(Axis::Y),
            LayoutMode::ZStack,
            LayoutMode::Canvas,
            LayoutMode::Grid(GridDefId::from_idx(0)),
            LayoutMode::Scroll(ScrollAxes::BOTH),
        ];
        for mode in slot_pure {
            assert_eq!(
                outside(mode),
                None,
                "{mode:?} arranges from its own subtree, so it may replay",
            );
        }
        assert_eq!(
            outside(LayoutMode::Scrollbars(def)),
            Some(content),
            "Scrollbars reads its viewport's scroll_content and must never replay",
        );
    }
}
