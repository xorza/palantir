//! NaN screen for authoring inputs.
//!
//! A NaN reaching paint poisons bboxes, cull and damage, and the frame comes out missing rather
//! than broken. It is stopped where the inputs are still in hand, in every build: the shape
//! setters, `Recorder::add_shape` and `Widget::record` panic on one. Refused: a second check of
//! the lowered record, where a clamp has laundered some and a gradient is an index. Bulk inputs
//! (polyline points, mesh vertices) are covered by their `bbox` under the AABB NaN contract
//! ([`Aabb`](crate::primitives::geometry::rect::aabb::Aabb)).

use glam::Vec2;

/// Whether a coordinate of `v` is NaN, in a `const fn`, which glam's own `is_nan` is not.
#[inline]
pub(crate) const fn vec2_has_nan(v: Vec2) -> bool {
    v.x.is_nan() || v.y.is_nan()
}
