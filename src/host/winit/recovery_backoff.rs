//! [`RecoveryBackoff`]: when a host tries again to attach a device after a recovery failed, and
//! when it stops.

use crate::gpu::device::device_floor::DeviceFloor;
use std::time::{Duration, Instant};

/// First wait after a failed attempt: a reset still running refuses an adapter for a while.
const RETRY_MIN: Duration = Duration::from_millis(100);

/// Ceiling for the doubling wait, so a GPU back from a reset is picked up within it.
const RETRY_MAX: Duration = Duration::from_secs(1);

/// How long attempts run before the host gives up: a Windows reset is done within it, as the
/// driver gets `TdrDdiDelay` (5 s) to leave the hung job
/// (<https://learn.microsoft.com/windows-hardware/drivers/display/tdr-registry-keys>); what still
/// fails after it does not come back by waiting.
const GIVE_UP_AFTER: Duration = Duration::from_secs(5);

/// New devices a host attaches inside [`RECOVERY_SPAN`]. A frame that hangs the GPU is painted
/// again on each, so with the loss that ends the last one that is 4 resets, below the 5 in 60 s
/// after which Windows crashes the computer (`TdrLimitCount`, `TdrLimitTime`, the page above).
const RECOVERIES_MAX: usize = 3;
const RECOVERY_SPAN: Duration = Duration::from_secs(60);

#[derive(Debug, Default)]
pub(super) struct RecoveryBackoff {
    /// The failed attempts of the recovery under way, if one failed.
    failing: Option<Failing>,
    /// When the last devices were attached, the oldest first.
    attached: [Option<Instant>; RECOVERIES_MAX],
}

#[derive(Clone, Copy, Debug)]
struct Failing {
    since: Instant,
    delay: Duration,
    next: Instant,
}

impl RecoveryBackoff {
    /// How long until the next attempt may run, or `None` when one may run at `now`.
    pub(super) fn wait_left(&self, now: Instant) -> Option<Duration> {
        let next = self.failing?.next;
        (now < next).then(|| next - now)
    }

    /// Note a failed attempt at `now`. The next waits [`RETRY_MIN`], doubling to [`RETRY_MAX`].
    pub(super) fn failed(&mut self, now: Instant) {
        let (since, delay) = match self.failing {
            None => (now, RETRY_MIN),
            Some(failing) => (failing.since, (failing.delay * 2).min(RETRY_MAX)),
        };
        self.failing = Some(Failing {
            since,
            delay,
            next: now + delay,
        });
    }

    /// Whether attempts have failed for [`GIVE_UP_AFTER`] since the first, so the next failure
    /// ends the host.
    pub(super) fn exhausted(&self, now: Instant) -> bool {
        self.failing
            .is_some_and(|failing| now.duration_since(failing.since) >= GIVE_UP_AFTER)
    }

    /// The least device an attempt at `now` may settle on: any on the attempt that ends the wait,
    /// a GPU before it, as a driver in reset can refuse its adapter while the CPU's answers.
    pub(super) fn floor(&self, now: Instant) -> DeviceFloor {
        if self.exhausted(now) {
            DeviceFloor::Any
        } else {
            DeviceFloor::Gpu
        }
    }

    /// The device attached and held: the next loss starts again at [`RETRY_MIN`].
    pub(super) const fn succeeded(&mut self) {
        self.failing = None;
    }

    /// Note a device attached at `now`, whether it holds or is lost again at once: each loss is a
    /// reset of the GPU.
    pub(super) const fn note_attached(&mut self, now: Instant) {
        self.attached.rotate_left(1);
        self.attached[RECOVERIES_MAX - 1] = Some(now);
    }

    /// Whether as many devices as a span may take were all attached inside the one that ends at
    /// `now`, so the device lost now is the last.
    pub(super) fn keeps_losing(&self, now: Instant) -> bool {
        self.attached[0].is_some_and(|oldest| now.duration_since(oldest) < RECOVERY_SPAN)
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::device::device_floor::DeviceFloor;
    use crate::host::winit::recovery_backoff::{GIVE_UP_AFTER, RETRY_MIN, RecoveryBackoff};
    use std::time::{Duration, Instant};

    /// The wait doubles from 100 ms and holds at 1 s: 100, 200, 400, 800, 1000, 1000, 1000 ms.
    /// An attempt waits it out; the host takes any device, and gives up, only once 5 s passed since
    /// the first failure, and a success starts over.
    #[test]
    fn a_failing_recovery_waits_longer_each_time_and_gives_up_after_its_window() {
        let t0 = Instant::now();
        let mut backoff = RecoveryBackoff::default();
        assert_eq!(backoff.wait_left(t0), None);
        assert!(!backoff.exhausted(t0));
        assert_eq!(backoff.floor(t0), DeviceFloor::Gpu);

        let mut now = t0;
        let mut waits = Vec::new();
        for _ in 0..7 {
            backoff.failed(now);
            let wait = backoff.wait_left(now).expect("a failed attempt waits");
            assert_eq!(backoff.wait_left(now + wait / 2), Some(wait / 2));
            assert_eq!(backoff.wait_left(now + wait), None);
            waits.push(wait.as_millis());
            now += wait;
        }
        assert_eq!(waits, [100, 200, 400, 800, 1000, 1000, 1000]);

        let before = t0 + GIVE_UP_AFTER - Duration::from_millis(1);
        assert!(!backoff.exhausted(before));
        assert_eq!(backoff.floor(before), DeviceFloor::Gpu);
        assert!(backoff.exhausted(t0 + GIVE_UP_AFTER));
        assert_eq!(backoff.floor(t0 + GIVE_UP_AFTER), DeviceFloor::Any);

        backoff.succeeded();
        assert!(!backoff.exhausted(t0 + GIVE_UP_AFTER));
        backoff.failed(now);
        assert_eq!(backoff.wait_left(now), Some(RETRY_MIN));
    }

    /// Three devices attached at 0, 10 and 20 s are as many as 60 s may take, so the host stops
    /// from the third on until the first is 60 s old, whether each held or failed at once; the
    /// next one, at 60 s, leaves 10, 20 and 60, which stop it until 70 s.
    #[test]
    fn a_minute_takes_three_devices_whether_they_held_or_not() {
        let t0 = Instant::now();
        let at = |secs| t0 + Duration::from_secs(secs);
        for held in [true, false] {
            let mut backoff = RecoveryBackoff::default();
            let attach = |backoff: &mut RecoveryBackoff, now| {
                backoff.note_attached(now);
                if held {
                    backoff.succeeded();
                } else {
                    backoff.failed(now);
                }
            };
            attach(&mut backoff, at(0));
            attach(&mut backoff, at(10));
            assert!(!backoff.keeps_losing(at(19)), "two devices, held: {held}");
            attach(&mut backoff, at(20));
            assert!(backoff.keeps_losing(at(20)), "held: {held}");
            assert!(backoff.keeps_losing(at(59)), "held: {held}");
            assert!(!backoff.keeps_losing(at(60)), "held: {held}");
            attach(&mut backoff, at(60));
            assert!(backoff.keeps_losing(at(69)), "held: {held}");
            assert!(!backoff.keeps_losing(at(70)), "held: {held}");
        }
    }
}
