//! The layout drivers, and what a pass asks of them: [`measure`], [`arrange`], [`intrinsic`] and
//! [`outside_input`], each a match over [`LayoutMode`] with no `_` arm, so a new mode answers all
//! four. [`placing`] runs the [`Layout`](crate::panels::layout::Layout) of a panel, and the scroll
//! is a driver of its own. A driver's value holds its node and the config off the mode.
//!
//! A driver's measure and arrange, through which a tree nests, are never inlined: the match would
//! hold the stack of all of them at each level, and a deep tree outgrow the fastest cache.
//!
//! Refused: a trait of the four with a visitor to write the match once, an op type a pass.

pub(crate) mod placing;
mod scroll;

use crate::layout::drivers::placing::Placing;
use crate::layout::drivers::scroll::Scroll;
use crate::layout::intrinsic::intrinsic_pass::IntrinsicPass;
use crate::layout::intrinsic::intrinsic_query::IntrinsicQuery;
use crate::layout::intrinsic::intrinsic_sizes::IntrinsicSizes;
use crate::layout::node_measure::ContentMeasure;
use crate::layout::pass::LayoutPass;
use crate::layout::plane_layout::PlaneLayout;
use crate::panels::canvas::Canvas;
use crate::panels::grid::GridLayout;
use crate::panels::layers::Layers;
use crate::panels::run_layout::Given;
use crate::panels::stack::Stack;
use crate::panels::wrap_stack::WrapStack;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::align::Align;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::layout_mode::{GridDefId, LayoutMode};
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
        LayoutMode::Stack(axis) => {
            Placing::new(node, &stack(pass.tree(), node, axis)).measure(pass, inner_avail)
        }
        LayoutMode::WrapStack(axis) => {
            Placing::new(node, &wrap_stack(pass.tree(), node, axis)).measure(pass, inner_avail)
        }
        LayoutMode::ZStack => Placing::new(node, &Layers).measure(pass, inner_avail),
        LayoutMode::Canvas => {
            Placing::new(node, &canvas(pass.tree(), node)).measure(pass, inner_avail)
        }
        LayoutMode::Grid(def) => grid(pass.tree(), node, &grid_layout(pass.tree(), node, def), def)
            .measure(pass, inner_avail),
        LayoutMode::Scroll(axes) => Scroll::new(node, axes).measure(pass, inner_avail),
        LayoutMode::Placed(id) => {
            pass.count_measure_call();
            Placing::placed(pass.tree(), node, id).measure(pass, inner_avail)
        }
    }
}

/// Top-down. Assigns each child a final rect and recurses through `pass.arrange(..)`.
/// **Local coordinates:** `inner` is the node's inner box size and children are placed in that
/// box's coordinates; `LayoutPass::arrange` moves each onto the page with a single add, so a moved
/// subtree is rebuilt exactly (see `LayoutPass::replay_arranged`).
pub(super) fn arrange(pass: &mut LayoutPass<'_>, node: NodeId, mode: LayoutMode, inner: Size) {
    match mode {
        LayoutMode::Leaf => {}
        LayoutMode::Stack(axis) => {
            Placing::new(node, &stack(pass.tree(), node, axis)).arrange(pass, inner);
        }
        LayoutMode::WrapStack(axis) => {
            Placing::new(node, &wrap_stack(pass.tree(), node, axis)).arrange(pass, inner);
        }
        LayoutMode::ZStack => Placing::new(node, &Layers).arrange(pass, inner),
        LayoutMode::Canvas => Placing::new(node, &canvas(pass.tree(), node)).arrange(pass, inner),
        LayoutMode::Grid(def) => {
            grid(pass.tree(), node, &grid_layout(pass.tree(), node, def), def).arrange(pass, inner);
        }
        LayoutMode::Scroll(axes) => Scroll::new(node, axes).arrange(pass, inner),
        LayoutMode::Placed(id) => {
            pass.count_place_call();
            Placing::placed(pass.tree(), node, id).arrange(pass, inner);
        }
    }
}

/// Writes the content sizes of `node` that `query` asks for to `content`, zero in each until then.
/// The one step taking an [`IntrinsicPass`]: it must not reach the frame's text shapes.
pub(super) fn intrinsic(
    pass: &mut IntrinsicPass<'_>,
    node: NodeId,
    mode: LayoutMode,
    query: IntrinsicQuery,
    content: &mut IntrinsicSizes,
) {
    match mode {
        LayoutMode::Leaf => unreachable!("a leaf has no driver"),
        LayoutMode::Stack(axis) => {
            Placing::new(node, &stack(pass.tree(), node, axis)).intrinsic(pass, query, content);
        }
        LayoutMode::WrapStack(axis) => {
            Placing::new(node, &wrap_stack(pass.tree(), node, axis))
                .intrinsic(pass, query, content);
        }
        LayoutMode::ZStack => Placing::new(node, &Layers).intrinsic(pass, query, content),
        LayoutMode::Canvas => {
            Placing::new(node, &canvas(pass.tree(), node)).intrinsic(pass, query, content);
        }
        LayoutMode::Grid(def) => {
            grid(pass.tree(), node, &grid_layout(pass.tree(), node, def), def)
                .intrinsic(pass, query, content);
        }
        LayoutMode::Scroll(axes) => Scroll::new(node, axes).intrinsic(pass, query, content),
        LayoutMode::Placed(id) => {
            Placing::placed(pass.tree(), node, id).intrinsic(pass, query, content);
        }
    }
}

fn stack(tree: &Tree, node: NodeId, axis: Axis) -> Stack {
    let panel = tree.panel(node);
    Stack::new(axis, panel.gaps.gap(), panel.justify)
}

fn wrap_stack(tree: &Tree, node: NodeId, axis: Axis) -> WrapStack {
    let panel = tree.panel(node);
    let layout = &tree.records.layout()[node.idx()];
    let grows_to = if axis.main_sizing(layout.size).fixed_value().is_some() {
        f32::NEG_INFINITY
    } else {
        axis.main(tree.bounds(node).max_size) - axis.spacing(layout.padding)
    };
    WrapStack::new(axis, panel.gaps, panel.justify, grows_to)
}

fn grid_layout(tree: &Tree, node: NodeId, def: GridDefId) -> GridLayout {
    let size = tree.records.layout()[node.idx()].size;
    GridLayout::new(
        size,
        tree.panel(node).gaps,
        tree.grid_defs[def.idx()].rows.len,
    )
}

/// A child stretches to its cell unless it, or the grid, says otherwise.
fn grid<'t>(
    tree: &'t Tree,
    node: NodeId,
    layout: &'t GridLayout,
    def: GridDefId,
) -> Placing<Given<'t, GridLayout>> {
    let tracks = &tree.grid_tracks[tree.grid_defs[def.idx()].tracks()];
    Placing::with_list(node, layout, tracks).child_align(Align::STRETCH)
}

const fn canvas(tree: &Tree, node: NodeId) -> Canvas {
    Canvas::new(tree.records.layout()[node.idx()].size)
}

/// The extent [`arrange`] read from outside the subtree of a node of `mode`, on which its rects
/// depend beside its slot; `None` for a driver whose arrange is a pure function of its slot.
///
/// The cascade folds it into the node's input, so damage sees a subtree whose rects moved with no
/// change of its own. `LayoutPass::replay_arranged` copies a measure-hit subtree's rects forward
/// only for `None`; a driver that reads outside its subtree would replay stale rects with no panic.
/// So each mode is named, and a new one answers.
pub(crate) fn outside_input(tree: &Tree, layout: &PlaneLayout, mode: LayoutMode) -> Option<Size> {
    match mode {
        LayoutMode::Placed(id) => {
            let viewport = tree.placings.def(id).viewport?;
            Some(layout.scroll_content[viewport.idx()])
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
    use crate::panels::layout::test_internals::Nowhere;
    use crate::primitives::geometry::size::Size;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::layout::axis::Axis;
    use crate::primitives::layout::layout_mode::{GridDefId, LayoutMode};
    use crate::primitives::layout::scroll_axes::ScrollAxes;
    use crate::scene::tree::Tree;
    use crate::scene::tree::node_id::NodeId;
    use crate::scene::tree::placings::PlacingViewport;

    /// A placed widget that names a viewport reads the content of that, node 1 here, and so never
    /// replays. It is the sole one: every other driver answers `None`, one that names none among them.
    #[test]
    fn only_a_placed_widget_reads_outside_its_subtree() {
        let mut tree = Tree::default();
        let viewport = PlacingViewport {
            id: WidgetId::from_hash("viewport"),
            node: NodeId(1),
        };
        let beside = tree.push_placing(Some(viewport), Nowhere, []);
        let alone = tree.push_placing(None, Nowhere, []);
        let content = Size::new(30.0, 70.0);
        let mut layout = PlaneLayout::default();
        layout.scroll_content = vec![Size::ZERO, content];
        let outside = |mode| drivers::outside_input(&tree, &layout, mode);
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
            LayoutMode::Placed(alone),
        ];
        for mode in slot_pure {
            assert_eq!(
                outside(mode),
                None,
                "{mode:?} arranges from its own subtree, so it may replay",
            );
        }
        assert_eq!(outside(LayoutMode::Placed(beside)), Some(content));
    }
}
