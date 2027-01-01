use crate::widgets::text_edit::tests::*;
use palantir_core::{FramePaint, Reduction, Reductions};

/// Whether the field `id`, with nothing selected, paints its caret at the frame's time.
fn caret_painted(h: &Harness, id: WidgetId) -> bool {
    !boxes(h, id).is_empty()
}

/// Caret blink: visible the first half-period, hidden the second, repeating.
/// Reset to visible by any caret / selection / text change; off when unfocused.
#[test]
fn caret_blinks_on_and_off_while_focused() {
    const ID: WidgetId = WidgetId::named("blink-ed");

    fn body(ui: &mut Ui, buf: &mut String) {
        Panel::hstack().auto_id().show(ui, |ui| {
            field::live(ui, ID, buf).size((180.0, 40.0)).show(ui);
        });
    }

    let mut h = harness_kit::mono(NARROW);
    let mut buf = String::new();

    h.set_time(Duration::ZERO).frame(|ui| body(ui, &mut buf));
    assert!(!caret_painted(&h, ID), "unfocused editor paints no caret");

    // Click focuses; caret at byte 0. A fresh frame at t=0 drains the click: phase 0, visible.
    h.click(Vec2::new(20.0, 20.0));
    h.set_time(Duration::from_secs_f32(0.0))
        .frame(|ui| body(ui, &mut buf));
    assert!(caret_painted(&h, ID), "freshly focused: caret visible");

    h.set_time(Duration::from_secs_f32(0.3))
        .frame(|ui| body(ui, &mut buf));
    assert!(
        caret_painted(&h, ID),
        "first half of blink cycle: caret visible",
    );

    h.set_time(Duration::from_secs_f32(0.7))
        .frame(|ui| body(ui, &mut buf));
    assert!(
        !caret_painted(&h, ID),
        "second half of blink cycle: caret hidden",
    );

    h.set_time(Duration::from_secs_f32(1.2))
        .frame(|ui| body(ui, &mut buf));
    assert!(
        caret_painted(&h, ID),
        "after a full period: caret visible again",
    );

    // Typing during a hidden phase must snap the caret back on.
    h.set_time(Duration::from_secs_f32(1.7))
        .frame(|ui| body(ui, &mut buf));
    assert!(
        !caret_painted(&h, ID),
        "precondition: hidden phase before keystroke",
    );
    h.key(Key::Char('a'));
    h.set_time(Duration::from_secs_f32(1.75))
        .frame(|ui| body(ui, &mut buf));
    assert!(
        caret_painted(&h, ID),
        "keystroke resets blink: caret immediately visible",
    );

    // The blink runs for 30 s from the keystroke. 30.75 s after it is a half-period parity hides.
    h.set_time(Duration::from_secs_f32(32.5))
        .frame(|ui| body(ui, &mut buf));
    assert!(caret_painted(&h, ID), "settled once 30 s are over");

    // Long idle: blink stops scheduling and the caret stays visible, so an unattended editor
    // doesn't repaint at 2 Hz forever. t=100s is past `BLINK_STOP_AFTER_IDLE` on an odd
    // half-period, so parity says hidden and the settle overrides it.
    let report = h
        .set_time(Duration::from_secs_f32(100.0))
        .frame(|ui| body(ui, &mut buf));
    assert!(
        caret_painted(&h, ID),
        "long-idle blink stops on the visible phase",
    );
    assert_eq!(
        report.repaint_at, None,
        "a settled caret must stop asking the host for frames",
    );
}

/// The caret blinks under reduced motion and under reduced power alike, as its blink is
/// essential, not decoration: visible at 0.3 s, hidden at 0.7 s, visible at 1.2 s.
#[test]
fn caret_blinks_under_reduced_motion_and_power() {
    let id = WidgetId::from_hash("blink-ed");
    let (kept, reduced) = (Reduction::Unreduced, Reduction::Reduced);
    for (motion, power) in [(reduced, kept), (kept, reduced)] {
        let mut h = harness_kit::mono(NARROW);
        h.set_system_reductions(Reductions {
            motion,
            power,
            ..Reductions::NONE
        });
        let mut buf = String::new();
        let mut body = |ui: &mut Ui| {
            field::live(ui, id, &mut buf).size((180.0, 40.0)).show(ui);
        };
        h.set_time(Duration::ZERO).frame(&mut body);
        h.click(Vec2::new(20.0, 20.0));
        h.set_time(Duration::ZERO).frame(&mut body);
        for (at, shown) in [(0.3, true), (0.7, false), (1.2, true)] {
            h.set_time(Duration::from_secs_f32(at)).frame(&mut body);
            assert_eq!(
                caret_painted(&h, id),
                shown,
                "motion {motion:?}, power {power:?}, at {at} s"
            );
        }
    }
}

/// Caret motion alone resets the blink: `End` leaves the text alone, so the reset rides on
/// `caret_moved` with `edited` and `focus_gained` false.
#[test]
fn caret_motion_alone_resets_blink() {
    const ID: WidgetId = WidgetId::named("caret-move-blink");

    fn body(ui: &mut Ui, buf: &mut String) {
        Panel::hstack().auto_id().show(ui, |ui| {
            field::live(ui, ID, buf).size((180.0, 40.0)).show(ui);
        });
    }

    let mut h = harness_kit::mono(NARROW);
    // Long enough that a click near the left edge is short of the end.
    let mut buf = String::from("abcdefghij");

    h.set_time(Duration::ZERO).frame(|ui| body(ui, &mut buf));
    h.click(Vec2::new(20.0, 20.0));
    h.set_time(Duration::from_secs_f32(0.0))
        .frame(|ui| body(ui, &mut buf));
    let caret_at_click = h.state::<TextEditState>(ID).unwrap().edit.caret.byte;
    assert!(
        caret_at_click < buf.len(),
        "click must land short of the end for `End` to move the caret",
    );

    // 0.7s past the focus reset: the hidden phase.
    h.set_time(Duration::from_secs_f32(0.7))
        .frame(|ui| body(ui, &mut buf));
    assert!(
        !caret_painted(&h, ID),
        "precondition: hidden phase before the caret moves",
    );

    h.key(Key::End);
    h.set_time(Duration::from_secs_f32(0.75))
        .frame(|ui| body(ui, &mut buf));
    let state = h.state::<TextEditState>(ID).unwrap().clone();
    assert_eq!(buf, "abcdefghij", "`End` must not edit the buffer");
    assert_eq!(
        state.edit.caret.byte,
        buf.len(),
        "`End` moves caret to the end"
    );
    assert!(
        caret_painted(&h, ID),
        "caret movement alone resets blink: caret immediately visible",
    );
}

/// Between quantum boundaries the caret anim must not add damage, or an unrelated 60 Hz wake
/// would repaint the caret every frame. `DamageEngine` gates it on
/// `entry.animation.next_wake(prev_now) <= now`.
#[test]
fn caret_animation_does_not_damage_between_quantum_boundaries() {
    // A single recording site keeps the Panel's auto-id stable.
    fn record(ui: &mut Ui, buf: &mut String) {
        Panel::hstack().auto_id().show(ui, |ui| {
            field::live(ui, WidgetId::from_hash("anim-damage"), buf)
                .size((180.0, 40.0))
                .show(ui);
        });
    }

    let mut h = harness_kit::mono(NARROW);
    let mut buf = String::new();

    h.set_time(Duration::from_secs_f32(0.0))
        .frame(|ui| record(ui, &mut buf));

    // Frame 2 (focus): the caret anim registers with started_at=0. This frame is
    // structurally dirty; not asserted.
    h.click(Vec2::new(20.0, 20.0));
    h.set_time(Duration::from_secs_f32(0.0))
        .frame(|ui| record(ui, &mut buf));

    // Frame 3 at t=0.2: `next_wake(0) = 0.5` is not `<= 0.2`, so no anim damage
    // and no other source: report damage is `None`.
    let report = h
        .set_time(Duration::from_secs_f32(0.2))
        .frame(|ui| record(ui, &mut buf));
    assert_eq!(
        report.paint,
        FramePaint::Skip,
        "mid-phase frame should not damage the caret rect",
    );

    // Frame 4 at t=0.6: `next_wake(0.2) = 0.5` is `<= 0.6`, so the caret rect
    // joins damage.
    let report = h
        .set_time(Duration::from_secs_f32(0.6))
        .frame(|ui| record(ui, &mut buf));
    assert_eq!(
        report.paint,
        FramePaint::Partial,
        "crossing a phase boundary damages the caret rect, and only it",
    );
}

/// Focusing at any wall-clock time must restart the blink even if caret, selection and text are
/// unchanged; otherwise a focus past `BLINK_STOP_AFTER_IDLE` registers an anim already past its
/// stop and the caret stays solid.
#[test]
fn focus_gain_resets_blink_even_without_caret_change() {
    fn body(ui: &mut Ui, buf: &mut String) {
        Panel::hstack().auto_id().show(ui, |ui| {
            field::live(ui, WidgetId::from_hash("refocus-blink"), buf)
                .size((180.0, 40.0))
                .show(ui);
        });
    }

    let mut h = harness_kit::mono(NARROW);
    let mut buf = String::new();

    // Warm up unfocused, past `BLINK_STOP_AFTER_IDLE`, so a stale
    // `last_caret_change=0` would put the blink past its cliff.
    h.set_time(Duration::from_secs_f32(100.0))
        .frame(|ui| body(ui, &mut buf));

    // Click to focus at t=100s; only the focus edge fires.
    h.click(Vec2::new(20.0, 20.0));
    let r = h
        .set_time(Duration::from_secs_f32(100.0))
        .frame(|ui| body(ui, &mut buf));

    // The focus edge resets the blink: the next flip is half a 0.5 s period in.
    assert_eq!(
        r.repaint_at,
        Some(Duration::from_secs_f32(100.5)),
        "focus gain must restart blink scheduling regardless of caret movement",
    );
}

/// A focused TextEdit keeps the host's repaint loop alive via the wake schedule; without it the
/// blink freezes on the last phase.
#[test]
fn focused_text_edit_schedules_blink_wake() {
    let mut h = harness_kit::mono(NARROW);
    let mut buf = String::new();

    let mut scene = |ui: &mut Ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            field::live(ui, WidgetId::from_hash("blink-wake"), &mut buf)
                .size((180.0, 40.0))
                .show(ui);
        });
    };
    let report = h.frame(&mut scene);
    assert_eq!(
        report.repaint_at, None,
        "unfocused editor doesn't schedule blink wakes",
    );

    // Focus, then another frame: a wake is requested at the next phase boundary.
    h.click(Vec2::new(20.0, 20.0));
    let report = h.frame(&mut scene);
    assert_eq!(
        report.repaint_at,
        Some(Duration::from_millis(500)),
        "focused editor schedules a blink wake at the first half-period flip",
    );
}
