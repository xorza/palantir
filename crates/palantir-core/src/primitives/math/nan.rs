//! NaN screen for authoring inputs.
//!
//! A NaN reaching paint poisons bboxes, cull and damage, and the frame comes out missing rather
//! than broken. Each type's `has_nan`, which reads every scalar the type holds, stops it where the
//! inputs are still in hand:
//!
//! - **Shapes.** `Recorder::add_shape` and the shape setters panic on a NaN; `Tree::push_shape`
//!   debug-asserts none got past.
//! - **Paints.** `RecordStore::lower_paint`, which every box and chrome lowers through,
//!   debug-asserts the `Paint` it receives holds none.
//!
//! Each is `O(1)`, so the setter checks run in release too. Bulk inputs (polyline points, mesh
//! vertices) are covered by their `bbox` under the AABB NaN contract
//! ([`Aabb`](crate::primitives::geometry::rect::aabb::Aabb)).

use glam::Vec2;

/// Whether a coordinate of `v` is NaN, in a `const fn`, which glam's own `is_nan` is not.
#[inline]
pub(crate) const fn vec2_has_nan(v: Vec2) -> bool {
    v.x.is_nan() || v.y.is_nan()
}
