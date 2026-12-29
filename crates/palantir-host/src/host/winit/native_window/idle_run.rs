//! [`IdleRun`]: the frames in a row an app asked for and did nothing with.

use std::time::Duration;

use palantir_core::LoopPolicy;
use palantir_core::parts::{FrameActivity, loop_policy};

/// The frames, and the time from the first to the last, that make a run a loop. Both, as one
/// stalled frame is long and a fast display runs the frames in under 3 s; and long, as an app may
/// wait a few seconds for something by asking for frames.
const LOOP_FRAMES: u32 = 600;
const LOOP_TIME: Duration = Duration::from_secs(10);

/// The run of idle frames up to now: each came of the app's ask, changed nothing and asked for the
/// next.
#[derive(Debug, Default)]
pub(super) struct IdleRun {
    frames: u32,
    /// The Ui time of its first frame.
    started_at: Duration,
    /// It is a loop, which `policy` was told.
    is_loop: bool,
}

impl IdleRun {
    /// Count the frame at `now`, which did `activity`. One that is not idle ends the run, but for a
    /// step of an animation, so a caret that blinks hides no loop. A run goes to `policy` once, as
    /// it becomes a loop.
    pub(super) fn note(&mut self, activity: FrameActivity, now: Duration, policy: LoopPolicy) {
        let ask = match activity {
            FrameActivity::Still(Some(ask)) => ask,
            FrameActivity::Animated => return,
            FrameActivity::Changed | FrameActivity::Still(None) => {
                self.end();
                return;
            }
        };
        if self.frames == 0 {
            self.started_at = now;
        }
        self.frames = self.frames.saturating_add(1);
        let lasted = now.saturating_sub(self.started_at);
        if !self.is_loop && self.frames >= LOOP_FRAMES && lasted >= LOOP_TIME {
            self.is_loop = true;
            loop_policy::found(
                policy,
                format_args!(
                    "an idle loop: for {} frames in {:.1} s the app asked for another in each, last at \
                 {ask}, and changed nothing. Ask when something moves, have work off the \
                 frame wake the window through its Waker, or poll with a longer \
                 Recorder::request_repaint_after. LoopPolicy::Log logs this instead",
                    self.frames,
                    lasted.as_secs_f64(),
                ),
            );
        }
    }

    /// The app did something with the frames it asked for, here or in a window that follows this
    /// one.
    pub(super) fn end(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use std::panic::Location;
    use std::time::Duration;

    use crate::host::winit::native_window::idle_run::IdleRun;
    use palantir_core::LoopPolicy;
    use palantir_core::parts::FrameActivity;
    use palantir_core::suite_internals::{captured, panic_probe};

    /// The frame, from 1, at which a run of `count` idle frames `step` apart logs, for each log.
    fn logged_at(count: u32, step: Duration) -> Vec<u32> {
        let mut run = IdleRun::default();
        (1..=count)
            .filter(|frame| {
                let now = step * (frame - 1);
                let idle = FrameActivity::Still(Some(Location::caller()));
                let ((), logged) = captured(|| run.note(idle, now, LoopPolicy::Log));
                !logged.is_empty()
            })
            .collect()
    }

    /// A run is a loop at 600 frames that took 10 s, and is told once. 20 ms apart, frame 600 comes
    /// at 599 × 20 ms = 11.98 s; 10 ms apart, 10 s have passed at frame 1001; 1 s apart, the frames
    /// decide again.
    #[test]
    fn a_run_is_a_loop_past_its_frames_and_its_time() {
        for (step_ms, want) in [(20, 600), (10, 1001), (1000, 600)] {
            let step = Duration::from_millis(step_ms);
            assert_eq!(logged_at(2500, step), [want], "{step_ms} ms");
            assert_eq!(logged_at(want - 1, step), [0; 0], "{step_ms} ms");
        }
    }

    /// What a frame between two idle ones does to the run, on frames 20 ms apart: after 599 idle
    /// ones, a step of an animation leaves it, so the next idle frame is the 600th and panics, naming
    /// the ask; any other frame, or an end from another window, starts it again, and the 600th past
    /// it panics.
    #[test]
    fn another_frame_ends_the_run_but_for_an_animations_step() {
        let ask = Location::caller();
        let idle = FrameActivity::Still(Some(ask));
        let step = Duration::from_millis(20);
        for (between, idle_after) in [
            (Some(FrameActivity::Animated), 0),
            (Some(FrameActivity::Changed), 599),
            (Some(FrameActivity::Still(None)), 599),
            (None, 599),
        ] {
            let mut run = IdleRun::default();
            let mut now = Duration::ZERO;
            let mut note = |run: &mut IdleRun, activity| {
                now += step;
                run.note(activity, now, LoopPolicy::Panic);
            };
            for _ in 0..599 {
                note(&mut run, idle);
            }
            match between {
                Some(activity) => note(&mut run, activity),
                None => run.end(),
            }
            for _ in 0..idle_after {
                note(&mut run, idle);
            }
            let message = format!(
                "an idle loop: for 600 frames in 12.0 s the app asked for another in each, last at \
                 {ask}"
            );
            panic_probe::assert_panics_with(&message, || note(&mut run, idle));
        }
    }
}
