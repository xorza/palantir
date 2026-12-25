//! What a radio option's pip wears.

use crate::theme::metrics::Metrics;
use crate::theme::palette::Palette;
use crate::theme::toggle::{ToggleGeometry, ToggleTheme};

/// Visuals for the pips of [`crate::RadioGroup`]: a toggle's looks and the dot over them.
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
pub struct RadioTheme {
    /// The pip's looks, in both states, and the dot's color. The pip is always round.
    pub toggle: ToggleTheme,
    /// The gap between the dot and the pip's edge: the dot's side is
    /// `box_size - 2 * dot_inset`.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub dot_inset: f32,
}

impl RadioTheme {
    /// The stock recipe over `p` and `m`: a 16 px pip.
    pub fn from_parts(p: &Palette, m: &Metrics) -> Self {
        Self {
            toggle: ToggleGeometry {
                corner: 8.0,
                box_size: 16.0,
            }
            .theme(p, m),
            dot_inset: 4.0,
        }
    }
}
