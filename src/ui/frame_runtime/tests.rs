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
use crate::ui::frame_runtime::wake::WakeReasons;
use crate::ui::resources::app_settings::ResolvedPreferences;
use std::num::NonZeroU32;

#[derive(Clone, Copy, Debug)]
struct Case {
    label: &'static str,
    prev: bool,
    display_changed: bool,
    damage_base: DamageBase,
    wake: WakeReasons,
    repaint_requested: bool,
    follow_requested: bool,
    input_policy: InputPolicy,
    input_signal: InputSignal,
    close_requested: bool,
    recorded: Option<RecordBaseline>,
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

/// A warm frame with only an animation wake pending paints without recording.
const QUIET: Case = Case {
    label: "quiet",
    prev: true,
    display_changed: false,
    damage_base: DamageBase::Prev,
    wake: WakeReasons::ANIMATION,
    repaint_requested: false,
    follow_requested: false,
    input_policy: InputPolicy::OnDelta,
    input_signal: InputSignal::None,
    close_requested: false,
    recorded: Some(BASELINE),
    expected: FramePlan::PaintOnly,
};

/// What each cause of a frame makes of it. A request and a follow each make a frame beside a due
/// animation wake run the app, and every recorded frame leads but one a follow alone caused.
#[test]
fn frame_classification_covers_external_entry_facts() {
    let cases = [
        Case {
            label: "first frame",
            prev: false,
            wake: WakeReasons::default(),
            expected: FramePlan::FullRecord {
                base: DamageBase::Discarded,
                leads: true,
            },
            ..QUIET
        },
        Case {
            label: "display change",
            display_changed: true,
            wake: WakeReasons::default(),
            expected: FramePlan::FullRecord {
                base: DamageBase::Discarded,
                leads: true,
            },
            ..QUIET
        },
        Case {
            label: "invalid prior output",
            damage_base: DamageBase::Discarded,
            expected: FramePlan::FullRecord {
                base: DamageBase::Discarded,
                leads: true,
            },
            ..QUIET
        },
        Case {
            label: "animation wake",
            expected: FramePlan::PaintOnly,
            ..QUIET
        },
        Case {
            label: "real wake",
            wake: WakeReasons::REAL,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: true,
            },
            ..QUIET
        },
        Case {
            label: "coalesced real and animation wake",
            wake: WakeReasons::REAL.merge(WakeReasons::ANIMATION),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: true,
            },
            ..QUIET
        },
        Case {
            label: "repaint request beside an animation wake",
            repaint_requested: true,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: true,
            },
            ..QUIET
        },
        Case {
            label: "follow beside an animation wake",
            follow_requested: true,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: false,
            },
            ..QUIET
        },
        Case {
            label: "follow alone",
            wake: WakeReasons::default(),
            follow_requested: true,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: false,
            },
            ..QUIET
        },
        Case {
            label: "repaint request beside a follow",
            wake: WakeReasons::default(),
            repaint_requested: true,
            follow_requested: true,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: true,
            },
            ..QUIET
        },
        Case {
            label: "real wake beside a follow",
            wake: WakeReasons::REAL,
            follow_requested: true,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: true,
            },
            ..QUIET
        },
        Case {
            label: "input beside a follow",
            input_signal: InputSignal::Repaint,
            follow_requested: true,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: true,
            },
            ..QUIET
        },
        Case {
            label: "close request beside a follow",
            close_requested: true,
            follow_requested: true,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: true,
            },
            ..QUIET
        },
        Case {
            label: "font loaded beside a follow",
            follow_requested: true,
            recorded: Some(RecordBaseline {
                font_epoch: 6,
                ..BASELINE
            }),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: false,
            },
            ..QUIET
        },
        Case {
            label: "no cause, as a redraw the platform asks",
            wake: WakeReasons::default(),
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: true,
            },
            ..QUIET
        },
        Case {
            label: "always input policy",
            input_policy: InputPolicy::Always,
            input_signal: InputSignal::Inert,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: true,
            },
            ..QUIET
        },
        Case {
            label: "delta input policy",
            input_signal: InputSignal::Repaint,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: true,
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
                leads: true,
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
                leads: true,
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
                leads: true,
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
                leads: true,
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
                leads: true,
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
                leads: true,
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
                leads: true,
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
                leads: true,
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
                leads: true,
            },
            ..QUIET
        },
        Case {
            label: "close request",
            close_requested: true,
            expected: FramePlan::FullRecord {
                base: DamageBase::Prev,
                leads: true,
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
            repaint_requested: case.repaint_requested,
            follow_requested: case.follow_requested,
            recorded: case.recorded,
            ..FrameRuntime::default()
        };
        if case.wake != WakeReasons::default() {
            runtime.schedule_wake(Duration::from_millis(10), case.wake, None);
        }

        let actual = runtime.take_frame_plan(FrameClassifyInput {
            display,
            record_baseline: BASELINE,
            damage_base: case.damage_base,
            input_policy: case.input_policy,
            input_signal: case.input_signal,
            close_requested: case.close_requested,
        });

        assert_eq!(actual, case.expected, "{}", case.label);
        assert!(!runtime.repaint_requested, "{}: consumed", case.label);
        assert!(!runtime.follow_requested, "{}: consumed", case.label);
        if actual != FramePlan::PaintOnly {
            assert_eq!(
                runtime.recorded,
                Some(BASELINE),
                "{}: a record adopts the baseline",
                case.label
            );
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

/// A chain of asks closer than the coalesce period does not push its first one back: at 60 Hz,
/// 16.67 ms, asks at 500 + 12k ms for k in 0..50 pair up, as a third would be 24 ms after its
/// first, into 25 wakes at the later of each pair, 512 + 24k ms. An ask that joins a later wake is
/// its first from then on: 508 joins 512, so 526, 14 ms past 512, is 18 ms past 508 and opens one.
#[test]
fn a_chain_of_near_wakes_fires_each_within_a_coalesce_period() {
    let mut runtime = FrameRuntime::default();
    let ms = |n: u64| Duration::from_millis(n);
    for k in 0..50 {
        runtime.schedule_wake(ms(500 + 12 * k), WakeReasons::REAL, NonZeroU32::new(60_000));
    }
    let deadlines: Vec<Duration> = runtime
        .repaint_wakes
        .iter()
        .map(|wake| wake.deadline)
        .collect();
    let want: Vec<Duration> = (0..25).map(|k| ms(512 + 24 * k)).collect();
    assert_eq!(deadlines, want);
    assert_eq!(want.last(), Some(&ms(1088)));

    let mut runtime = FrameRuntime::default();
    for at in [512, 508, 526] {
        runtime.schedule_wake(ms(at), WakeReasons::REAL, NonZeroU32::new(60_000));
    }
    let wakes = runtime.repaint_wakes.iter();
    assert!(wakes.map(|wake| wake.deadline).eq([ms(512), ms(526)]));
}

/// Wakes past the cap fold into a neighbour that fires no later than asked: at 64 distinct
/// deadlines a 65th, between two, pulls the later one forward to it, and one past them all rides
/// the last. A wake pulled forward holds its new time as its first, so an ask 5 ms after it joins
/// it. None fires a coalesce period late, and the count stays at the cap.
#[test]
fn wakes_past_the_cap_fold_without_firing_late() {
    use crate::ui::frame_runtime::MAX_WAKES;
    let mut runtime = FrameRuntime::default();
    let ms = |n: u64| Duration::from_millis(n);
    for n in 0..MAX_WAKES as u64 {
        runtime.schedule_wake(ms(100 * (n + 1)), WakeReasons::REAL, None);
    }
    assert_eq!(runtime.repaint_wakes.len(), MAX_WAKES);
    runtime.schedule_wake(ms(150), WakeReasons::REAL, None);
    assert_eq!(runtime.repaint_wakes.len(), MAX_WAKES);
    assert_eq!(runtime.repaint_wakes[1].deadline, ms(150), "pulled forward");
    runtime.schedule_wake(ms(155), WakeReasons::REAL, None);
    assert_eq!(runtime.repaint_wakes[1].deadline, ms(155), "joined");
    runtime.schedule_wake(ms(100_000), WakeReasons::REAL, None);
    assert_eq!(runtime.repaint_wakes.len(), MAX_WAKES);
    assert_eq!(
        runtime.repaint_wakes[MAX_WAKES - 1].deadline,
        ms(100 * MAX_WAKES as u64),
        "rides the last, which fires before it"
    );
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
