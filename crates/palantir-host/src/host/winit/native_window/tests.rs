use std::time::{Duration, Instant};

use crate::host::realtime_clock::RealtimeClock;
use crate::host::winit::native_window::visibility::Visibility;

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
    use crate::host::winit::native_window::applied_levels::{AppliedLevels, ImeChange};
    use palantir_core::parts::ImeArea;
    use palantir_core::{ColorScheme, CursorIcon, Rect, WidgetId};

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

/// A redraw runs in a window that shows and is past its hold, and in no other; input that may move
/// the focus runs through a hold, as the next key does not wait for it; a close request runs in
/// each, as skipping it would close a hidden document with no prompt, or leave it open.
#[test]
fn a_close_request_runs_where_a_redraw_is_skipped() {
    use crate::host::winit::native_window::FrameTurn;

    for hidden in [false, true] {
        for held in [false, true] {
            assert_eq!(
                FrameTurn::Redraw.runs(hidden, held),
                !hidden && !held,
                "hidden {hidden}, held {held}",
            );
            assert_eq!(
                FrameTurn::Input.runs(hidden, held),
                !hidden,
                "hidden {hidden}, held {held}",
            );
            assert!(
                FrameTurn::Close.runs(hidden, held),
                "hidden {hidden}, held {held}"
            );
        }
    }
}

/// What a window does after each acquire outcome. A frame that painted nothing, as one that
/// presented, runs the next for what it asked, and a window found hidden waits to be shown, whatever
/// its frame asked for. A validation failure backs off from 16 ms, doubling to the 500 ms ceiling
/// (16, 32, 64, 128, 256, 500, 500); a frame withheld tries the next at once and leaves the back-off
/// where it stands, so it neither resets nor grows; a lost surface backs off the same way and
/// reconfigures nothing, as the host makes a new one, and so does a timeout; any other outcome
/// clears the back-off. A suboptimal swapchain rebuilds once per size, an outdated one every time,
/// at once where its size is new since a present and backing off where a rebuild did not mend it; a
/// present in between lets the size rebuild again, as an output or transform change makes a
/// swapchain of a size seen before suboptimal.
#[test]
fn the_schedule_follows_each_acquire_outcome() {
    use crate::host::winit::native_window::present_schedule::{
        AcquireOutcome as O, NextFrame, PresentDecision, PresentSchedule,
    };
    use glam::UVec2;

    let ms = |delay| Some(Duration::from_millis(delay));
    let small = UVec2::new(64, 48);
    let large = UVec2::new(80, 48);
    let (asked, retry, idle) = (NextFrame::Asked, NextFrame::Retry, NextFrame::Idle);
    let mut schedule = PresentSchedule::default();
    for (label, outcome, rebuild, next, retry_after) in [
        ("a still frame", O::Skipped, false, asked, None),
        ("a painted frame", O::Presented, false, asked, None),
        ("withheld", O::Withheld, false, retry, None),
        ("a hidden window", O::Occluded, false, idle, None),
        ("a timeout", O::Timeout, false, retry, ms(16)),
        (
            "an outdated swapchain",
            O::Outdated(small),
            true,
            retry,
            None,
        ),
        (
            "outdated by a resize",
            O::Outdated(large),
            true,
            retry,
            None,
        ),
        ("outdated still", O::Outdated(large), true, retry, ms(16)),
        ("and again", O::Outdated(large), true, retry, ms(32)),
        ("stale at 64 × 48", O::Suboptimal(small), true, asked, None),
        (
            "still stale there",
            O::Suboptimal(small),
            false,
            asked,
            None,
        ),
        ("stale at 80 × 48", O::Suboptimal(large), true, asked, None),
        ("presented at last", O::Presented, false, asked, None),
        (
            "stale at 80 × 48 again",
            O::Suboptimal(large),
            true,
            asked,
            None,
        ),
        (
            "outdated after a present",
            O::Outdated(large),
            true,
            retry,
            None,
        ),
        ("rejected", O::Validation, false, retry, ms(16)),
        ("withheld between two", O::Withheld, false, retry, ms(16)),
        ("rejected twice", O::Validation, false, retry, ms(32)),
        ("three times", O::Validation, false, retry, ms(64)),
        ("four times", O::Validation, false, retry, ms(128)),
        ("five times", O::Validation, false, retry, ms(256)),
        ("six times", O::Validation, false, retry, ms(500)),
        ("at the ceiling", O::Validation, false, retry, ms(500)),
        ("presented again", O::Presented, false, asked, None),
        ("rejected anew", O::Validation, false, retry, ms(16)),
        ("a still frame clears it", O::Skipped, false, asked, None),
        ("a lost surface", O::Lost, false, retry, ms(16)),
        ("lost again", O::Lost, false, retry, ms(32)),
        ("made again and presented", O::Presented, false, asked, None),
    ] {
        assert_eq!(
            schedule.after(outcome),
            PresentDecision {
                rebuild,
                next,
                retry_after,
            },
            "{label}"
        );
    }
}
