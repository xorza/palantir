use std::time::Duration;

use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::input::capture::DOUBLE_CLICK_INTERVAL;
use crate::input::test_internals::{Heard, listen};
use crate::input::tests::{BUTTON_SURFACE, build_button, fixed_button};
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::pointer::{PointerButton, PointerKind};
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::ui::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::{button::Button, panel::Panel};

/// A gap inside [`DOUBLE_CLICK_INTERVAL`], explicit because the harness clock stands still until
/// moved.
const IN_WINDOW: Duration = Duration::from_millis(100);
const _: () = assert!(IN_WINDOW.as_millis() < DOUBLE_CLICK_INTERVAL.as_millis());

const INSIDE: Vec2 = Vec2::new(50.0, 20.0);

fn target() -> WidgetId {
    WidgetId::from_hash("target")
}

/// A press and a release on a widget are one press and one click of its button, for one frame.
#[test]
fn a_press_and_release_on_a_widget_is_one_click() {
    for button in [PointerButton::Left, PointerButton::Right] {
        let mut h = Harness::acting(BUTTON_SURFACE);
        let build = build_button(target());
        h.frame(build);
        h.press(INSIDE, button);
        h.release(button);
        assert_eq!(
            h.acts(build),
            [Heard::Press(button, 1), Heard::Click(button, 1)]
        );
        assert_eq!(h.acts(build), [], "{button:?}: a click is one-shot");
    }
}

/// A click on a stack, off the button in it, is the stack's where it senses clicks, and it is
/// hovered where it senses anything.
#[test]
fn stack_sense_routing() {
    for (sense, clicked, hovered) in [
        (Sense::NONE, &[][..], false),
        (Sense::CLICK, &["stack"][..], true),
        (Sense::HOVER, &[][..], true),
    ] {
        let stack = WidgetId::from_hash("stack");
        let mut h = Harness::acting(UVec2::new(200, 100));
        let build = |ui: &mut Ui<&'static str>| {
            Panel::hstack()
                .id(stack)
                .padding(20.0)
                .sense(sense)
                .show(ui, |ui| {
                    Button::new()
                        .id(WidgetId::from_hash("inside"))
                        .size((Sizing::fixed(40.0), Sizing::fixed(40.0)))
                        .show(ui)
                        .on_click(ui, |_| "inside");
                })
                .response
                .on_click(ui, |_| "stack");
        };
        h.frame(build);
        h.click(Vec2::new(5.0, 5.0));
        assert_eq!(h.acts(build), clicked, "{sense:?}");
        assert_eq!(
            h.shown().response_for(stack).hovered(),
            hovered,
            "{sense:?}"
        );
    }
}

/// A disabled widget covers what it is painted over: it keeps its declared sense, so the press
/// still routes to it, but it answers nothing; the widget beneath neither clicks nor takes
/// focus. The `Sense::NONE` case is the control: an inert cover is a hole, so only the disabling
/// stops the press in the other case.
#[test]
fn a_disabled_cover_absorbs_the_press_it_is_painted_over() {
    use crate::widgets::block::Block;

    let under = WidgetId::from_hash("under");
    let cover = WidgetId::from_hash("cover");
    for (label, sense, disabled, clicked, focused) in [
        (
            "inert cover",
            Sense::NONE,
            false,
            &["under"][..],
            Some(under),
        ),
        ("disabled cover", Sense::CLICK, true, &[][..], None),
    ] {
        let mut h = Harness::acting(UVec2::splat(100));
        let build = |ui: &mut Ui<&'static str>| {
            Panel::zstack()
                .auto_id()
                .size(Sizing::fixed(100.0))
                .show(ui, |ui| {
                    Block::new()
                        .id(under)
                        .size(SizeSpec::FILL)
                        .sense(Sense::CLICK)
                        .focusable(true)
                        .show(ui)
                        .on_click(ui, |_| "under");
                    Block::new()
                        .id(cover)
                        .size(SizeSpec::FILL)
                        .sense(sense)
                        .disabled(disabled)
                        .show(ui)
                        .on_click(ui, |_| "cover");
                });
        };
        h.frame(build);
        h.click(Vec2::splat(50.0));
        assert_eq!(h.acts(build), clicked, "{label}");
        assert_eq!(h.ui().focused(), focused, "{label}: focus");
    }
}

#[test]
fn a_release_outside_does_not_click() {
    let mut h = Harness::acting(UVec2::new(400, 80));
    let build = build_button(target());
    h.frame(build);
    let outside = Vec2::new(300.0, 20.0);
    assert_eq!(h.hit_at(INSIDE), Some(target()), "the press lands on it");
    assert_ne!(h.hit_at(outside), Some(target()), "the release is off it");
    h.press(INSIDE, PointerButton::Left);
    h.drag_to(outside);
    h.release(PointerButton::Left);
    assert_eq!(h.acts(build), [Heard::Press(PointerButton::Left, 1)]);
}

#[test]
fn click_on_overflow_outside_clipped_parent_is_suppressed() {
    let inner = WidgetId::from_hash("inner");
    let mut h = Harness::acting(UVec2::new(400, 400));
    let build = |ui: &mut Ui<&'static str>| {
        Panel::hstack().auto_id().show(ui, |ui| {
            Panel::zstack()
                .id(WidgetId::from_hash("clipper"))
                .size((Sizing::fixed(100.0), Sizing::fixed(100.0)))
                .clip(ClipMode::Rect)
                .show(ui, |ui| {
                    Button::new()
                        .id(inner)
                        .size((Sizing::fixed(200.0), Sizing::fixed(200.0)))
                        .show(ui)
                        .on_click(ui, |_| "inner");
                });
        });
    };
    h.frame(build);
    // The control: the same button clicks where the clip shows it.
    let (shown, overflow) = (Vec2::new(50.0, 50.0), Vec2::new(150.0, 150.0));
    assert_eq!(h.hit_at(shown), Some(inner));
    h.click(shown);
    assert_eq!(
        h.acts(build),
        ["inner"],
        "a click inside the clip registers"
    );

    assert_ne!(
        h.hit_at(overflow),
        Some(inner),
        "the clip hides the overflow"
    );
    h.click(overflow);
    assert!(h.acts(build).is_empty(), "a click outside the clip");
}

#[test]
fn transformed_panels_route_clicks_by_composed_world_rect() {
    use crate::primitives::geometry::translate_scale::TranslateScale;
    let cases = [
        (
            "scale_2x_inside",
            TranslateScale::IDENTITY,
            TranslateScale::from_scale(2.0),
            Vec2::new(75.0, 75.0),
            true,
        ),
        (
            "scale_0.5x_outside_world",
            TranslateScale::IDENTITY,
            TranslateScale::from_scale(0.5),
            Vec2::new(40.0, 40.0),
            false,
        ),
        (
            "nested_composition_inside",
            TranslateScale::new(Vec2::new(10.0, 20.0), 2.0),
            TranslateScale::new(Vec2::new(5.0, 7.0), 3.0),
            Vec2::new(250.0, 250.0),
            true,
        ),
        (
            "nested_composition_before_composed_min",
            TranslateScale::new(Vec2::new(10.0, 20.0), 2.0),
            TranslateScale::new(Vec2::new(5.0, 7.0), 3.0),
            Vec2::new(15.0, 30.0),
            false,
        ),
    ];
    for (label, parent_transform, child_transform, click_pos, expect) in cases {
        let mut h = Harness::acting(UVec2::new(400, 400));
        let build = |ui: &mut Ui<&'static str>| {
            Panel::hstack().auto_id().show(ui, |ui| {
                Panel::zstack()
                    .id(WidgetId::from_hash("zoomer"))
                    .size((Sizing::fixed(50.0), Sizing::fixed(50.0)))
                    .transform(parent_transform)
                    .show(ui, |ui| {
                        Panel::zstack()
                            .id(WidgetId::from_hash("inner_transform"))
                            .size((Sizing::fixed(50.0), Sizing::fixed(50.0)))
                            .transform(child_transform)
                            .show(ui, |ui| {
                                Button::new()
                                    .id(WidgetId::from_hash("inner"))
                                    .size((Sizing::fixed(50.0), Sizing::fixed(50.0)))
                                    .show(ui)
                                    .on_click(ui, |_| "inner");
                            });
                    });
            });
        };
        h.frame(build);
        h.click(click_pos);
        let want: &[&str] = if expect { &["inner"] } else { &[] };
        assert_eq!(h.acts(build), want, "case {label}");
    }
}

/// A run of clicks reaches the button's rows: each press and click carries its place in the run,
/// and the double-click row runs exactly at the second. The press-run rule's edges are the unit
/// table's (`capture` tests); these rows hold what only a frame shows. A press carries its own
/// arrival time, so ten idle seconds before a pair, when an event-driven host runs no frame, leave
/// it a double click.
#[test]
fn a_run_of_clicks_reaches_the_rows() {
    let at = Vec2::new(20.0, 20.0);
    let drifted = Vec2::new(40.0, 20.0);
    let rows: &[(&str, Duration, &[Vec2], &[u8])] = &[
        ("one click", Duration::ZERO, &[at], &[1]),
        ("two in the window", Duration::ZERO, &[at, at], &[1, 2]),
        (
            "a third chains on",
            Duration::ZERO,
            &[at, at, at],
            &[1, 2, 3],
        ),
        (
            "20 px apart, past the radius",
            Duration::ZERO,
            &[at, drifted],
            &[1, 1],
        ),
        (
            "after ten idle seconds",
            Duration::from_secs(10),
            &[at, at],
            &[1, 2],
        ),
    ];
    let build = build_button(target());
    for &(label, idle, clicks, counts) in rows {
        let mut h = Harness::acting(BUTTON_SURFACE);
        h.frame(build);
        h.advance(idle);
        for (n, (&pos, &count)) in clicks.iter().zip(counts).enumerate() {
            if n > 0 {
                h.advance(IN_WINDOW);
            }
            h.click(pos);
            let left = PointerButton::Left;
            let mut want = vec![Heard::Press(left, count), Heard::Click(left, count)];
            want.extend((count == 2).then_some(Heard::Double));
            assert_eq!(h.acts(build), want, "{label}: click {n}");
        }
        assert_eq!(h.acts(build), [], "{label}: one-shot");
    }
}

/// A right click made while the left button is held clicks beside the left's own click.
#[test]
fn left_and_right_click_are_independent() {
    let (left, right) = (PointerButton::Left, PointerButton::Right);
    let mut h = Harness::acting(BUTTON_SURFACE);
    let build = build_button(target());
    h.frame(build);

    h.press(INSIDE, left);
    h.on_input(InputEvent::PointerPressed {
        button: right,
        kind: PointerKind::Mouse,
    });
    h.release(right);
    h.release(left);
    assert_eq!(
        h.acts(build),
        [
            Heard::Press(left, 1),
            Heard::Press(right, 1),
            Heard::Click(right, 1),
            Heard::Click(left, 1)
        ]
    );
}

/// A disabled button gives no edge, whether it was disabled before the press or between the press
/// and the release.
#[test]
fn a_disabled_button_gives_no_edge() {
    let left = PointerButton::Left;
    let enabled = build_button(target());
    let disabled = |ui: &mut Ui<Heard>| {
        Panel::hstack().auto_id().show(ui, |ui| {
            let button = fixed_button(target()).label("hi").disabled(true).show(ui);
            listen(button, ui);
        });
    };
    let mut h = Harness::acting(BUTTON_SURFACE);
    h.frame(disabled);
    h.press(INSIDE, left);
    assert_eq!(h.acts(disabled), [], "it takes no press");
    h.release(left);
    assert_eq!(h.acts(disabled), [], "it takes no click");

    h.frame(enabled);
    h.press(INSIDE, left);
    assert_eq!(
        h.acts(enabled),
        [Heard::Press(left, 2)],
        "the control, a second press at once"
    );
    h.frame(disabled);
    h.release(left);
    assert_eq!(
        h.acts(disabled),
        [],
        "disabled mid-press, it takes no click"
    );
}
