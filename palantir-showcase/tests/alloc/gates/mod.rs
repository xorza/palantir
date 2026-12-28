//! Coarse gates over the whole pipeline, counterpart to the small fixtures next door: full-scale allocation, the wgpu floor, and a frame where every glyph and icon misses its atlas.
//!
//! | gate | covers | budget |
//! |---|---|---|
//! | [`full_tree_cpu_frame_alloc_free`] | record through compose over each of the showcase's pages, real cosmic shaping, deviceless | strict zero |
//! | [`second_showcase_cpu_frame_alloc_free`] | the same over each page of `palantir-showcase2` | strict zero |
//! | [`backdrop::backdrop_cpu_frames_alloc_free`] | the same with three materials over it, plain, frosted and glass, still and with a material going stale every frame | strict zero |
//! | [`on_gpu::still_tree_frame_costs_the_empty_floor`] | a whole frame through `OffscreenHost::frame` over a still tree | an empty scene's cost through the same target |
//! | [`on_gpu::scale_ramp_rasterizes_at_a_flat_cost_per_frame`] | a frame under continuous zoom: full damage, glyph and icon rasterization | the measured miss cost |
//!
//! The two in [`on_gpu`] take a device, so what they count is partly the driver's, not a strict zero.
//!
//! Each measured frame is audited on its own, so a grow-on-Nth-frame allocation fails on its frame with backtraces.

mod backdrop;
mod on_gpu;

use std::cell::Cell;
use std::time::Duration;
use std::vec;

use palantir::bench::scene::{BENCH_DPR, BENCH_SURFACE};
use palantir::{App, Assets, Commands, Frame, Harness, HarnessDepth, Window};
use palantir::{FramePaint, FrameReport};
use palantir_showcase::Shell;
use palantir_showcase2::Page;

use crate::harness::Audit;

/// Frames before a gate measures, as a scene allocates while it settles; too short is the safe direction.
const WARMUP_FRAMES: usize = 16;
/// Long enough for a once-every-N-frames allocation to land inside the window.
const MEASURE_FRAMES: usize = 256;

/// Pins the `AGENTS.md` claim that steady state is heap-alloc-free after warmup; strict zero, since everything on this path is ours.
///
/// Renders each of the showcase's pages through real cosmic shaping; every frame repaints the whole scene through compose on the deviceless frontend. The window holds a page's first expiries, which bring the buffers its first frames shaped into the kept store and the ticket pool.
#[test]
fn full_tree_cpu_frame_alloc_free() {
    for page in 0..Shell::PAGE_COUNT {
        audit_page(&format!("page {page}"), 0, |assets| {
            Shell::open(page, assets)
        });
    }
}

/// The same over the second showcase's pages, a stage's inspector and code beside it.
#[test]
fn second_showcase_cpu_frame_alloc_free() {
    for page in Page::ALL {
        // Frames counts the frames, two new texts a record, and shaping new text allocates, as
        // `fixtures::churn` holds.
        let budget = if page == Page::Frames { 28 } else { 0 };
        audit_page(&format!("{page:?}"), budget, |assets| {
            palantir_showcase2::Shell::open(page, assets)
        });
    }
}

/// An app, and how many times it recorded.
#[derive(Debug)]
struct Counted<S> {
    app: S,
    records: Cell<u32>,
}

impl<S: App> App for Counted<S> {
    type Action = S::Action;

    fn update(
        &mut self,
        window: &Window,
        actions: vec::Drain<'_, S::Action>,
        commands: &mut Commands<S::Action>,
    ) {
        self.app.update(window, actions, commands);
    }

    fn record(&self, frame: Frame<'_, S::Action>) {
        self.records.set(self.records.get() + 1);
        self.app.record(frame);
    }
}

#[expect(clippy::print_stdout, reason = "a failure shows the page it came from")]
fn audit_page<S: App>(label: &str, budget: u64, open: impl Fn(Assets) -> S) {
    println!("{label}");
    let mut app = None;
    audit_compose_frames(budget, |frontend| {
        let app = app.get_or_insert_with(|| Counted {
            app: open(frontend.assets()),
            records: Cell::new(0),
        });
        frontend.frame_app(app)
    });
    let recorded = app.expect("the audit ran").records.get();
    // A page with a paint-only animation, as Materials and Motion, records in its first frames
    // alone, and the window audits its paint.
    assert!(recorded > 0, "{label} recorded no frame");
}

/// `frame` audited on a composing harness at the bench surface, [`WARMUP_FRAMES`] warmed, then
/// [`MEASURE_FRAMES`] measured, 16 ms apart, so an animated scene composes at a new angle each frame;
/// a frame that paints less than the whole is composed whole after it.
fn audit_compose_frames<A: 'static>(
    budget: u64,
    mut frame: impl FnMut(&mut Harness<A>) -> FrameReport,
) {
    let mut frontend = Harness::builder(BENCH_SURFACE)
        .actions()
        .system_scale(BENCH_DPR)
        .depth(HarnessDepth::Compose)
        .build();
    Audit::new()
        .warmup(WARMUP_FRAMES)
        .frames(MEASURE_FRAMES)
        .budget(budget)
        .run_frames(|| {
            frontend.advance(Duration::from_millis(16));
            if frame(&mut frontend).paint != FramePaint::Full {
                frontend.paint_full();
            }
        });
}
