//! What lays out a node, its panned axes, alignment and visibility, packed into one `u32`.

use crate::primitives::layout::align::Align;
use crate::primitives::layout::node_layout::NodeLayout;
use crate::primitives::layout::scroll_axes::ScrollAxes;
use crate::primitives::layout::visibility::Visibility;

/// From the lowest bit: the [`NodeLayout`], the panned axes, the [`Align`] and the
/// [`Visibility`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, bytemuck::NoUninit)]
pub struct PackedLayoutMeta(u32);

impl PackedLayoutMeta {
    const LAYOUT_MASK: u32 = (1 << NodeLayout::BITS) - 1;
    const PANS_SHIFT: u32 = NodeLayout::BITS;
    const PANS_MASK: u32 = (1 << ScrollAxes::BITS) - 1;
    const ALIGN_SHIFT: u32 = Self::PANS_SHIFT + ScrollAxes::BITS;
    const ALIGN_MASK: u32 = 0b11_1111;
    const VIS_SHIFT: u32 = Self::ALIGN_SHIFT + 6;
    const VIS_MASK: u32 = 0b11;

    #[inline(always)]
    pub(crate) fn new(
        layout: NodeLayout,
        pans: ScrollAxes,
        align: Align,
        visibility: Visibility,
    ) -> Self {
        Self(
            layout.to_bits()
                | (u32::from(pans.to_bits()) << Self::PANS_SHIFT)
                | ((u32::from(align.raw()) & Self::ALIGN_MASK) << Self::ALIGN_SHIFT)
                | ((visibility as u32) << Self::VIS_SHIFT),
        )
    }

    #[inline(always)]
    pub const fn align(self) -> Align {
        Align::from_raw(((self.0 >> Self::ALIGN_SHIFT) & Self::ALIGN_MASK) as u8)
    }

    #[inline(always)]
    pub(crate) const fn layout(self) -> NodeLayout {
        NodeLayout::from_bits(self.0 & Self::LAYOUT_MASK)
    }

    /// The axes this node pans, as a viewport over its inside.
    #[inline(always)]
    pub(crate) const fn pans(self) -> ScrollAxes {
        ScrollAxes::from_bits(((self.0 >> Self::PANS_SHIFT) & Self::PANS_MASK) as u8)
    }

    /// Whether [`Self::layout`] is [`NodeLayout::Leaf`], as the passes ask it of every node.
    #[inline(always)]
    pub(crate) const fn is_leaf(self) -> bool {
        self.0 & Self::LAYOUT_MASK == NodeLayout::LEAF
    }

    /// All but which layout a [`NodeLayout::Stored`] is, as its id is the index of one frame.
    #[inline(always)]
    pub(super) const fn without_id(self) -> u32 {
        let id = match self.layout() {
            NodeLayout::Leaf | NodeLayout::Layers(_) => 0,
            NodeLayout::Stored(id) => id.idx() as u32,
        };
        self.0 - id
    }

    /// Matched, not transmuted: the two-bit field admits a `3` that is no `Visibility`
    /// discriminant, and the `const _` below only pins that the widest valid variant fits.
    /// `NodeFlags::clip_mode` unpacks its own two-bit enum the same way.
    #[inline(always)]
    pub(crate) fn visibility(self) -> Visibility {
        match (self.0 >> Self::VIS_SHIFT) & Self::VIS_MASK {
            0 => Visibility::Visible,
            1 => Visibility::Hidden,
            2 => Visibility::Collapsed,
            _ => unreachable!("packed visibility bits are invalid"),
        }
    }

    #[inline(always)]
    pub(crate) const fn with_visibility(mut self, visibility: Visibility) -> Self {
        let cleared = self.0 & !(Self::VIS_MASK << Self::VIS_SHIFT);
        self.0 = cleared | ((visibility as u32) << Self::VIS_SHIFT);
        self
    }
}

const _: () = {
    assert!(
        (Visibility::Collapsed as u32) <= PackedLayoutMeta::VIS_MASK,
        "Visibility discriminant exceeds 2 bits",
    );
    assert!(
        PackedLayoutMeta::VIS_SHIFT + 2 == u32::BITS,
        "the fields fill the word"
    );
};

#[cfg(test)]
mod tests {
    use crate::primitives::layout::align::{Align, HAlign, VAlign};
    use crate::primitives::layout::node_layout::{LayoutId, NodeLayout};
    use crate::primitives::layout::packed_layout_meta::PackedLayoutMeta;
    use crate::primitives::layout::scroll_axes::ScrollAxes;
    use crate::primitives::layout::sizing::{SizeSpec, Sizing};
    use crate::primitives::layout::visibility::Visibility;

    /// Every layout, the last id included, packs and unpacks beside each pan, alignment and
    /// visibility it shares the word with. What is left without the id tells a stored layout from
    /// the other two and each from its neighbors, but no id from another.
    #[test]
    fn every_field_round_trips_beside_the_others() {
        let first = NodeLayout::Stored(LayoutId::from_idx(0));
        let last = NodeLayout::Stored(LayoutId::from_idx(LayoutId::COUNT_MAX - 1));
        let layouts = [
            NodeLayout::Leaf,
            NodeLayout::Layers(Align::default()),
            NodeLayout::Layers(Align::STRETCH),
            first,
            last,
        ];
        let fitted = ScrollAxes::BOTH.fit_content(SizeSpec::new(Sizing::HUG, Sizing::FILL));
        let pans = [
            ScrollAxes::NONE,
            ScrollAxes::VERTICAL,
            ScrollAxes::HORIZONTAL,
            fitted,
        ];
        let looks = [
            (Align::new(HAlign::Auto, VAlign::Auto), Visibility::Visible),
            (Align::new(HAlign::Left, VAlign::Center), Visibility::Hidden),
            (
                Align::new(HAlign::Right, VAlign::Bottom),
                Visibility::Collapsed,
            ),
        ];
        let mut without_ids = Vec::new();
        for layout in layouts {
            for pan in pans {
                for (align, visibility) in looks {
                    let packed = PackedLayoutMeta::new(layout, pan, align, visibility);
                    assert_eq!(packed.layout(), layout);
                    assert_eq!(packed.is_leaf(), layout == NodeLayout::Leaf);
                    assert_eq!(packed.pans(), pan, "{layout:?}");
                    assert_eq!(packed.align(), align, "{layout:?}");
                    assert_eq!(packed.visibility(), visibility, "{layout:?}");
                    for (_, other) in looks {
                        assert_eq!(
                            packed.with_visibility(other).0,
                            PackedLayoutMeta::new(layout, pan, align, other).0,
                            "{layout:?} {visibility:?} to {other:?}"
                        );
                    }
                    if layout == last {
                        let first = PackedLayoutMeta::new(first, pan, align, visibility);
                        assert_eq!(packed.without_id(), first.without_id());
                    } else {
                        without_ids.push(packed.without_id());
                    }
                }
            }
        }
        let count = without_ids.len();
        without_ids.sort_unstable();
        without_ids.dedup();
        assert_eq!((count, without_ids.len()), (48, 48));
    }
}
