//! Curve-pipeline wire constants and per-instance GPU data.

use crate::primitives::brush::fill_kind::FillKind;
use crate::primitives::color::rgba_f16::RgbaF16;
use crate::renderer::render_buffer::clip_chain::ClipChain;
use crate::renderer::render_buffer::curve_caps::CurveCaps;
use crate::renderer::render_buffer::curve_kind::CurveKind;
use crate::renderer::row_table::lut_row::LutRow;
use glam::Vec2;

/// Chord subdivisions per curve sub-instance; the composer and backend both derive from it.
pub(crate) const SEGMENTS_PER_INSTANCE: u32 = 16;

/// Per-curve-sub-instance GPU state. The shader evaluates the basis picked by `kind` at
/// `t = mix(t0, t1, segment / SEGMENTS_PER_INSTANCE)` and offsets by ±(width/2 + AA fringe).
/// Geometry and `width` are physical px.
///
/// Lanes by `kind`:
/// - [`CurveKind::CUBIC`]: `p0..p3` are the control points.
/// - [`CurveKind::ARC`]: `p0` = center, `p1.x` = radius, `p2 = (a0, a1)` start/end radians
///   (0 = +x, y-down).
/// - [`CurveKind::SEGMENT`]: `p0`/`p3` are the endpoints; `p1`/`p2` are the unit directions of the
///   segments before and after it, unread at an end `caps` names; `(t0, t1)` is its own unit
///   direction, as its range is always all of it. The two segments of a joint and its join hold the
///   same f32 directions, so the shader's tests of them partition the joint's pixels.
/// - `CurveKind::JOIN_*`: `p0` = joint, `p1`/`p2` the unit directions into it and out of it; one
///   billboard quad filling the wedge. `(t0, t1)` is unread.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct CurveInstance {
    pub(crate) p0: Vec2,
    pub(crate) p1: Vec2,
    pub(crate) p2: Vec2,
    pub(crate) p3: Vec2,
    /// `[t0, t1]`: the sub-range of the parent curve this instance covers, or a segment's
    /// direction.
    pub(crate) t0: f32,
    pub(crate) t1: f32,
    pub(crate) width: f32,
    /// Stroke color at `t = 0`; under a ramp it multiplies the LUT color.
    pub(crate) color0: RgbaF16,
    /// Stroke color at `t = 1`, lerped along `t`.
    pub(crate) color1: RgbaF16,
    /// The stroke's cap and which ends of this instance are the stroke's ends.
    pub(crate) caps: CurveCaps,
    /// [`FillKind::SOLID`] or [`FillKind::RAMP`]; `t` is already in [0, 1], so no spread.
    pub(crate) fill_kind: FillKind,
    /// Atlas row when `fill_kind` is a gradient, else ignored.
    pub(crate) fill_lut_row: LutRow,
    pub(crate) kind: CurveKind,
    pub(crate) clip: ClipChain,
}
