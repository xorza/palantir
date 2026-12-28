//! What a checkbox wears.

use crate::primitives::math::domain;
use crate::theme::metrics::Metrics;
use crate::theme::palette::Palette;
use crate::theme::toggle::{ToggleGeometry, ToggleTheme};
use glam::Vec2;

/// Visuals for `Checkbox`: a toggle's looks and the tick over them.
#[derive(
    Clone,
    Debug,
    PartialEq,
    serde::Serialize,
    serde::Deserialize,
    palantir_derive::Lerp,
    palantir_derive::ThemeWalk,
)]
#[serde(deny_unknown_fields)]
pub struct CheckboxTheme {
    /// The box's looks, in both states, and the tick's color.
    pub toggle: ToggleTheme,
    /// Stroke width of the tick.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub check_width: f32,
    /// The tick's three points as fractions of [`ToggleTheme::box_size`].
    #[serde(deserialize_with = "crate::primitives::file::offset_points3")]
    pub check_points: [Vec2; 3],
}

impl CheckboxTheme {
    /// The stock recipe over `p` and `m`: a 16 px box, control-rounded.
    pub fn from_parts(p: &Palette, m: &Metrics) -> Self {
        Self {
            toggle: ToggleGeometry {
                corner: m.radius.control,
                box_size: 16.0,
            }
            .theme(p, m),
            check_width: m.stroke.line,
            check_points: [
                Vec2::new(3.5 / 16.0, 8.5 / 16.0),
                Vec2::new(7.0 / 16.0, 12.0 / 16.0),
                Vec2::new(12.5 / 16.0, 4.5 / 16.0),
            ],
        }
    }

    /// [`Self::check_points`] scaled to the [box's side](ToggleTheme::box_side), in box-local
    /// pixels.
    #[doc(hidden)]
    pub fn check_polyline(&self) -> [Vec2; 3] {
        let side = self.toggle.box_side();
        self.check_points.map(|p| p * side)
    }

    /// [`Self::check_width`], never negative.
    #[doc(hidden)]
    pub const fn check_stroke(&self) -> f32 {
        domain::length_at_least(self.check_width, 0.0)
    }
}
