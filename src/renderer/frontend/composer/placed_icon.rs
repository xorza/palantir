//! [`PlacedIcon`]: the raster an icon draws from and the whole pixels it lands on.

use crate::icons::icon_raster_key::IconRasterKey;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::icon_ref::IconRef;
use crate::primitives::math::num;
use glam::{IVec2, UVec2, Vec2};

/// An icon's raster and its quad, physical px, unturned.
#[derive(Clone, Copy, Debug)]
pub(super) struct PlacedIcon {
    pub(super) key: IconRasterKey,
    pub(super) origin: IVec2,
    pub(super) size: UVec2,
}

impl PlacedIcon {
    /// `icon` drawn into `rect`, which is not empty.
    pub(super) fn of(icon: IconRef, rect: Rect) -> Self {
        let box_px = Vec2::from(rect.size);
        let key = IconRasterKey::for_box(icon, box_px);
        let (origin, size) = if key.is_exact() {
            // Whole-pixel origin with the raster centered in its box; the `Nearest` atlas sampler
            // needs integer origins.
            let centered = rect.min + (box_px - key.size().as_vec2()) * 0.5;
            (num::fast_round(centered).as_ivec2(), key.size().as_uvec2())
        } else {
            // Above the exact band the raster is a nearby or capped rung; at its own size it
            // would stick out of or leave a gap in the box the cull and damage rects use. So
            // the quad is the box and the raster is resampled.
            let min = num::fast_round(rect.min);
            let max = num::fast_round(rect.max());
            let size = (max - min).max(Vec2::ONE);
            (min.as_ivec2(), size.as_uvec2())
        };
        Self { key, origin, size }
    }

    pub(super) fn rect(&self) -> Rect {
        let min = self.origin.as_vec2();
        Rect::from_min_max(min, min + self.size.as_vec2())
    }
}
