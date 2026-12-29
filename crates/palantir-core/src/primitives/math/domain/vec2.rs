//! Per-axis twins of the [`domain`](super) rules for two-axis widgets.

use crate::primitives::math::domain;
use glam::Vec2;

/// True if `a` and `b` are within [`EPS`](domain::EPS) by Euclidean distance; for coincident
/// points (degenerate stroke endpoints, zero-length segments).
#[inline]
pub(crate) const fn approx_eq(a: Vec2, b: Vec2) -> bool {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    dx * dx + dy * dy <= domain::EPS * domain::EPS
}

#[inline]
pub(crate) const fn is_offset(v: Vec2) -> bool {
    domain::is_offset(v.x) && domain::is_offset(v.y)
}

/// `v`, whose axes must both be *offsets*.
#[inline]
#[track_caller]
pub const fn offset(v: Vec2) -> Vec2 {
    assert!(is_offset(v), "{}", domain::OFFSET_RULE);
    v
}

#[inline]
pub(crate) const fn is_lane(v: Vec2) -> bool {
    domain::is_lane(v.x) && domain::is_lane(v.y)
}

#[inline]
pub(crate) const fn is_file_length(v: Vec2) -> bool {
    domain::is_file_length(v.x) && domain::is_file_length(v.y)
}

#[inline]
pub(crate) const fn is_file_offset(v: Vec2) -> bool {
    domain::is_file_offset(v.x) && domain::is_file_offset(v.y)
}
