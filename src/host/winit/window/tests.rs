use std::time::{Duration, Instant};

use glam::Vec2;

use crate::host::winit::input::translator::PointerTrace;
use crate::host::winit::window::PointerAnchor;

const AT: Vec2 = Vec2::new(300.0, 120.0);

fn anchor(scale: f32) -> Option<PointerAnchor> {
    PointerAnchor::after(None, PointerTrace::At(AT), scale)
}

#[test]
fn a_trace_records_a_position_and_a_departure_clears_one() {
    let held = anchor(2.0);
    assert_eq!(held.map(|a| a.physical), Some(AT));

    assert_eq!(
        PointerAnchor::after(held, PointerTrace::Unchanged, 4.0),
        held,
        "an event carrying no position leaves the anchor alone, scale included",
    );
    assert_eq!(PointerAnchor::after(held, PointerTrace::Gone, 2.0), None);
    assert_eq!(
        PointerAnchor::after(None, PointerTrace::Unchanged, 2.0),
        None,
    );
}

/// The pointer sits at physical (300, 120). At scale 2 the recorder holds (150, 60); after a move
/// to 2.5 it must hold (120, 48).
#[test]
fn a_scale_move_restates_the_position_once() {
    let mut held = anchor(2.0).unwrap();
    assert_eq!(held.restate_at(2.5), Some(Vec2::new(120.0, 48.0)));
    assert_eq!(
        held.restate_at(2.5),
        None,
        "the anchor adopted the scale, so the recorder is up to date",
    );
    assert_eq!(
        held.restate_at(2.0),
        Some(Vec2::new(150.0, 60.0)),
        "and a move back restates the position it started at",
    );
}

#[test]
fn an_unmoved_scale_restates_nothing() {
    assert_eq!(anchor(1.5).unwrap().restate_at(1.5), None);
}

/// Hidden by occlusion at 0 s and shown at 3 s, the clock skips 3 s. A minimize during an
/// occlusion keeps the window hidden past the un-occlude, so the span ends only when both clear
/// (at 10 s, after 4 s). A frame run while hidden at 12 s restarts the span, so showing at 14 s
/// skips 2 s, not 4 s; a second occlusion report does not move the start. Each span's end marks
/// the next frame as shown again, once.
#[test]
fn a_hidden_span_ends_when_every_reason_clears() {
    use crate::host::winit::window::visibility::Visibility;

    let t0 = Instant::now();
    let at = |s: u64| t0 + Duration::from_secs(s);
    let mut v = Visibility::default();
    assert!(!v.is_hidden());
    assert_eq!(v.set_occluded(true, at(0)), None);
    assert_eq!(
        v.set_occluded(true, at(1)),
        None,
        "a repeat keeps the start"
    );
    assert!(v.is_hidden());
    assert!(!v.take_shown_again(), "still hidden");
    assert_eq!(v.set_occluded(false, at(3)), Some(Duration::from_secs(3)));
    assert!(!v.is_hidden());
    assert!(v.take_shown_again());
    assert!(!v.take_shown_again(), "one frame takes it");

    assert_eq!(v.set_occluded(true, at(6)), None);
    assert_eq!(v.set_minimized(true, at(7)), None);
    assert_eq!(v.set_occluded(false, at(8)), None, "still minimized");
    assert!(v.is_hidden() && v.is_minimized());
    assert!(!v.take_shown_again(), "still minimized");
    assert_eq!(v.set_minimized(false, at(10)), Some(Duration::from_secs(4)));
    assert!(v.take_shown_again());

    assert_eq!(v.set_occluded(true, at(11)), None);
    v.restart(at(12));
    assert_eq!(v.set_occluded(false, at(14)), Some(Duration::from_secs(2)));
    v.restart(at(15));
    assert!(!v.is_hidden(), "a restart while shown hides nothing");
}

/// Each level reaches the platform only on a change: the IME turns on with its first area, moves
/// with a new one of the same widget, starts again for another widget's, at the same caret too,
/// stays for a repeat, and turns off once. Its area goes in physical px, every component times the
/// scale (10, 20, 2, 16 at 1.5 → 15, 30, 3, 24), so a new scale moves it. The decorations' scheme
/// moves only away from the one the window opened in.
#[test]
fn applied_levels_report_only_changes() {
    use crate::host::winit::window::applied_levels::{AppliedLevels, ImeChange};
    use crate::primitives::geometry::rect::Rect;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::theme::color_scheme::ColorScheme;
    use crate::window::cursor_icon::CursorIcon;
    use crate::window::window_output::ImeArea;

    let mut levels = AppliedLevels::new(ColorScheme::Dark);
    for (cursor, changed) in [
        (CursorIcon::default(), false),
        (CursorIcon::Text, true),
        (CursorIcon::Text, false),
        (CursorIcon::Pointer, true),
    ] {
        assert_eq!(levels.set_cursor(cursor), changed, "{cursor:?}");
    }

    let a = Rect::new(10.0, 20.0, 2.0, 16.0);
    let b = Rect::new(30.0, 20.0, 2.0, 16.0);
    let c = Rect::new(10.0, 60.0, 2.0, 16.0);
    let of = |owner: u64, rect| {
        Some(ImeArea {
            owner: Some(WidgetId::from_hash(owner)),
            rect,
        })
    };
    let scaled = Rect::new(15.0, 30.0, 3.0, 24.0);
    for (area, scale, change) in [
        (None, 1.0, None),
        (of(1, a), 1.0, Some(ImeChange::Enable(a))),
        (of(1, a), 1.0, None),
        (of(1, a), 1.5, Some(ImeChange::Move(scaled))),
        (of(1, a), 1.5, None),
        (of(1, b), 1.0, Some(ImeChange::Move(b))),
        (of(2, c), 1.0, Some(ImeChange::Restart(c))),
        (of(3, c), 1.0, Some(ImeChange::Restart(c))),
        (None, 1.0, Some(ImeChange::Disable)),
        (None, 1.0, None),
        (of(3, c), 1.0, Some(ImeChange::Enable(c))),
    ] {
        assert_eq!(
            levels.set_ime_area(area, scale),
            change,
            "{area:?} at {scale}"
        );
    }

    // Opened dark: a repeat of the opening scheme tells the platform nothing.
    for (scheme, changed) in [
        (ColorScheme::Dark, false),
        (ColorScheme::Light, true),
        (ColorScheme::Light, false),
        (ColorScheme::Dark, true),
    ] {
        assert_eq!(levels.set_color_scheme(scheme), changed, "{scheme:?}");
    }
}

/// A redraw runs in a window that shows and is past its hold, and in no other; a close request runs
/// in each, as skipping it would close a hidden document with no prompt, or leave it open.
#[test]
fn a_close_request_runs_where_a_redraw_is_skipped() {
    use crate::host::winit::window::FrameTurn;

    for hidden in [false, true] {
        for held in [false, true] {
            assert_eq!(
                FrameTurn::Redraw.runs(hidden, held),
                !hidden && !held,
                "hidden {hidden}, held {held}",
            );
            assert!(
                FrameTurn::Close.runs(hidden, held),
                "hidden {hidden}, held {held}"
            );
        }
    }
}

/// How each acquire outcome schedules the next frame. A validation failure backs off from 16 ms,
/// doubling to the 500 ms ceiling (16, 32, 64, 128, 256, 500, 500), ahead of any repaint the frame
/// asked for or a wake it is due at; a frame withheld asks for the next at once and leaves the
/// back-off where it stands, so it neither resets nor grows; a lost surface backs off the same way
/// and reconfigures nothing, as the host makes a new one; any other outcome clears the back-off. A
/// suboptimal swapchain rebuilds once per size, an outdated one every time; a present in between
/// lets the size rebuild again, as an output or transform change makes a swapchain of a size seen
/// before suboptimal.
#[test]
fn the_schedule_follows_each_acquire_outcome() {
    use crate::host::winit::window::present_schedule::{
        AcquireOutcome as O, PresentDecision, PresentSchedule, Wake,
    };
    use crate::ui::frame_report::{FramePaint, FrameReport};
    use glam::UVec2;

    let report = |repaint_requested, repaint_at| FrameReport {
        repaint_requested,
        repaint_at,
        earliest_repaint_at: None,
        paint: FramePaint::Skip,
    };
    let due = Duration::from_secs(2);
    let ms = Duration::from_millis;
    let mut schedule = PresentSchedule::default();
    let mut step = |outcome, report: &FrameReport| schedule.after(outcome, report);
    let wake = |wake| PresentDecision {
        rebuild: false,
        wake,
        retry_after: None,
    };
    let rebuild = |wake| PresentDecision {
        rebuild: true,
        wake,
        retry_after: None,
    };
    let retry = |delay| PresentDecision {
        rebuild: false,
        wake: Wake::Now,
        retry_after: Some(delay),
    };

    for (label, outcome, report, want) in [
        (
            "a still frame",
            O::Skipped,
            report(false, None),
            wake(Wake::Idle),
        ),
        (
            "a still frame that asks",
            O::Skipped,
            report(true, None),
            wake(Wake::Now),
        ),
        (
            "a timed wake",
            O::Presented,
            report(false, Some(due)),
            wake(Wake::At(due)),
        ),
        (
            "withheld",
            O::Withheld,
            report(false, None),
            wake(Wake::Now),
        ),
        (
            "a hidden window",
            O::Occluded,
            report(true, None),
            wake(Wake::Idle),
        ),
        (
            "a timeout",
            O::Timeout,
            report(false, None),
            wake(Wake::Now),
        ),
        (
            "an outdated swapchain",
            O::Outdated,
            report(false, None),
            rebuild(Wake::Now),
        ),
        (
            "and again",
            O::Outdated,
            report(false, None),
            rebuild(Wake::Now),
        ),
        (
            "stale at 64 × 48",
            O::Suboptimal(UVec2::new(64, 48)),
            report(false, None),
            rebuild(Wake::Idle),
        ),
        (
            "still stale there",
            O::Suboptimal(UVec2::new(64, 48)),
            report(false, None),
            wake(Wake::Idle),
        ),
        (
            "stale at 80 × 48",
            O::Suboptimal(UVec2::new(80, 48)),
            report(false, None),
            rebuild(Wake::Idle),
        ),
        (
            "presented at last",
            O::Presented,
            report(false, None),
            wake(Wake::Idle),
        ),
        (
            "stale at 80 × 48 again",
            O::Suboptimal(UVec2::new(80, 48)),
            report(false, None),
            rebuild(Wake::Idle),
        ),
        (
            "rejected",
            O::Validation,
            report(true, Some(due)),
            retry(ms(16)),
        ),
        (
            "withheld between two",
            O::Withheld,
            report(false, None),
            retry(ms(16)),
        ),
        (
            "rejected twice",
            O::Validation,
            report(false, None),
            retry(ms(32)),
        ),
        (
            "three times",
            O::Validation,
            report(false, None),
            retry(ms(64)),
        ),
        (
            "four times",
            O::Validation,
            report(false, None),
            retry(ms(128)),
        ),
        (
            "five times",
            O::Validation,
            report(false, None),
            retry(ms(256)),
        ),
        (
            "six times",
            O::Validation,
            report(false, None),
            retry(ms(500)),
        ),
        (
            "at the ceiling",
            O::Validation,
            report(false, None),
            retry(ms(500)),
        ),
        (
            "presented again",
            O::Presented,
            report(false, None),
            wake(Wake::Idle),
        ),
        (
            "rejected anew",
            O::Validation,
            report(false, None),
            retry(ms(16)),
        ),
        (
            "a still frame clears it",
            O::Skipped,
            report(false, None),
            wake(Wake::Idle),
        ),
        (
            "a lost surface",
            O::Lost,
            report(false, None),
            retry(ms(16)),
        ),
        ("lost again", O::Lost, report(true, None), retry(ms(32))),
        (
            "made again and presented",
            O::Presented,
            report(false, None),
            wake(Wake::Idle),
        ),
    ] {
        assert_eq!(step(outcome, &report), want, "{label}");
    }
}
