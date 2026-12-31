//! [`NodeSettings`]: what a node was set to, as layout reads it.

use crate::common::content_hash::ContentHash;
use crate::common::hash::word::Word;
use crate::primitives::layout::bounds_extras::BoundsExtras;
use crate::primitives::layout::layout_child::LayoutChild;
use crate::primitives::layout::layout_core::LayoutCore;
use crate::primitives::math::float_hash::FloatHash as _;
use std::hash::{Hash as _, Hasher};

/// The two halves the settings of a node are kept in.
#[derive(Clone, Copy, Debug)]
pub(crate) struct NodeSettings<'a> {
    pub(crate) core: &'a LayoutCore,
    pub(crate) bounds: &'a BoundsExtras,
}

impl NodeSettings<'_> {
    /// As a child, for the layout of its parent.
    #[inline]
    pub(crate) const fn child(self) -> LayoutChild {
        let Self { core, bounds } = self;
        LayoutChild {
            size: core.size,
            max_size: bounds.max_size,
            margin: core.margin,
            align: core.meta.align(),
        }
    }

    /// Feeds all that measure and arrange read, and the hash of the `child_data` its parent gave
    /// it. Destructured, so a new field fails to compile until it is hashed or named as left out.
    ///
    /// Bounds that layout reads as defaults hash as none, so a node that gains a row of them for
    /// its Tab key keeps its ancestors' measure. Which layout a node's stored one is stays out: its
    /// id is an index of one frame, so [`Tree`](crate::scene::tree::Tree)'s rollup hashes the
    /// layout itself.
    #[inline]
    pub(crate) fn hash_layout<H: Hasher>(self, child_data: Option<ContentHash>, h: &mut H) {
        let Self { core, bounds } = self;
        let LayoutCore {
            size,
            padding,
            margin,
            meta,
        } = core;
        let BoundsExtras {
            min_size,
            max_size,
            tab_idx: _,
        } = bounds;
        let bounded = !bounds.is_layout_default();
        h.write_u64(size.as_u64());
        h.write_u64(padding.as_u64());
        h.write_u64(margin.as_u64());
        // The word says which optional payloads follow, so no stream reads as another's.
        h.write_u64(
            Word::new()
                .u32(meta.without_id())
                .bit(bounded)
                .bit(child_data.is_some())
                .get(),
        );
        if bounded {
            // Under visual canonicalization, so a sub-`EPS` bound hashes as zero.
            min_size.hash_visual(h);
            max_size.hash_visual(h);
        }
        if let Some(data) = child_data {
            data.hash(h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::hash::Hasher;
    use crate::primitives::geometry::size::Size;
    use crate::primitives::geometry::spacing::Spacing;
    use crate::primitives::layout::align::Align;
    use crate::primitives::layout::node_layout::NodeLayout;
    use crate::primitives::layout::packed_layout_meta::PackedLayoutMeta;
    use crate::primitives::layout::scroll_axes::ScrollAxes;
    use crate::primitives::layout::sizing::SizeSpec;
    use crate::primitives::layout::visibility::Visibility;

    /// Only what layout reads tells two nodes apart: each bound and the data of the parent do, a
    /// Tab key does not.
    #[test]
    fn the_layout_hash_takes_what_layout_reads() {
        let core = LayoutCore {
            size: SizeSpec::default(),
            padding: Spacing::ZERO,
            margin: Spacing::ZERO,
            meta: PackedLayoutMeta::new(
                NodeLayout::Leaf,
                ScrollAxes::NONE,
                Align::default(),
                Visibility::Visible,
            ),
        };
        let hash = |bounds: BoundsExtras, child_data| {
            let settings = NodeSettings {
                core: &core,
                bounds: &bounds,
            };
            let mut hasher = Hasher::new();
            settings.hash_layout(child_data, &mut hasher);
            ContentHash::finish(&hasher)
        };
        let plain = BoundsExtras::DEFAULT;
        let floored = BoundsExtras {
            min_size: Size::new(1.0, 0.0),
            ..plain
        };
        let capped = BoundsExtras {
            max_size: Size::new(1.0, f32::INFINITY),
            ..plain
        };
        let data = |value: u32| Some(ContentHash::of(value));

        let tabbed = BoundsExtras {
            tab_idx: 1,
            ..plain
        };
        assert_eq!(hash(tabbed, None), hash(plain, None));
        let told_apart = [
            hash(plain, None),
            hash(floored, None),
            hash(capped, None),
            hash(plain, data(1)),
            hash(plain, data(2)),
            hash(floored, data(1)),
        ];
        for (i, a) in told_apart.iter().enumerate() {
            for b in &told_apart[..i] {
                assert_ne!(a, b);
            }
        }
    }
}
