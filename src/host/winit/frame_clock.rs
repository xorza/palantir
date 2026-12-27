//! [`FrameClock`]: when a window may start the next frame its app drives.

use std::num::NonZeroU32;
use std::time::{Duration, Instant};

use crate::display::frame_pacing;
use crate::window::vsync::Vsync;

/// The refreshes the frames handed to the display may run ahead of it: the images a swapchain takes
/// before a present or an acquire waits, with one to spare. While they wait, the clock holds
/// nothing.
const QUEUED_FRAMES_MAX: u32 = 3;

/// What a frame left for the display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FrameOutcome {
    /// A new picture, which a vsync should have waited for.
    Presented,
    /// Nothing, so nothing waited.
    Unpresented,
}

/// Paces the frames an app drives to the display, so none runs them as fast as a core does. A
/// present that waits for the vsync does so alone, and the clock then asks for no wait; it paces a
/// frame that presented nothing, and presents that a driver does not hold though the window asks for
/// vsync. A window without vsync presents as fast as it can.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct FrameClock {
    /// When a display that shows one frame a refresh has shown all it was handed; `None` where
    /// nothing says.
    shown_by: Option<Instant>,
}

impl FrameClock {
    /// Note the frame that started at `start` on a display at `refresh_millihertz`; the instant
    /// before which the next one the app drives waits, which may have passed, or `None` for no wait.
    pub(super) fn tick(
        &mut self,
        start: Instant,
        outcome: FrameOutcome,
        vsync: Vsync,
        refresh_millihertz: Option<NonZeroU32>,
    ) -> Option<Instant> {
        match (outcome, vsync, refresh_millihertz) {
            (FrameOutcome::Unpresented, ..) => {
                Some(start + frame_pacing::refresh_interval(refresh_millihertz))
            }
            (FrameOutcome::Presented, Vsync::On, Some(stated)) => {
                let refresh = shortest_refresh(stated);
                // Bounded ahead too, as frames for input wait for no clock: each would add to the
                // wait of the app's next one.
                let queue = refresh * QUEUED_FRAMES_MAX;
                let shown_by = self
                    .shown_by
                    .map_or(start, |at| at.clamp(start, start + queue))
                    + refresh;
                self.shown_by = Some(shown_by);
                shown_by.checked_sub(queue)
            }
            // An unknown rate may be a faster one than any assumed, which a wait would slow.
            (FrameOutcome::Presented, ..) => {
                self.shown_by = None;
                None
            }
        }
    }
}

/// The shortest refresh of a display said to run at `stated`: a system may drop the part of a hertz,
/// as Windows states 59 for 59.94, and a clock slower than the panel would come to hold its frames.
fn shortest_refresh(stated: NonZeroU32) -> Duration {
    const HERTZ_MILLIHERTZ: u32 = 1000;
    frame_pacing::refresh_interval(Some(stated.saturating_add(HERTZ_MILLIHERTZ)))
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;
    use std::time::{Duration, Instant};

    use crate::host::winit::frame_clock::{FrameClock, FrameOutcome};
    use crate::window::vsync::Vsync;

    /// 49 Hz: a refresh is 1/49 s = 20 408.163 µs, and a present moves the clock by 1/50 s = 20 ms.
    const RATE: Option<NonZeroU32> = NonZeroU32::new(49_000);
    const US: Duration = Duration::from_micros(1);

    /// The starts, in µs, of `count` frames that each run as soon as the clock lets them, `held` by
    /// a present until that long after its start at the soonest.
    fn starts(
        count: usize,
        outcome: FrameOutcome,
        vsync: Vsync,
        rate: Option<NonZeroU32>,
        held: Duration,
    ) -> Vec<u128> {
        let t0 = Instant::now();
        let mut clock = FrameClock::default();
        let mut now = t0;
        (0..count)
            .map(|_| {
                let start = now;
                let free = start + held;
                let waits = clock.tick(start, outcome, vsync, rate);
                now = waits.map_or(free, |at| at.max(free));
                (start - t0).as_micros()
            })
            .collect()
    }

    /// Frames that present nothing start one refresh apart, with vsync and without.
    #[test]
    fn frames_that_present_nothing_start_a_refresh_apart() {
        for vsync in [Vsync::On, Vsync::Off] {
            assert_eq!(
                starts(4, FrameOutcome::Unpresented, vsync, RATE, US),
                [0, 20_408, 40_816, 61_224],
                "{vsync:?}"
            );
        }
    }

    /// Presents that wait for nothing under vsync: the third brings the clock to 3 × 20 = 60 ms, as
    /// far as the queue holds, so the fourth starts at once; it brings the clock to 80 ms, so the
    /// fifth waits until 80 − 60 = 20 ms, and each after it 20 ms more. Without vsync none waits.
    #[test]
    fn presents_that_wait_for_nothing_are_paced_past_the_queue() {
        assert_eq!(
            starts(7, FrameOutcome::Presented, Vsync::On, RATE, US),
            [0, 1, 2, 3, 20_000, 40_000, 60_000]
        );
        assert_eq!(
            starts(4, FrameOutcome::Presented, Vsync::Off, RATE, US),
            [0, 1, 2, 3]
        );
    }

    /// Frames that input starts wait for no clock, and do not add up: once the queue is full, the
    /// app's next waits until 20 ms past the last of them, however many ran.
    #[test]
    fn frames_that_input_starts_do_not_add_up() {
        let t0 = Instant::now();
        let mut clock = FrameClock::default();
        for idx in 0..1000 {
            let start = t0 + US * idx;
            let waits = clock.tick(start, FrameOutcome::Presented, Vsync::On, RATE);
            if idx > 3 {
                assert_eq!(waits, Some(start + US * 20_000), "frame {idx}");
            }
        }
    }

    /// Presents that wait for the vsync are never held, on a panel at the rate stated and on one
    /// whose rate the system cut to whole hertz: 59.94 stated as 59, a refresh of 16 683 µs, and
    /// 23.976 as 23, one of 41 708. 100 000 frames start as the presents free them, over which a
    /// clock 1 µs a frame too slow falls 100 ms behind, more than the 50 the queue covers at 59 Hz.
    #[test]
    fn presents_that_wait_for_the_vsync_are_not_held() {
        for (stated, refresh_us) in [(49_000, 20_408), (59_000, 16_683), (23_000, 41_708)] {
            let rate = NonZeroU32::new(stated);
            let held = US * refresh_us;
            let got = starts(100_000, FrameOutcome::Presented, Vsync::On, rate, held);
            let late = got
                .iter()
                .zip(0..)
                .find(|&(&at, idx)| at != idx * u128::from(refresh_us));
            assert_eq!(late, None, "{stated} mHz");
        }
    }

    /// With no rate stated a present is not held, and a frame that presented nothing waits 1/120 s.
    #[test]
    fn an_unknown_rate_holds_no_present() {
        let start = Instant::now();
        let mut clock = FrameClock::default();
        for _ in 0..8 {
            let waits = clock.tick(start, FrameOutcome::Presented, Vsync::On, None);
            assert_eq!(waits, None);
        }
        assert_eq!(
            clock.tick(start, FrameOutcome::Unpresented, Vsync::On, None),
            Some(start + Duration::from_nanos(8_333_333))
        );
    }
}
