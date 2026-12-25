//! [`FrameReport`]: what one frame tells its host, and [`RecordedFrame`], the crate's own record
//! of the frame it is read from.

use crate::damage::Damage;
use crate::renderer::render_plan::RenderPlan;
use crate::ui::frame_runtime::frame_cause::FrameCause;
use std::time::Duration;

/// How `WindowFrames::frame` resolved this frame: which passes ran. Crate-private; consumers read
/// [`FramePaint`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FrameProcessing {
    /// Paint-animation-only short-circuit: no record, layout or cascade.
    PaintOnly,
    SingleLayout,
    /// A second record pass ran, because the first set the action flag, asked for a relayout or
    /// left an overlay cancelled; at most one per frame.
    DoubleLayout,
}

/// How much of the output this frame repaints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FramePaint {
    /// The previous output remains current; no paint work ran.
    Skip,
    /// The whole output repaints.
    Full,
    /// Only the internally tracked damage region repaints.
    Partial,
}

/// What one frame did, and what the host owes the next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameReport {
    /// Whether another frame is owed: an animation still moving, a widget or the app asked
    /// ([`Ui::request_repaint`](crate::Ui::request_repaint)), a screenshot landed or input is held.
    /// A host requests a redraw after present.
    pub repaint_requested: bool,
    /// Absolute Ui-time at which the host should wake and run another frame; `None` for none. Set
    /// by [`crate::Ui::request_repaint_after`] and a paint animation's next step.
    pub repaint_at: Option<Duration>,
    /// Absolute Ui-time before which the host starts no next frame; `None` while the frame rate is
    /// full ([`Ui::is_frame_rate_reduced`](crate::Ui::is_frame_rate_reduced)). It falls on a grid
    /// of whole refresh periods, at most 30 Hz of the panel's nominal rate, so frames land on a
    /// vsync. A host on a real clock may start up to half a refresh period sooner, or 1/240 s
    /// where the rate is unknown.
    pub earliest_repaint_at: Option<Duration>,
    /// How much of the output this frame repainted.
    pub paint: FramePaint,
}

/// One frame as the crate's hosts see it: the [`FrameReport`]'s facts plus the render plan and
/// passes behind them. The report is derived at the boundary, as a painting host may still widen
/// the plan after the record.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RecordedFrame {
    pub(crate) repaint_requested: bool,
    pub(crate) repaint_at: Option<Duration>,
    pub(crate) earliest_repaint_at: Option<Duration>,
    pub(crate) plan: Option<RenderPlan>,
    pub(crate) processing: FrameProcessing,
    /// The cause the other windows follow this frame for, which ran the app; `None` where they do
    /// not, as it only followed another window's and changed no image.
    #[cfg_attr(
        all(not(feature = "winit"), not(test)),
        expect(
            dead_code,
            reason = "only the windowed host drives more than one window, and the tests"
        )
    )]
    pub(crate) leads: Option<FrameCause>,
}

impl RecordedFrame {
    /// The frame as its host reports it, without renderer-only damage data.
    pub(crate) const fn report(&self) -> FrameReport {
        FrameReport {
            repaint_requested: self.repaint_requested,
            repaint_at: self.repaint_at,
            earliest_repaint_at: self.earliest_repaint_at,
            paint: match self.plan {
                None => FramePaint::Skip,
                Some(RenderPlan {
                    damage: Damage::Full,
                    ..
                }) => FramePaint::Full,
                Some(RenderPlan {
                    damage: Damage::Partial(..),
                    ..
                }) => FramePaint::Partial,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::damage::Damage;
    use crate::damage::region::DamageRegion;
    use crate::primitives::color::RgbaF32;
    use crate::primitives::geometry::rect::Rect;
    use crate::renderer::render_plan::RenderPlan;
    use crate::ui::frame_report::{FramePaint, FrameProcessing, RecordedFrame};

    #[test]
    fn the_report_classifies_every_render_plan_shape() {
        let cases = [
            (None, FramePaint::Skip),
            (
                Some(RenderPlan {
                    clear: RgbaF32::BLACK,
                    damage: Damage::Full,
                }),
                FramePaint::Full,
            ),
            (
                Some(RenderPlan {
                    clear: RgbaF32::BLACK,
                    damage: Damage::Partial(
                        DamageRegion::from(Rect::new(1.0, 2.0, 3.0, 4.0)).unmeasured(),
                    ),
                }),
                FramePaint::Partial,
            ),
        ];

        for (plan, expected) in cases {
            let frame = RecordedFrame {
                repaint_requested: false,
                repaint_at: None,
                earliest_repaint_at: None,
                plan,
                processing: FrameProcessing::SingleLayout,
                leads: None,
            };
            assert_eq!(frame.report().paint, expected);
        }
    }
}
