//! [`Stroke`]: what a line, a curve, an arc or a polyline is drawn with.

use crate::primitives::brush::gradient::color_ramp::ColorRamp;
use crate::primitives::color::RgbaF32;
use crate::primitives::math::domain;
use crate::primitives::math::nan::NanCheck;
use crate::primitives::paint::line_style::{Dash, LineCap, LineJoin};

/// A line's paint: its color, multiplied along the path by a ramp where it has one; its width,
/// centered on the path; how it ends; how a polyline turns; and the dashes it breaks into, as
/// SVG's `stroke` and Skia's stroke paint hold them. A line, a curve, an arc, a circle and a
/// polyline take it ([`Recorder::add_shape`](crate::widget::Recorder::add_shape)); a box's edge is a
/// [`Border`](crate::Border).
///
/// Plain data, checked where it enters a shape: the width a
/// [length](crate::widget::domain::is_length) and the color a
/// [color](crate::widget::domain::is_color). A polyline's colors per point or per segment are its
/// vertices', set on the geometry, and it draws no ramp and no dash.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
#[must_use]
pub struct Stroke {
    /// The color.
    pub color: RgbaF32,
    /// The width in logical px, centered on the path.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub width: f32,
    /// A ramp along the path, `t` from its start to its end, which multiplies the color; `None`
    /// for none. A polyline draws none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ramp: Option<ColorRamp>,
    /// How each end looks.
    #[serde(default)]
    pub cap: LineCap,
    /// How a polyline turns at each interior point; a curve has no joint.
    #[serde(default)]
    pub join: LineJoin,
    /// The dash pattern the line breaks into; `None` for a whole line. A polyline draws none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dash: Option<Dash>,
}

impl Stroke {
    /// A stroke of `color` and `width`, butt-capped and mitered, with no ramp and no dash.
    pub const fn new(color: RgbaF32, width: f32) -> Self {
        Self {
            color,
            width,
            ramp: None,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            dash: None,
        }
    }

    /// This stroke with its color multiplied along the path by `ramp`.
    pub const fn with_ramp(mut self, ramp: ColorRamp) -> Self {
        self.ramp = Some(ramp);
        self
    }

    /// This stroke with its ends `cap`.
    pub const fn with_cap(mut self, cap: LineCap) -> Self {
        self.cap = cap;
        self
    }

    /// This stroke with its turns `join`.
    pub const fn with_join(mut self, join: LineJoin) -> Self {
        self.join = join;
        self
    }

    /// This stroke broken into `dash`.
    pub const fn with_dash(mut self, dash: Dash) -> Self {
        self.dash = Some(dash);
        self
    }

    /// True when this stroke paints nothing: an invisible width or color, or a ramp of nothing.
    pub const fn is_noop(&self) -> bool {
        domain::is_invisible(self.width)
            || self.color.is_noop()
            || match &self.ramp {
                Some(ramp) => ramp.is_noop(),
                None => false,
            }
    }

    /// Panics unless the width is a [length](domain::length), the color a
    /// [color](crate::widget::domain::is_color), and a dash's two lengths lengths.
    #[inline]
    #[track_caller]
    pub(crate) const fn validate(&self) {
        domain::length(self.width);
        self.color.validate();
        if let Some(dash) = self.dash {
            dash.validate();
        }
    }
}

impl NanCheck for Stroke {
    fn has_nan(&self) -> bool {
        self.width.is_nan() || self.color.has_nan() || self.dash.has_nan()
    }
}
