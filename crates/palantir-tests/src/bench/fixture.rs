//! What GPU cases share: the window they draw into, the clear that makes each of its frames paint
//! whole, and how they read device time back.

use std::time::Duration;

use glam::UVec2;

use palantir_core::widget::Recorder;
use palantir_core::{BatchKind, RgbaF32};
use palantir_host::{Harness, HarnessDepth};
use palantir_render::internals::BenchGpu;
use palantir_widgets::WidgetsTheme;

/// A window of `size` at scale 1 on `gpu` whose panels paint no theme chrome, so a GPU case's own
/// draws are all a frame holds.
pub(crate) fn plain_window(gpu: &BenchGpu, size: UVec2, collect_gpu_stats: bool) -> Harness {
    let mut window = Harness::builder(size)
        .swapchain_present()
        .collect_gpu_stats(collect_gpu_stats)
        .depth(HarnessDepth::gpu(gpu.handles()))
        .build();
    window
        .ui_mut()
        .theme_part_mut::<WidgetsTheme>()
        .panel_chrome = None;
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

/// What of its scene a bench draws: the tracer publishes no kind of a frame that changes kinds more
/// often than it has timestamps, so a scene that alternates them times each kind drawn alone.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Draw {
    All,
    Only(BatchKind),
}

impl Draw {
    pub(crate) fn includes(self, kind: BatchKind) -> bool {
        match self {
            Self::All => true,
            Self::Only(want) => want == kind,
        }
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
