//! [`FrameReport`]: what one frame tells its host, and [`RecordedFrame`], the crate's own record
//! of the frame it is read from.

use std::panic::Location;
use std::time::Duration;

use crate::damage::Damage;
use crate::ui::frame_cause::FrameCause;

/// How `WindowFrames::record` resolved this frame: which passes ran. Crate-private; consumers read
/// [`FramePaint`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameProcessing {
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
    /// ([`Recorder::request_repaint`](crate::widget::Recorder::request_repaint)), a screenshot landed or input is held.
    /// A host requests a redraw after present.
    pub repaint_requested: bool,
    /// Absolute Ui-time at which the host should wake and run another frame; `None` for none. Set
    /// by [`crate::widget::Recorder::request_repaint_after`] and a paint animation's next step.
    pub repaint_at: Option<Duration>,
    /// Absolute Ui-time before which the host starts no next frame; `None` while the frame rate is
    /// full ([`Window::is_frame_rate_reduced`](crate::Window::is_frame_rate_reduced)). It falls on a grid
    /// of whole refresh periods, at most 30 Hz of the panel's nominal rate, so frames land on a
    /// vsync. A host on a real clock may start up to half a refresh period sooner, or 1/240 s
    /// where the rate is unknown.
    pub earliest_repaint_at: Option<Duration>,
    /// How much of the output this frame repainted.
    pub paint: FramePaint,
}

/// One frame as the crate's hosts see it: the [`FrameReport`]'s facts plus the damage and passes
/// behind them. The report is derived at the boundary, as a painting host may still widen the
/// damage after the record.
#[derive(Clone, Copy, Debug)]
pub struct RecordedFrame {
    pub repaint_at: Option<Duration>,
    pub earliest_repaint_at: Option<Duration>,
    pub damage: Option<Damage>,
    pub processing: FrameProcessing,
    /// The cause the other windows follow this frame for, which ran the app; `None` where they do
    /// not, as it only followed another window's and changed no image.
    pub leads: Option<FrameCause>,
    /// What the frame did, to tell an idle loop ([`LoopPolicy`](crate::LoopPolicy)) by.
    pub activity: FrameActivity,
}

/// What a frame did past running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameActivity {
    /// It recorded something else than the frame before it, painted or refilled an image; or a key
    /// or a button was held, under which it may well ask for each frame, whatever comes of it.
    Changed,
    /// It recorded the same and painted steps of paint animations alone, which come without the
    /// app's asks.
    Animated,
    /// It recorded the same and painted nothing. Where it came of a record's ask alone and asked for
    /// the next frame, that ask: one step of an idle loop.
    Still(Option<&'static Location<'static>>),
}

impl RecordedFrame {
    /// How much of the output the frame repaints.
    pub const fn paint(&self) -> FramePaint {
        match self.damage {
            None => FramePaint::Skip,
            Some(Damage::Full) => FramePaint::Full,
            Some(Damage::Partial(..)) => FramePaint::Partial,
        }
    }

    /// The frame as its host reports it, without renderer-only damage data. `owes` is what the
    /// window owes its next frame for once the host is done with this one.
    pub const fn report(&self, owes: Option<FrameCause>) -> FrameReport {
        FrameReport {
            repaint_requested: owes.is_some(),
            repaint_at: self.repaint_at,
            earliest_repaint_at: self.earliest_repaint_at,
            paint: self.paint(),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::damage::Damage;
    use crate::damage::region::DamageRegion;
    use crate::primitives::geometry::rect::Rect;
    use crate::ui::frame_report::{FrameActivity, FramePaint, FrameProcessing, RecordedFrame};

    #[test]
    fn the_report_classifies_every_damage() {
        let cases = [
            (None, FramePaint::Skip),
            (Some(Damage::Full), FramePaint::Full),
            (
                Some(Damage::Partial(
                    DamageRegion::from(Rect::new(1.0, 2.0, 3.0, 4.0)).unmeasured(),
                )),
                FramePaint::Partial,
            ),
        ];

        for (damage, expected) in cases {
            let frame = RecordedFrame {
                repaint_at: None,
                earliest_repaint_at: None,
                damage,
                processing: FrameProcessing::SingleLayout,
                leads: None,
                activity: FrameActivity::Changed,
            };
            assert_eq!(frame.paint(), expected);
        }
    }
}
