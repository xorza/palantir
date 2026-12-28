//! The cascade's two costs: a run over the scene (incremental after a paint-only or transform
//! change, and a forced full rebuild), and the hit test input runs per event against a disjoint
//! grid of interactive rows.

use std::hint::black_box;

use criterion::Criterion;
use glam::{UVec2, Vec2};

use crate::bench::backends::Backend;
use crate::bench::kind::{Kind, Scale};
use crate::bench::scene::{Scene, SceneFrame};
use crate::cascade::Cascade;
use crate::cascade::cascade_source::CascadeSource;
use crate::cascade::engine::CascadeEngine;
use crate::cascade::rows::entry_row::EntryRow;
use crate::cascade::rows::hit_row::HitRow;
use crate::display::Display;
use crate::display::system_scale::SystemScale;
use crate::host::harness::Harness;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::sense::Sense;

const ENTRY_COUNT: usize = 8192;
/// Tile pitch for the hit fixture's disjoint rects, and how many fit a row; `TILE` leaves a 2 px
/// gutter.
const TILE: f32 = 20.0;
const TILES_PER_ROW: usize = 64;
/// In a gutter: no rect contains it, so the scan runs to the end (full traversal).
const QUERY_MISS: Vec2 = Vec2::new(TILE - 1.0, TILE - 1.0);

/// Inside the last-pushed tile, top of paint order, so `hits_under`'s reverse scan matches first.
/// Pairs with [`QUERY_MISS`] to give a scan-length curve.
fn topmost_query(interactive_count: usize) -> Vec2 {
    let idx = interactive_count.saturating_sub(1);
    let x = (idx % TILES_PER_ROW) as f32 * TILE;
    let y = (idx / TILES_PER_ROW) as f32 * TILE;
    Vec2::new(x + TILE * 0.5, y + TILE * 0.5)
}
const FRAME_SIZE: UVec2 = UVec2::new(3840, 4800);
const DISPLAY_SCALE: f32 = 2.0;

#[derive(Clone, Copy, Debug)]
struct Density {
    label: &'static str,
    percent: usize,
}

/// Interactive shares of the [`ENTRY_COUNT`] rows: a busy UI, and every row.
/// None interactive scans nothing, so it is not an arm.
const DENSITIES: [Density; 2] = [
    Density {
        label: "10_percent",
        percent: 10,
    },
    Density {
        label: "100_percent",
        percent: 100,
    },
];

/// `density.percent` of [`ENTRY_COUNT`] rows are interactive, in a disjoint grid.
///
/// Disjoint matters: identical full-screen rects let `hits_under`'s reverse scan exit on the first
/// test at every density, measuring an early exit, not the traversal.
fn fixture(density: Density) -> Cascade {
    let interactive_count = ENTRY_COUNT * density.percent / 100;
    let mut cascade = Cascade::default();
    cascade.entries.reserve(ENTRY_COUNT);
    for idx in 0..ENTRY_COUNT {
        if idx < interactive_count {
            let x = (idx % TILES_PER_ROW) as f32 * TILE;
            let y = (idx / TILES_PER_ROW) as f32 * TILE;
            cascade.hits.push(HitRow {
                rect: Rect::new(x, y, TILE - 2.0, TILE - 2.0),
                widget_id: WidgetId::from_hash(idx),
                sense: Sense::HOVER | Sense::CLICK | Sense::SCROLL | Sense::PINCH,
                focusable: true,
                disabled: false,
            });
        }
        cascade.entries.push(EntryRow {
            rect: Rect::new(0.0, 0.0, 1280.0, 800.0),
            transform: TranslateScale::IDENTITY,
            disabled: false,
            invisible: false,
        });
    }
    cascade
}

#[derive(Clone, Copy, Debug)]
enum RunMutation {
    PaintOnly,
    Transform,
}

#[derive(Debug)]
struct CascadeRunFixture<A> {
    first: Harness<A>,
    second: Harness<A>,
    engine: CascadeEngine,
    cascade: Cascade,
    display: Display,
    use_second: bool,
}

impl<A: 'static> CascadeRunFixture<A> {
    fn new<S: Scene<Action = A>>(mutation: RunMutation) -> Self {
        let display = Display::from_physical(FRAME_SIZE, DISPLAY_SCALE);
        let first = record_fixture::<S>(|_| {});
        let second = record_fixture::<S>(|state| match mutation {
            RunMutation::PaintOnly => state.tick = 1,
            RunMutation::Transform => state.scroll = Vec2::new(1.5, 0.7),
        });
        let mut engine = CascadeEngine::default();
        let mut cascade = Cascade::default();
        engine.run(source_of(&first, display), &mut cascade);
        Self {
            first,
            second,
            engine,
            cascade,
            display,
            use_second: true,
        }
    }

    fn run_next(&mut self) {
        let source = if self.use_second {
            &self.second
        } else {
            &self.first
        };
        self.engine
            .run(source_of(source, self.display), &mut self.cascade);
        self.use_second = !self.use_second;
    }

    fn run_next_full(&mut self) {
        let source = if self.use_second {
            &self.second
        } else {
            &self.first
        };
        self.engine
            .run_full(source_of(source, self.display), &mut self.cascade);
        self.use_second = !self.use_second;
    }
}

/// Check that each run of one cycle of `step` walks the scene, by a full rebuild where `full` says,
/// else in place with no plane's patch given up halfway.
fn assert_walks<A: 'static>(
    fixture: &mut CascadeRunFixture<A>,
    full: bool,
    step: fn(&mut CascadeRunFixture<A>),
) {
    for _ in 0..2 {
        let rebuilds = fixture.engine.counters.full_rebuilds();
        let abandoned = fixture.engine.counters.abandoned_incrementals();
        step(fixture);
        let counters = &fixture.engine.counters;
        assert!(counters.ran(), "a run skipped");
        assert_eq!(counters.full_rebuilds() - rebuilds, u32::from(full));
        assert_eq!(counters.abandoned_incrementals(), abandoned);
    }
}

/// What the frame hands each run; the run builds its key from it, so the cost is what a frame pays.
fn source_of<A: 'static>(h: &Harness<A>, display: Display) -> CascadeSource<'_> {
    CascadeSource {
        forest: h.ui().forest(),
        layout: h.ui().layout(),
        display,
        font_epoch: h.ui().font_epoch(),
    }
}

fn record_fixture<S: Scene>(prepare: impl FnOnce(&mut SceneFrame<S>)) -> Harness<S::Action> {
    let mut h = Harness::builder(FRAME_SIZE)
        .system_scale(SystemScale::new(DISPLAY_SCALE).unwrap())
        .actions()
        .build();
    let mut state = SceneFrame::open(h.assets());
    prepare(&mut state);
    let _ = h.frame_app(&mut state);
    h
}

/// The cascade's run and the hit test it serves.
pub(crate) fn atomic<S: Scene>(c: &mut Criterion) {
    run::<S>(c);
    hit_test(c);
}

/// `atomic/cascade/cpu/<mutation>`: the cascade run alone over the scene, incremental
/// after a paint-only or a transform change, and a forced full rebuild.
fn run<S: Scene>(c: &mut Criterion) {
    let mut group = Kind::Atomic.group(c, "cascade", Scale::Sample);
    for (label, mutation) in [
        ("paint_only", RunMutation::PaintOnly),
        ("transform", RunMutation::Transform),
    ] {
        group.bench_function(Backend::Cpu.case(label), |b| {
            let mut fixture = CascadeRunFixture::new::<S>(mutation);
            assert_walks(&mut fixture, false, CascadeRunFixture::run_next);
            b.iter(|| {
                fixture.run_next();
                black_box(&fixture.cascade);
            });
        });
    }
    group.bench_function(Backend::Cpu.case("full_rebuild"), |b| {
        let mut fixture = CascadeRunFixture::new::<S>(RunMutation::Transform);
        assert_walks(&mut fixture, true, CascadeRunFixture::run_next_full);
        b.iter(|| {
            fixture.run_next_full();
            black_box(&fixture.cascade);
        });
    });
    group.finish();
}

/// `atomic/hit_test/cpu/<test>/<query>/<density>`: one hit test against [`ENTRY_COUNT`] rows, a
/// share of them interactive in a disjoint grid. `topmost` exits on the first row and stays flat;
/// `miss` traverses every row and scales: the gap is the scan a spatial index would remove.
fn hit_test(c: &mut Criterion) {
    let mut group = Kind::Atomic.group(c, "hit_test", Scale::Sample);
    for density in DENSITIES {
        let interactive = ENTRY_COUNT * density.percent / 100;
        for (query_label, query) in [
            ("topmost", topmost_query(interactive)),
            ("miss", QUERY_MISS),
        ] {
            let case =
                |test: &str| Backend::Cpu.case(&format!("{test}/{query_label}/{}", density.label));
            group.bench_function(case("targets"), |b| {
                let cascade = fixture(density);
                b.iter(|| black_box(cascade.hit_test_targets(black_box(query))));
            });
            group.bench_function(case("click_focus"), |b| {
                let cascade = fixture(density);
                b.iter(|| black_box(cascade.hit_test_press(black_box(query))));
            });
        }
    }
    group.finish();
}
