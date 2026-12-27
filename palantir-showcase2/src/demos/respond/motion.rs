//! Motion: a tile sent from one end of its track to the other, and the course it took.

use palantir::widget::Recorder;
use std::time::Duration;

use crate::action::Ui;
use palantir::glam::Vec2;
use palantir::{
    AddedShape, Animated, AnimationRequest, AnimationSpec, Block, Chrome, Configure, Corners,
    Easing, LineJoin, MotionRole, PaintAnimation, Panel, Rect, Sense, Shape, SizeSpec, Sizing,
    Stroke, Text, TranslateScale, WidgetId, fmt,
};

use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::stage::inspector::{Choice, Inspector, Number, choice};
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
    at_end: bool,
    course: Course,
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
            at_end: false,
            course: Course::default(),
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

    fn knobs(&mut self, inspector: &mut Inspector<'_>) {
        inspector.choice("drive", &mut self.drive, &DRIVES);
        inspector.flag("essential", &mut self.essential);
        inspector.flag("turns", &mut self.turns);
        inspector.group("Duration");
        let seconds = Number {
            range: 0.1..=2.0,
            step: 0.1,
            unit: " s",
        };
        inspector.number("seconds", &mut self.seconds, seconds);
        inspector.choice("easing", &mut self.easing, &EASINGS);
        inspector.group("Spring");
        let plain = |range, step| Number {
            range,
            step,
            unit: "",
        };
        inspector.number("stiffness", &mut self.stiffness, plain(60.0..=600.0, 10.0));
        inspector.number("damping", &mut self.damping, plain(4.0..=40.0, 1.0));
    }

    fn stage(&mut self, ui: &mut Ui, _app: &mut AppState, k: Kit) {
        if ui.response_for(tile_id()).clicked() {
            self.at_end = !self.at_end;
            self.course.start(ui.now(), self.at_end);
        }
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
        let target = if self.at_end { 1.0 } else { 0.0 };
        let request = AnimationRequest::new(tile_id(), "along", target).with_motion(motion);
        let along = ui.animate(request, spec);
        self.course.record(ui.now(), along);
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
            self.course.plot(ui, k);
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
                        .show(ui, face);
                });
        });
}

/// The course of the tile's last run, a point on the plot for each frame of it.
#[derive(Debug)]
struct Course {
    run: Option<Run>,
    points: Vec<Vec2>,
}

/// A run on its way: when it started, and whether to the track's end or back from it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Run {
    started: Duration,
    to_end: bool,
}

impl Default for Course {
    fn default() -> Self {
        Self {
            run: None,
            points: Vec::with_capacity(Self::LEN),
        }
    }
}

impl Course {
    /// Two seconds at 240 frames a second.
    const LEN: usize = 480;
    /// The plot's length; a spring still ringing then runs off its end.
    const SECONDS: f32 = 2.0;
    const HEIGHT: f32 = 120.0;

    fn start(&mut self, now: Duration, to_end: bool) {
        self.run = Some(Run {
            started: now,
            to_end,
        });
        self.points.clear();
    }

    fn record(&mut self, now: Duration, along: Animated<f32>) {
        let Some(run) = self.run else {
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
        if along.settled {
            self.run = None;
        }
    }

    /// From where a run starts up to where it goes, with room above for a swing past that.
    fn place(seconds: f32, done: f32) -> Vec2 {
        Vec2::new(
            seconds / Self::SECONDS * BOARD_W,
            Self::HEIGHT * 0.7f32.mul_add(-done, 0.95),
        )
    }

    fn plot(&self, ui: &mut Ui, k: Kit) {
        Panel::canvas()
            .size((Sizing::FILL, Sizing::fixed(Self::HEIGHT)))
            .clip_rect()
            .show(ui, |ui| {
                for level in [0.0, 1.0] {
                    let ends = [0.0, Self::SECONDS].map(|at| Self::place(at, level));
                    ui.add_shape(Shape::polyline(&ends), Stroke::new(k.t.hairline, 1.0));
                }
                if self.points.len() > 1 {
                    let line = Stroke::new(k.t.ink, 2.0).with_join(LineJoin::Round);
                    ui.add_shape(Shape::polyline(&self.points), line);
                }
            });
        Panel::hstack().size(SizeSpec::FILL_W).show(ui, |ui| {
            let line = match self.points.last() {
                None => ui.intern("click the tile"),
                Some(last) => {
                    let seconds = last.x / BOARD_W * Self::SECONDS;
                    fmt!(ui, "{seconds:.2} s, {} frames", self.points.len())
                }
            };
            Text::new(line).style(&k.t.mono(k.t.ink_dim)).show(ui);
        });
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use palantir::Animated;

    use crate::demos::respond::motion::Course;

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
            course.record(at(0.5), moving(0.2));
            assert!(course.points.is_empty(), "nothing runs yet");
            course.start(at(1.0), to_end);
            course.record(at(1.0), moving(0.0));
            course.record(at(1.5), moving(0.6));
            course.record(at(3.5), moving(0.9));
            course.record(
                at(4.0),
                Animated {
                    value: 1.0,
                    settled: true,
                },
            );
            course.record(at(4.5), moving(0.3));
            let placed = [Course::place(0.0, up[0]), Course::place(0.5, up[1])];
            assert_eq!(course.points, placed, "to the end: {to_end}");
            assert_eq!(course.run, None);
        }
    }
}
