//! The per-node sizing column every measure and arrange pass reads.

use crate::common::hash::word::Word;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::layout::sizing::SizeSpec;
use crate::scene::node::Node;
use crate::scene::node::node_flags::NodeFlags;
use crate::scene::node::packed_layout_meta::PackedLayoutMeta;
use std::hash;

#[doc(hidden)]
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct LayoutCore {
    pub(crate) size: SizeSpec,
    pub padding: Spacing,
    pub margin: Spacing,
    pub meta: PackedLayoutMeta,
}

// SAFETY: every field is plain data with no padding, as the size assertion below holds.
unsafe impl bytemuck::NoUninit for LayoutCore {}

const _: () = assert!(
    size_of::<LayoutCore>() == 2 * size_of::<u32>() + 2 * size_of::<Spacing>() + size_of::<u32>()
);

impl LayoutCore {
    pub(super) fn from_node(node: &Node) -> Self {
        let size = node.size.unwrap_or_default();
        let mode = node.mode.sized(size).resolved();
        Self {
            size,
            padding: node.padding.unwrap_or(Spacing::ZERO),
            margin: node.margin.unwrap_or(Spacing::ZERO),
            meta: PackedLayoutMeta::new(mode, node.align, node.visibility),
        }
    }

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

    /// Fold this column and the node's flags into one hash. A method, not `Hash`: the flags live
    /// in their own column, and folding them into the tail word saves a write per node.
    /// Destructured, so a new field fails to compile until it is hashed. The mode's tag is here,
    /// its payload is not: [`Tree`](crate::scene::tree::Tree)'s rollup hashes each payload in one
    /// exhaustive match, as a grid's and a placed widget's live in side tables.
    #[inline]
    pub(crate) fn hash_with_flags<H: hash::Hasher>(&self, flags: NodeFlags, h: &mut H) {
        let Self {
            size,
            padding,
            margin,
            meta,
        } = self;
        h.write_u64(size.as_u64());
        h.write_u64(padding.as_u64());
        h.write_u64(margin.as_u64());
        h.write_u64(
            Word::new()
                .u8(meta.metadata())
                .u8(meta.tag())
                .u32(flags.bits())
                .get(),
        );
    }
}
