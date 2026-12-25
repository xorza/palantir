//! [`SubpixelOrigin`]: a run's origin as its glyphs land on it.

use crate::primitives::math::num::F32Px;
use cosmic_text::SubpixelBin;
use glam::{IVec2, Vec2};

/// A physical-px origin on the grid glyphs draw at: quarter pixels across, whole rows down.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SubpixelOrigin {
    /// The whole pixel `x_bin` counts from, and the row nearest the origin.
    pub(crate) pixel: IVec2,
    /// Quarter pixels past `pixel.x`, 0 to 3.
    pub(crate) x_bin: u8,
}

impl SubpixelOrigin {
    /// Splits x with the binning `LayoutGlyph::physical` folds into each raster key, so the
    /// encoded-run identity cannot drift from cosmic's.
    pub(crate) fn of(origin: Vec2) -> Self {
        let (x, x_bin) = SubpixelBin::new(origin.x);
        Self {
            pixel: IVec2::new(x, origin.y.fast_round() as i32),
            x_bin: x_bin as u8,
        }
    }
}
