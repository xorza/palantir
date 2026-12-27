//! Non-shipping code: test and bench subsystems, and the surface that
//! integration suites, the showcase and bench targets reach them through.
//! **Not a supported API**; it breaks without notice.
//!
//! Items are `pub` when code outside the crate calls them, `pub(crate)` when
//! only the crate's own tests and benches do. A module only the crate's own
//! tests use is gated `#[cfg(test)]`.

#[cfg(test)]
pub(crate) mod bound;
pub(crate) mod cache_fixture;
pub(crate) mod compose_rig;
pub mod dock_fixture;
#[cfg(test)]
mod hot_struct_sizes;
#[cfg(test)]
pub(crate) mod layout_rig;
#[cfg(test)]
pub(crate) mod log_capture;
#[cfg(test)]
mod module_order;
pub mod oracle;
pub mod oracle_scene;
pub(crate) mod paint_capture;
#[cfg(test)]
pub(crate) mod panic_probe;
#[cfg(test)]
pub(crate) mod scratch_report;
pub mod seeded_rng;
#[cfg(test)]
pub(crate) mod size_trio;
#[cfg(test)]
pub(crate) mod srgb_reference;

use crate::host::harness::recorded::Recorded;
use crate::text;
use crate::ui;
use crate::ui::app::App;
use crate::ui::window::Window;

/// What the main pass recorded, which [`main_pass_counts`] reads.
pub use crate::diagnostics::gpu_pass_stats::PassCounts;
/// The bench device lives in `crate::gpu` (`clippy.toml` keeps wgpu types there); re-exported for
/// benches outside the crate, which share its adapter check and its devices.
pub use crate::gpu::bench_gpu::{BenchGpu, Timing};
/// A texture a harness renders into and reads back, and what it is made as.
pub use crate::gpu::surface::owned_target::OwnedTarget;
/// The GPU test device lives in `crate::gpu` (`clippy.toml` keeps wgpu types there); re-exported for the suites.
pub use crate::gpu::test_gpu::{
    TestGpu, headless_test_adapter, headless_test_gpu, isolated_headless_test_gpu,
};
pub use crate::gpu::texel::TargetSpec;

pub use crate::text::internals::SHAPED_BUFFER_RING_FRAMES;
pub use crate::ui::internals::Ui;

/// The raster-scale quantum, so the allocation suite's scale ramp steps one rung a frame.
pub const TEXT_SCALE_STEP: f32 = text::TEXT_SCALE_STEP;

/// The calls the main pass of `window` recorded on its last painted frame, after the
/// recorder's elision: what a change to batching moves.
pub fn main_pass_counts(window: &Window) -> PassCounts {
    window.gpu_pass_stats().pass_counts
}

/// `record` as an app of any action, under the settings its host holds, for an
/// [`OffscreenHost`](crate::OffscreenHost) as [`Harness::frame`](crate::Harness::frame) takes one.
/// Its actions go nowhere.
pub fn recorded_app<A: 'static>(record: impl FnMut(&mut ui::Ui<A>)) -> impl App<Action = A> {
    Recorded::new(record, Vec::new())
}
