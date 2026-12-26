//! The pacing of a window set, on windows and a clock of the test's own: no winit window, no event
//! loop, and every instant an offset from one start.

use crate::host::winit::frame_pace::FramePace;
use crate::host::winit::frame_present::FramePresent;
use crate::host::winit::window_set::{Paced, WindowSet, WindowSlot};
use crate::ui::frame_runtime::frame_cause::FrameCause;
use std::cell::Cell;
use std::mem;
use std::time::{Duration, Instant};

/// A window that keeps its pace, counts the redraws the pacing asks of it, and keeps the cause of
/// each follow.
#[derive(Debug)]
struct FakeWindow {
    pace: FramePace,
    redraws: Cell<u32>,
    follows: Vec<FrameCause>,
    /// Whether the next frame has a cause besides a follow.
    own_cause: bool,
}

impl Paced for FakeWindow {
    fn pace(&self) -> FramePace {
        self.pace
    }

    fn pace_mut(&mut self) -> &mut FramePace {
        &mut self.pace
    }

    fn follow(&mut self, cause: FrameCause) {
        self.follows.push(cause);
        self.pace.next = FramePresent::Immediate;
    }

    fn request_redraw(&self) {
        self.redraws.set(self.redraws.get() + 1);
    }
}

fn set(nexts: impl IntoIterator<Item = FramePresent>) -> WindowSet<FakeWindow> {
    WindowSet {
        windows: nexts
            .into_iter()
            .map(|next| FakeWindow {
                pace: FramePace {
                    next,
                    ..FramePace::IDLE
                },
                redraws: Cell::new(0),
                follows: Vec::new(),
                own_cause: next == FramePresent::Immediate,
            })
            .collect(),
    }
}

fn nexts(windows: &WindowSet<FakeWindow>) -> Vec<FramePresent> {
    windows.iter().map(|win| win.pace.next).collect()
}

fn follows(windows: &WindowSet<FakeWindow>) -> Vec<usize> {
    windows.iter().map(|win| win.follows.len()).collect()
}

fn redrawn(windows: &WindowSet<FakeWindow>) -> Vec<usize> {
    windows
        .iter()
        .enumerate()
        .filter(|(_, win)| win.redraws.get() > 0)
        .map(|(idx, _)| idx)
        .collect()
}

fn ms(t0: Instant, ms: u64) -> Instant {
    t0 + Duration::from_millis(ms)
}

/// A wake asks a redraw of each window due now, one with a deadline already past included, and
/// hands back the nearest deadline still ahead.
#[test]
fn a_wake_redraws_what_is_due_and_returns_the_nearest_deadline() {
    let t0 = Instant::now();
    let at = |offset| FramePresent::At(ms(t0, offset));
    for (label, presents, want_redrawn, want_wake) in [
        ("none", vec![], vec![], None),
        ("idle", vec![FramePresent::Idle], vec![], None),
        (
            "nearest of three",
            vec![at(30), at(10), at(20)],
            vec![],
            Some(ms(t0, 10)),
        ),
        (
            "mixed",
            vec![
                FramePresent::Immediate,
                at(40),
                FramePresent::Idle,
                FramePresent::Immediate,
            ],
            vec![0, 3],
            Some(ms(t0, 40)),
        ),
        (
            "a deadline at now is due",
            vec![at(0), at(5)],
            vec![0],
            Some(ms(t0, 5)),
        ),
    ] {
        let windows = set(presents);
        let due: Vec<_> = (0..windows.len())
            .filter(|&slot| windows.is_due(WindowSlot(slot), t0))
            .collect();
        assert_eq!(due, want_redrawn, "{label}: due");
        assert_eq!(windows.wake(t0), want_wake, "{label}: wake");
        assert_eq!(redrawn(&windows), want_redrawn, "{label}: redrawn");
    }
}

/// A reduced-power hold delays a window due now or before its end to the end, and a deadline past
/// it stays; an idle window stays idle, and a window with no hold redraws now. Each window's own
/// next frame stays as it was. A follow ends no hold: a window held to 500 ms after a failed
/// acquire and then followed is not drawn at 16 ms and is at 500.
#[test]
fn a_reduced_power_hold_delays_each_due_frame_to_its_end() {
    let t0 = Instant::now();
    let presents = [
        FramePresent::Immediate,
        FramePresent::At(ms(t0, 5)),
        FramePresent::At(ms(t0, 30)),
        FramePresent::Idle,
        FramePresent::Immediate,
    ];
    let held = || {
        let mut windows = set(presents);
        for win in windows.iter_mut().take(4) {
            win.pace.earliest_redraw_at = Some(ms(t0, 10));
        }
        windows
    };
    let windows = held();
    assert_eq!(windows.wake(t0), Some(ms(t0, 10)));
    assert_eq!(redrawn(&windows), [4], "only the window with no hold");
    assert_eq!(nexts(&windows), presents, "the next frames stay");

    let windows = held();
    assert_eq!(windows.wake(ms(t0, 10)), Some(ms(t0, 30)));
    assert_eq!(redrawn(&windows), [0, 1, 4], "the hold ended");

    let mut windows = set([FramePresent::Immediate]);
    windows.at(WindowSlot(0)).pace.earliest_redraw_at = Some(ms(t0, 500));
    windows.follow_all();
    assert_eq!(windows.wake(ms(t0, 16)), Some(ms(t0, 500)));
    assert_eq!(
        redrawn(&windows),
        Vec::<usize>::new(),
        "followed, still held"
    );
    assert_eq!(windows.wake(ms(t0, 500)), None);
    assert_eq!(redrawn(&windows), [0]);
}

/// A frame that leads makes every other window follow it for its cause, due now whatever it waited
/// for. The window that ran keeps the next frame its frame set, and follows nothing. A frame that
/// leads none, as a skipped one, moves no other window.
#[test]
fn a_frame_that_leads_makes_every_other_window_follow() {
    let t0 = Instant::now();
    let start = [
        FramePresent::Immediate,
        FramePresent::Idle,
        FramePresent::At(ms(t0, 50)),
        FramePresent::Immediate,
    ];
    let run = |leads: Option<FrameCause>| {
        let mut windows = set(start);
        windows.run(WindowSlot(0), |win| {
            win.pace.next = FramePresent::Idle;
            leads
        });
        let causes: Vec<_> = windows.iter().map(|win| win.follows.clone()).collect();
        (causes, nexts(&windows))
    };
    let due = FramePresent::Immediate;
    for cause in [FrameCause::Carried, FrameCause::Driven] {
        let followed = vec![cause];
        assert_eq!(
            run(Some(cause)),
            (
                vec![vec![], followed.clone(), followed.clone(), followed],
                vec![FramePresent::Idle, due, due, due]
            )
        );
    }
    assert_eq!(
        run(None),
        (
            vec![vec![]; 4],
            vec![FramePresent::Idle, start[1], start[2], start[3]]
        )
    );
}

/// How many frames each window of `windows` runs until none is due now, and how many follows it is
/// asked. A frame with a cause of the window's own leads if it ran the app, as `ran_app` says; one
/// that only follows leads none. Each frame leaves its window at `rest`. Bounded, so a policy that
/// ping-pongs fails rather than hangs.
fn frames_until_settled(
    windows: &mut WindowSet<FakeWindow>,
    ran_app: &[bool],
    rest: FramePresent,
) -> Vec<(usize, usize)> {
    let mut frames = vec![0; ran_app.len()];
    for _ in 0..16 {
        let Some(due) = nexts(windows)
            .iter()
            .position(|next| *next == FramePresent::Immediate)
        else {
            return frames.into_iter().zip(follows(windows)).collect();
        };
        frames[due] += 1;
        windows.run(WindowSlot(due), |win| {
            win.pace.next = rest;
            (mem::take(&mut win.own_cause) && ran_app[due]).then_some(FrameCause::Driven)
        });
    }
    panic!("the windows never settled: {frames:?}");
}

/// A frame of one window costs each other window one frame, and nothing more: input to one of two
/// or three windows; input to both, where the first runs again for the second's frame; a change
/// every window follows, which leads none; and input to one of two windows that each run a spinner,
/// which wait on their next steps again after one frame each. A paint-only frame costs the others
/// none.
#[test]
fn windows_settle_after_one_follow_each() {
    let step = FramePresent::At(ms(Instant::now(), 16));
    let (own, idle) = (FramePresent::Immediate, FramePresent::Idle);
    for (label, nexts, ran_app, rest, want) in [
        (
            "input to one of two",
            vec![own, idle],
            vec![true; 2],
            idle,
            vec![(1, 0), (1, 1)],
        ),
        (
            "input to one of three",
            vec![idle, own, idle],
            vec![true; 3],
            idle,
            vec![(1, 1), (1, 0), (1, 1)],
        ),
        (
            "input to both",
            vec![own, own],
            vec![true; 2],
            idle,
            vec![(2, 1), (1, 1)],
        ),
        (
            "input to one of two that spin",
            vec![own, step],
            vec![true; 2],
            step,
            vec![(1, 0), (1, 1)],
        ),
        (
            "a caret blinks in one of two",
            vec![own, idle],
            vec![false, true],
            idle,
            vec![(1, 0), (0, 0)],
        ),
    ] {
        let mut windows = set(nexts);
        assert_eq!(
            frames_until_settled(&mut windows, &ran_app, rest),
            want,
            "{label}"
        );
    }

    let mut windows = set([idle, step]);
    windows.follow_all();
    assert_eq!(
        frames_until_settled(&mut windows, &[true; 2], idle),
        [(1, 1), (1, 1)],
        "a change all follow"
    );
}

/// A device recovery holds every window until its backoff ends, whatever each was due for: a wake
/// before then redraws none and waits for the end, a follow in between included, and the wake at it
/// redraws all; a window with a later hold of its own keeps it. A recovery that holds then follows:
/// each window due now.
#[test]
fn a_recovery_holds_every_window_then_each_follows() {
    let t0 = Instant::now();
    let mut windows = set([
        FramePresent::Immediate,
        FramePresent::Idle,
        FramePresent::At(ms(t0, 500)),
    ]);
    windows.hold_until(ms(t0, 100));
    windows.follow_all();
    let due = |windows: &WindowSet<FakeWindow>, at| {
        [0, 1, 2].map(|slot| windows.is_due(WindowSlot(slot), ms(t0, at)))
    };
    assert_eq!(due(&windows, 99), [false; 3]);
    assert_eq!(due(&windows, 100), [true; 3]);
    assert_eq!(windows.wake(ms(t0, 99)), Some(ms(t0, 100)));
    assert_eq!(redrawn(&windows), Vec::<usize>::new(), "held");
    assert_eq!(windows.wake(ms(t0, 100)), None);
    assert_eq!(redrawn(&windows), [0, 1, 2], "the backoff ended");
    windows.at(WindowSlot(1)).pace.earliest_redraw_at = Some(ms(t0, 300));
    windows.hold_until(ms(t0, 200));
    assert_eq!(
        windows
            .iter()
            .map(|win| win.pace.earliest_redraw_at)
            .collect::<Vec<_>>(),
        [200, 300, 200].map(|at| Some(ms(t0, at))),
    );

    let mut windows = set([
        FramePresent::Immediate,
        FramePresent::Idle,
        FramePresent::At(ms(t0, 500)),
    ]);
    windows.follow_all();
    assert_eq!(nexts(&windows), [FramePresent::Immediate; 3]);
    assert_eq!(follows(&windows), [1; 3]);
}
