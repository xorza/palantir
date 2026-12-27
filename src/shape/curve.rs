//! [`CurveShape`]: a line or a Bézier, which a [`Stroke`] draws; every geometry lowers to one
//! stroke record of a Bézier.

use crate::primitives::geometry::cubic_bezier::CubicBezier;
use crate::primitives::geometry::fit::Fit;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::paint::stroke::Stroke;
use crate::shape::PaintedBy;
use crate::shape::draw::Draw;
use crate::shape::geometry::point_placement::PointPlacement;
use crate::shape::sealed;

/// A line or a Bézier, its points logical px from its rect's top-left: the owner's arranged rect
/// or [`Self::at`] a rect of its own, its points fit into it by [`Self::fit`]. A [`Stroke`] draws
/// it ([`Recorder::add_shape`](crate::widget::Recorder::add_shape)).
#[derive(Clone, Copy, Debug)]
#[must_use]
pub struct CurveShape {
    /// What the shape draws: a line and a quadratic are the cubic that traces them.
    pub(crate) bezier: CubicBezier,
    pub(crate) placement: PointPlacement,
}

impl CurveShape {
    pub(super) const fn new(bezier: CubicBezier) -> Self {
        Self {
            bezier,
            placement: PointPlacement::NATURAL,
        }
    }

    /// Lays out in `rect`, owner-relative, instead of the owner's arranged rect.
    ///
    /// # Panics
    ///
    /// Panics unless every component of `rect` is an [offset](crate::widget::domain::is_offset).
    #[track_caller]
    pub const fn at(mut self, rect: Rect) -> Self {
        rect.validate();
        self.placement.local_rect = Some(rect);
        self
    }

    /// Fit the points into the rect by `fit`; [`Fit::Natural`], as given, by default.
    pub const fn fit(mut self, fit: Fit) -> Self {
        self.placement.fit = fit;
        self
    }
}

impl PaintedBy<Stroke> for CurveShape {}

/// A line or a Bézier drawn with a [`Stroke`].
impl sealed::DrawWith<Stroke> for CurveShape {
    type Prepared = Stroke;

    fn prepare(paint: Stroke) -> Stroke {
        paint
    }

    #[track_caller]
    fn check(&self, stroke: &Stroke) {
        stroke.validate();
    }

    fn draw<'a>(&'a self, stroke: &'a Stroke) -> Draw<'a> {
        Draw::Curve {
            shape: self,
            stroke,
        }
    }
}
