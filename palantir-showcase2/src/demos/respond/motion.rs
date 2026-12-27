//! Motion: a tile sent from one end of its track to the other, and the course it took.

use std::time::Duration;

use palantir::Recording;
use palantir::glam::Vec2;
use palantir::widget::Recorder;
use palantir::{
    AddedShape, Animated, AnimationRequest, AnimationSpec, Block, Chrome, ClipMode, Configure,
    Corners, Easing, LineJoin, MotionRole, PaintAnimation, Panel, Rect, Sense, Shape, SizeSpec,
    Sizing, Stroke, Text, TranslateScale, WidgetId, fmt,
};

use crate::action::Ui;
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::stage::inspector::{Choice, Inspector, Number, choice, field};
use crate::stage::{self, Demo, Preset};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drive {
    Timed,
    Spring,
}
const DRIVES: [Choice<Drive>; 2] = [
    choice!("Duration", Drive::Timed),
    choice!("Spring", Drive::Spring),
];
const EASINGS: [Choice<Easing>; 5] = [
    choice!("Linear", Easing::Linear),
    choice!("Out, cubic", Easing::OutCubic),
    choice!("In and out, cubic", Easing::InOutCubic),
    choice!("Out, quartic", Easing::OutQuart),
    choice!("Out, past the end", Easing::OutBack),
];

#[derive(Debug)]
pub(crate) struct Motion {
    drive: Drive,
    seconds: f32,
    easing: Easing,
    stiffness: f32,
    damping: f32,
    essential: bool,
    turns: bool,
    /// The last run, or the one on its way; `None` until the tile is first sent.
    run: Option<Run>,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            drive: Drive::Spring,
            seconds: 0.6,
            easing: Easing::OutCubic,
            stiffness: 170.0,
            damping: 14.0,
            essential: true,
            turns: false,
            run: None,
        }
    }
}

impl Demo for Motion {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Respond,
            seen_in: &[],
            apis: &[
                api!(
                    Recorder::animate
                        as fn(&mut Recorder, AnimationRequest<f32>, AnimationSpec) -> Animated<f32>
                ),
                api!(AnimationSpec::duration),
                api!(AnimationSpec::spring),
                api!(type Easing),
                api!(MotionRole::Essential),
                api!(AddedShape::animate),
                api!(PaintAnimation::turn),
            ],
        }),
        label: "Motion",
        blurb: "A value on its way to a target, by the clock or on a spring; midway it can turn back.",
        gestures: &[Gesture::Act("click")],
        source: source!("src/demos/respond/motion.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Loose spring",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Tight spring",
            set: |d| {
                *d = Self {
                    stiffness: 400.0,
                    damping: 36.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Ease out",
            set: |d| {
                *d = Self {
                    drive: Drive::Timed,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Past the end",
            set: |d| {
                *d = Self {
                    drive: Drive::Timed,
                    easing: Easing::OutBack,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Turning",
            set: |d| {
                *d = Self {
                    turns: true,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        inspector.choice(field!(drive), &DRIVES);
        inspector.flag(field!(essential));
        inspector.flag(field!(turns));
        inspector.group("Duration");
        let seconds = Number {
            range: 0.1..=2.0,
            step: 0.1,
            unit: " s",
        };
        inspector.number(field!(seconds), seconds);
        inspector.choice(field!(easing), &EASINGS);
        inspector.group("Spring");
        let plain = |range, step| Number {
            range,
            step,
            unit: "",
        };
        inspector.number(field!(stiffness), plain(60.0..=600.0, 10.0));
        inspector.number(field!(damping), plain(4.0..=40.0, 1.0));
    }

    fn stage(&self, ui: &mut Ui, _app: &AppState, k: Kit) {
        let spec = match self.drive {
            Drive::Timed => {
                AnimationSpec::duration(Duration::from_secs_f32(self.seconds), self.easing)
            }
            Drive::Spring => AnimationSpec::spring(self.stiffness, self.damping),
        };
        // Under reduced motion a decorative value is at its target at once, an essential one moves.
        let motion = if self.essential {
            MotionRole::Essential
        } else {
            MotionRole::Decorative
        };
        let at_end = self.run.is_some_and(|run| run.to_end);
        let target = if at_end { 1.0 } else { 0.0 };
        let request = AnimationRequest::new(tile_id(), "along", target).with_motion(motion);
        let along = ui.animate(request, spec);
        board(ui, |ui| {
            track(ui, k, along.value, |ui| {
                let face = Shape::rect().at(FACE).corners(Corners::all(6.0));
                let added = ui.add_shape(face, k.t.ground);
                if self.turns
                    && let Some(face) = added
                {
                    // Turned as it is painted: no frame records for it.
                    let turn = PaintAnimation::turn(0.0, 1.0).with_motion(motion);
                    face.animate(turn.with_period(Duration::from_secs(4)));
                }
            });
            plot(ui, k, self.run, along);
        });
    }
}

const TILE: f32 = 64.0;
const FACE: Rect = Rect::new(20.0, 20.0, 24.0, 24.0);
const BOARD_W: f32 = 440.0;
/// Room at each end of the track for a spring's swing past it.
const SWING: f32 = 40.0;
const TRAVEL: f32 = BOARD_W - TILE - 2.0 * SWING;

fn tile_id() -> WidgetId {
    WidgetId::from_hash("showcase::motion::tile")
}

fn board(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .size((Sizing::fixed(BOARD_W), Sizing::HUG))
        .gap(M.space.lg)
        .show(ui, body);
}

/// The track, and on it the tile at `along`, 0 to 1. A transform carries the tile, by parts of a
/// pixel, where a place given to layout lands on whole ones.
fn track(ui: &mut Ui, k: Kit, along: f32, face: impl FnOnce(&mut Ui)) {
    let x = SWING + along * TRAVEL;
    Panel::zstack()
        .size((Sizing::FILL, Sizing::fixed(TILE)))
        .show(ui, |ui| {
            Block::new()
                .size((Sizing::FILL, Sizing::fixed(M.stroke.line)))
                .margin((SWING, 0.5 * (TILE - M.stroke.line), SWING, 0.0))
                .chrome(Chrome::new(k.t.border))
                .show(ui);
            Panel::zstack()
                .transform(TranslateScale::from_translation(Vec2::new(x, 0.0)))
                .show(ui, |ui| {
                    Panel::zstack()
                        .id(tile_id())
                        .size(TILE)
                        .sense(Sense::CLICK)
                        .chrome(Chrome::rounded(k.swatch.teal, Corners::all(M.radius.card)))
                        .show(ui, face)
                        .response
                        .on_click(ui, |_| {
                            stage::ask(|app, _| {
                                let started = app.now;
                                let demo = stage::demo::<Motion>(app);
                                let to_end = !demo.run.is_some_and(|run| run.to_end);
                                demo.run = Some(Run { started, to_end });
                            })
                        });
                });
        });
}

/// The tile sent on its way: when, and whether to the track's end or back from it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Run {
    started: Duration,
    to_end: bool,
}

/// The course of the tile's last run, a point on the plot for each record of it: what the window
/// showed, so it is kept there.
#[derive(Debug)]
struct Course {
    run: Option<Run>,
    points: Vec<Vec2>,
    settled: bool,
}

impl Default for Course {
    fn default() -> Self {
        Self {
            run: None,
            points: Vec::with_capacity(Self::LEN),
            settled: false,
        }
    }
}

impl Course {
    /// Two seconds at 240 frames a second.
    const LEN: usize = 480;
    /// The plot's length; a spring still ringing then runs off its end.
    const SECONDS: f32 = 2.0;
    const HEIGHT: f32 = 120.0;

    /// Take in where the tile is at `now`, on `run`; another run than the last starts over.
    fn record(&mut self, run: Option<Run>, now: Duration, along: Animated<f32>) {
        if self.run != run {
            self.run = run;
            self.points.clear();
            self.settled = false;
        }
        let Some(run) = run.filter(|_| !self.settled) else {
            return;
        };
        let seconds = now.saturating_sub(run.started).as_secs_f32();
        let done = if run.to_end {
            along.value
        } else {
            1.0 - along.value
        };
        if seconds <= Self::SECONDS && self.points.len() < Self::LEN {
            self.points.push(Self::place(seconds, done));
        }
        self.settled = along.settled;
    }

    /// From where a run starts up to where it goes, with room above for a swing past that.
    fn place(seconds: f32, done: f32) -> Vec2 {
        Vec2::new(
            seconds / Self::SECONDS * BOARD_W,
            Self::HEIGHT * 0.7f32.mul_add(-done, 0.95),
        )
    }
}

/// The course of `run`, with the tile `along` it now.
fn plot(ui: &mut Ui, k: Kit, run: Option<Run>, along: Animated<f32>) {
    let id = WidgetId::from_hash("showcase::motion::plot");
    ui.with_state(id, |ui, course: &mut Course| {
        course.record(run, ui.now(), along);
        Panel::canvas()
            .id(id)
            .size((Sizing::FILL, Sizing::fixed(Course::HEIGHT)))
            .clip(ClipMode::Rect)
            .show(ui, |ui| {
                for level in [0.0, 1.0] {
                    let ends = [0.0, Course::SECONDS].map(|at| Course::place(at, level));
                    ui.add_shape(Shape::polyline(&ends), Stroke::new(k.t.hairline, 1.0));
                }
                if course.points.len() > 1 {
                    let line = Stroke::new(k.t.ink, 2.0).with_join(LineJoin::Round);
                    ui.add_shape(Shape::polyline(&course.points), line);
                }
            });
        Panel::hstack().size(SizeSpec::FILL_W).show(ui, |ui| {
            let line = match course.points.last() {
                None => ui.intern("click the tile"),
                Some(last) => {
                    let seconds = last.x / BOARD_W * Course::SECONDS;
                    fmt!(ui, "{seconds:.2} s, {} frames", course.points.len())
                }
            };
            Text::new(line).style(&k.t.mono(k.t.ink_dim)).show(ui);
        });
    });
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use palantir::Animated;

    use crate::demos::respond::motion::{Course, Run};

    /// A run is recorded from its start until it settles, and no longer than the plot shows.
    #[test]
    fn a_course_holds_one_run() {
        let at = |seconds: f32| Duration::from_secs_f32(seconds);
        let moving = |value| Animated {
            value,
            settled: false,
        };
        for (to_end, up) in [(true, [0.0, 0.6]), (false, [1.0, 0.4])] {
            let mut course = Course::default();
            course.record(None, at(0.5), moving(0.2));
            assert!(course.points.is_empty(), "nothing runs yet");
            for started in [1.0, 6.0] {
                let run = Some(Run {
                    started: at(started),
                    to_end,
                });
                course.record(run, at(started), moving(0.0));
                course.record(run, at(started + 0.5), moving(0.6));
                course.record(run, at(started + 2.5), moving(0.9));
                let settled = Animated {
                    value: 1.0,
                    settled: true,
                };
                course.record(run, at(started + 3.0), settled);
                course.record(run, at(started + 3.5), moving(0.3));
                let placed = [Course::place(0.0, up[0]), Course::place(0.5, up[1])];
                assert_eq!(
                    course.points, placed,
                    "to the end: {to_end}, from {started} s"
                );
                assert!(course.settled);
            }
        }
    }
}
