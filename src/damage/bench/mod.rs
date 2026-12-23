//! DamageEngine regression bench: whole CPU frames (record through damage, no encode or GPU) over
//! a ~1056-node grid on each `Damage` path, shape-count churn, a raised sibling's paint-order
//! inversion, and the three `DamageRegion::add` branches, with text measured by the mono
//! fallback; and whole GPU frames of production's decision on the damage sweep's scenarios.

pub(crate) mod sweep;

use crate::bench::backends::{Backend, Backends};
use crate::bench::case_group::CaseGroup;
use crate::bench::kind::{Kind, Scale};
use crate::bench::scene::Scene;
use crate::cascade::plane_backdrop::PlaneBackdrop;
use crate::damage::Damage;
use crate::damage::backdrop_walk::BackdropWalk;
use crate::damage::bench::sweep::player::{PlayedFrame, Player};
use crate::damage::bench::sweep::policy::Policy;
use crate::damage::bench::sweep::scenario::named;
use crate::damage::bench::sweep::stage::Stage;
use crate::damage::dirty_backdrops::DirtyBackdrops;
use crate::damage::region::DamageRegion;
use crate::display::system_scale::SystemScale;
use crate::host::harness::Harness;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::backdrop_key::BackdropKey;
use crate::primitives::identity::backdrop_keys::BackdropKeys;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::math::libm_ext::Libm;
use crate::primitives::paint::chrome::Chrome;
use crate::shape::Shape;
use crate::ui::Ui;
use crate::ui::bench::TIMING;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::panel::Panel;
use criterion::Criterion;
use std::hint::black_box;

const SURFACE: glam::UVec2 = glam::UVec2::new(1280, 800);
const ROW_BG: RgbaF32 = RgbaF32::srgb(0.1, 0.1, 0.12);
const COLS: usize = 32;
const ROWS: usize = 32;

/// The surface that holds the whole of [`build_grid`]'s grid at scale 2: each track with its gap,
/// inside the padding.
const GRID_SURFACE: glam::UVec2 = glam::UVec2::new(
    2 * (4 + COLS as u32 * 32 - 2 + 4),
    2 * (4 + ROWS as u32 * 22 - 2 + 4),
);

/// 32x32 grid of small frames in a vstack (a dashboard workload), cell `i` filled `fill(i)`. Id
/// salts keep identity stable so damage diffs against the right `prev`. With `row_bg`, every row
/// paints, so on a stable frame the subtree-skip fires at each row.
fn build_grid(ui: &mut Ui, row_bg: Option<RgbaF32>, fill: impl Fn(usize) -> RgbaF32) {
    Panel::vstack()
        .id_salt("root")
        .gap(2.0)
        .padding(4.0)
        .size(SizeSpec::FILL)
        .show(ui, |ui| {
            for r in 0..ROWS {
                let mut row = Panel::hstack()
                    .id_salt(("row", r))
                    .gap(2.0)
                    .size((Sizing::FILL, Sizing::fixed(20.0)));
                if let Some(bg) = row_bg {
                    row = row.chrome(Chrome::new(bg));
                }
                row.show(ui, |ui| {
                    for c in 0..COLS {
                        Block::new()
                            .id_salt(("cell", r, c))
                            .size((Sizing::fixed(30.0), Sizing::FILL))
                            .chrome(Chrome::new(fill(r * COLS + c)))
                            .show(ui);
                    }
                });
            }
        });
}

/// [`build_grid`] with the cells in `hot` filled `hot_color` and the rest a fixed gray.
fn build_hot(ui: &mut Ui, row_bg: Option<RgbaF32>, hot: &[usize], hot_color: RgbaF32) {
    build_grid(ui, row_bg, |i| {
        if hot.contains(&i) {
            hot_color
        } else {
            RgbaF32::srgb(0.2, 0.2, 0.25)
        }
    });
}

fn damage_kind(h: &Harness) -> &'static str {
    match Damage::new(h.collapsed_damage()) {
        None => "skip",
        Some(Damage::Full) => "full",
        Some(Damage::Partial(_)) => "partial",
    }
}

/// Warms two frames so iterations land on the intended `Damage` path (the same closure twice for
/// `skip`, two variants for `partial`/`full`); otherwise the first iter is always `Full`.
fn warm_and_assert(
    h: &mut Harness,
    frame1: impl Fn(&mut Ui),
    frame2: impl Fn(&mut Ui),
    expect_kind: &str,
) {
    let _ = h.frame(&frame1);
    let _ = h.frame(&frame2);
    let kind = damage_kind(h);
    assert_eq!(kind, expect_kind, "warmup did not settle on {expect_kind}");
}

/// Runs frames until the paint-snapshot arena stops growing and returns the size it settled at. A
/// churn workload recycles blocks, so storage is flat after warm-up; the post-bench assertion
/// guards against tail-appending returning.
fn warm_until_arena_settles<B: FnMut(&mut Ui)>(
    h: &mut Harness,
    build: impl Fn(u32) -> B,
    from_frame: u32,
) -> ArenaSettle {
    const FLAT_FRAMES: u32 = 512;
    const MAX_FRAMES: u32 = 4096;

    let mut frame = from_frame;
    let mut settled_at = h.frames().damage().paints().slots.len();
    let mut flat = 0;
    while flat < FLAT_FRAMES && frame - from_frame < MAX_FRAMES {
        let _ = h.frame(build(frame));
        frame += 1;
        let now = h.frames().damage().paints().slots.len();
        flat = if now == settled_at { flat + 1 } else { 0 };
        settled_at = now;
    }
    assert!(
        flat >= FLAT_FRAMES,
        "the paint arena never stopped growing in {MAX_FRAMES} frames (at {settled_at} entries) \
         — block recycling is not reclaiming what the churn frees",
    );
    ArenaSettle {
        entries: settled_at,
        next_frame: frame,
    }
}

#[derive(Clone, Copy, Debug)]
struct ArenaSettle {
    entries: usize,
    next_frame: u32,
}

fn bench_workloads(group: &mut CaseGroup<'_>) {
    let cold = RgbaF32::srgb(0.2, 0.4, 0.8);
    let hot = RgbaF32::srgb(0.9, 0.4, 0.2);

    // Skip path: nothing dirty; non-painting rows, so the diff walks every painting leaf.
    group.bench_function(Backend::Cpu.case("skip"), |b| {
        let mut h = Harness::builder(GRID_SURFACE)
            .mono()
            .system_scale(SystemScale::new(2.0).unwrap())
            .build();
        warm_and_assert(
            &mut h,
            |ui| build_hot(ui, None, &[], cold),
            |ui| build_hot(ui, None, &[], cold),
            "skip",
        );
        b.iter(|| {
            let _ = h.frame(|ui| build_hot(ui, None, &[], cold));
            black_box(&h);
        });
    });

    // Skip path with painting rows: the subtree-skip fires at every row; compare against `skip`.
    group.bench_function(Backend::Cpu.case("skip_painted_rows"), |b| {
        let mut h = Harness::builder(GRID_SURFACE)
            .mono()
            .system_scale(SystemScale::new(2.0).unwrap())
            .build();
        warm_and_assert(
            &mut h,
            |ui| build_hot(ui, Some(ROW_BG), &[], cold),
            |ui| build_hot(ui, Some(ROW_BG), &[], cold),
            "skip",
        );
        assert!(
            h.frames().damage().counters().subtree_skips() > 0,
            "no subtree skips at all — fixture is broken",
        );
        b.iter(|| {
            let _ = h.frame(|ui| build_hot(ui, Some(ROW_BG), &[], cold));
            black_box(&h);
        });
    });

    group.bench_function(Backend::Cpu.case("single_button_change"), |b| {
        let mut h = Harness::builder(GRID_SURFACE)
            .mono()
            .system_scale(SystemScale::new(2.0).unwrap())
            .build();
        let cell = [42usize];
        warm_and_assert(
            &mut h,
            |ui| build_hot(ui, None, &cell, cold),
            |ui| build_hot(ui, None, &cell, hot),
            "partial",
        );
        let mut toggle = false;
        b.iter(|| {
            toggle = !toggle;
            let color = if toggle { hot } else { cold };
            let _ = h.frame(|ui| build_hot(ui, None, &cell, color));
            black_box(&h);
        });
    });

    // Partial multi-rect: two distant cells flip; the merge budget rejects (huge bbox waste).
    group.bench_function(Backend::Cpu.case("two_corner_change"), |b| {
        let mut h = Harness::builder(GRID_SURFACE)
            .mono()
            .system_scale(SystemScale::new(2.0).unwrap())
            .build();
        let cells = [0usize, (ROWS - 1) * COLS + (COLS - 1)];
        warm_and_assert(
            &mut h,
            |ui| build_hot(ui, None, &cells, cold),
            |ui| build_hot(ui, None, &cells, hot),
            "partial",
        );
        assert_eq!(h.damage_region().iter_rects().count(), 2);
        let mut toggle = false;
        b.iter(|| {
            toggle = !toggle;
            let color = if toggle { hot } else { cold };
            let _ = h.frame(|ui| build_hot(ui, None, &cells, color));
            black_box(&h);
        });
    });

    group.bench_function(Backend::Cpu.case("full_repaint"), |b| {
        let mut h = Harness::builder(GRID_SURFACE)
            .mono()
            .system_scale(SystemScale::new(2.0).unwrap())
            .build();
        let varying = |frame_n: u32| {
            move |ui: &mut Ui| {
                build_grid(ui, None, |i| {
                    let phase = (i as u32 + frame_n) as f32 * 0.013;
                    RgbaF32::srgb(
                        0.4 + phase.libm_sin() * 0.4,
                        0.4 + phase.libm_cos() * 0.4,
                        0.6,
                    )
                });
            }
        };
        let _ = h.frame(varying(0));
        let _ = h.frame(varying(1));
        assert_eq!(damage_kind(&h), "full");
        let mut frame_n = 2u32;
        b.iter(|| {
            frame_n = frame_n.wrapping_add(1);
            let _ = h.frame(varying(frame_n));
            black_box(&h);
        });
    });

    // Shape-count churn exercises the per-shape diff's grow/shrink/orphan path: `shape_churn_partial`
    // mutates one canvas per frame (like a graph canvas where ~1 connection changes),
    // `shape_churn_full` all of them. The arena settling is asserted during warmup so all-Skip
    // degeneration doesn't pass.

    // Logical surface 640x400: a 16x16 grid of 40x25 px canvases fits; a vstack would push most
    // off-surface.
    let canvas_body = |c: usize, count: u32, ui: &mut Ui| {
        Panel::vstack()
            .id(WidgetId::from_hash(("canvas", c)))
            .size((Sizing::fixed(40.0), Sizing::fixed(25.0)))
            .chrome(Chrome::new(RgbaF32::srgb(0.1, 0.1, 0.12)))
            .show(ui, |ui| {
                for s in 0..count {
                    ui.add_shape(
                        Shape::rect()
                            .at(Rect::new((s as f32) * 4.0, 2.0, 3.0, 20.0))
                            .corners(1.0),
                        RgbaF32::srgb(0.3 + (s as f32) * 0.05, 0.4, 0.6),
                    );
                }
            });
    };

    let build_grid_layout = |build_one: &dyn Fn(usize, &mut Ui), ui: &mut Ui| {
        const CANVAS_COLS: usize = 16;
        const CANVAS_ROWS: usize = 16;
        Panel::vstack()
            .id_salt("root")
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                for r in 0..CANVAS_ROWS {
                    Panel::hstack()
                        .id_salt(("row", r))
                        .size((Sizing::FILL, Sizing::fixed(25.0)))
                        .show(ui, |ui| {
                            for col in 0..CANVAS_COLS {
                                let c = r * CANVAS_COLS + col;
                                build_one(c, ui);
                            }
                        });
                }
            });
    };

    // Case A: 256 canvases in a 16x16 grid, one mutates per frame (rotating), flipping between 7
    // and 8 shapes: the common grow/shrink-by-one pattern.
    group.bench_function(Backend::Cpu.case("shape_churn_partial"), |b| {
        const CANVASES: usize = 256;
        const STABLE_COUNT: u32 = 8;

        let build = |frame_n: u32| {
            move |ui: &mut Ui| {
                let mutating = (frame_n as usize) % CANVASES;
                let one = |c: usize, ui: &mut Ui| {
                    let count = if c == mutating {
                        STABLE_COUNT - 1 + (frame_n & 1)
                    } else {
                        STABLE_COUNT
                    };
                    canvas_body(c, count, ui);
                };
                build_grid_layout(&one, ui);
            }
        };

        let mut h = Harness::builder(SURFACE)
            .mono()
            .system_scale(SystemScale::new(2.0).unwrap())
            .build();
        let settled = warm_until_arena_settles(&mut h, build, 0);
        assert!(
            settled.entries >= CANVASES * (STABLE_COUNT as usize - 1),
            "partial churn: arena underpopulated (len={}, expected >= {})",
            settled.entries,
            CANVASES * (STABLE_COUNT as usize - 1),
        );
        let mut frame_n = settled.next_frame;
        b.iter(|| {
            frame_n = frame_n.wrapping_add(1);
            let _ = h.frame(build(frame_n));
            black_box(&h);
        });
        // The regression guard: thousands of churn frames must not add one entry.
        assert_eq!(
            h.frames().damage().paints().slots.len(),
            settled.entries,
            "[shape_churn_partial] the arena grew over {} measured frames",
            frame_n - settled.next_frame,
        );
    });

    // Case B: full churn, measuring the per-shape diff merge cost; damage likely escalates to
    // `Full`, which is fine.
    group.bench_function(Backend::Cpu.case("shape_churn_full"), |b| {
        const CANVASES: usize = 256;
        const BASE_SHAPES: u32 = 4;
        const VARY_SHAPES: u32 = 4;

        let build = |frame_n: u32| {
            move |ui: &mut Ui| {
                let one = |c: usize, ui: &mut Ui| {
                    let count = BASE_SHAPES + (frame_n.wrapping_add(c as u32) % VARY_SHAPES);
                    canvas_body(c, count, ui);
                };
                build_grid_layout(&one, ui);
            }
        };

        let mut h = Harness::builder(SURFACE)
            .mono()
            .system_scale(SystemScale::new(2.0).unwrap())
            .build();
        let settled = warm_until_arena_settles(&mut h, build, 0);
        assert!(
            settled.entries >= CANVASES * BASE_SHAPES as usize,
            "full churn: arena underpopulated (len={}, expected >= {})",
            settled.entries,
            CANVASES * BASE_SHAPES as usize,
        );
        let mut frame_n = settled.next_frame;
        b.iter(|| {
            frame_n = frame_n.wrapping_add(1);
            let _ = h.frame(build(frame_n));
            black_box(&h);
        });
        assert_eq!(
            h.frames().damage().paints().slots.len(),
            settled.entries,
            "[shape_churn_full] the arena grew over {} measured frames",
            frame_n - settled.next_frame,
        );
    });
}

/// `atomic/damage/cpu/region_add/<branch>/<n>_in_<m>_out`: a region built from rects, once
/// for each branch of `DamageRegion::add`; and [`backdrop_walk`]'s cases.
pub(crate) fn atomic(c: &mut Criterion) {
    let mut group = Kind::Atomic.group(c, "damage", Scale::Sample);

    // One scenario per `DamageRegion::add` branch: **append** (8 disjoint rects, exactly under the
    // cap), **min_growth** (16 disjoint, min-growth from the 9th; the cliff vs `append` is the
    // cap-overflow cost), **cascade** (8 overlapping rects collapsing to 1).
    let cases: &[(&str, usize, Vec<Rect>)] = &[
        (
            "append",
            8,
            (0..8)
                .map(|i| Rect::new(i as f32 * 2000.0, 0.0, 5.0, 5.0))
                .collect(),
        ),
        (
            "min_growth",
            8,
            (0..16)
                .map(|i| Rect::new(i as f32 * 2000.0, 0.0, 5.0, 5.0))
                .collect(),
        ),
        (
            "cascade",
            1,
            (0..8)
                .map(|i| Rect::new(i as f32 * 5.0, 0.0, 10.0, 10.0))
                .collect(),
        ),
    ];

    for (label, want, rects) in cases {
        let retained = DamageRegion::from_rects(rects).iter_rects().count();
        assert_eq!(retained, *want, "{label} leaves another fold's branch");
        let case = format!("region_add/{label}/{}_in_{retained}_out", rects.len());
        group.bench_function(Backend::Cpu.case(&case), |b| {
            b.iter(|| black_box(DamageRegion::from_rects(rects).iter_rects().count()));
        });
    }
    backdrop_walk(&mut group);
    group.finish();
}

/// Sibling counts for the paint-order arms: a quadratic pair walk reads ~16x from one to the
/// other.
const ORDER_FANOUT: [usize; 2] = [128, 512];

/// `count` overlapping sibling frames under one parent, painted in `order`.
///
/// A `ZStack`, because stacking is the only case where raising one means anything and every
/// extent overlaps every other (the worst case); a list would overflow the viewport and tip
/// damage to `full`. Ids follow the content, not the slot, so reordering leaves rows
/// exact-matched and only their relative positions change.
fn build_ordered_siblings(ui: &mut Ui, order: &[usize]) {
    Panel::zstack()
        .id_salt("order-root")
        .size(SizeSpec::FILL)
        .show(ui, |ui| {
            for &i in order {
                Block::new()
                    .id_salt(("sib", i))
                    .size((Sizing::fixed(120.0), Sizing::fixed(60.0)))
                    .chrome(Chrome::new(RgbaF32::srgb(0.2, 0.2, 0.25)))
                    .show(ui);
            }
        });
}

/// Raises one child to the front, as clicking a node on a graph canvas does.
///
/// Once `has_order_inversion` fires, `emit_inverted_overlaps` damages in `O(n log n)`; these arms
/// catch a return to enumerating every `(j1, j2)` pair, which reads ~16x from one fanout to the
/// other. Each iteration alternates orders so every frame trips the inversion.
fn bench_paint_order_inversion(group: &mut CaseGroup<'_>) {
    for count in ORDER_FANOUT {
        group.bench_function(Backend::Cpu.case(&format!("paint_order_{count}")), |b| {
            let flat: Vec<usize> = (0..count).collect();
            let mut raised = flat.clone();
            let last = raised.pop().expect("fanout is non-empty");
            raised.insert(0, last);

            let mut h = Harness::builder(SURFACE).mono().build();
            warm_and_assert(
                &mut h,
                |ui| build_ordered_siblings(ui, &flat),
                |ui| build_ordered_siblings(ui, &raised),
                "partial",
            );
            let mut flipped = false;
            b.iter(|| {
                flipped = !flipped;
                let order = if flipped { &raised } else { &flat };
                let _ = h.frame(|ui| build_ordered_siblings(ui, order));
                black_box(h.collapsed_damage());
            });
        });
    }
}

/// `integration/damage/cpu/<workload>` and `integration/damage/cpu/paint_order_<count>`: whole
/// CPU frames, record through damage, on each `Damage` path, under shape churn, and with one
/// raised sibling inverting paint order.
pub(crate) fn integration(c: &mut Criterion) {
    let mut group = Kind::Integration.group(c, "damage", Scale::Sample);
    bench_workloads(&mut group);
    bench_paint_order_inversion(&mut group);
    group.finish();
}

/// `atomic/damage/cpu/backdrop_walk/<backdrops>/<rects>`: the forward walk over `backdrops`
/// backdrops in a row against `rects` raw rects, each painted after the backdrop before it and
/// touching no footprint, so every backdrop scans every rect before it and none goes stale: the
/// walk's worst case.
fn backdrop_walk(group: &mut CaseGroup<'_>) {
    for backdrops in [1u32, 8, 64] {
        for rects in [1u32, 16, 256] {
            let case = format!("backdrop_walk/{backdrops}/{rects}");
            group.bench_function(Backend::Cpu.case(&case), |b| {
                let rows: Vec<(u64, PlaneBackdrop)> = (0..backdrops)
                    .map(|i| {
                        let rect = Rect::new(i as f32 * 20.0, 0.0, 10.0, 10.0);
                        let key = BackdropKey {
                            owner: WidgetId::from_hash(i),
                            shape: 0,
                        };
                        let backdrop = PlaneBackdrop {
                            footprint: rect.inflated(4.0),
                            ..PlaneBackdrop::fixture(key, 2 * i + 1, rect)
                        };
                        (BackdropWalk::position(0, backdrop.row), backdrop)
                    })
                    .collect();
                let mut keys = BackdropKeys::default();
                keys.refill(rows.iter().map(|(_, backdrop)| backdrop.key));
                let mut walk = BackdropWalk::default();
                let mut raw = Vec::new();
                let fill = |walk: &mut BackdropWalk, raw: &mut Vec<Rect>| {
                    walk.start_over(&keys);
                    raw.clear();
                    for r in 0..rects {
                        walk.mark(raw.len(), BackdropWalk::position(0, 2 * (r % backdrops)));
                        raw.push(Rect::new(r as f32, 500.0, 4.0, 4.0));
                    }
                };
                // The first walk holds no backdrop, so every one is new and stale.
                fill(&mut walk, &mut raw);
                let _ = walk.walk_over(&rows, &mut raw);
                fill(&mut walk, &mut raw);
                assert!(walk.walk_over(&rows, &mut raw));
                assert_eq!(
                    *walk.dirty(),
                    DirtyBackdrops::default(),
                    "no backdrop goes stale"
                );
                b.iter(|| {
                    fill(&mut walk, &mut raw);
                    black_box(walk.walk_over(&rows, &mut raw))
                });
            });
        }
    }
}

/// The scenarios of the sweep kept as regression cases: one decision of each kind production
/// makes, so a change to the renderer that moves one shows in a plain `cargo bench-all`.
pub(crate) const POLICY_CASES: [&str; 8] = [
    "pair/l_touching",
    "pair/l_overlap",
    "pair/cross_strips",
    "pair/rows_gap1",
    "pair/icons_gap400",
    "triple/cluster_outlier",
    "seq/oscillate_39_41",
    "seq/spike_1_in_16",
];

/// `integration/damage_policy/gpu/<scenario>`: a frame of a sweep scenario over the scene, as
/// production decides it, on the desktop's present path. A cycle's frames take turns.
pub(crate) fn policy<S: Scene>(c: &mut Criterion, backends: &Backends) {
    let Some(backend) = backends.gpu() else {
        return;
    };
    let mut group = Kind::Integration.group(c, "damage_policy", Scale::Frame);
    for name in POLICY_CASES {
        group.bench_function(backend.case(name), |b| {
            let stage = Stage::SCENE;
            let raw = stage.raw_frames(&named(name));
            let facts = stage.facts::<S>();
            let frames: Vec<PlayedFrame> = raw
                .iter()
                .map(|rects| PlayedFrame::new(&Policy::PRODUCTION.decide(rects, &facts), rects))
                .collect();
            let mut player = Player::<S>::new(backends.device(TIMING), stage);
            player.settle(&frames);
            let mut at = 0;
            b.iter(|| {
                player.play(&frames[at]);
                at = (at + 1) % frames.len();
            });
        });
    }
    group.finish();
}
