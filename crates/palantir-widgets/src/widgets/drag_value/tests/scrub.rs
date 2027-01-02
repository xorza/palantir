//! The drag gesture: what continues it, what ends it, and what never starts it.

use crate::tests_kit::harness_kit::{self, Ui};
use glam::{UVec2, Vec2};

use crate::tests_kit::given::Given;
use crate::widgets::drag_value::DragValue;
use crate::widgets::drag_value::tests::support::{SCRUB, Settings, deferred_frame, live_frame};
use crate::widgets::edit::Edit;
use crate::widgets::panel::Panel;
use palantir_core::{Configure, EditEnd, InputEvent, PointerButton, Sense, SystemScale, WidgetId};
use palantir_host::Harness;

#[test]
fn scrub_distance_is_scale_invariant() {
    use palantir_core::TranslateScale;

    let id = WidgetId::from_hash("scaled-drag-value");
    for scale in [0.5, 1.0, 2.0] {
        let mut h = harness_kit::acting(UVec2::new(300, 120));
        let mut value = 10.0_f64;
        let build = |ui: &mut Ui<Edit<f64>>, value: &f64| {
            Panel::zstack()
                .id(WidgetId::from_hash("scaled-drag-value-parent"))
                .transform(TranslateScale::from_scale(scale))
                .size((100.0, 40.0))
                .show(ui, |ui| {
                    DragValue::new(*value)
                        .editable(false)
                        .id(id)
                        .size((100.0, 40.0))
                        .show(ui)
                        .on_event(ui, |edit| edit);
                });
        };
        Given::live(&mut h, &mut value, build);

        let drag = h.point_in(id, Vec2::new(70.0, 20.0));
        h.press(h.point_in(id, Vec2::new(50.0, 20.0)), PointerButton::Left);
        h.hover(drag);
        Given::live(&mut h, &mut value, build);

        assert_eq!(value, 30.0, "20 logical px at {scale}× must add exactly 20");
    }
}

#[test]
fn pointer_leaving_surface_does_not_split_the_gesture() {
    // A mid-scrub window exit must not commit, and the resumed drag must commit on the real release.
    let id = WidgetId::from_hash("dv-pointer-leave");
    let mut h = harness_kit::acting(UVec2::new(300, 100));
    let mut canonical = 10.0_f64;
    deferred_frame(&mut h, id, &mut canonical, SCRUB);

    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    h.drag_to(Vec2::new(70.0, 20.0));
    deferred_frame(&mut h, id, &mut canonical, SCRUB);

    h.on_input(InputEvent::PointerLeft);
    let s = deferred_frame(&mut h, id, &mut canonical, SCRUB);
    assert!(!s.committed(), "window exit is not a release");
    assert_eq!(canonical, 10.0);

    h.hover(Vec2::new(75.0, 20.0));
    let s = deferred_frame(&mut h, id, &mut canonical, SCRUB);
    assert!(s.changed() && !s.committed(), "resumed drag keeps writing");

    h.release(PointerButton::Left);
    let s = deferred_frame(&mut h, id, &mut canonical, SCRUB);
    assert!(s.committed() && s.commits() == 1);
    assert_eq!(canonical, 35.0, "one gesture, one commit, full travel");
}

/// A scrub shows its value as it runs, so losing the surface's focus commits it where it got to:
/// 20 px from 10 at speed 1.
#[test]
fn a_scrub_cut_off_commits_where_it_got_to() {
    let id = WidgetId::from_hash("dv-cut");
    let mut h = harness_kit::acting(UVec2::new(300, 100));
    let mut canonical = 10.0_f64;
    deferred_frame(&mut h, id, &mut canonical, SCRUB);
    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    h.drag_to(Vec2::new(70.0, 20.0));
    deferred_frame(&mut h, id, &mut canonical, SCRUB);
    h.on_input(InputEvent::SurfaceFocusLost);
    let s = deferred_frame(&mut h, id, &mut canonical, SCRUB);
    assert_eq!(s.commits(), 1);
    assert_eq!(canonical, 30.0);
}

/// Asking a chip that opens no editor for an edit, or ending the one it does not have, is nothing to
/// its scrub: 20 px from 10 at speed 1 stay 30 over it, and 10 px more with the release commit 40,
/// one gesture, in an app that takes each value as it comes.
#[test]
fn an_edit_that_never_shows_leaves_the_scrub() {
    let id = WidgetId::from_hash("dv-stop");
    for end in [None, Some(EditEnd::Canceled), Some(EditEnd::Blurred)] {
        let mut h = harness_kit::acting(UVec2::new(300, 100));
        let mut canonical = 10.0_f64;
        live_frame(&mut h, id, &mut canonical, SCRUB);
        h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
        h.drag_to(Vec2::new(70.0, 20.0));
        live_frame(&mut h, id, &mut canonical, SCRUB);
        h.command(|commands| match end {
            None => DragValue::start_editing(commands, id),
            Some(end) => DragValue::stop_editing(commands, id, end),
        });
        let s = live_frame(&mut h, id, &mut canonical, SCRUB);
        assert_eq!(s.0, [], "{end:?}");
        h.drag_to(Vec2::new(80.0, 20.0));
        h.release(PointerButton::Left);
        let s = live_frame(&mut h, id, &mut canonical, SCRUB);
        assert_eq!((s.commits(), canonical), (1, 40.0), "{end:?}");
    }
}

/// A flick commits where it was let go, not where the last frame saw it: latched at +10 from 0, then
/// moved to +280 and released before the next frame, at a speed of 1 the value ends at 280, stored
/// by one commit.
#[test]
fn a_flick_commits_the_travel_its_release_came_with() {
    let id = WidgetId::from_hash("dv-flick");
    let mut h = harness_kit::acting(UVec2::new(400, 100));
    let mut canonical = 0.0_f64;
    deferred_frame(&mut h, id, &mut canonical, SCRUB);
    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    h.drag_to(Vec2::new(60.0, 20.0));
    deferred_frame(&mut h, id, &mut canonical, SCRUB);
    deferred_frame(&mut h, id, &mut canonical, SCRUB);
    h.drag_to(Vec2::new(330.0, 20.0));
    h.release(PointerButton::Left);
    let mut commits = 0;
    for _ in 0..3 {
        let s = deferred_frame(&mut h, id, &mut canonical, SCRUB);
        commits += s.commits();
    }
    assert_eq!((canonical, commits), (280.0, 1));
}

/// A scrub back to where it began stores the value it began from, digits past the decimals and all,
/// and commits nothing: 0.1234 out 5 px at 0.1 stores 0.62 at two decimals, back at 0 it is 0.1234.
#[test]
fn a_scrub_out_and_back_leaves_the_value() {
    let id = WidgetId::from_hash("dv-out-and-back");
    let mut h = harness_kit::acting(UVec2::new(300, 100));
    let mut value = 0.1234_f64;
    let mut frame = |h: &mut Harness<Edit<f64>>| {
        let given = live_frame(h, id, &mut value, |d| d.editable(false).speed(0.1));
        (value, given.changed(), given.committed())
    };
    assert_eq!(frame(&mut h), (0.1234, false, false));
    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    h.drag_to(Vec2::new(55.0, 20.0));
    assert_eq!(frame(&mut h), (0.62, true, false));
    h.hover(Vec2::new(50.0, 20.0));
    assert_eq!(frame(&mut h), (0.1234, true, false));
    h.release(PointerButton::Left);
    assert_eq!(frame(&mut h), (0.1234, false, false));
}

#[test]
fn transient_disable_does_not_swallow_the_gesture() {
    let id = WidgetId::from_hash("dv-transient-disable");
    let mut h = harness_kit::acting(UVec2::new(300, 100));
    let mut canonical = 10.0_f64;
    deferred_frame(&mut h, id, &mut canonical, SCRUB);

    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    h.drag_to(Vec2::new(70.0, 20.0));
    deferred_frame(&mut h, id, &mut canonical, SCRUB);

    let s = deferred_frame(&mut h, id, &mut canonical, |d| {
        d.editable(false).disabled(true)
    });
    assert!(
        !s.changed() && !s.committed(),
        "disabled frame writes nothing"
    );

    // Re-enabled, button held: one settle frame (the cascaded disabled flag is stale), then
    // scrubbing resumes.
    deferred_frame(&mut h, id, &mut canonical, SCRUB);
    h.drag_to(Vec2::new(75.0, 20.0));
    let s = deferred_frame(&mut h, id, &mut canonical, SCRUB);
    assert!(s.changed(), "scrub resumes after the disable blip");

    h.release(PointerButton::Left);
    let s = deferred_frame(&mut h, id, &mut canonical, SCRUB);
    assert!(s.committed() && s.commits() == 1, "release still commits");
    assert_eq!(canonical, 35.0);
}

#[test]
fn release_while_disabled_drops_the_gesture() {
    let id = WidgetId::from_hash("dv-disabled-release");
    let mut h = harness_kit::acting(UVec2::new(300, 100));
    let mut canonical = 10.0_f64;
    deferred_frame(&mut h, id, &mut canonical, SCRUB);

    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    h.drag_to(Vec2::new(70.0, 20.0));
    deferred_frame(&mut h, id, &mut canonical, SCRUB);

    // Released over a chip shown disabled: a locked control gives no edit and the gesture is over
    // for good.
    let locked: Settings = |d| d.editable(false).disabled(true);
    deferred_frame(&mut h, id, &mut canonical, locked);
    h.release(PointerButton::Left);
    let s = deferred_frame(&mut h, id, &mut canonical, locked);
    assert_eq!(s.0, [], "disabled release drops the gesture");
    let s = deferred_frame(&mut h, id, &mut canonical, SCRUB);
    assert!(!s.committed() && !s.changed());
    assert_eq!(canonical, 10.0);
}

/// The scrub anchors on the integer the target holds, so the whole `i64` domain survives; an `f64`
/// anchor would round values past 2^53 and a sub-step drag would store the rounded number.
#[test]
fn an_exact_integer_survives_a_scrub_that_moves_it_nowhere() {
    const EXACT: i64 = 9_007_199_254_740_993;
    const SLOW: f64 = 0.001;
    let id = WidgetId::from_hash("dv-exact-integer");
    let mut h = harness_kit::acting(UVec2::new(300, 100));
    let mut value = EXACT;
    let frame = |h: &mut Harness<Edit<i64>>, value: &mut i64, speed: f64| {
        Given::live(h, value, |ui, &value| {
            DragValue::new(value)
                .speed(speed)
                .id(id)
                .size((100.0, 40.0))
                .show(ui)
                .on_event(ui, |edit| edit);
        });
    };
    frame(&mut h, &mut value, SLOW);

    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    h.drag_to(Vec2::new(70.0, 20.0));
    frame(&mut h, &mut value, SLOW);
    assert_eq!(value, EXACT, "a sub-step drag moves nothing");
    h.release(PointerButton::Left);
    frame(&mut h, &mut value, SLOW);
    assert_eq!(value, EXACT, "and its commit stores nothing new");

    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    h.drag_to(Vec2::new(70.0, 20.0));
    frame(&mut h, &mut value, 1.0);
    assert_eq!(value, EXACT + 20);
}

#[test]
fn non_left_drags_do_not_scrub() {
    // A right-button drag is someone else's gesture: neither write nor commit.
    let id = WidgetId::from_hash("dv-right-drag");
    for (button, scrubs) in [(PointerButton::Left, true), (PointerButton::Right, false)] {
        let mut h = harness_kit::acting(UVec2::new(300, 100));
        let mut canonical = 10.0_f64;
        deferred_frame(&mut h, id, &mut canonical, SCRUB);

        let press = h.point_in(id, Vec2::new(50.0, 20.0));
        h.press(press, button);
        h.drag_to(press + Vec2::new(20.0, 0.0));
        let s = deferred_frame(&mut h, id, &mut canonical, SCRUB);
        assert_eq!(
            (s.changed(), s.committed()),
            (scrubs, false),
            "{button:?} drag",
        );

        h.release(button);
        let s = deferred_frame(&mut h, id, &mut canonical, SCRUB);
        assert_eq!(s.committed(), scrubs, "{button:?} release");
        assert_eq!(canonical, if scrubs { 30.0 } else { 10.0 }, "{button:?}");
    }
}

/// The widget's sense is folded over the caller's at `show`, so no chain order leaves the chip
/// unable to scrub; `editable` only decides whether the opening click joins the drag.
#[test]
fn the_widgets_own_sense_survives_every_builder_order() {
    let mut h = harness_kit::mono(UVec2::new(300, 100));
    let mut ids = Vec::new();
    let value = 0.0_f64;
    h.frame(|ui| {
        ids.push(DragValue::new(value).auto_id().show(ui).id);
        ids.push(DragValue::new(value).editable(false).auto_id().show(ui).id);
        ids.push(
            DragValue::new(value)
                .editable(false)
                .editable(true)
                .auto_id()
                .show(ui)
                .id,
        );
        ids.push(
            DragValue::new(value)
                .sense(Sense::SCROLL)
                .auto_id()
                .show(ui)
                .id,
        );
    });
    let want = [
        ("plain", Sense::CLICK | Sense::DRAG),
        ("not editable", Sense::DRAG),
        ("toggled back on", Sense::CLICK | Sense::DRAG),
        (
            "caller's own scroll",
            Sense::SCROLL | Sense::CLICK | Sense::DRAG,
        ),
    ];
    let shown = h.widgets(None);
    for (id, (case, sense)) in ids.into_iter().zip(want) {
        let widget = shown.iter().find(|widget| widget.id == id);
        assert_eq!(widget.expect("shown").sense, sense, "case: {case}");
    }
}

/// A value no number names stays until the scrub moves it: a drag straight down over `+inf` writes
/// and commits nothing, and 15 px at 0.1 store 1.5 from the neutral 0.
#[test]
fn a_scrub_of_an_infinite_value_starts_at_zero_once_it_moves() {
    let id = WidgetId::from_hash("dv-infinite");
    for (by, want, moved) in [
        (Vec2::new(0.0, 6.0), f64::INFINITY, false),
        (Vec2::new(15.0, 0.0), 1.5, true),
    ] {
        let mut h = harness_kit::acting(UVec2::new(300, 100));
        let mut value = f64::INFINITY;
        let mut frame = |h: &mut Harness<Edit<f64>>| {
            let given = live_frame(h, id, &mut value, |d| d.editable(false).speed(0.1));
            (value, given.changed(), given.committed())
        };
        frame(&mut h);
        let start = Vec2::new(50.0, 20.0);
        h.press(start, PointerButton::Left);
        h.drag_to(start + by);
        assert_eq!(frame(&mut h), (want, moved, false), "{by}");
        h.release(PointerButton::Left);
        assert_eq!(frame(&mut h), (want, false, moved), "{by}: released");
    }
}

/// A scrub that ended while its chip was disabled is over: a click later opens no gesture on the
/// value the app set since.
#[test]
fn a_scrub_released_while_disabled_does_not_come_back() {
    let id = WidgetId::from_hash("dv-late-click");
    let mut h = harness_kit::acting(UVec2::new(300, 100));
    let mut value = 10.0_f64;
    let frame = |h: &mut Harness<Edit<f64>>, value: &mut f64, disabled: bool| {
        let set: Settings = if disabled {
            |d| d.editable(false).disabled(true)
        } else {
            SCRUB
        };
        live_frame(h, id, value, set)
    };
    frame(&mut h, &mut value, false);
    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    h.drag_to(Vec2::new(70.0, 20.0));
    frame(&mut h, &mut value, false);
    assert_eq!(value, 30.0, "premise");
    frame(&mut h, &mut value, true);
    h.release(PointerButton::Left);
    frame(&mut h, &mut value, true);
    value = 5.0;
    frame(&mut h, &mut value, false);
    frame(&mut h, &mut value, false);
    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    h.release(PointerButton::Left);
    for _ in 0..2 {
        let clicked = frame(&mut h, &mut value, false);
        assert_eq!(clicked.0, []);
    }
    assert_eq!(value, 5.0);
}

/// A scrub keeps its value over a change of scale and goes on from there: 20 px from 10 is 30, the
/// scale doubles, and 5 px of the new ones more is 35.
#[test]
fn a_scrub_stands_over_a_scale_change() {
    let id = WidgetId::from_hash("dv-rescaled");
    let mut h = harness_kit::acting(UVec2::new(600, 200));
    let mut canonical = 10.0_f64;
    deferred_frame(&mut h, id, &mut canonical, SCRUB);
    h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    h.drag_to(Vec2::new(70.0, 20.0));
    deferred_frame(&mut h, id, &mut canonical, SCRUB);
    h.set_system_scale(SystemScale::new(2.0).unwrap());
    for _ in 0..2 {
        deferred_frame(&mut h, id, &mut canonical, SCRUB);
    }
    let chip = h.shown().response_for(id);
    let pointer = chip
        .pointer_local
        .map(|local| local + chip.layout_rect.unwrap().min);
    assert_eq!(pointer, Some(Vec2::new(35.0, 10.0)));
    h.drag_to(Vec2::new(40.0, 10.0));
    deferred_frame(&mut h, id, &mut canonical, SCRUB);
    h.release(PointerButton::Left);
    deferred_frame(&mut h, id, &mut canonical, SCRUB);
    assert_eq!(canonical, 35.0);
}
