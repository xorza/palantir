//! Layout alone over the scene: `atomic/layout/cpu/<arm>`, one run of measure and
//! arrange over the recorded tree, the measure cache warm (`cached`) or emptied first
//! (`forced_miss`). What [`integration/frame`](crate::ui::bench) pays for layout, apart from
//! record, cascade and paint. `grid_forced_miss`, `canvas_forced_miss` and `wrap_forced_miss` lay
//! out one panel alone, and `waterfall_forced_miss` one of an app's own.

use std::hint::black_box;

use criterion::Criterion;

use crate::bench::scene::{Scene, SceneFrame};
use palantir_core::internals::{BENCH_DPR, BENCH_SURFACE};
use palantir_core::internals::{Plane, Ui, Waterfall};
use palantir_core::parts::FrameLayout;
use palantir_core::widget::Widget;
use palantir_core::{Configure, GridCell, Sizing, Track};
use palantir_host::Harness;
use palantir_render::bench::backends::Backend;
use palantir_render::bench::case_group::CaseGroup;
use palantir_render::bench::kind::{Kind, Scale};
use palantir_widgets::{Block, Grid, Panel};

pub(crate) fn atomic<S: Scene>(c: &mut Criterion) {
    let mut group = Kind::Atomic.group(c, "layout", Scale::Sample);
    for (label, miss) in [("cached", false), ("forced_miss", true)] {
        group.bench_function(Backend::Cpu.case(label), |b| {
            let mut h = Harness::builder(BENCH_SURFACE)
                .system_scale(BENCH_DPR)
                .actions()
                .build();
            let mut state = SceneFrame::<S>::open(h.assets());
            h.frame_app(&mut state);
            let surface = h.ui().display().logical_rect();
            let mut out = FrameLayout::default();
            let run = |h: &mut Harness<S::Action>, out: &mut FrameLayout| {
                if miss {
                    h.frames_mut().layout_mut().cache.forget_all();
                } else {
                    h.frames_mut().layout_mut().forget_last_run();
                }
                h.frames_mut().run_layout(surface, out);
            };
            run(&mut h, &mut out);
            let rects = &out[Plane::MAIN].rect;
            assert!(
                rects.len() > 100,
                "the scene lays out {} rects",
                rects.len()
            );
            assert_eq!(
                *rects,
                h.ui().layout()[Plane::MAIN].rect,
                "the frame's own layout"
            );
            b.iter(|| {
                run(&mut h, &mut out);
                black_box(&out);
            });
        });
    }
    panel_forced_miss(&mut group, "grid_forced_miss", grid);
    panel_forced_miss(&mut group, "canvas_forced_miss", canvas);
    panel_forced_miss(&mut group, "wrap_forced_miss", wrap);
    panel_forced_miss(&mut group, "waterfall_forced_miss", waterfall);
    group.finish();
}

/// The case `label`: a frame of `panel` alone, laid out with nothing kept.
fn panel_forced_miss(group: &mut CaseGroup<'_>, label: &str, panel: fn(&mut Ui)) {
    group.bench_function(Backend::Cpu.case(label), |b| {
        let mut h = Harness::builder(BENCH_SURFACE)
            .system_scale(BENCH_DPR)
            .build();
        h.frame(panel);
        let surface = h.ui().display().logical_rect();
        let mut out = FrameLayout::default();
        let run = |h: &mut Harness, out: &mut FrameLayout| {
            h.frames_mut().layout_mut().cache.forget_all();
            h.frames_mut().run_layout(surface, out);
        };
        run(&mut h, &mut out);
        assert_eq!(
            out[Plane::MAIN].rect.len(),
            SIDE * SIDE + 2,
            "the frame's root, the panel and its children"
        );
        b.iter(|| {
            run(&mut h, &mut out);
            black_box(&out);
        });
    });
}

/// Blocks along each side of [`grid`] and of [`canvas`], and on each line of [`wrap`].
const SIDE: usize = 32;

/// A grid of Hug tracks, [`SIDE`] a side, a fixed block in each cell and none spanning.
fn grid(ui: &mut Ui) {
    Grid::new()
        .cols(&[Track::HUG; SIDE])
        .rows(&[Track::HUG; SIDE])
        .show(ui, |ui| {
            for row in 0..SIDE as u16 {
                for col in 0..SIDE as u16 {
                    Block::new()
                        .id_salt((row, col))
                        .size((8.0, 8.0))
                        .grid_cell(GridCell::at(row, col))
                        .show(ui);
                }
            }
        });
}

/// A canvas that hugs the blocks of [`grid`], each at a position of its own.
fn canvas(ui: &mut Ui) {
    Panel::canvas().show(ui, |ui| {
        for row in 0..SIDE as u16 {
            for col in 0..SIDE as u16 {
                Block::new()
                    .id_salt((row, col))
                    .size((8.0, 8.0))
                    .at((f32::from(col) * 8.0, f32::from(row) * 8.0))
                    .show(ui);
            }
        }
    });
}

/// A wrap stack of the blocks of [`grid`], [`SIDE`] on a line.
fn wrap(ui: &mut Ui) {
    Panel::wrap_hstack()
        .size((SIDE as f32 * 8.0, Sizing::HUG))
        .show(ui, |ui| {
            for idx in 0..SIDE * SIDE {
                Block::new().id_salt(idx).size((8.0, 8.0)).show(ui);
            }
        });
}

/// The blocks of [`wrap`] in a layout of an app's own. Four columns, as it looks through all of
/// them for each block, which at 32 takes most of the time.
fn waterfall(ui: &mut Ui) {
    let mut panel = Widget::placed().size((SIDE as f32 * 8.0, Sizing::HUG));
    let columns = Waterfall {
        columns: 4,
        gap: 0.0,
    };
    panel.place_by(ui, None, columns);
    panel.record(ui, None, |ui| {
        for idx in 0..SIDE * SIDE {
            Block::new().id_salt(idx).size((8.0, 8.0)).show(ui);
        }
    });
}
