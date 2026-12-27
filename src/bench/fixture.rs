//! What GPU cases share: the window they draw into, the clear that makes each of its frames paint
//! whole, and how they read device time back.

use std::time::Duration;

use glam::UVec2;

use crate::gpu::bench_gpu::BenchGpu;
use crate::host::harness::Harness;
use crate::host::harness::harness_builder::HarnessDepth;
use crate::primitives::color::RgbaF32;
use crate::widget::Recorder;

/// A window of `size` at scale 1 on `gpu` whose panels paint no theme chrome, so a GPU case's own
/// draws are all a frame holds.
pub(crate) fn plain_window(gpu: &BenchGpu, size: UVec2, collect_gpu_stats: bool) -> Harness {
    let mut window = Harness::builder(size)
        .swapchain_present()
        .collect_gpu_stats(collect_gpu_stats)
        .depth(HarnessDepth::gpu(gpu.handles()))
        .build();
    window.ui_mut().theme_mut().panel_chrome = None;
    window
}

/// A window color that differs from the last frame's, so each frame paints whole.
#[derive(Debug, Default)]
pub(crate) struct AlternatingClear {
    odd: bool,
}

impl AlternatingClear {
    /// Give `ui` the next frame's color.
    pub(crate) fn turn(&mut self, ui: &mut Recorder) {
        self.odd = !self.odd;
        ui.theme_mut().window_bg = if self.odd {
            RgbaF32::BLACK
        } else {
            RgbaF32::srgb(0.0, 0.0, 0.01)
        };
    }
}

/// Run `frame` until it returns a device time: timestamps read back a frame late.
///
/// # Panics
///
/// Panics if eight frames return none, though the adapter writes timestamps.
pub(crate) fn settle_timestamps(mut frame: impl FnMut() -> Option<Duration>) {
    let timed = (0..8).any(|_| frame().is_some());
    assert!(timed, "no timestamps, though the adapter writes them");
}

/// The sum of `iters` of `frame`'s device times, for `iter_custom`.
///
/// # Panics
///
/// Panics if a frame returns none once [`settle_timestamps`] saw one.
pub(crate) fn device_time(iters: u64, mut frame: impl FnMut() -> Option<Duration>) -> Duration {
    (0..iters)
        .map(|_| frame().expect("a timestamp every frame once one arrived"))
        .sum()
}
