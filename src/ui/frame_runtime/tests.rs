use crate::primitives::reduction::{Reduction, Reductions};
use std::time::Duration;

use glam::UVec2;

use crate::damage::DamageBase;
use crate::display::Display;
use crate::display::frame_stamp::FrameStamp;
use crate::primitives::input::input_policy::{InputPolicy, InputSignal};
use crate::ui::frame_runtime::FrameClassifyInput;
use crate::ui::frame_runtime::FramePlan;
use crate::ui::frame_runtime::FrameRuntime;
use crate::ui::frame_runtime::MAX_ANIMATION_DT;
use crate::ui::frame_runtime::RecordBaseline;
use crate::ui::frame_runtime::frame_cause::FrameCause;
use crate::ui::frame_runtime::wakes::{FiredWakes, Wakes};
use crate::ui::resources::app_settings::ResolvedPreferences;
use std::num::NonZeroU32;

#[derive(Clone, Copy, Debug)]
struct Case {
    label: &'static str,
    prev: bool,
    display_changed: bool,
    damage_base: DamageBase,
    fired: FiredWakes,
    asked: Option<FrameCause>,
    followed: Option<FrameCause>,
    input_policy: InputPolicy,
    input_signal: InputSignal,
    close_requested: bool,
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
    if let Some(cause) = fired.record {
        wakes.ask_record(at, cause);
    }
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
    input_policy: InputPolicy::OnDelta,
    input_signal: InputSignal::None,
    close_requested: false,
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
            },
            ..QUIET
        },
        Case {
            label: "invalid prior output",
            damage_base: DamageBase::Discarded,
            expected: FramePlan::FullRecord {
                base: DamageBase::Discarded,
                leads: Some(FrameCause::Driven),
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
            },
            ..QUIET
        },
        Case {
            label: "input beside a follow",
            driven: true,
            input_signal: InputSignal::Repaint,
            followed: Some(FrameCause::Driven),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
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
            },
            ..QUIET
        },
        Case {
            label: "no cause, as a redraw the platform asks",
            fired: NONE,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
            },
            ..QUIET
        },
        Case {
            label: "always input policy",
            driven: true,
            input_policy: InputPolicy::Always,
            input_signal: InputSignal::Inert,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
            },
            ..QUIET
        },
        Case {
            label: "delta input policy",
            driven: true,
            input_signal: InputSignal::Repaint,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: Some(FrameCause::Driven),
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
        let mut runtime = FrameRuntime {
            stamp: FrameStamp::new(Display::default(), Duration::from_millis(10)),
            prev_stamp: case
                .prev
                .then_some(FrameStamp::new(base_display, Duration::ZERO)),
            asked: case.asked,
            followed: case.followed,
            recorded: case.recorded,
            wakes: due(case.fired),
            ..FrameRuntime::default()
        };

        let actual = runtime.take_frame_plan(FrameClassifyInput {
            display,
            record_baseline: BASELINE,
            damage_base: case.damage_base,
            input_policy: case.input_policy,
            input_signal: case.input_signal,
            close_requested: case.close_requested,
        });

        assert_eq!(actual, case.expected, "{}", case.label);
        assert_eq!(runtime.driven, case.driven, "{}: driven", case.label);
        assert_eq!(runtime.asked, None, "{}: consumed", case.label);
        assert_eq!(runtime.followed, None, "{}: consumed", case.label);
        if actual != FramePlan::PaintOnly {
            assert_eq!(
                runtime.recorded,
                Some(BASELINE),
                "{}: a record adopts the baseline",
                case.label
            );
            assert_eq!(runtime.next_wake(), None, "{}: none left", case.label);
        }
    }
}

/// A frame's dt is the wall delta since the last, clamped at `MAX_ANIMATION_DT`: 1 ms is 1 ms, a
/// 100 ms stall clamps to 100 ms, and every frame of a 240 Hz panel and of a 10 µs loop spends its
/// own delta, where a 1/240 s accumulator spent nothing on every other one.
#[test]
fn a_frame_spends_its_wall_delta_inside_the_animation_bound() {
    let mut runtime = FrameRuntime::default();
    runtime.advance_clock(Duration::from_millis(1));
    assert_eq!(runtime.dt, Duration::from_millis(1).as_secs_f32());
    runtime.advance_clock(Duration::from_millis(201));
    assert_eq!(runtime.dt, MAX_ANIMATION_DT, "a stall clamps");
    runtime.advance_clock(Duration::from_millis(217));
    assert_eq!(runtime.dt, Duration::from_millis(16).as_secs_f32());

    for step in [Duration::from_nanos(4_166_666), Duration::from_micros(10)] {
        let mut runtime = FrameRuntime::default();
        let mut now = Duration::ZERO;
        for frame in 1..=8 {
            now += step;
            runtime.advance_clock(now);
            assert_eq!(runtime.dt, step.as_secs_f32(), "{step:?}: frame {frame}");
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
        let mut runtime = FrameRuntime {
            stamp: FrameStamp::new(display, time),
            preferences: ResolvedPreferences {
                frame_rate,
                ..ResolvedPreferences::default()
            },
            earliest_repaint_at: held,
            ..FrameRuntime::default()
        };
        runtime.take_frame_slot();
        runtime.earliest_repaint_at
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
