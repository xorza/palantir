use std::num::NonZeroU32;
use std::panic::Location;
use std::time::Duration;

use glam::UVec2;

use crate::damage::DamageBase;
use crate::display::Display;
use crate::display::frame_stamp::FrameStamp;
use crate::primitives::reduction::{Reduction, Reductions};
use crate::ui::frame_asks::{FrameAsks, RecordWake};
use crate::ui::frame_cause::FrameCause;
use crate::ui::frame_report::FrameProcessing;
use crate::ui::loop_policy::LoopPolicy;
use crate::ui::window::window_clock::WindowClock;
use crate::ui::window_frames::schedule::carried_run::MAX_CARRIED_FRAMES;
use crate::ui::window_frames::schedule::wakes::{FiredWakes, Wakes};
use crate::ui::window_frames::schedule::{
    FrameEnd, FrameOwed, FramePlan, FrameSchedule, PlanInput, RecordBaseline, RecordEnd,
};

#[derive(Clone, Copy, Debug)]
struct Case {
    label: &'static str,
    prev: bool,
    display_changed: bool,
    damage_base: DamageBase,
    fired: FiredWakes,
    asked: Option<FrameCause>,
    followed: Option<FrameCause>,
    input_asks: bool,
    close_requested: bool,
    image_landed: bool,
    recorded: Option<RecordBaseline>,
    /// Whether what the frame carries counts as no loop.
    driven: bool,
    expected: FramePlan,
}

const BASELINE: RecordBaseline = RecordBaseline {
    theme_epoch: 3,
    font_epoch: 7,
    effect_epoch: 4,
    icon_epoch: 2,
    image_epoch: 5,
    device_epoch: 1,
    reductions: Reductions::NONE,
};

const NONE: FiredWakes = FiredWakes {
    record: None,
    step: false,
};
const RECORD: FiredWakes = FiredWakes {
    record: Some(FrameCause::Driven),
    step: false,
};
const STEP: FiredWakes = FiredWakes {
    record: None,
    step: true,
};
const BOTH: FiredWakes = FiredWakes {
    record: Some(FrameCause::Driven),
    step: true,
};

/// The wakes that fire as `fired` in a frame at 10 ms.
fn due(fired: FiredWakes) -> Wakes {
    let at = Duration::from_millis(10);
    let mut wakes = Wakes::default();
    wakes.set_record(fired.record.map(|cause| RecordWake { at, cause }));
    wakes.set_step(fired.step.then_some(at));
    wakes
}

/// A warm frame with only an animation wake pending paints without recording.
const QUIET: Case = Case {
    label: "quiet",
    prev: true,
    display_changed: false,
    damage_base: DamageBase::Prev,
    fired: STEP,
    asked: None,
    followed: None,
    input_asks: false,
    close_requested: false,
    image_landed: false,
    recorded: Some(BASELINE),
    driven: false,
    expected: FramePlan::PaintOnly,
};

/// What each cause of a frame makes of it. An ask and a follow each make a frame beside a due
/// animation wake run the app. A recorded frame leads with its own cause, one a follow alone caused
/// leads none, and one with neither leads as driven. A frame counts as driven for every cause but a
/// carried one.
#[test]
fn frame_classification_covers_external_entry_facts() {
    let cases = [
        Case {
            label: "first frame",
            prev: false,
            fired: NONE,
            expected: FramePlan::FullRecord {
                base: DamageBase::Discarded,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "display change",
            driven: true,
            display_changed: true,
            fired: NONE,
            expected: FramePlan::FullRecord {
                base: DamageBase::Discarded,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "invalid prior output",
            damage_base: DamageBase::Discarded,
            expected: FramePlan::FullRecord {
                base: DamageBase::Discarded,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "animation wake",
            expected: FramePlan::PaintOnly,
            ..QUIET
        },
        Case {
            label: "record wake",
            driven: true,
            fired: RECORD,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "record wake beside an animation wake",
            driven: true,
            fired: BOTH,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "repaint request beside an animation wake",
            driven: true,
            asked: Some(FrameCause::Driven),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "follow beside an animation wake",
            driven: true,
            followed: Some(FrameCause::Driven),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: None,
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "follow alone",
            driven: true,
            fired: NONE,
            followed: Some(FrameCause::Driven),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: None,
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "repaint request beside a follow",
            driven: true,
            fired: NONE,
            asked: Some(FrameCause::Driven),
            followed: Some(FrameCause::Driven),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "record wake beside a follow",
            driven: true,
            fired: RECORD,
            followed: Some(FrameCause::Driven),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "input beside a follow",
            driven: true,
            input_asks: true,
            followed: Some(FrameCause::Driven),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "close request beside a follow",
            driven: true,
            close_requested: true,
            followed: Some(FrameCause::Driven),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "carried ask",
            fired: NONE,
            asked: Some(FrameCause::Carried),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Carried),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "carried follow",
            fired: NONE,
            followed: Some(FrameCause::Carried),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: None,
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "carried ask beside a driven follow",
            driven: true,
            fired: NONE,
            asked: Some(FrameCause::Carried),
            followed: Some(FrameCause::Driven),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Carried),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "display change beside a carried ask and follow",
            driven: true,
            display_changed: true,
            asked: Some(FrameCause::Carried),
            followed: Some(FrameCause::Carried),
            expected: FramePlan::FullRecord {
                base: DamageBase::Discarded,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "font loaded beside a follow",
            driven: true,
            followed: Some(FrameCause::Driven),
            recorded: Some(RecordBaseline {
                font_epoch: 6,
                ..BASELINE
            }),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: None,
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "no cause, as a redraw the platform asks",
            fired: NONE,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "input",
            driven: true,
            input_asks: true,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: true,
            },
            ..QUIET
        },
        Case {
            label: "input beside a screenshot that landed",
            driven: true,
            input_asks: true,
            image_landed: true,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "a screenshot that landed",
            driven: true,
            fired: NONE,
            image_landed: true,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "theme swapped since the record",
            recorded: Some(RecordBaseline {
                theme_epoch: 2,
                ..BASELINE
            }),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "font loaded since the record",
            recorded: Some(RecordBaseline {
                font_epoch: 6,
                ..BASELINE
            }),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "effect loaded since the record",
            recorded: Some(RecordBaseline {
                effect_epoch: 3,
                ..BASELINE
            }),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "icon set freed since the record",
            recorded: Some(RecordBaseline {
                icon_epoch: 0,
                ..BASELINE
            }),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "image updated since the record",
            recorded: Some(RecordBaseline {
                image_epoch: 0,
                ..BASELINE
            }),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "transparency reduced since the record",
            recorded: Some(RecordBaseline {
                reductions: Reductions {
                    transparency: Reduction::Reduced,
                    ..Reductions::NONE
                },
                ..BASELINE
            }),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "power reduced since the record",
            recorded: Some(RecordBaseline {
                reductions: Reductions {
                    power: Reduction::Reduced,
                    ..Reductions::NONE
                },
                ..BASELINE
            }),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "motion reduced since the record",
            recorded: Some(RecordBaseline {
                reductions: Reductions {
                    motion: Reduction::Reduced,
                    ..Reductions::NONE
                },
                ..BASELINE
            }),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "device attached since the record",
            recorded: Some(RecordBaseline {
                device_epoch: 0,
                ..BASELINE
            }),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
        Case {
            label: "close request",
            driven: true,
            close_requested: true,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
            ..QUIET
        },
    ];

    let base_display = Display::from_physical(UVec2::new(100, 80), 1.0);
    for case in cases {
        let display = if case.display_changed {
            Display::from_physical(UVec2::new(101, 80), 1.0)
        } else {
            base_display
        };
        let ms = Duration::from_millis;
        let mut clock = WindowClock::default();
        if case.prev {
            clock.open(FrameStamp::new(base_display, Duration::ZERO), false);
            clock.close(FrameProcessing::SingleLayout);
        }
        clock.open(FrameStamp::new(display, ms(10)), false);
        let mut schedule = FrameSchedule {
            asked: case.asked,
            followed: case.followed,
            recorded: case.recorded,
            wakes: due(case.fired),
            ..FrameSchedule::default()
        };

        let actual = schedule.plan(PlanInput {
            clock: &clock,
            baseline: BASELINE,
            base: case.damage_base,
            input_asks: case.input_asks,
            close_asked: case.close_requested,
            image_landed: case.image_landed,
        });

        assert_eq!(actual, case.expected, "{}", case.label);
        assert_eq!(
            schedule.origin.driven, case.driven,
            "{}: driven",
            case.label
        );
        assert_eq!(schedule.asked, None, "{}: consumed", case.label);
        assert_eq!(schedule.followed, None, "{}: consumed", case.label);
        assert_eq!(
            schedule.wakes.next(Duration::ZERO),
            None,
            "{}: none left",
            case.label
        );
        if actual != FramePlan::PaintOnly {
            assert_eq!(
                schedule.recorded,
                Some(BASELINE),
                "{}: a record adopts the baseline",
                case.label
            );
        }
    }
}

/// The reduced frame-rate grid at 60 Hz, interval 33_333_333 ns and slack 8_333_333 ns: a first
/// frame at 10 ms holds the next slot an interval on. A frame at the slot, or a slack before it,
/// takes it, so the next slot is two intervals from the first frame. A frame 1 ns sooner than
/// that, or one past the slot, starts the grid again at its own time. A full frame rate holds no
/// slot.
#[test]
fn a_frame_takes_its_reduced_frame_rate_slot_within_the_slack() {
    let ns = Duration::from_nanos;
    let interval = ns(33_333_333);
    let slack = ns(8_333_333);
    let display = Display {
        refresh_millihertz: NonZeroU32::new(60_000),
        ..Display::default()
    };
    let first = Duration::from_millis(10);
    let slot = first + interval;
    let at = |held: Option<Duration>, time: Duration, frame_rate: Reduction| {
        let mut clock = WindowClock::default();
        clock.open(FrameStamp::new(display, time), false);
        let mut schedule = FrameSchedule {
            slot: held,
            ..FrameSchedule::default()
        };
        schedule.take_slot(&clock, frame_rate);
        schedule.slot
    };
    for (label, held, time, want) in [
        ("first", None, first, Some(slot)),
        ("at the slot", Some(slot), slot, Some(slot + interval)),
        (
            "a slack early",
            Some(slot),
            slot - slack,
            Some(slot + interval),
        ),
        (
            "past the slack",
            Some(slot),
            slot - slack - ns(1),
            Some(slot - slack - ns(1) + interval),
        ),
        (
            "late",
            Some(slot),
            slot + ns(1),
            Some(slot + ns(1) + interval),
        ),
    ] {
        assert_eq!(at(held, time, Reduction::Reduced), want, "{label}");
    }
    assert_eq!(
        at(Some(slot), slot, Reduction::Unreduced),
        None,
        "a full frame rate"
    );
}

/// A frame at `clock` that recorded `end` and left nothing else.
fn recorded(clock: &WindowClock, end: RecordEnd) -> FrameEnd<'_> {
    FrameEnd {
        clock,
        record: Some(end),
        actions_left: false,
        drives: false,
        step: None,
        image_epoch: BASELINE.image_epoch,
        frame_rate: Reduction::Unreduced,
        policy: LoopPolicy::Log,
    }
}

/// A record that asked nothing, under the baseline it was planned for.
const QUIET_END: RecordEnd = RecordEnd {
    asks: FrameAsks {
        next: None,
        after: None,
        relayout: false,
    },
    hover_moved: false,
    theme_epoch: BASELINE.theme_epoch,
    reductions: BASELINE.reductions,
};

/// Plan a warm frame of `schedule` that nothing but what it holds asked for, and close it by `end`.
fn run(
    schedule: &mut FrameSchedule,
    end: impl FnOnce(&WindowClock) -> FrameEnd<'_>,
) -> (FramePlan, FrameOwed) {
    let mut clock = WindowClock::default();
    let stamp = FrameStamp::new(Display::default(), Duration::from_millis(10));
    clock.open(stamp, false);
    clock.close(FrameProcessing::SingleLayout);
    clock.open(stamp, false);
    let plan = schedule.plan(PlanInput {
        clock: &clock,
        baseline: BASELINE,
        base: DamageBase::Prev,
        input_asks: false,
        close_asked: false,
        image_landed: false,
    });
    (plan, schedule.close(end(&clock)))
}

/// Each of the three runs carries [`MAX_CARRIED_FRAMES`] frames after a driven one, 8, and then no
/// more. A frame that something else brings the next after, or that was driven itself, starts the
/// count again, and so does one that left the run nothing to carry.
#[test]
fn a_run_carries_eight_frames_and_starts_again_where_something_else_drives() {
    type Leaves = fn(&WindowClock, bool) -> FrameEnd<'_>;
    let runs: [(&str, Leaves); 3] = [
        ("actions", |clock, carries| FrameEnd {
            actions_left: carries,
            ..recorded(clock, QUIET_END)
        }),
        ("relayout", |clock, carries| {
            let asks = FrameAsks {
                relayout: carries,
                ..FrameAsks::default()
            };
            recorded(clock, RecordEnd { asks, ..QUIET_END })
        }),
        ("hover", |clock, hover_moved| {
            recorded(
                clock,
                RecordEnd {
                    hover_moved,
                    ..QUIET_END
                },
            )
        }),
    ];
    let carried = Some(FrameCause::Carried);
    let driven = Some(FrameCause::Driven);
    for (label, leaves) in runs {
        let mut schedule = FrameSchedule {
            recorded: Some(BASELINE),
            ..FrameSchedule::default()
        };
        let whole_run = |schedule: &mut FrameSchedule| {
            for frame in 1..=MAX_CARRIED_FRAMES {
                let (_, owed) = run(schedule, |clock| leaves(clock, true));
                assert_eq!(owed.asked, carried, "{label}: frame {frame}");
            }
        };
        schedule.ask();
        let (_, owed) = run(&mut schedule, |clock| leaves(clock, true));
        assert_eq!(owed.asked, carried, "{label}: the driven frame counts none");
        whole_run(&mut schedule);
        for frame in ["the 9th", "one past it"] {
            let (_, owed) = run(&mut schedule, |clock| leaves(clock, true));
            assert_eq!(owed.asked, None, "{label}: {frame}");
        }

        let (_, owed) = run(&mut schedule, |clock| FrameEnd {
            drives: true,
            ..leaves(clock, true)
        });
        assert_eq!(owed.asked, driven, "{label}: something drives the next");
        let (_, owed) = run(&mut schedule, |clock| leaves(clock, true));
        assert_eq!(owed.asked, carried, "{label}: which counts none itself");
        whole_run(&mut schedule);
        let (_, owed) = run(&mut schedule, |clock| leaves(clock, false));
        assert_eq!(owed.asked, None, "{label}: nothing left to carry");
        whole_run(&mut schedule);
    }
}

/// What a frame owes, by what its record left. An ask of a record is told as the frame's own where
/// such an ask alone brought it, and not where another cause brings the next. A frame that records
/// nothing keeps the wake the record before asked for, and one that records takes only its own.
#[test]
fn a_closed_frame_owes_what_its_record_asked() {
    let ms = Duration::from_millis;
    let here = Location::caller();
    let asks = FrameAsks {
        next: Some(FrameCause::Asked(here)),
        ..FrameAsks::default()
    };
    let wake = |at| RecordWake {
        at,
        cause: FrameCause::Driven,
    };
    let mut schedule = FrameSchedule {
        recorded: Some(BASELINE),
        ..FrameSchedule::default()
    };
    let asked = RecordEnd { asks, ..QUIET_END };

    let (_, owed) = run(&mut schedule, |clock| recorded(clock, asked));
    assert_eq!(owed.asked, Some(FrameCause::Asked(here)));
    assert_eq!(owed.asks_itself, None, "no ask brought this one");
    let (_, owed) = run(&mut schedule, |clock| recorded(clock, asked));
    assert_eq!(owed.asks_itself, Some(here));
    let (_, owed) = run(&mut schedule, |clock| FrameEnd {
        drives: true,
        ..recorded(clock, asked)
    });
    assert_eq!(owed.asked, Some(FrameCause::Driven));
    assert_eq!(owed.asks_itself, None, "something else brings the next");

    let after = RecordEnd {
        asks: FrameAsks {
            after: Some(wake(ms(90))),
            ..FrameAsks::default()
        },
        ..QUIET_END
    };
    let (_, owed) = run(&mut schedule, |clock| FrameEnd {
        step: Some(ms(10)),
        ..recorded(clock, after)
    });
    assert_eq!(owed.repaint_at, Some(ms(10)), "the step is sooner");
    let (plan, owed) = run(&mut schedule, |clock| FrameEnd {
        record: None,
        ..recorded(clock, QUIET_END)
    });
    assert_eq!(plan, FramePlan::PaintOnly);
    assert!(owed.stepped);
    assert_eq!(owed.repaint_at, Some(ms(90)), "the record's wake stays");
    let (_, owed) = run(&mut schedule, |clock| recorded(clock, QUIET_END));
    assert_eq!(owed.repaint_at, None, "a record asks again or has none");

    let moved = |schedule: &mut FrameSchedule, image_epoch| {
        let (_, owed) = run(schedule, |clock| FrameEnd {
            image_epoch,
            ..recorded(clock, QUIET_END)
        });
        owed.images_moved
    };
    assert!(!moved(&mut schedule, BASELINE.image_epoch));
    assert!(moved(&mut schedule, BASELINE.image_epoch + 1));
}

/// The settings a record says are what it recorded under: the next frame, planned under them, finds
/// no move, so a step of an animation paints alone.
#[test]
fn a_record_stands_for_the_look_its_own_settings_said() {
    let step = Some(Duration::from_millis(10));
    for (theme_epoch, plans) in [
        (BASELINE.theme_epoch, FramePlan::PaintOnly),
        (
            BASELINE.theme_epoch + 1,
            FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
                may_skip: false,
            },
        ),
    ] {
        let mut schedule = FrameSchedule::default();
        let _ = run(&mut schedule, |clock| FrameEnd {
            step,
            ..recorded(
                clock,
                RecordEnd {
                    theme_epoch,
                    ..QUIET_END
                },
            )
        });
        let (plan, _) = run(&mut schedule, |clock| recorded(clock, QUIET_END));
        assert_eq!(plan, plans, "recorded under {theme_epoch}");
    }
}
