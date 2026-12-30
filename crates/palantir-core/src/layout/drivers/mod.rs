//! What a pass asks of the layout of a node: [`measure`], [`arrange`], [`intrinsic`] and
//! [`outside_input`]. [`placing`] runs a layout over the children, and [`viewport`] is the rule
//! around any inside that a node pans.
//!
//! The measure and the arrange of [`placing`], through which a tree nests, are never inlined: each
//! level would hold more of the stack, and a deep tree outgrow the fastest cache.

pub(crate) mod placing;
mod viewport;

use crate::layout::drivers::placing::Placing;
use crate::layout::intrinsic::intrinsic_pass::IntrinsicPass;
use crate::layout::intrinsic::intrinsic_query::IntrinsicQuery;
use crate::layout::intrinsic::intrinsic_sizes::IntrinsicSizes;
use crate::layout::node_measure::ContentMeasure;
use crate::layout::pass::LayoutPass;
use crate::layout::plane_layout::PlaneLayout;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::node_layout::NodeLayout;
use crate::primitives::layout::packed_layout_meta::PackedLayoutMeta;
use crate::scene::tree::Tree;
use crate::scene::tree::node_id::NodeId;

/// Bottom-up. Recurses through `pass.measure(..)` and returns the content size and floor of
/// `node`, before padding, margin and clamping (which [`LayoutPass::measure`] folds in); see
/// [`ContentMeasure`]. Called once per measure: a `Fill` axis growing past `inner_avail` needs no
/// re-measure (`NodeSlot::resolve` carries the reason).
#[inline]
pub(super) fn measure(
    pass: &mut LayoutPass<'_>,
    node: NodeId,
    meta: PackedLayoutMeta,
    inner_avail: Size,
) -> ContentMeasure {
    let pans = meta.pans();
    if pans.is_any() {
        viewport::measure(pass, node, meta.layout(), pans, inner_avail)
    } else {
        measure_inside(pass, node, meta.layout(), inner_avail)
    }
}

/// [`measure`] of what `layout` makes of the inside, apart from how the node pans it.
fn measure_inside(
    pass: &mut LayoutPass<'_>,
    node: NodeId,
    layout: NodeLayout,
    inner_avail: Size,
) -> ContentMeasure {
    match Placing::new(pass.tree(), node, layout) {
        Some(placing) => placing.measure(pass, inner_avail),
        None => pass.measure_leaf(node, inner_avail),
    }
}

/// Top-down. Assigns each child a final rect and recurses through `pass.arrange(..)`.
/// **Local coordinates:** `inner` is the node's inner box size and children are placed in that
/// box's coordinates; `LayoutPass::arrange` moves each onto the page with a single add, so a moved
/// subtree is rebuilt exactly (see `LayoutPass::replay_arranged`).
///
/// On an axis the node pans, the box is as large as the content where the viewport is smaller, and
/// nothing in it gives way.
#[inline]
pub(super) fn arrange(
    pass: &mut LayoutPass<'_>,
    node: NodeId,
    meta: PackedLayoutMeta,
    inner: Size,
) {
    let Some(placing) = Placing::new(pass.tree(), node, meta.layout()) else {
        return;
    };
    let pans = meta.pans();
    let inner = if pans.is_any() {
        viewport::inside(pass, node, pans, inner)
    } else {
        inner
    };
    placing.arrange(pass, inner, pans.pan_mask());
}

/// Writes the content sizes of the children of `node` that `query` asks for to `content`, zero in
/// each until then. The one step taking an [`IntrinsicPass`]: it must not reach the frame's text
/// shapes.
pub(super) fn intrinsic(
    pass: &mut IntrinsicPass<'_>,
    node: NodeId,
    layout: NodeLayout,
    query: IntrinsicQuery,
    content: &mut IntrinsicSizes,
) {
    Placing::new(pass.tree(), node, layout)
        .expect("the pass measures a leaf itself")
        .intrinsic(pass, query, content);
}

/// The extent [`arrange`] read from outside the subtree of a node laid out by `layout`, on which
/// its rects depend beside its slot; `None` where its arrange is a pure function of its slot.
///
/// The cascade folds it into the node's input, so damage sees a subtree whose rects moved with no
/// change of its own. `LayoutPass::replay_arranged` copies a measure-hit subtree's rects forward
/// only for `None`; a layout that reads outside its subtree would replay stale rects with no panic.
pub(crate) fn outside_input(tree: &Tree, plane: &PlaneLayout, layout: NodeLayout) -> Option<Size> {
    let NodeLayout::Stored(id) = layout else {
        return None;
    };
    let viewport = tree.layouts.def(id).viewport?;
    Some(plane.scroll_content[viewport.idx()])
}

#[cfg(test)]
mod tests {
    use crate::layout::drivers;
    use crate::layout::plane_layout::PlaneLayout;
    use crate::panels::layout::test_internals::Nowhere;
    use crate::primitives::geometry::size::Size;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::layout::align::Align;
    use crate::primitives::layout::node_layout::NodeLayout;
    use crate::scene::tree::Tree;
    use crate::scene::tree::node_id::NodeId;
    use crate::scene::tree::stored_layouts::ViewportAt;

    /// A layout beside a viewport reads the content of that, node 1 here, and so never replays. It
    /// is the sole one: a layout beside none answers `None`, as what core runs for itself does.
    #[test]
    fn only_a_layout_beside_a_viewport_reads_outside_its_subtree() {
        let mut tree = Tree::default();
        let viewport = ViewportAt {
            id: WidgetId::from_hash("viewport"),
            node: NodeId(1),
        };
        let beside = tree.push_layout(Some(viewport), Nowhere, []);
        let alone = tree.push_layout(None, Nowhere, []);
        let content = Size::new(30.0, 70.0);
        let mut plane = PlaneLayout::default();
        plane.scroll_content = vec![Size::ZERO, content];
        for (layout, want) in [
            (NodeLayout::Leaf, None),
            (NodeLayout::Layers(Align::default()), None),
            (NodeLayout::Stored(alone), None),
            (NodeLayout::Stored(beside), Some(content)),
        ] {
            assert_eq!(
                drivers::outside_input(&tree, &plane, layout),
                want,
                "{layout:?}"
            );
        }
    }
}
