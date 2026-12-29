//! Layout: the measure and arrange passes over a recorded forest, and the per-plane rect tables they
//! produce. [`LayoutEngine`](engine::LayoutEngine) owns the scratch, text system and measure cache; the
//! finalized [`Layout`] is threaded out to cascade, encoder, hit testing and scroll refresh. Each
//! container kind is a module of [`drivers`], reached by a match over its mode.
//!
//! # Decisions
//!
//! - **A subtree's rects follow from its node.** Every rect and shaped run in a node's subtree is a
//!   function of the subtree's authoring (its `subtree_hash`), the node's own arranged rect, the
//!   class of the offer it was measured at
//!   ([`OfferClass`](crate::primitives::layout::offer::OfferClass)), and what its driver read from
//!   outside the subtree ([`drivers::outside_input`]).
//!   [`CascadeInputHash`](crate::cascade::cascade_input_hash::CascadeInputHash) folds in the rect
//!   and the last, and the class stands beside it, so the incremental cascade and the damage walk
//!   both skip a subtree whose hash, class and cascade input held, and read no rect inside it. The
//!   oracle (`ui::tests::oracle`) checks the retained cascade against a full rebuild after every
//!   frame. Refused: a skip only while every rect of the plane held, which a move anywhere in the
//!   plane turned off; the raw offer in the place of its class, which walks every subtree on each
//!   step of a resize; a hash of each subtree's rects, a second pass over all nodes.
//! - **A container offers each child the width it knows**, a wrap row its own and a grid's Fill
//!   column its share of a finite offer, so text in them wraps or takes its ellipsis, as WPF's
//!   `WrapPanel` measures each child with the panel's constraint
//!   ([source](https://github.com/dotnet/wpf/blob/main/src/Microsoft.DotNet.Wpf/src/PresentationFramework/System/Windows/Controls/WrapPanel.cs)).
//!   Refused: an endless offer where the final width may be smaller, with which text overflows in a
//!   grid that a stack would wrap.
//! - **A widget places its children by a named fn over plain bytes**
//!   ([`Widget::placed`](crate::widget_core::widget::Widget::placed)), once sizes are known, and a
//!   scroll's bars are one such widget. It is the arrange half of a custom panel; iced and Masonry
//!   have the whole of it
//!   ([iced](https://github.com/iced-rs/iced/blob/master/core/src/widget.rs),
//!   [Masonry](https://github.com/linebender/xilem/blob/main/masonry_core/src/core/widget.rs)). The
//!   props are `Pod`, as an effect's parameters are, so they hash and compare with no trait of ours.
//!   Refused: bars placed at record by
//!   [`Recorder::tracked`](crate::ui::recorder::Recorder::tracked), which records a scroll twice in
//!   the frame it mounts and in each that resizes it; a layout mode for bars alone; `Hash` for the
//!   props, which `f32` lacks.
//! - **A cut label is as wide as its glyphs**, and its offer's class tells one cut from another.
//!   Refused: a label as wide as the offer it was cut to, which moves what follows it by up to a
//!   glyph and a marker.

mod axis_align_pair;
mod axis_share;
mod axis_slot;
pub(crate) mod cache;
pub(crate) mod counters;
mod depth_scratch;
pub(crate) mod drivers;
pub(crate) mod engine;
mod fill_item;
mod hug_item;
pub(crate) mod intrinsic;
mod justify_offsets;
mod layout_scratch;
pub(crate) mod measure_cols;
mod measured;
mod pass;
mod placed_child;
mod plane_input;
pub(crate) mod plane_layout;
pub(crate) mod text;

use std::ops::{Index, IndexMut};

use crate::layout::plane_layout::PlaneLayout;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::scene::endpoint::Endpoint;
use crate::scene::forest::Forest;
use crate::scene::per_plane::PerPlane;
use crate::scene::plane::Plane;

/// Per-frame layout output across all planes, indexed by `Plane` (see `PerPlane`); filled in place.
#[derive(Debug, Default)]
pub struct Layout {
    /// Private: `Index<Plane>` is the one way to a plane's columns.
    planes: PerPlane<PlaneLayout>,
}

impl Layout {
    /// Grow to a slot for every plane `forest` records into.
    pub(crate) fn cover(&mut self, forest: &Forest) {
        self.planes.cover(&forest.trees);
    }

    /// Measured content extent of the scroll viewport at `endpoint`, `ZERO` for non-`LayoutMode::Scroll` nodes.
    ///
    /// Takes an [`Endpoint`] ([`Cascade::endpoint`](crate::cascade::Cascade::endpoint)) to bridge the id-keyed and node-keyed tables.
    #[inline]
    pub(crate) fn scroll_content(&self, endpoint: Endpoint) -> Size {
        self.planes[endpoint.plane].scroll_content[endpoint.node.idx()]
    }

    /// The least extent the content of the node at `endpoint` leaves it on each axis; see
    /// [`PlaneLayout::content_floors`].
    #[inline]
    pub(crate) fn content_floor(&self, endpoint: Endpoint) -> Size {
        self.planes[endpoint.plane].content_floors[endpoint.node.idx()]
    }

    /// The node's arranged rect: pre-transform, unclipped, world coords; the single home of arranged rects.
    #[inline]
    pub(crate) fn arranged_rect(&self, endpoint: Endpoint) -> Rect {
        self.planes[endpoint.plane].rect[endpoint.node.idx()]
    }
}

impl Index<Plane> for Layout {
    type Output = PlaneLayout;
    #[inline]
    fn index(&self, plane: Plane) -> &PlaneLayout {
        &self.planes[plane]
    }
}

impl IndexMut<Plane> for Layout {
    #[inline]
    fn index_mut(&mut self, plane: Plane) -> &mut PlaneLayout {
        &mut self.planes[plane]
    }
}

#[cfg(test)]
mod tests;
