//! The rule of a node that pans its inside, whatever lays that out: the inside measures unbounded
//! on the panned axes, its extent is kept for the bars, and the node gives way to any size.

use crate::layout::drivers;
use crate::layout::node_measure::ContentMeasure;
use crate::layout::pass::LayoutPass;
use crate::primitives::geometry::size::Size;
use crate::primitives::layout::node_layout::NodeLayout;
use crate::primitives::layout::scroll_axes::ScrollAxes;
use crate::scene::tree::node_id::NodeId;

/// Measures the inside with unbounded room on the panned axes, records its full extent on
/// [`PlaneLayout::scroll_content`](crate::layout::plane_layout::PlaneLayout::scroll_content), and
/// returns what the viewport takes of it. [`ScrollAxes::passes_on`] states the same for the content
/// sizes.
#[inline(never)]
pub(super) fn measure(
    pass: &mut LayoutPass<'_>,
    node: NodeId,
    layout: NodeLayout,
    pans: ScrollAxes,
    inner_avail: Size,
) -> ContentMeasure {
    // A panned axis measures unbounded: what it scrolls over isn't limited by what it shows.
    let inside_avail = Size::INF.select(pans.pan_mask(), inner_avail);
    let raw = drivers::measure_inside(pass, node, layout, inside_avail);

    // A child pulled out past its own size leaves an extent under zero, and there is nothing to
    // scroll over.
    let content = raw.size.max(Size::ZERO);
    pass.set_scroll_content(node, content);

    // A panned axis gives way whatever it shows, so it floors at zero, as its least content size is.
    ContentMeasure {
        size: content.select(pans.contributes_mask(), Size::ZERO),
        floor: Size::ZERO.select(pans.pan_mask(), raw.floor.max(Size::ZERO)),
        stable_from: Size::ZERO.select(pans.pan_mask(), raw.stable_from),
    }
}

/// The box the inside is placed in, of a viewport that shows `shown` of it: the content where that
/// is more, as it was measured with that room. WPF's `ScrollViewer` arranges its child so, in the
/// larger of the two.
#[inline(never)]
pub(super) fn inside(pass: &LayoutPass<'_>, node: NodeId, pans: ScrollAxes, shown: Size) -> Size {
    let content = pass.scroll_content(node);
    shown.max(content).select(pans.pan_mask(), shown)
}
