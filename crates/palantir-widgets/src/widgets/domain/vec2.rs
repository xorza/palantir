//! Per-axis twins of the [`domain`](super) rules for two-axis widgets.

use crate::widgets::domain::{self, OFFSET_RULE};
use glam::Vec2;
use palantir_core::widget::domain::{band_fraction as share_along, is_offset};

/// [`band_fraction`](share_along) per axis.
#[inline]
pub(crate) const fn band_fraction(pos: Vec2, extent: Vec2, band: Vec2) -> Vec2 {
    Vec2::new(
        share_along(pos.x, extent.x, band.x),
        share_along(pos.y, extent.y, band.y),
    )
}

/// [`domain::fraction_or`] per axis.
#[inline]
#[track_caller]
pub(crate) const fn fraction_or(v: Vec2, fallback: Vec2) -> Vec2 {
    Vec2::new(
        domain::fraction_or(v.x, fallback.x),
        domain::fraction_or(v.y, fallback.y),
    )
}

/// `v`, whose axes must both be *offsets*.
#[inline]
#[track_caller]
pub(crate) const fn offset(v: Vec2) -> Vec2 {
    assert!(is_offset(v.x) && is_offset(v.y), "{}", OFFSET_RULE);
    v
}
