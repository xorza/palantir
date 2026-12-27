//! Pure-input dispatch throughput: a grid of buttons over a scroll view over overlapping regions,
//! warmed through two frames, then `on_input` events streamed without recording a frame. Each event
//! walks the rows under the pointer from the top, `Cascade::hit_test_targets`, and nothing here
//! pinches, so a walk goes through the overlaps to the last.
//!
//! A press and its release never share a frame (see `InputQueue`), so a case that clicks closes
//! the input frame between them; otherwise every later event would queue behind the release.
//!
//! Cases, each under `atomic/input/cpu/`:
//! - `pointer_move_still`: one `PointerMoved` inside the button it was over.
//! - `pointer_move_crossing`: one `PointerMoved` onto another button.
//! - `click_stream`: press, input frame, release, input frame, on another button each, so focus
//!   moves.
//! - `scroll_stream`: pixel scrolls against a scroll target.
//! - `mixed_stream`: interleaved moves, scroll and an occasional click, one input frame per burst.

use std::array;
use std::hint::black_box;

use criterion::Criterion;
use glam::{UVec2, Vec2};

use crate::bench::backends::Backend;
use crate::bench::kind::{Kind, Scale};
use crate::display::system_scale::SystemScale;
use crate::host::harness::Harness;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::math::libm_ext::Libm;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::button::Button;
use crate::widgets::panel::Panel;
use crate::widgets::scroll::Scroll;
use crate::widgets::text::Text;

const SIZE: UVec2 = UVec2::new(1280, 800);
const SCALE: SystemScale = SystemScale::new(2.0).unwrap();
const OVERLAP_LAYERS: usize = 64;
const GRID_COLS: usize = 12;
const GRID_ROWS: usize = 8;
const CELLS: usize = GRID_COLS * GRID_ROWS;

fn cell_id(cell: usize) -> WidgetId {
    WidgetId::from_hash(("input-bench-cell", cell))
}

fn scroll_id() -> WidgetId {
    WidgetId::from_hash("input-bench-scroll")
}

fn build_ui(ui: &mut Ui) {
    Panel::zstack()
        .auto_id()
        .size(SizeSpec::FILL)
        .show(ui, |ui| {
            // Every pointer position hits the worst-case reverse scan, with each filter populated.
            Panel::zstack()
                .auto_id()
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    for i in 0..OVERLAP_LAYERS {
                        let sense = match i % 4 {
                            0 => Sense::HOVER,
                            1 => Sense::CLICK,
                            2 => Sense::CLICK | Sense::DRAG,
                            _ => Sense::SCROLL,
                        };
                        Block::new()
                            .id_salt(("ovl", i))
                            .sense(sense)
                            .size(SizeSpec::FILL)
                            .show(ui);
                    }
                });

            Scroll::both()
                .id(scroll_id())
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    Panel::vstack()
                        .auto_id()
                        .gap(0.0)
                        .size((Sizing::fixed(4000.0), Sizing::fixed(4000.0)))
                        .show(ui, |ui| {
                            for i in 0..64 {
                                Text::new("scroll content")
                                    .id_salt(("scrolltxt", i))
                                    .show(ui);
                            }
                            Block::new()
                                .auto_id()
                                .size((Sizing::fixed(4000.0), Sizing::fixed(4000.0)))
                                .show(ui);
                        });
                });

            Panel::vstack()
                .auto_id()
                .gap(0.0)
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    for r in 0..GRID_ROWS {
                        Panel::hstack()
                            .id_salt(("grid-row", r))
                            .gap(0.0)
                            .size(SizeSpec::FILL)
                            .show(ui, |ui| {
                                for c in 0..GRID_COLS {
                                    Button::new()
                                        .id(cell_id(r * GRID_COLS + c))
                                        .label("·")
                                        .size(SizeSpec::FILL)
                                        .show(ui);
                                }
                            });
                    }
                });
        });
}

/// The grid warmed under a pointer, and where each button's center is.
#[derive(Debug)]
struct Grid {
    h: Harness,
    centers: [Vec2; CELLS],
}

impl Grid {
    fn new() -> Self {
        let mut h = Harness::builder(SIZE).mono().system_scale(SCALE).build();
        // Two frames: the first builds the cascade, the second latches the scroll target.
        h.frame(build_ui);
        let centers = array::from_fn(|cell| {
            let rect = h.ui().response_for(cell_id(cell)).layout_rect;
            rect.expect("the grid is laid out").center()
        });
        h.hover(centers[0]);
        h.frame(build_ui);
        let targets = h.ui().input().pointer.targets;
        assert_eq!(targets.hover, Some(cell_id(0)));
        assert_eq!(targets.scroll.y, Some(scroll_id()));
        Self { h, centers }
    }

    /// The center of the `i`th button of a walk along the rows, around from the last.
    const fn center(&self, i: usize) -> Vec2 {
        self.centers[i % CELLS]
    }

    /// Move the pointer to `at`, and whether that asks for a frame.
    fn moved(&mut self, at: Vec2) -> bool {
        self.h
            .on_input(InputEvent::PointerMoved(at))
            .repaint_requested
    }

    /// Click the `i`th button of the walk, each half in an input frame of its own.
    fn click(&mut self, i: usize) {
        self.h.press(self.center(i), PointerButton::Left);
        self.h.frames_mut().end_input_frame();
        self.h.release(PointerButton::Left);
        self.h.frames_mut().end_input_frame();
    }

    fn scroll(&mut self, delta: Vec2) -> bool {
        self.h
            .on_input(InputEvent::Scroll(WheelDelta::pixels(delta)))
            .repaint_requested
    }
}

/// `atomic/input/cpu/<stream>`: one event, or one burst between redraws, dispatched into a
/// warmed dense UI with no frame between.
pub(crate) fn atomic(c: &mut Criterion) {
    let mut group = Kind::Atomic.group(c, "input", Scale::Sample);
    group.bench_function(Backend::Cpu.case("pointer_move_still"), |b| {
        let mut grid = Grid::new();
        let mut i = 0_usize;
        let mut step = || {
            i = i.wrapping_add(1);
            grid.moved(grid.center(0) + Vec2::new((i % 8) as f32, 0.0))
        };
        assert!(
            (0..8).all(|_| !step()),
            "a move inside a button changes nothing"
        );
        b.iter(|| black_box(step()));
    });

    group.bench_function(Backend::Cpu.case("pointer_move_crossing"), |b| {
        let mut grid = Grid::new();
        let mut i = 0_usize;
        let mut step = || {
            i = i.wrapping_add(1);
            grid.moved(grid.center(i))
        };
        assert!((0..CELLS).all(|_| step()), "each move enters a button");
        b.iter(|| black_box(step()));
    });

    group.bench_function(Backend::Cpu.case("click_stream"), |b| {
        let mut grid = Grid::new();
        for i in 1..=CELLS {
            grid.click(i);
            assert_eq!(grid.h.ui().focused(), Some(cell_id(i % CELLS)), "click {i}");
        }
        let mut i = 0_usize;
        b.iter(|| {
            i = i.wrapping_add(1);
            grid.click(i);
        });
    });

    group.bench_function(Backend::Cpu.case("scroll_stream"), |b| {
        let mut grid = Grid::new();
        let mut i: u32 = 0;
        let mut step = || {
            let t = i as f32 * 0.05;
            i = i.wrapping_add(1);
            grid.scroll(Vec2::new(t.libm_cos() * 5.0, (t * 0.7).libm_cos() * 5.0))
        };
        assert!((0..8).all(|_| step()), "each scroll reaches its target");
        b.iter(|| black_box(step()));
    });

    group.bench_function(Backend::Cpu.case("mixed_stream"), |b| {
        let mut grid = Grid::new();
        let mut i = 0_usize;
        b.iter(|| {
            let crossed = [i + 1, i + 2, i + 3].map(|at| grid.moved(grid.center(at)));
            assert_eq!(crossed, [true; 3], "each move enters a button");
            assert!(grid.scroll(Vec2::new(0.0, 3.0)));
            if i.is_multiple_of(16) {
                grid.click(i + 3);
            }
            grid.h.frames_mut().end_input_frame();
            i = (i + 3) % (16 * CELLS);
        });
    });
    group.finish();
}
