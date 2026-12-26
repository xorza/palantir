use std::time::{Duration, Instant};

use crate::host::realtime_clock::RealtimeClock;
use crate::host::winit::window::visibility::Visibility;

/// A frame run 5 ms into a hidden span is stamped with the reading that restarts the span, so
/// showing at 100 ms skips 95 ms and the clock goes on from the stamp exactly.
#[test]
fn a_frame_in_a_hidden_window_leaves_the_clock_at_its_stamp() {
    let mut clock = RealtimeClock::new();
    let start = clock.deadline(Duration::ZERO).unwrap();
    let at = |ms| start + Duration::from_millis(ms);
    let mut visibility = Visibility::default();
    assert_eq!(visibility.set_occluded(true, at(0)), None);
    visibility.restart(at(5));
    let stamp = clock.at(at(5));
    assert_eq!(stamp, Duration::from_millis(5));
    let hidden = visibility.set_occluded(false, at(100)).unwrap();
    assert_eq!(hidden, Duration::from_millis(95));
    clock.skip(hidden);
    assert_eq!(clock.at(at(100)), stamp);
}

/// Hidden by occlusion at 0 s and shown at 3 s, the clock skips 3 s. A minimize during an
/// occlusion keeps the window hidden past the un-occlude, so the span ends only when both clear
/// (at 10 s, after 4 s). A frame run while hidden at 12 s restarts the span, so showing at 14 s
/// skips 2 s, not 4 s; a second occlusion report does not move the start. Each span's end marks
/// the next frame as shown again, once.
#[test]
fn a_hidden_span_ends_when_every_reason_clears() {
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
    use crate::window::ime_area::ImeArea;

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
            owner: WidgetId::from_hash(owner),
            rect,
        })
    };
    let scaled = Rect::new(15.0, 30.0, 3.0, 24.0);
    // (area, scale, what the platform must do, the physical area held after it)
    for (area, scale, change, held) in [
        (None, 1.0, None, None),
        (of(1, a), 1.0, Some(ImeChange::Enable(a)), Some(a)),
        (of(1, a), 1.0, None, Some(a)),
        (of(1, a), 1.5, Some(ImeChange::Move(scaled)), Some(scaled)),
        (of(1, a), 1.5, None, Some(scaled)),
        (of(1, b), 1.0, Some(ImeChange::Move(b)), Some(b)),
        (of(2, c), 1.0, Some(ImeChange::Restart(c)), Some(c)),
        (of(3, c), 1.0, Some(ImeChange::Restart(c)), Some(c)),
        (None, 1.0, Some(ImeChange::Disable), None),
        (None, 1.0, None, None),
        (of(3, c), 1.0, Some(ImeChange::Enable(c)), Some(c)),
    ] {
        assert_eq!(
            levels.set_ime_area(area, scale),
            change,
            "{area:?} at {scale}"
        );
        assert_eq!(levels.ime_area(), held, "{area:?} at {scale}");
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

/// How each acquire outcome schedules the next frame. A repaint that a frame which painted nothing
/// asks for waits for the next refresh, and without vsync runs at once, as after a present. A
/// validation failure backs off from 16 ms, doubling to the 500 ms ceiling (16, 32, 64, 128, 256,
/// 500, 500), ahead of any repaint the frame asked for or a wake it is due at; a frame withheld
/// asks for the next at once and leaves the back-off where it stands, so it neither resets nor
/// grows; a lost surface backs off the same way and reconfigures nothing, as the host makes a new
/// one; any other outcome clears the back-off. A suboptimal swapchain rebuilds once per size, an
/// outdated one every time; a present in between lets the size rebuild again, as an output or
/// transform change makes a swapchain of a size seen before suboptimal.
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
    let refresh = Duration::from_secs(1);
    let still = O::Skipped {
        next_refresh: Some(refresh),
    };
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
            still,
            report(false, None),
            wake(Wake::Idle),
        ),
        (
            "a still frame that asks",
            still,
            report(true, None),
            wake(Wake::At(refresh)),
        ),
        (
            "a still frame that asks, and is due later",
            still,
            report(true, Some(due)),
            wake(Wake::At(refresh)),
        ),
        (
            "a still frame that asks, without vsync",
            O::Skipped { next_refresh: None },
            report(true, Some(due)),
            wake(Wake::Now),
        ),
        (
            "a still frame due later",
            still,
            report(false, Some(due)),
            wake(Wake::At(due)),
        ),
        (
            "a painted frame that asks",
            O::Presented,
            report(true, Some(due)),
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
            still,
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
