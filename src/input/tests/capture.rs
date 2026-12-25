//! The press-run rule on its own: whether a press chains onto the last one, at the interval's and
//! the radius's edges.

use crate::cascade::PressTarget;
use crate::input::capture::{
    Capture, DOUBLE_CLICK_INTERVAL, DOUBLE_CLICK_RADIUS, PressMotion, PressRun,
};
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::pointer::PointerKind;
use crate::primitives::input::sense::Sense;
use glam::Vec2;
use std::time::Duration;

fn target() -> WidgetId {
    WidgetId::from_hash("target")
}

const fn sensing(id: WidgetId, sense: Sense) -> PressTarget {
    PressTarget { id, sense }
}

/// Each row presses once after a run of `count` presses on `target` at the origin at time zero,
/// under the double-click `interval`. The interval is the press's to read, as a platform setting
/// moves it: 300 ms after the last chains under a 400 ms interval, as GNOME's default, and starts
/// over under a 200 ms one.
#[test]
fn a_press_chains_inside_the_window_and_radius_on_the_same_target() {
    #[derive(Debug)]
    struct Row {
        label: &'static str,
        count: u8,
        on: WidgetId,
        pos: Vec2,
        now: Duration,
        interval: Duration,
        want: u8,
    }
    let row = |label, count, pos, now, want| Row {
        label,
        count,
        on: target(),
        pos,
        now,
        interval: DOUBLE_CLICK_INTERVAL,
        want,
    };
    let ms = Duration::from_millis;
    let rows = [
        row(
            "a quick press on the spot chains",
            1,
            Vec2::ZERO,
            Duration::ZERO,
            2,
        ),
        row(
            "exactly the interval still chains",
            1,
            Vec2::ZERO,
            DOUBLE_CLICK_INTERVAL,
            2,
        ),
        row(
            "a nanosecond past the interval starts over",
            1,
            Vec2::ZERO,
            DOUBLE_CLICK_INTERVAL + Duration::from_nanos(1),
            1,
        ),
        row(
            "exactly the radius still chains",
            2,
            Vec2::new(DOUBLE_CLICK_RADIUS, 0.0),
            Duration::ZERO,
            3,
        ),
        row(
            "past the radius starts over",
            2,
            Vec2::new(DOUBLE_CLICK_RADIUS + 0.01, 0.0),
            Duration::ZERO,
            1,
        ),
        Row {
            on: WidgetId::from_hash("other"),
            ..row(
                "another target starts over",
                1,
                Vec2::ZERO,
                Duration::ZERO,
                1,
            )
        },
        row(
            "the count saturates",
            u8::MAX,
            Vec2::ZERO,
            Duration::ZERO,
            u8::MAX,
        ),
        Row {
            interval: ms(400),
            ..row(
                "a 400 ms interval holds a 300 ms gap",
                1,
                Vec2::ZERO,
                ms(300),
                2,
            )
        },
        Row {
            interval: ms(200),
            ..row("a 200 ms interval does not", 1, Vec2::ZERO, ms(300), 1)
        },
    ];
    for Row {
        label,
        count,
        on,
        pos,
        now,
        interval,
        want,
    } in rows
    {
        let mut cap = Capture::after(PressRun::new(
            Duration::ZERO,
            target(),
            Vec2::ZERO,
            PointerKind::Mouse,
            count,
        ));
        cap.begin_press(
            sensing(on, Sense::CLICK),
            pos,
            PointerKind::Mouse,
            now,
            interval,
        );
        assert_eq!(cap.press_count(), Some(want), "{label}");
        assert_eq!(
            cap.run(),
            Some(PressRun::new(now, on, pos, PointerKind::Mouse, want)),
            "{label}: the run follows the press"
        );
    }
}

#[test]
fn a_first_press_starts_a_run_at_one() {
    let mut cap = Capture::default();
    cap.begin_press(
        sensing(target(), Sense::CLICK),
        Vec2::ONE,
        PointerKind::Mouse,
        Duration::from_secs(3),
        DOUBLE_CLICK_INTERVAL,
    );
    assert_eq!(cap.press_count(), Some(1));
}

/// A press is held to its own kind's limits: how far apart two of them chain, and how far one
/// travels before it drags.
#[test]
fn a_finger_and_a_mouse_keep_their_own_limits() {
    let at = |x: f32| Vec2::new(x, 0.0);
    let press = |cap: &mut Capture, kind, x| {
        let on = sensing(target(), Sense::DRAG);
        cap.begin_press(on, at(x), kind, Duration::ZERO, DOUBLE_CLICK_INTERVAL);
        cap.press_count()
    };
    for (x, mouse, finger) in [(5.0, 2, 2), (5.01, 1, 2), (100.0, 1, 2), (100.01, 1, 1)] {
        for (kind, want) in [(PointerKind::Mouse, mouse), (PointerKind::Touch, finger)] {
            let mut cap = Capture::default();
            press(&mut cap, kind, 0.0);
            cap.abandon_press();
            assert_eq!(
                press(&mut cap, kind, x),
                Some(want),
                "{kind:?} {x} px apart"
            );
        }
    }
    for (x, mouse, finger) in [
        (3.99, false, false),
        (4.0, true, false),
        (17.99, true, false),
        (18.0, true, true),
    ] {
        for (kind, want) in [(PointerKind::Mouse, mouse), (PointerKind::Touch, finger)] {
            let mut cap = Capture::default();
            press(&mut cap, kind, 0.0);
            let want = if want {
                PressMotion::Latched
            } else {
                PressMotion::Still
            };
            assert_eq!(cap.travel_to(at(x)), want, "{kind:?} travels {x} px");
        }
    }
    let mut cap = Capture::default();
    press(&mut cap, PointerKind::Mouse, 0.0);
    cap.abandon_press();
    assert_eq!(
        press(&mut cap, PointerKind::Touch, 0.0),
        Some(1),
        "a finger's press does not chain onto a mouse's"
    );
}
