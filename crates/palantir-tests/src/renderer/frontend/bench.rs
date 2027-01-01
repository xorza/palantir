//! Record to compose over [`ROWS`] blocks of repeated chrome: what a gradient fill costs the
//! frontend over a solid one.

use std::hint::black_box;
use std::time::Instant;

use criterion::{Criterion, Throughput};
use glam::{UVec2, Vec2};

use crate::bench::scene::{Scene, SceneFrame};
use palantir_core::internals::Ui;
use palantir_core::internals::{BENCH_DPR, BENCH_SURFACE};
use palantir_core::parts::{Damage, DamageRegion, RenderPlan};
use palantir_core::{
    Brush, Chrome, Configure, CubicBezier, FramePaint, Gradient, Rect, RgbaF32, Shape, Sizing,
    Stroke, TextShaper,
};
use palantir_host::{Harness, HarnessDepth};
use palantir_render::bench::backends::Backend;
use palantir_render::bench::case_group::CaseGroup;
use palantir_render::bench::kind::{Kind, Scale};
use palantir_widgets::{Block, Canvas};

const ROWS: usize = 1_024;
/// Blocks a row of the sheet, and a block's side: 32 × 32 blocks of 8 px, none over another, as
/// blocks on one spot compose to the last alone.
const SHEET_COLS: usize = 32;
const BLOCK: f32 = 8.0;
const PHYSICAL: UVec2 = UVec2::new(256, 256);

#[derive(Clone, Copy, Debug)]
enum FillCase {
    Solid,
    Gradient,
}

impl FillCase {
    const ALL: [Self; 2] = [Self::Solid, Self::Gradient];

    const fn label(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Gradient => "gradient",
        }
    }

    fn chrome(self) -> Chrome {
        let fill = match self {
            Self::Solid => Brush::Solid(RgbaF32::srgb(0.12, 0.24, 0.48)),
            Self::Gradient => {
                Gradient::linear(0.5, [RgbaF32::hex(0x1a1a2e), RgbaF32::hex(0x4c5cdb)]).into()
            }
        };
        Chrome::new(fill)
    }
}

#[derive(Debug)]
struct ChromeBench {
    h: Harness,
    start: Instant,
}

impl ChromeBench {
    fn new() -> Self {
        Self {
            h: Harness::builder(PHYSICAL)
                .shaper(TextShaper::mono())
                .depth(HarnessDepth::Compose)
                .build(),
            start: Instant::now(),
        }
    }

    fn frame(&mut self, fill_case: FillCase) -> usize {
        let chrome = fill_case.chrome();
        self.h.set_time(self.start.elapsed());
        let report = self.h.frame(|ui| {
            Canvas::new()
                .id_salt("sheet")
                .size(Sizing::FILL)
                .show(ui, |canvas| {
                    for idx in 0..ROWS {
                        let cell = Vec2::new((idx % SHEET_COLS) as f32, (idx / SHEET_COLS) as f32);
                        canvas.at(cell * BLOCK, |ui| {
                            Block::new()
                                .id_salt(idx)
                                .size((BLOCK, BLOCK))
                                .chrome(chrome.clone())
                                .show(ui)
                        });
                    }
                });
        });
        if report.paint == FramePaint::Skip {
            self.h.paint_full();
        }
        self.h.render_buffer().quads.len()
    }
}

/// `integration/frontend/cpu/repeated_chrome/<fill>`: record to compose over [`ROWS`] blocks,
/// solid and gradient filled. Per block.
pub(crate) fn integration(c: &mut Criterion) {
    let mut group = Kind::Integration.group(c, "frontend", Scale::Sample);
    group.throughput(Throughput::Elements(ROWS as u64));
    for fill_case in FillCase::ALL {
        let case = format!("repeated_chrome/{}", fill_case.label());
        group.bench_function(Backend::Cpu.case(&case), |b| {
            let mut fixture = ChromeBench::new();
            for _ in 0..4 {
                assert_eq!(fixture.frame(fill_case), ROWS, "{case}: a quad a block");
            }
            let expected_gradients = match fill_case {
                FillCase::Solid => 0,
                FillCase::Gradient => 1,
            };
            assert_eq!(
                fixture.h.ui().forest().record_store.gradients.records.len(),
                expected_gradients,
            );
            b.iter(|| black_box(fixture.frame(fill_case)));
        });
    }
    group.finish();
}

/// Frames the scene takes to reach a look at rest, its theme built on the first.
const SETTLE_FRAMES: u32 = 3;

/// `atomic/encode/cpu/<arm>`: encode and compose alone over the scene, its tree recorded
/// and laid out once: `full` builds the whole screen's draw list, `partial` the one the
/// counter's tick plans; and [`partial_nodes`]'s cases. Per draw group built.
pub(crate) fn atomic<S: Scene>(c: &mut Criterion) {
    let mut group = Kind::Atomic.group(c, "encode", Scale::Sample);
    for (label, partial) in [("full", false), ("partial", true)] {
        group.bench_function(Backend::Cpu.case(label), |b| {
            let mut h = Harness::builder(BENCH_SURFACE)
                .system_scale(BENCH_DPR)
                .depth(HarnessDepth::Compose)
                .actions()
                .build();
            let mut state = SceneFrame::<S>::open(h.assets());
            for _ in 0..SETTLE_FRAMES {
                h.frame_app(&mut state);
            }
            state.tick += 1;
            let recorded = h.step_recorded(&mut state);
            let plan = if partial {
                recorded.plan.expect("a tick paints")
            } else {
                RenderPlan {
                    clear: h.ui().theme().window_bg,
                    damage: Damage::Full,
                }
            };
            assert_eq!(
                matches!(plan.damage, Damage::Partial(_)),
                partial,
                "encode/{label}: the plan"
            );
            let mut build = || h.rebuild(plan).runs.len();
            let runs = build();
            assert!(runs > 0, "encode/{label}: no run built");
            b.iter(|| black_box(build()));
        });
    }
    partial_nodes(&mut group);
    group.finish();
}

const NODE_COLS: u32 = 64;
const NODE_CELL: f32 = 16.0;
const NODE_SURFACE: UVec2 = UVec2::new(1024, 1024);

/// The curves of [`partial_nodes`] the damage holds: 1 % of 4096.
const NODE_DAMAGED: u32 = 41;

/// `atomic/encode/cpu/partial_node_<count>`: encode and compose of a partial frame over one node
/// of `count` cubics, one a cell row by row, the damage on the first [`NODE_DAMAGED`]: what the
/// curves of a node outside its damage cost.
fn partial_nodes(group: &mut CaseGroup<'_>) {
    for count in [NODE_COLS * NODE_COLS, NODE_DAMAGED] {
        group.bench_function(Backend::Cpu.case(&format!("partial_node_{count}")), |b| {
            let mut h = Harness::builder(NODE_SURFACE)
                .shaper(TextShaper::mono())
                .depth(HarnessDepth::Compose)
                .build();
            let _ = h.frame(|ui| node_of_cubics(ui, count));
            let damaged = Rect::new(0.0, 0.0, NODE_DAMAGED as f32 * NODE_CELL, NODE_CELL);
            let plan = RenderPlan {
                clear: h.ui().theme().window_bg,
                damage: Damage::Partial(DamageRegion::from_rects(&[damaged]).unmeasured()),
            };
            let mut build = || h.rebuild(plan).curves.len();
            assert!(
                build() >= NODE_DAMAGED as usize,
                "encode/partial_node_{count}: a damaged curve is not built"
            );
            b.iter(|| black_box(build()));
        });
    }
}

fn node_of_cubics(ui: &mut Ui, count: u32) {
    Canvas::new()
        .id_salt("node-of-cubics")
        .size(Sizing::FILL)
        .show(ui, |canvas| {
            for i in 0..count {
                let cell = UVec2::new(i % NODE_COLS, i / NODE_COLS).as_vec2() * NODE_CELL;
                canvas.ui().add_shape(
                    Shape::cubic_bezier(CubicBezier {
                        p0: cell + Vec2::new(2.0, 8.0),
                        p1: cell + Vec2::new(5.0, 5.5),
                        p2: cell + Vec2::new(11.0, 10.5),
                        p3: cell + Vec2::new(14.0, 8.0),
                    }),
                    Stroke::new(RgbaF32::srgb(0.2, 0.8, 1.0), 2.0),
                );
            }
        });
}
