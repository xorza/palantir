//! The GPU time of a frame's work, published into [`GpuPassStats`]: one entity over the
//! [`QueryTracer`], `wgpu` timestamp and pipeline-statistics queries, so the backend records the
//! same calls on every platform.
//!
//! A step the tracer cannot take does nothing, and what it cannot measure publishes as absent. A
//! frame publishes three frames after it, and never after a later one. The tracer asks the queue to
//! call back once a frame's work is done, which wgpu boxes, an allocation per frame a frame pays
//! only while it collects GPU statistics.
//!
//! # Decisions
//!
//! - **A device that writes no timestamps times no frame**, and every time reads as absent. Refused:
//!   the CPU clock from the submit to the queue's work-done callback, as wgpu runs the callback
//!   inside the next submit, so an idle window read the time to its next frame. A bench, which
//!   waits for its device, still times a run of passes so where the device writes no timestamp
//!   between passes (`WallClockTracer`, under `internals`). An enum, as the set is closed. Refused:
//!   a branch on the platform; a trait object.
//! - **A frame's queries resolve after the queue said it is done.** On an Apple laptop a render
//!   pass's end timestamp, resolved in the command buffer that wrote it or in one submitted at
//!   once after, reads as zero or as the frame before's; resolved after the work-done callback,
//!   it reads the pass's 22 ms against 22.6 ms of wall time (wgpu #9414 reports the same race).
//!   So every backend resolves a frame in a later one, two frames late. Refused: the wall clock
//!   for Metal frames, whose latency reads tens of µs too long; Metal's command buffer times,
//!   which wgpu cannot hand out, as its `as_hal` encoder refuses to mix with wgpu encoding;
//!   empty passes bracketing the work, which Metal drops with their samples (Tracy PR 793).

mod query_tracer;
#[cfg(feature = "internals")]
mod wall_clock_tracer;

use crate::diagnostics::gpu_pass_stats::{BatchKind, GpuPassStats};
use crate::gpu::device::gpu::Gpu;
use crate::gpu::frame::gpu_timings::query_tracer::QueryTracer;
use crate::gpu::frame::main_segment::MainSegment;
use crate::gpu::pipeline::pass_recorder::PassRecorder;

/// Whether the backend times the frames it submits, which a host opts into.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FrameTiming {
    #[default]
    Off,
    On,
}

impl FrameTiming {
    /// [`Self::On`] when a host's builder asks it to collect GPU stats.
    pub(crate) const fn new(collect_gpu_stats: bool) -> Self {
        if collect_gpu_stats {
            Self::On
        } else {
            Self::Off
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackdropPhase {
    CaptureStart = 0,
    BlurStart = 1,
    BlurEnd = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    #[cfg(feature = "internals")]
    RunStart,
    #[cfg(feature = "internals")]
    RunEnd,
    CopyOutStart,
    CopyOutEnd,
    Backdrop {
        at: usize,
        phase: BackdropPhase,
    },
}

/// A render owner's GPU timings: the calls a frame records, the same on every device and with
/// timing off. Held by value, so no call site asks whether
/// timing is on. The query tracer is boxed, as it holds its query sets and staging slots inline.
#[derive(Debug)]
pub(crate) enum GpuTimings {
    Off,
    Queries(Box<QueryTracer>),
    #[cfg(feature = "internals")]
    WallClock(wall_clock_tracer::WallClockTracer),
}

impl GpuTimings {
    /// A frame's timings for `gpu`, at `period_ns` per timestamp tick, as `features` allow:
    /// [`Self::Off`] on a device that writes no timestamps.
    pub(crate) fn new(gpu: &Gpu, period_ns: f32, features: wgpu::Features) -> Self {
        if features.contains(wgpu::Features::TIMESTAMP_QUERY) {
            Self::Queries(Box::new(QueryTracer::new(gpu, period_ns, features)))
        } else {
            Self::Off
        }
    }

    pub(crate) fn pass_writes(
        &self,
        segment: MainSegment,
    ) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        match self {
            Self::Queries(t) => t.pass_writes(segment),
            Self::Off => None,
            #[cfg(feature = "internals")]
            Self::WallClock(_) => None,
        }
    }

    /// Open the timing of the main pass's `segment` inside it, right after `begin_render_pass`.
    pub(crate) fn segment_begin(&mut self, pass: &mut wgpu::RenderPass<'_>, segment: MainSegment) {
        if let Self::Queries(t) = self {
            t.segment_begin(pass, segment);
        }
    }

    pub(crate) fn mark(&mut self, rec: &mut PassRecorder<'_>, kind: BatchKind) {
        if let Self::Queries(t) = self {
            t.mark(rec.untracked(), kind);
        }
    }

    pub(crate) fn segment_end(&mut self, rec: &mut PassRecorder<'_>, segment: MainSegment) {
        if let Self::Queries(t) = self {
            t.segment_end(rec.untracked(), segment);
        }
    }

    pub(crate) fn encoder_mark(&mut self, encoder: &mut wgpu::CommandEncoder, mark: Mark) {
        if let Self::Queries(t) = self {
            t.encoder_mark(encoder, mark);
        }
    }

    pub(crate) fn finish(&mut self, encoder: &mut wgpu::CommandEncoder) {
        match self {
            Self::Off => {}
            Self::Queries(t) => t.finish(encoder),
            #[cfg(feature = "internals")]
            Self::WallClock(t) => t.finish(encoder),
        }
    }

    /// After `queue.submit` on `gpu`: start reading the frame back, and publish into `sink` each
    /// earlier frame that landed.
    pub(crate) fn after_submit(&mut self, gpu: &Gpu, sink: &mut GpuPassStats) {
        match self {
            Self::Off => {}
            Self::Queries(t) => t.after_submit(gpu, sink),
            #[cfg(feature = "internals")]
            Self::WallClock(t) => t.after_submit(gpu, sink),
        }
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::gpu::device::gpu::Gpu;
    use crate::gpu::frame::gpu_timings::GpuTimings;
    use crate::gpu::frame::gpu_timings::wall_clock_tracer::WallClockTracer;

    impl GpuTimings {
        /// The timings of a run of passes a bench times between [`Mark::RunStart`] and
        /// [`Mark::RunEnd`]: the query tracer where the device writes timestamps between passes,
        /// else the wall clock.
        ///
        /// [`Mark::RunStart`]: crate::gpu::frame::gpu_timings::Mark::RunStart
        /// [`Mark::RunEnd`]: crate::gpu::frame::gpu_timings::Mark::RunEnd
        pub(crate) fn for_runs(gpu: &Gpu, period_ns: f32, features: wgpu::Features) -> Self {
            if features.contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS) {
                Self::new(gpu, period_ns, features)
            } else {
                Self::WallClock(WallClockTracer::new())
            }
        }

        /// Record the resolve of every frame the queue said is done into `encoder`, closing no
        /// frame: a run's readback, which no later frame resolves.
        pub(crate) fn resolve_done(&mut self, encoder: &mut wgpu::CommandEncoder) {
            if let Self::Queries(t) = self {
                t.resolve_done(encoder);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::gpu::frame::gpu_timings::GpuTimings;
    use crate::gpu::test_gpu::headless_test_gpu;

    /// A device that writes no timestamps times no frame: what its queue says is done it says in the
    /// next submit, so a wall clock read an idle window's time to its next frame. With them, the
    /// queries. The second half is skipped on an adapter without timestamps.
    #[test]
    fn a_device_without_timestamps_times_no_frame() {
        let gpu = headless_test_gpu();
        let timings = |features| GpuTimings::new(&gpu, 1.0, features);
        assert!(matches!(timings(wgpu::Features::empty()), GpuTimings::Off));
        let timestamps = wgpu::Features::TIMESTAMP_QUERY;
        if gpu.device.features().contains(timestamps) {
            assert!(matches!(timings(timestamps), GpuTimings::Queries(_)));
        }
    }
}
