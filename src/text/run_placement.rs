//! [`RunPlacement`]: where a text run lands on the target.

use crate::primitives::geometry::urect::URect;
use glam::Vec2;

#[derive(Clone, Copy, Debug)]
pub(crate) struct RunPlacement {
    /// Top-left of the run's box; its fractional part feeds subpixel binning.
    pub(crate) origin: Vec2,
    pub(crate) scale: f32,
    /// Whole-line y-cull bounds, `None` when the caller clips with its own scissor.
    pub(crate) bounds: Option<URect>,
}
