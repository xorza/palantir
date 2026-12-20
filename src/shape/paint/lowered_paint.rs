//! [`LoweredPaint`]: a box's paint as its record keeps it.

use crate::common::hash::Hasher;
use crate::common::hash::word::Word;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::shape::geometry::closed_geometry::ClosedGeometry;
use crate::shape::paint::lowered_border::LoweredBorder;
use crate::shape::paint::lowered_brush::{BrushHash, LoweredBrush};
use crate::shape::paint::lowered_material::LoweredMaterial;
use crate::shape::paint::lowered_shadow::LoweredShadow;
use std::hash::Hasher as _;

/// A [`Paint`](crate::Paint) lowered for a box, a node's, a rect's or a circle's: its fill
/// interned, its border at its inset, its shadow, and a shape's material.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LoweredPaint {
    pub(crate) fill: LoweredBrush,
    pub(crate) border: LoweredBorder,
    pub(crate) shadow: LoweredShadow,
    pub(crate) material: Option<LoweredMaterial>,
}

impl LoweredPaint {
    /// Folds the paint into `h`, its fields under 64 bits in one leading word with whether a
    /// material follows, so a box's paint costs five writes before its material. Destructured, so
    /// a new field fails to compile until it is hashed. A brush gives its content hash, never its
    /// frame-local id.
    pub(crate) fn hash_into(&self, h: &mut Hasher) {
        let Self {
            fill,
            border:
                LoweredBorder {
                    width,
                    color: border_color,
                },
            shadow:
                LoweredShadow {
                    color: shadow_color,
                    geometry_f16,
                    inset_flag,
                },
            material,
        } = self;
        let BrushHash { tag, payload } = fill.hash_parts();
        h.write_u64(
            Word::new()
                .u8(tag)
                .u32(width.to_bits())
                .u16(*inset_flag)
                .bit(material.is_some())
                .get(),
        );
        h.write_u64(payload);
        h.write_u64(border_color.as_u64());
        h.write_u64(shadow_color.as_u64());
        h.write_u64(geometry_f16.as_u64());
        if let Some(material) = material {
            material.hash_into(h);
        }
    }

    /// The owner-local rect this paints over `geometry` in an owner of `owner_size`: the shape's
    /// covering rect, grown by its shadow.
    pub(crate) fn bbox_local(&self, geometry: ClosedGeometry, owner_size: Size) -> Rect {
        let rect = geometry.local_bounds(owner_size);
        if self.shadow.is_noop() {
            rect
        } else {
            rect.union(self.shadow.paint_rect(rect))
        }
    }
}
