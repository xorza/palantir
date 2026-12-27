//! Frames: what brings one, what a frame costs, and how a still window costs nothing.

use std::time::Duration;

use palantir::glam::Vec2;
use palantir::widget::Recorder;
use palantir::{
    AddedShape, Align, BatchKind, Block, Button, Chrome, Configure, Corners, Key, MotionRole,
    PaintAnimation, Panel, Rect, RgbaF32, Shadow, Shape, Shortcut, Sizing, Stroke, Text, VAlign,
    Window, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::frame_counts::FrameCounts;
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::page::Page;
use crate::stage::inspector::{Choice, Inspector, Number, choice, field};
use crate::stage::{self, Demo, Preset};

/// What moves on the stage.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Moves {
    Nothing,
    Clock,
    Paint,
    Record,
}
const MOVES: [Choice<Moves>; 4] = [
    choice!("Nothing", Moves::Nothing),
    choice!("The hand, each second", Moves::Clock),
    choice!("The hand, painted alone", Moves::Paint),
    choice!("The hand, each frame", Moves::Record),
];

#[derive(Debug)]
pub(crate) struct Frames {
    moves: Moves,
    shadows: i32,
    blur: f32,
    since: FrameCounts,
}

impl Default for Frames {
    fn default() -> Self {
        Self {
            moves: Moves::Nothing,
            shadows: 0,
            blur: 24.0,
            since: FrameCounts::default(),
        }
    }
}

impl Demo for Frames {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Extend,
            seen_in: &[Page::Telemetry],
            apis: &[
                api!(Recorder::request_repaint),
                api!(Recorder::request_repaint_after),
                api!(AddedShape::animate),
                api!(PaintAnimation::turn),
                api!(Window::record_frame_idx),
                api!(Window::render_frame_idx),
                api!(Window::gpu_pass_stats),
                api!(type BatchKind),
            ],
        }),
        label: "Frames",
        blurb: "A frame comes when something asks for one, and paints only what changed.",
        gestures: &[
            Gesture::Chord(Shortcut::key(Key::F9)),
            Gesture::Chord(Shortcut::key(Key::F10)),
            Gesture::Chord(Shortcut::key(Key::F12)),
        ],
        source: source!("src/demos/extend/frames.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "At rest",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Each second",
            set: |d| {
                *d = Self {
                    moves: Moves::Clock,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Painted alone",
            set: |d| {
                *d = Self {
                    moves: Moves::Paint,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Recorded each frame",
            set: |d| {
                *d = Self {
                    moves: Moves::Record,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "A heavy pass",
            set: |d| {
                *d = Self {
                    moves: Moves::Record,
                    shadows: 200,
                    blur: 60.0,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        inspector.choice(field!(moves), &MOVES);
        inspector.group("Work for the GPU");
        inspector.count(field!(shadows), 0..=300);
        let blur = Number {
            range: 0.0..=80.0,
            step: 2.0,
            unit: " px",
        };
        inspector.number(field!(blur), blur);
    }

    fn stage(&self, ui: &mut Ui, _app: &AppState, k: Kit) {
        let seconds = ui.now().as_secs_f32();
        beside(ui, |ui| {
            clock(ui, k, |ui| {
                shadows(ui, self.shadows, self.blur);
                let turn = match self.moves {
                    Moves::Nothing | Moves::Paint => 0.0,
                    Moves::Clock => {
                        // One record as each second begins, and none between.
                        let left = 1.0 - seconds.fract();
                        ui.request_repaint_after(Duration::from_secs_f32(left));
                        seconds.floor() / 60.0
                    }
                    Moves::Record => {
                        ui.request_repaint();
                        seconds / 60.0
                    }
                };
                let hand = hand(ui, k, turn);
                if self.moves == Moves::Paint
                    && let Some(hand) = hand
                {
                    // The painter turns it. Nothing records, and one small rectangle repaints.
                    let turn = PaintAnimation::turn(0.0, 1.0).with_motion(MotionRole::Essential);
                    hand.animate(turn.with_period(Duration::from_secs(60)));
                }
            });
            // This card is as old as the record that drew it; its button brings a new one.
            let now = FrameCounts {
                recorded: ui.record_frame_idx(),
                painted: ui.render_frame_idx(),
            };
            costs(ui, k, now.since(self.since));
        });
    }
}

const CLOCK: f32 = 180.0;

fn beside(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Panel::hstack()
        .gap(M.space.xl)
        .child_align(Align::CENTER)
        .show(ui, body);
}

fn clock(ui: &mut Ui, k: Kit, body: impl FnOnce(&mut Ui)) {
    Panel::canvas()
        .size(CLOCK)
        .chrome(Chrome::rounded(k.t.ground, Corners::all(0.5 * CLOCK)))
        .show(ui, body);
}

/// The second hand at `turn` of its round; the canvas behind it gives it its place.
fn hand(ui: &mut Ui, k: Kit, turn: f32) -> Option<AddedShape<'_>> {
    let angle = turn * std::f32::consts::TAU;
    let tip = Vec2::new(angle.sin(), -angle.cos());
    let middle = Vec2::splat(0.5 * CLOCK);
    // As long behind the middle as before it, so its box turns about the clock's own center.
    let ends = [middle - tip * 70.0, middle + tip * 70.0];
    ui.add_shape(Shape::line(ends[0], ends[1]), Stroke::new(k.t.ink, 3.0))
}

/// `count` soft shadows, one over another.
fn shadows(ui: &mut Ui, count: i32, blur: f32) {
    let shadow = Shadow::drop(RgbaF32::BLACK.with_alpha(0.01), Vec2::ZERO, blur);
    let at = Rect::new(50.0, 50.0, CLOCK - 100.0, CLOCK - 100.0);
    for _ in 0..count {
        ui.add_shape(Shape::rect().at(at).corners(Corners::all(40.0)), shadow);
    }
}

/// The frames there were, and what the GPU took for the last by what it drew.
fn costs(ui: &mut Ui, k: Kit, counts: FrameCounts) {
    let stats = *ui.gpu_pass_stats();
    Panel::vstack()
        .size((Sizing::fixed(260.0), Sizing::HUG))
        .padding(M.space.lg)
        .gap(M.space.sm)
        .chrome(k.t.card())
        .show(ui, |ui| {
            for (label, count) in [("recorded", counts.recorded), ("painted", counts.painted)] {
                line(ui, k, label, |ui| {
                    let count = fmt!(ui, "{count}");
                    Text::new(count).style(&k.t.mono(k.t.ink)).show(ui);
                });
            }
            line(ui, k, "GPU pass", |ui| match stats.last_pass() {
                Some(pass) => micros(ui, k, pass),
                None => {
                    Text::new("not measured here")
                        .style(&k.t.caption())
                        .show(ui);
                }
            });
            for kind in BatchKind::ALL {
                if let (Some(pass), Some(took)) = (stats.last_pass(), stats.last_kind(kind)) {
                    line(ui, k, kind.label(), |ui| share(ui, k, took, pass));
                }
            }
            Button::new()
                .label("Count from here")
                .show(ui)
                .on_click(ui, |_| {
                    Action::app(|app| {
                        let now = app.frames;
                        stage::demo::<Frames>(app).since = now;
                    })
                });
        });
}

fn line(ui: &mut Ui, k: Kit, label: &'static str, body: impl FnOnce(&mut Ui)) {
    Panel::hstack()
        .id_salt(label)
        .gap(M.space.sm)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            Text::new(label)
                .style(&k.t.caption())
                .min_size((64.0, 0.0))
                .show(ui);
            body(ui);
        });
}

fn micros(ui: &mut Ui, k: Kit, time: Duration) {
    let time = fmt!(ui, "{:.0} µs", 1e6 * time.as_secs_f32());
    Text::new(time).style(&k.t.mono(k.t.ink_dim)).show(ui);
}

/// One kind's time, and a bar as long as its part of the pass.
fn share(ui: &mut Ui, k: Kit, took: Duration, pass: Duration) {
    let part = if pass.is_zero() {
        0.0
    } else {
        took.div_duration_f32(pass).min(1.0)
    };
    Block::new()
        .size((Sizing::fixed(1.0 + 90.0 * part), Sizing::fixed(6.0)))
        .chrome(Chrome::rounded(k.t.ink_dim, Corners::all(2.0)))
        .show(ui);
    micros(ui, k, took);
}

#[cfg(test)]
mod tests {
    use palantir::glam::UVec2;
    use palantir::{AgentWindow, Harness};

    use crate::demos::extend::frames::Frames;
    use crate::frame_counts::FrameCounts;
    use crate::page::Page;
    use crate::shell::Shell;
    use crate::stage::test_internals::{demo, set_preset};

    /// The button counts from the frame its click brings: that one is the first.
    #[test]
    fn the_count_starts_over() {
        let mut h = Harness::builder(UVec2::new(1000, 680))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Frames, h.assets());
        h.session(&mut shell).settle().unwrap();
        h.click("Count from here");
        h.frame_app(&mut shell);
        let since = |shell: &mut Shell| demo::<Frames, _>(shell, |frames| frames.since);
        let counted = FrameCounts::of(h.window()).since(since(&mut shell));
        assert_eq!((counted.recorded, counted.painted), (1, 1));
        h.frame_app(&mut shell);
        let counted = FrameCounts::of(h.window()).since(since(&mut shell));
        assert_eq!((counted.recorded, counted.painted), (2, 2));
    }

    /// At rest no frame follows, the clock's comes by its next second, and a hand recorded each
    /// frame asks for the next at once.
    #[test]
    fn each_mover_asks_for_the_frames_it_needs() {
        for (preset, at_once, later) in [
            ("At rest", false, false),
            ("Each second", false, true),
            ("Recorded each frame", true, false),
        ] {
            let mut h = Harness::builder(UVec2::new(1000, 680))
                .mono()
                .actions()
                .build();
            let mut shell = Shell::open(Page::Frames, h.assets());
            h.session(&mut shell).settle().unwrap();
            set_preset::<Frames>(&mut shell, preset);
            h.frame_app(&mut shell);
            h.frame_app(&mut shell);
            let report = h.frame_app(&mut shell);
            assert_eq!(report.repaint_requested, at_once, "{preset}");
            if !at_once {
                assert_eq!(report.repaint_at.is_some(), later, "{preset}");
            }
        }
    }
}
