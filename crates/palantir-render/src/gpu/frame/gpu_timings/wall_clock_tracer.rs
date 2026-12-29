//! The tracer of a bench's run of passes on a device that writes no timestamps between them: timed
//! on the CPU clock, from its submit to the queue's work-done callback, which the bench waits for.

use crate::device::gpu::Gpu;
use palantir_core::BatchKind;
use palantir_core::parts::{BackdropTimes, GpuSample};
use std::array;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Acquire, Ordering::Release};
use std::time::{Duration, Instant};

/// Frames timed at once; a frame submitted while every slot waits goes unmeasured.
const SLOTS: usize = 2;

/// Not done yet; no done time, a nanosecond count past the tracer's origin, equals it.
const PENDING: u64 = u64::MAX;

#[derive(Debug)]
struct Slot {
    submitted: u64,
    /// Written by the queue's callback; [`PENDING`] until then.
    done: Arc<AtomicU64>,
    in_flight: bool,
}

/// Times each frame from its submit to the queue's work-done callback, so the span also holds the
/// submit's and the wake-up's latency. No marks inside or between passes, no pipeline statistics.
#[derive(Debug)]
pub(crate) struct WallClockTracer {
    origin: Instant,
    slots: [Slot; SLOTS],
    pending: Option<usize>,
}

impl WallClockTracer {
    pub(super) fn new() -> Self {
        Self {
            origin: Instant::now(),
            slots: array::from_fn(|_| Slot {
                submitted: 0,
                done: Arc::new(AtomicU64::new(PENDING)),
                in_flight: false,
            }),
            pending: None,
        }
    }

    pub(super) fn finish(&mut self, _encoder: &mut wgpu::CommandEncoder) {
        self.pending = self.slots.iter().position(|slot| !slot.in_flight);
    }

    /// Starts timing the frame [`Self::finish`] closed and publishes each done frame into `sink`:
    /// its span as the pass time, every finer time absent.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "nanoseconds since the tracer opened fit a u64 for 584 years"
    )]
    pub(super) fn after_submit(&mut self, gpu: &Gpu, sink: &mut GpuSample) {
        let origin = self.origin;
        if let Some(slot) = self.pending.take().map(|at| &mut self.slots[at]) {
            slot.submitted = origin.elapsed().as_nanos() as u64;
            slot.done.store(PENDING, Release);
            slot.in_flight = true;
            let done = Arc::clone(&slot.done);
            gpu.queue.on_submitted_work_done(move || {
                done.store(origin.elapsed().as_nanos() as u64, Release);
            });
        }
        for slot in self.slots.iter_mut().filter(|slot| slot.in_flight) {
            let done = slot.done.load(Acquire);
            if done == PENDING {
                continue;
            }
            slot.in_flight = false;
            let elapsed = Duration::from_nanos(done.saturating_sub(slot.submitted));
            sink.pass = Some(elapsed);
            sink.kinds = [None; BatchKind::ALL.len()];
            sink.copy_out = None;
            sink.backdrops = BackdropTimes::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::device::gpu;
    use crate::device::gpu_wait::GpuWait;
    use crate::gpu::frame::gpu_timings::wall_clock_tracer::{PENDING, WallClockTracer};
    use crate::gpu::test_gpu::headless_test_gpu;
    use palantir_core::BatchKind;
    use palantir_core::parts::{BackdropTimes, GpuSample};
    use std::sync::atomic::Ordering::Acquire;
    use std::time::Duration;

    /// A closed frame publishes as the pass time, every finer time absent; a call with no frame
    /// closed since starts nothing, so a second collect publishes that frame and no other.
    #[test]
    fn a_closed_frame_publishes_its_wall_time_once() {
        let test_gpu = headless_test_gpu();
        let gpu = test_gpu.handles();
        let mut tracer = WallClockTracer::new();
        let mut sink = GpuSample::default();
        sink.kinds[BatchKind::Quads as usize] = Some(Duration::from_nanos(5));
        let mut encoder = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        tracer.finish(&mut encoder);
        gpu.queue.submit([encoder.finish()]);
        tracer.after_submit(&gpu, &mut sink);
        assert_eq!(
            tracer.slots.iter().filter(|slot| slot.in_flight).count()
                + usize::from(sink.pass.is_some()),
            1,
            "one frame timed"
        );
        // Another thread's poll can run the work-done callback after the device's wait returns.
        let landed = || {
            tracer
                .slots
                .iter()
                .all(|slot| !slot.in_flight || slot.done.load(Acquire) != PENDING)
        };
        assert_eq!(gpu::wait_until(&gpu, &landed), GpuWait::Done);
        tracer.after_submit(&gpu, &mut sink);
        assert!(sink.pass.is_some(), "the frame published");
        assert!(
            tracer.slots.iter().all(|slot| !slot.in_flight),
            "no frame started without a finish"
        );
        assert_eq!(sink.kinds[BatchKind::Quads as usize], None);
        assert_eq!(sink.copy_out, None);
        assert_eq!(sink.backdrops, BackdropTimes::default());
    }
}
