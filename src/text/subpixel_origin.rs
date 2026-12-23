//! [`SubpixelOrigin`]: a run's origin as its glyphs' raster keys bin it.

use cosmic_text::SubpixelBin;
use glam::{IVec2, Vec2};

/// A physical-px origin: integer part plus cosmic's packed subpixel bins.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SubpixelOrigin {
    pub(crate) pixel: IVec2,
    /// Bits 0-1: `y_bin`; bits 2-3: `x_bin`.
    pub(crate) bins: u8,
}

impl SubpixelOrigin {
    /// Splits `origin` with the binning `LayoutGlyph::physical` folds into each raster key, so the
    /// encoded-run identity cannot drift from cosmic's.
    pub(crate) fn of(origin: Vec2) -> Self {
        let (x, x_bin) = SubpixelBin::new(origin.x);
        let (y, y_bin) = SubpixelBin::new(origin.y);
        Self {
            pixel: IVec2::new(x, y),
            bins: ((x_bin as u8) << 2) | (y_bin as u8),
        }
    }
}
