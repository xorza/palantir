//! How close two frames may come: one refresh interval, and the reduced frame rate's grid.

use std::num::{NonZeroU32, NonZeroU64};
use std::time::Duration;

/// The interval taken where the refresh rate is unknown (headless, unmapped window, no rate, VRR).
/// 1/120 s doesn't throttle a 60 Hz panel.
const DEFAULT_REFRESH_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 120);

/// One refresh interval of a display at `refresh_millihertz` (Hz × 1000, winit's
/// `refresh_rate_millihertz`), [`DEFAULT_REFRESH_INTERVAL`] for `None`: what wakes coalesce within,
/// and how long the frame after one that presented nothing waits, so the host never runs faster
/// than the panel presents.
pub(crate) fn refresh_interval(refresh_millihertz: Option<NonZeroU32>) -> Duration {
    match refresh_millihertz {
        // period = 1 / (mHz / 1000) s = 1e12 / mHz ns.
        Some(mhz) => Duration::from_nanos(1_000_000_000_000 / NonZeroU64::from(mhz)),
        None => DEFAULT_REFRESH_INTERVAL,
    }
}

/// The most frames a window starts a second while the frame rate is reduced, as WebKit limits its
/// rendering update to 30 Hz in Low Power Mode (<https://bugs.webkit.org/show_bug.cgi?id=215745>).
const REDUCED_FRAME_RATE_HZ: u64 = 30;

/// The least time between two frame starts while the frame rate is reduced: whole refresh periods,
/// at most 30 Hz of the panel's nominal rate, so each frame lands on a vsync, or 1/30 s where the
/// rate is unknown. The nominal rate, the whole Hz nearest the real one, counts the periods, so a
/// 60.01 Hz panel gives every second one, not every third; the real rate times them.
/// Integer-truncated nanoseconds, as [`refresh_interval`]: a grid of them falls behind the
/// panel by under a nanosecond a frame, which a frame late by a period re-anchors.
pub(crate) fn reduced_frame_interval(refresh_millihertz: Option<NonZeroU32>) -> Duration {
    match refresh_millihertz {
        Some(mhz) => {
            let mhz = NonZeroU64::from(mhz);
            let nominal_hz = (mhz.get() + 500) / 1000;
            // N periods of 1/Hz s reach 1/30 s at N ≥ Hz / 30.
            let periods = nominal_hz.div_ceil(REDUCED_FRAME_RATE_HZ).max(1);
            Duration::from_nanos(periods * 1_000_000_000_000 / mhz)
        }
        None => Duration::from_nanos(1_000_000_000 / REDUCED_FRAME_RATE_HZ),
    }
}

/// How much sooner than its slot a frame may start while the frame rate is reduced: half a
/// refresh period, or half of [`DEFAULT_REFRESH_INTERVAL`] where the rate is unknown. A real
/// clock's timer fires late, and a frame that starts at its slot presents a vsync after it, so a
/// windowed host wakes this much early and the frame still presents at its slot's vsync.
pub(crate) fn reduced_frame_slack(refresh_millihertz: Option<NonZeroU32>) -> Duration {
    refresh_interval(refresh_millihertz) / 2
}

#[cfg(test)]
mod tests;
