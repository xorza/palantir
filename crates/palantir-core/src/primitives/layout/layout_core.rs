//! The per-node sizing column every measure and arrange pass reads.

use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::layout::packed_layout_meta::PackedLayoutMeta;
use crate::primitives::layout::sizing::SizeSpec;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::NoUninit)]
pub struct LayoutCore {
    pub(crate) size: SizeSpec,
    pub padding: Spacing,
    pub margin: Spacing,
    pub meta: PackedLayoutMeta,
}

impl LayoutCore {
    /// The box this node's content lives in: `rect` less padding, in `rect`'s space.
    ///
    /// **Four passes must agree**: arrange places children in it, container-text wraps to its
    /// width, cascade clips shapes and descendant damage to it, and the encoder pushes it as the
    /// clip mask. `Tree::open_node` already folds a chrome border into `padding`.
    #[inline]
    pub fn inner_rect(&self, rect: Rect) -> Rect {
        rect.deflated_by(self.padding)
    }

    /// The least margin-inclusive extent this node is offered: none, or the negative margin that
    /// pulls it out, at which its own box is empty.
    #[inline]
    pub(crate) fn least_offer(&self) -> Size {
        self.margin.sums().min(Size::ZERO)
    }
}
