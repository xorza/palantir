//! What lays out the inside of a node.

/// How a node sizes itself from its inside and puts its children. Core runs the two it needs for
/// itself, and any other by what a widget gave it, of which it knows nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeLayout {
    /// By the text it draws; children it has take no part.
    Leaf,
    /// Each child over the one before.
    Layers,
    /// By a [`Layout`](crate::widget::Layout) the tree keeps.
    Stored(LayoutId),
}

/// An index into [`StoredLayouts`](crate::scene::tree::stored_layouts::StoredLayouts), below
/// [`Self::COUNT_MAX`].
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutId(u32);

impl LayoutId {
    /// How many a plane holds: what the bits a node has for its layout leave beside the other two.
    pub(crate) const COUNT_MAX: usize = (1 << NodeLayout::BITS) - 2;

    /// # Panics
    ///
    /// Panics unless `idx` is below [`Self::COUNT_MAX`], at the caller's site.
    #[inline]
    #[track_caller]
    pub(crate) fn from_idx(idx: usize) -> Self {
        assert!(
            idx < Self::COUNT_MAX,
            "a layer holds at most {} widgets with a layout",
            Self::COUNT_MAX
        );
        Self(idx as u32)
    }

    #[inline]
    pub(crate) const fn idx(self) -> usize {
        self.0 as usize
    }
}

impl NodeLayout {
    /// The width of [`Self::to_bits`].
    pub(super) const BITS: u32 = 20;

    pub(super) const LEAF: u32 = 0;
    const LAYERS: u32 = 1;
    const STORED: u32 = 2;

    #[inline(always)]
    pub(super) const fn to_bits(self) -> u32 {
        match self {
            Self::Leaf => Self::LEAF,
            Self::Layers => Self::LAYERS,
            Self::Stored(LayoutId(idx)) => Self::STORED + idx,
        }
    }

    #[inline(always)]
    pub(super) const fn from_bits(bits: u32) -> Self {
        match bits {
            Self::LEAF => Self::Leaf,
            Self::LAYERS => Self::Layers,
            stored => Self::Stored(LayoutId(stored - Self::STORED)),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::internals::panic_probe;
    use crate::primitives::layout::node_layout::LayoutId;

    /// 20 bits hold 1 048 576 values, of which two are the leaf and the layers.
    #[test]
    fn a_layout_id_stops_at_its_ceiling() {
        assert_eq!(LayoutId::from_idx(1_048_573).idx(), 1_048_573);
        panic_probe::assert_panics_with("a layer holds at most 1048574 widgets", || {
            LayoutId::from_idx(1_048_574)
        });
    }
}
