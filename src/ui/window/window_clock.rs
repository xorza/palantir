//! [`WindowClock`]: the time a window's record reads, and the frames it counts.

use std::time::Duration;

use crate::animation::pass_stamp::PassStamp;
use crate::display::Display;
use crate::display::frame_stamp::FrameStamp;
use crate::display::user_scale::UserScale;
use crate::primitives::math::domain::EPS;
use crate::ui::frame_report::FrameProcessing;
use crate::ui::record_pass::RecordPass;

/// Per-frame animation delta clamp: stalled frames freeze motion instead of teleporting.
pub(crate) const MAX_ANIMATION_DT: f32 = 0.1;

/// The time a record reads. Its fields are private, so it moves by the methods below alone.
#[derive(Debug, Default)]
pub(crate) struct WindowClock {
    /// This frame's display and host-supplied monotonic time.
    stamp: FrameStamp,
    /// Time and display from the previous frame, `None` before the first; drives surface-change
    /// classification and the paint-animation damage gate.
    prev_stamp: Option<FrameStamp>,
    /// The per-frame dt fed to the animation integrators: the wall delta since the last frame,
    /// clamped at [`MAX_ANIMATION_DT`] so a stall freezes motion instead of jumping it. Not
    /// gathered into steps: rows step in offset space, where a small delta keeps its precision.
    dt: f32,
    /// Bumped once per frame, before either record pass, so a settling pass cannot double-advance
    /// animation. Counts `PaintOnly` frames too, unlike [`Self::record_frame_idx`].
    render_frame_idx: u64,
    /// Full-record frames so far, bumped as one closes, so both passes of a frame see one value.
    record_frame_idx: u64,
    /// How many of [`Self::record_frame_idx`]'s frames needed a settling second pass; cumulative,
    /// so a caller reads the delta across a gesture. `PaintOnly` frames count in neither.
    settle_frames: u32,
    /// EMA of `1/raw_dt`; zero before a second timestamp. Uses unclamped wall time.
    fps_ema: f32,
    /// The record pass that runs, or that ran last.
    record_pass: RecordPass,
    /// The window showed no frame between the last one and the running one, hidden by occlusion or a
    /// minimize.
    shown_again: bool,
}

impl WindowClock {
    /// Open the frame `stamp` describes, `shown_again` where the window showed none since its last
    /// one: the clock advances to its time.
    pub(crate) fn open(&mut self, stamp: FrameStamp, shown_again: bool) {
        self.shown_again = shown_again;
        let true_dt = stamp.time.saturating_sub(self.stamp.time).as_secs_f32();
        if self.render_frame_idx > 0 && true_dt > EPS {
            let instant_fps = 1.0 / true_dt;
            self.fps_ema = if self.fps_ema == 0.0 {
                instant_fps
            } else {
                self.fps_ema * 0.9 + instant_fps * 0.1
            };
        }
        self.dt = true_dt.min(MAX_ANIMATION_DT);
        self.stamp = stamp;
        self.render_frame_idx += 1;
    }

    pub(crate) const fn begin_pass(&mut self, pass: RecordPass) {
        self.record_pass = pass;
    }

    /// The record said another scale: the running frame lays out at it.
    pub(crate) const fn set_user_scale(&mut self, scale: UserScale) {
        self.stamp.display.user_scale = scale;
    }

    /// Close the frame, which `processing` ran: its stamp becomes the previous one.
    pub(crate) const fn close(&mut self, processing: FrameProcessing) {
        match processing {
            FrameProcessing::PaintOnly => {}
            FrameProcessing::SingleLayout => self.record_frame_idx += 1,
            FrameProcessing::DoubleLayout => {
                self.record_frame_idx += 1;
                self.settle_frames += 1;
            }
        }
        self.prev_stamp = Some(self.stamp);
        self.shown_again = false;
    }

    /// Whether the running frame is the first the window shows after a hidden span.
    pub(crate) const fn is_shown_again(&self) -> bool {
        self.shown_again
    }

    /// No frame has been stamped yet: no previous display and no retained pixels.
    pub(crate) const fn is_first_frame(&self) -> bool {
        self.prev_stamp.is_none()
    }

    /// Whether the display rasters otherwise than the last frame's.
    pub(crate) fn raster_moved(&self) -> bool {
        self.prev_stamp
            .is_some_and(|prev| !prev.display.raster_eq(&self.stamp.display))
    }

    pub(crate) const fn pass_stamp(&self) -> PassStamp {
        PassStamp::new(self.render_frame_idx, self.record_pass as u8)
    }

    pub(crate) const fn stamp(&self) -> FrameStamp {
        self.stamp
    }

    pub(crate) const fn time(&self) -> Duration {
        self.stamp.time
    }

    pub(crate) const fn display(&self) -> Display {
        self.stamp.display
    }

    pub(crate) fn prev_time(&self) -> Option<Duration> {
        self.prev_stamp.map(|stamp| stamp.time)
    }

    pub(crate) const fn dt(&self) -> f32 {
        self.dt
    }

    pub(crate) const fn render_frame_idx(&self) -> u64 {
        self.render_frame_idx
    }

    pub(crate) const fn record_frame_idx(&self) -> u64 {
        self.record_frame_idx
    }

    pub(crate) const fn settle_frames(&self) -> u32 {
        self.settle_frames
    }

    pub(crate) const fn fps_ema(&self) -> f32 {
        self.fps_ema
    }

    /// Set the last frame's stamp, so the next frame starts warm, with no warmup pass.
    pub(crate) const fn set_prev_stamp(&mut self, stamp: FrameStamp) {
        self.prev_stamp = Some(stamp);
    }

    /// Replace the display the next frame lays out at, as a harness shows it before the frame.
    pub(crate) const fn set_display(&mut self, display: Display) {
        self.stamp.display = display;
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::ui::record_pass::RecordPass;
    use crate::ui::window::window_clock::WindowClock;

    impl WindowClock {
        pub(crate) const fn record_pass(&self) -> RecordPass {
            self.record_pass
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::display::Display;
    use crate::display::frame_stamp::FrameStamp;
    use crate::ui::frame_report::FrameProcessing;
    use crate::ui::window::window_clock::{MAX_ANIMATION_DT, WindowClock};
    use std::time::Duration;

    /// A window reads as shown again for the one frame that says so, whatever ran in it.
    #[test]
    fn a_window_is_shown_again_for_one_frame() {
        let mut clock = WindowClock::default();
        let open = |clock: &mut WindowClock, shown_again| {
            clock.open(FrameStamp::default(), shown_again);
            clock.is_shown_again()
        };
        assert!(open(&mut clock, true));
        clock.close(FrameProcessing::PaintOnly);
        assert!(!clock.is_shown_again());
        assert!(!open(&mut clock, false));
    }

    /// A frame's dt is the wall delta since the last, clamped at `MAX_ANIMATION_DT`: 1 ms is 1 ms, a
    /// 100 ms stall clamps to 100 ms, and every frame of a 240 Hz panel and of a 10 µs loop spends its
    /// own delta, where a 1/240 s accumulator spent nothing on every other one.
    #[test]
    fn a_frame_spends_its_wall_delta_inside_the_animation_bound() {
        let open = |clock: &mut WindowClock, now| {
            clock.open(FrameStamp::new(Display::default(), now), false);
            clock.dt()
        };
        let mut clock = WindowClock::default();
        let ms = Duration::from_millis;
        assert_eq!(open(&mut clock, ms(1)), ms(1).as_secs_f32());
        assert_eq!(
            open(&mut clock, ms(201)),
            MAX_ANIMATION_DT,
            "a stall clamps"
        );
        assert_eq!(open(&mut clock, ms(217)), ms(16).as_secs_f32());

        for step in [Duration::from_nanos(4_166_666), Duration::from_micros(10)] {
            let mut clock = WindowClock::default();
            let mut now = Duration::ZERO;
            for frame in 1..=8 {
                now += step;
                assert_eq!(
                    open(&mut clock, now),
                    step.as_secs_f32(),
                    "{step:?}: frame {frame}"
                );
            }
        }
    }
}
