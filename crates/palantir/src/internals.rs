//! What suites, showcases and benches reach beside the public API: fixtures, the headless test GPU
//! and reach-ins. **Not a supported API**; it breaks without notice.

pub use palantir_core::internals::{
    BENCH_DPR, BENCH_SURFACE, NoopPaint, SHAPED_BUFFER_RING_FRAMES, SeededRng, Ui, main_pass_counts,
};
pub use palantir_core::parts::{PassCounts, TEXT_SCALE_STEP};
pub use palantir_host::internals::recorded_app;
pub use palantir_render::bench;
pub use palantir_render::internals::{
    BenchGpu, HiddenFragments, TargetSpec, TestGpu, Timing, headless_test_adapter,
    headless_test_gpu, isolated_headless_test_gpu,
};
pub use palantir_render::parts::OwnedTarget;
pub use palantir_widgets::internals::DockFixture;
