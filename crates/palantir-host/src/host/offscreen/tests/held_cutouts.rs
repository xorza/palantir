//! A shadow's corner tables, baked once and held in the atlas across frames, paint what a bake
//! from a clear paints.

use glam::{UVec2, Vec2};

use crate::host::offscreen::OffscreenHost;
use crate::internals::recorded_app;
use palantir_core::internals::Ui;
use palantir_core::{Chrome, Configure, Corners, Paint, RgbaF32, Shadow, SizeSpec, TextShaper};
use palantir_render::internals::headless_test_gpu;
use palantir_widgets::{Block, Canvas};

/// Thirty shadowed blocks of one radius and blur, and three of another, shifted `x` px right:
/// enough of each key's corners that a table pays for its bake (`CutoutPlan`).
fn scene(ui: &mut Ui, x: f32) {
    let blocks = (0..30)
        .map(|i| (i, 6.0, 3.0, 40.0 * (i % 6) as f32, 40.0 * (i / 6) as f32))
        .chain((30..33).map(|i| (i, 10.0, 6.0, 260.0, 20.0 + 70.0 * (i - 30) as f32)));
    blocks_at(ui, x, blocks);
}

fn blocks_at(ui: &mut Ui, x: f32, blocks: impl IntoIterator<Item = (u32, f32, f32, f32, f32)>) {
    Canvas::new()
        .auto_id()
        .size(SizeSpec::FILL)
        .show(ui, |ui, canvas| {
            for (i, r, sigma, at_x, at_y) in blocks {
                canvas.at(ui, (x + 12.0 + at_x, 12.0 + at_y), |ui| {
                    Block::new()
                        .id_salt(("shadowed", i))
                        .size(22.0)
                        .chrome(Chrome {
                            corners: Corners::all(r),
                            paint: Paint {
                                fill: RgbaF32::hex(0x30364a).into(),
                                shadow: Shadow::drop(
                                    RgbaF32::srgba(0.0, 0.0, 0.0, 0.7),
                                    Vec2::new(1.0, 3.0),
                                    sigma,
                                ),
                                ..Chrome::NONE.paint
                            },
                        })
                        .show(ui)
                });
            }
        });
}

/// A host that painted the blocks at each of five places, its atlas holding their tables from
/// the frames before, paints the last place as a new host paints it, from a clear.
#[test]
fn a_held_table_paints_what_a_fresh_bake_paints() {
    let gpu = headless_test_gpu();
    let host = || {
        let mut host = OffscreenHost::builder(gpu.handles())
            .shaper(TextShaper::test_mono())
            .build();
        host.set_window_bg(RgbaF32::WHITE);
        host
    };
    let size = UVec2::new(340, 240);
    let held = gpu.target("palantir.test.cutouts.held", size);
    let fresh = gpu.target("palantir.test.cutouts.fresh", size);
    let mut across = host();
    for step in 0..5 {
        let x = 1.25 * step as f32;
        across.frame(
            held.as_target(),
            &mut recorded_app(|ui: &mut Ui| scene(ui, x)),
        );
    }
    assert_eq!(
        across.device.backend.baked_cutout_tables(),
        2,
        "a table for each key the blocks' corners share"
    );
    host().frame(
        fresh.as_target(),
        &mut recorded_app(|ui: &mut Ui| scene(ui, 5.0)),
    );
    assert!(
        held.read_back() == fresh.read_back(),
        "the held tables paint other pixels"
    );
}

/// A frame's build places and releases its tables on the display frame its submit belongs to: the
/// first frame, display frame 0, places the table of the thirty blocks' key; the second, frame 1,
/// draws three blocks of another key alone, so its build places that key's table and releases the
/// first, both stamped 1. On the last submit's frame, the pool's until the submit moved it, both
/// were stamped 0, where an insert met that frame's dry latch.
#[test]
fn a_build_places_its_tables_on_its_submits_frame() {
    let gpu = headless_test_gpu();
    let mut host = OffscreenHost::builder(gpu.handles())
        .shaper(TextShaper::test_mono())
        .build();
    let target = gpu.target("palantir.test.cutouts.frame", UVec2::new(340, 240));
    let first = (0..30).map(|i| (i, 6.0, 3.0, 40.0 * (i % 6) as f32, 40.0 * (i / 6) as f32));
    host.frame(
        target.as_target(),
        &mut recorded_app(|ui: &mut Ui| {
            blocks_at(ui, 0.0, first.clone());
        }),
    );
    let last_uses = |host: &mut OffscreenHost| host.device.backend.cutout_placing().last_uses();
    assert_eq!(last_uses(&mut host), [0]);
    let second = (30..33).map(|i| (i, 10.0, 6.0, 260.0, 20.0 + 70.0 * (i - 30) as f32));
    host.frame(
        target.as_target(),
        &mut recorded_app(|ui: &mut Ui| {
            blocks_at(ui, 0.0, second.clone());
        }),
    );
    assert_eq!(last_uses(&mut host), [1, 1]);
}
