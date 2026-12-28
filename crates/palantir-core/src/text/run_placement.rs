//! [`RunPlacement`]: where a text run lands on the target.

use crate::primitives::geometry::urect::URect;
use glam::Vec2;

#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct RunPlacement {
    /// Top-left of the run's box; its fractional part feeds subpixel binning.
    pub origin: Vec2,
    pub scale: f32,
    /// Whole-line y-cull bounds, `None` when the caller clips with its own scissor.
    pub bounds: Option<URect>,
}
