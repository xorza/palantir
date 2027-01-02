//! Fixtures that push shape *count* and *variety* through a whole frame; the other widget
//! fixtures push structure.
//!
//! **These encode and compose.** `Audit::run` drives a `Harness`, which stops at damage; these use
//! a compose-depth `Harness`, running the deviceless frontend on every painting frame,
//! from `add_shape` to the render buffer. No device, so the budget is strict zero; real-adapter
//! cost is `gates::on_gpu`'s.
use palantir::glam::Vec2;
use palantir::internals::{NoopPaint, Ui};
use palantir::{
    Block, Chrome, Configure, FramePaint, GpuView, Grid, IconPaint, Mesh, Panel, RgbaF32, Shape,
    Sizing, Stroke, Track, TranslateScale,
};

use crate::fixtures::parked_icons::ParkedIcons;
use crate::harness;
use crate::harness::Audit;

/// Distinct nudge positions: more than one so damage is full every frame, few
/// enough that the tree isn't culled off the surface.
const NUDGE_POSS: u32 = 4;

/// Whole nudge cycles of warmup; the scene cycles, so the probe could settle
/// before its widest frame (see `Warmup::Probe`).
const WARMUP_CYCLES: u32 = 4;

/// Frames of `scene` through the deviceless frontend, nudged one pixel sideways each frame so
/// every shape is re-encoded.
///
/// **The nudge makes this an audit of the frontend:** a still tree damages nothing, so encode and
/// compose would never run. The record side is not free: the transform folds into the
/// node hash, so the measure cache misses and layout re-runs. These are whole-frame numbers.
#[track_caller]
fn frontend_audit(mut scene: impl FnMut(&mut Ui)) {
    let mut frontend = harness::new_compose();
    let mut step = 0u32;
    Audit::new()
        .warmup((WARMUP_CYCLES * NUDGE_POSS) as usize)
        .run_frames(|| {
            step = (step + 1) % NUDGE_POSS;
            let report = frontend.frame(|ui| {
                Panel::zstack()
                    .auto_id()
                    .size(Sizing::FILL)
                    .transform(TranslateScale::from_translation(Vec2::new(
                        step as f32,
                        0.0,
                    )))
                    .show(ui, |ui| scene(ui));
            });
            // A small scene repaints partially, still encoding every shape the nudge moved.
            assert_ne!(report.paint, FramePaint::Skip, "the frame repaints");
        });
}

/// 16x16 grid of `Block`s: 256 quads re-encoded every frame, stressing the
/// encoder's and `RenderBuffer.quads`' capacity reuse.
#[test]
fn many_rects_compose_alloc_free() {
    frontend_audit(|ui| {
        Grid::new()
            .auto_id()
            .cols(&[Track::FILL; 16])
            .rows(&[Track::FILL; 16])
            .size(Sizing::FILL)
            .show(ui, |grid| {
                for r in 0..16u16 {
                    for c in 0..16u16 {
                        grid.cell((r, c), |ui| {
                            Block::new()
                                .id_salt((r, c))
                                .chrome(Chrome::new(RgbaF32::WHITE))
                                .show(ui)
                        });
                    }
                }
            });
    });
}

/// Static polyline pushed every frame. Slice borrows are copied into the
/// window's record store at `add_shape`, so the closure can hold the `Vec`.
/// Pins the composer's polyline point / index / direction scratch reuse.
#[test]
fn polyline_static_alloc_free() {
    let points: Vec<Vec2> = (0..32)
        .map(|i| Vec2::new(i as f32 * 20.0, 100.0 + (i as f32).sin() * 30.0))
        .collect();
    frontend_audit(move |ui| {
        Panel::vstack().auto_id().size(Sizing::FILL).show(ui, |ui| {
            ui.add_shape(Shape::polyline(&points), Stroke::new(RgbaF32::WHITE, 2.0));
        });
    });
}

/// Static `Mesh` pushed every frame via `Ui::add_shape`; vertex and index bytes
/// are copied into the tree's mesh arena. Pins that mesh encoding doesn't
/// allocate at steady state.
#[test]
fn mesh_static_alloc_free() {
    let mesh = {
        let mut m = Mesh::with_capacity(3, 3);
        let a = m.add_vertex(Vec2::new(0.0, 0.0), RgbaF32::WHITE);
        let b = m.add_vertex(Vec2::new(100.0, 0.0), RgbaF32::WHITE);
        let c = m.add_vertex(Vec2::new(50.0, 100.0), RgbaF32::WHITE);
        m.add_triangle(a, b, c);
        m
    };
    frontend_audit(move |ui| {
        Panel::vstack().auto_id().size(Sizing::FILL).show(ui, |ui| {
            ui.add_shape(Shape::mesh(&mesh), RgbaF32::WHITE);
        });
    });
}

/// 200 icons per frame, each going record, encode, compose: a push onto
/// `RenderBuffer.icons` and nothing else. Rasters and atlas slots belong to the
/// backend, which this frontend never runs (`gates::on_gpu`'s scale ramp
/// reaches them).
/// The set is a [`ParkedIcons`], so a settled frame loads none.
#[test]
fn many_icons_compose_alloc_free() {
    let mut icons = ParkedIcons::default();

    frontend_audit(move |ui| {
        let chip = icons.chip(ui);
        Grid::new()
            .auto_id()
            .cols(&[Track::FILL; 20])
            .rows(&[Track::FILL; 10])
            .size(Sizing::FILL)
            .show(ui, |grid| {
                for r in 0..10u16 {
                    for c in 0..20u16 {
                        grid.cell((r, c), |ui| {
                            Panel::zstack().id_salt((r, c)).show(ui, |ui| {
                                ui.add_shape(Shape::rect(), IconPaint::new(chip));
                            })
                        });
                    }
                }
            });
    });
}

/// Four views of one painter, the first of which shows other params in every frame, so its row
/// updates, its shape is hashed anew and its target is drawn.
#[test]
fn gpu_views_alloc_free() {
    let mut frontend = harness::new_compose();
    let painter = frontend.assets().load_painter(NoopPaint);
    let mut frame = 0;
    Audit::new().run_frames(|| {
        frame += 1;
        let report = frontend.frame(|ui| {
            Panel::hstack().auto_id().size(Sizing::FILL).show(ui, |ui| {
                for i in 0..4 {
                    let params = if i == 0 { frame } else { 0 };
                    GpuView::new(&painter, params).id_salt(i).show(ui);
                }
            });
        });
        assert_ne!(report.paint, FramePaint::Skip, "the first view repaints");
    });
}
