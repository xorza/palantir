//! [`FrameLayout`]: what the layout of a frame gives the passes after it.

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
pub struct FrameLayout {
    /// Private: `Index<Plane>` is the one way to a plane's columns.
    planes: PerPlane<PlaneLayout>,
}

impl FrameLayout {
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

impl Index<Plane> for FrameLayout {
    type Output = PlaneLayout;
    #[inline]
    fn index(&self, plane: Plane) -> &PlaneLayout {
        &self.planes[plane]
    }
}

impl IndexMut<Plane> for FrameLayout {
    #[inline]
    fn index_mut(&mut self, plane: Plane) -> &mut PlaneLayout {
        &mut self.planes[plane]
    }
}
