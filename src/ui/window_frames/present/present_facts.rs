//! How a frame reaches its target, worked out from plain facts with no device.

use crate::damage::Damage;
use crate::gpu::frame::submission::Route;
use crate::renderer::render_plan::RenderPlan;
use crate::ui::window_frames::present::present_strategy::PresentStrategy;
use glam::UVec2;

/// The density at which [`promote_share`] reads one half, in rows that draw on the surface per
/// million physical pixels.
pub(crate) const PROMOTE_HALF_ROWS_PER_MPX: f32 = 400.0;

/// What all of the surface under backdrop footprints counts for in [`promote_share`]'s density, in
/// the same rows per million physical pixels.
pub(crate) const PROMOTE_BACKDROP_ROWS_PER_MPX: f32 = 300.0;

/// A scene's rows per million physical pixels.
pub(crate) fn rows_per_mpx(row_count: usize, physical: UVec2) -> f32 {
    row_count as f32 / (physical.x as f32 * physical.y as f32 / 1e6)
}

/// The share of the surface a damage may cover before a whole repaint is cheaper, at a density
/// that reads one half at `half_rows_per_mpx`.
pub(crate) fn density_share(rows_per_mpx: f32, half_rows_per_mpx: f32) -> f32 {
    rows_per_mpx / (rows_per_mpx + half_rows_per_mpx)
}

/// The share of the surface a damage may cover before [`PresentStrategy::DirectAdaptive`] paints a
/// whole frame direct: `d / (d + 400)` of the density `d`, the rows that draw on the surface per
/// million physical pixels, and 300 for all of the surface under backdrop footprints.
///
/// A partial frame pays a copy of the whole surface, and saves the rows and pixels outside its
/// damage and the captures of the backdrops it leaves, so a denser scene makes more damage worth a
/// partial frame. Both sides scale with the surface, which leaves the density. The numbers are in
/// `.notes/PERF.md`.
///
/// Refused: one share, whose best value ran from 0.1 on a plain screen to 0.7 on a dense one; the
/// bounds as the measure, on a tiler too, whose partial frame moves them; a lower share on a stale
/// backbuffer, and a first whole frame through the backbuffer, which helped one GPU and cost
/// another.
pub(super) fn promote_share(row_count: usize, backdrop_share: f32, physical: UVec2) -> f32 {
    density_share(
        rows_per_mpx(row_count, physical) + PROMOTE_BACKDROP_ROWS_PER_MPX * backdrop_share,
        PROMOTE_HALF_ROWS_PER_MPX,
    )
}

/// How a frame that paints reaches its target, with the plan its draw list is built for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PaintPath {
    pub(crate) route: Route,
    pub(crate) plan: RenderPlan,
}

impl PaintPath {
    pub(super) const fn direct(plan: RenderPlan) -> Self {
        Self {
            route: Route::Direct,
            plan,
        }
    }

    pub(super) const fn through_backbuffer(plan: RenderPlan) -> Self {
        Self {
            route: Route::ViaBackbuffer,
            plan,
        }
    }
}

/// The whole path a refused partial frame takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Escalation {
    ByStrategy,
    /// Through the backbuffer: a target that cannot keep its pixels paints there, and a whole frame
    /// leaves the backbuffer ready for the partial frames after it.
    ThroughBackbuffer,
}

/// What [`Self::path`] reads beside the plan, fixed for the frame.
#[derive(Clone, Copy, Debug)]
pub(super) struct PresentFacts {
    pub(super) strategy: PresentStrategy,
    /// The frame takes a screenshot, which reads the backbuffer, so it paints all of it there
    /// whatever its damage or the strategy.
    pub(super) capturing: bool,
    pub(super) backbuffer_fresh: bool,
}

impl PresentFacts {
    /// How the frame `plan` paints reaches its target. `promote_share` answers [`promote_share`]
    /// of the scene; it walks the paint rows, so only the choice that weighs it asks.
    pub(super) fn path(self, plan: RenderPlan, promote_share: impl FnOnce() -> f32) -> PaintPath {
        let damage = match plan.damage {
            Damage::Partial(damage) if !self.capturing => damage,
            Damage::Partial(_) | Damage::Full => return self.whole(plan.to_full()),
        };
        match self.strategy {
            PresentStrategy::DirectAdaptive => {
                if damage.coverage > promote_share() {
                    self.whole(plan.to_full())
                } else if self.backbuffer_fresh {
                    PaintPath::through_backbuffer(plan)
                } else {
                    PaintPath::through_backbuffer(plan.to_full())
                }
            }
            PresentStrategy::BackbufferCopy => PaintPath::through_backbuffer(plan),
            PresentStrategy::Retained => PaintPath::direct(plan),
        }
    }

    /// The path the strategy gives a whole frame.
    const fn whole(self, whole: RenderPlan) -> PaintPath {
        if self.capturing || matches!(self.strategy, PresentStrategy::BackbufferCopy) {
            PaintPath::through_backbuffer(whole)
        } else {
            PaintPath::direct(whole)
        }
    }

    /// The path of `whole`, the plan a partial frame refused by `escalation` paints instead.
    pub(super) const fn whole_path(self, whole: RenderPlan, escalation: Escalation) -> PaintPath {
        match escalation {
            Escalation::ByStrategy => self.whole(whole),
            Escalation::ThroughBackbuffer => PaintPath::through_backbuffer(whole),
        }
    }
}
