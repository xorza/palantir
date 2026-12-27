//! What the layers below see while a popup is open, per click-outside mode.

use crate::host::harness::Harness;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::pointer::{PointerButton, PointerKind};
use crate::primitives::input::sense::Sense;
use crate::primitives::input::zoom_factor::ZoomFactor;
use crate::primitives::layout::anchor::Anchor;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::ui::internals::Ui;
use crate::widget_core::click_outside::ClickOutside;
use crate::widget_core::configure::Configure;
use crate::widget_core::overlay_response::OverlayClose;
use crate::widgets::button::Button;
use crate::widgets::panel::Panel;
use crate::widgets::popup::Popup;
use crate::widgets::popup::tests::support::{ANCHOR, BODY_H, BODY_W, SURFACE, frame_body};
use glam::Vec2;

/// Pointer gestures outside the popup body must be absorbed by the barrier, not leak to a `Main`
/// widget. `None` is the control: the burst reaches `Main` there.
#[test]
fn outside_pointer_gestures_do_not_leak_to_main() {
    for (mode, leaks) in [(Some(ClickOutside::Block), false), (None, true)] {
        let mut h = Harness::mono(SURFACE);
        let bg_id = WidgetId::from_hash("scroll-bg");
        let scene = |ui: &mut Ui| {
            Panel::vstack()
                .id(bg_id)
                .size(SizeSpec::FILL)
                .sense(Sense::DRAG | Sense::SCROLL | Sense::PINCH)
                .show(ui, |ui| {
                    Popup::new()
                        .anchor(Anchor::at_point(ANCHOR))
                        .id(WidgetId::from_hash("test-popup"))
                        .click_outside(mode)
                        .padding(4.0)
                        .show(ui, |ui| {
                            Panel::vstack()
                                .id(WidgetId::from_hash("popup-content"))
                                .size((Sizing::fixed(BODY_W), Sizing::fixed(BODY_H)))
                                .show(ui, |_| {});
                        });
                });
        };
        h.frame(scene);

        let outside = Vec2::new(300.0, 300.0);
        h.scroll_pixels(outside, Vec2::new(0.0, 25.0));
        h.on_input(InputEvent::Scroll(WheelDelta::notches(Vec2::new(0.0, 3.0))));
        h.on_input(InputEvent::Pinch(ZoomFactor::new(1.4).unwrap()));
        h.on_input(InputEvent::PointerPressed {
            button: PointerButton::Middle,
            kind: PointerKind::Mouse,
        });

        let bg = h.response_in(bg_id, scene);
        assert_eq!(
            bg.scroll.wheel.pixels != Vec2::ZERO,
            leaks,
            "{mode:?}: scroll pixels"
        );
        assert_eq!(
            bg.scroll.wheel.lines != Vec2::ZERO,
            leaks,
            "{mode:?}: scroll lines"
        );
        assert_eq!(bg.scroll.zoom.get() != 1.0, leaks, "{mode:?}: pinch zoom");
        h.hover(outside + Vec2::new(40.0, 0.0));
        let bg = h.response_in(bg_id, scene);
        assert_eq!(bg.middle.drag.is_live(), leaks, "{mode:?}: middle drag");
        h.release(PointerButton::Middle);
    }
}

#[test]
fn click_outside_blocks_main_without_signaling_with_block_mode() {
    let mut h = Harness::mono(SURFACE);
    frame_body(&mut h, ClickOutside::Block);
    h.click(Vec2::new(300.0, 300.0));

    let pass = frame_body(&mut h, ClickOutside::Block);
    assert!(!pass.dismissed, "`Block` mode must not signal dismissal");
    assert!(
        !pass.main_clicked,
        "`Block` mode must still eat the click — no leak to Main",
    );
}

/// The whole outside-press contract in one table; `signals` is `dismissed`, which only `Dismiss`
/// reports.
#[test]
fn each_click_outside_mode_decides_whether_main_sees_the_press() {
    for (mode, reaches_main, signals) in [
        (Some(ClickOutside::Block), false, false),
        (Some(ClickOutside::Dismiss), false, true),
        (None, true, false),
    ] {
        let mut h = Harness::mono(SURFACE);
        frame_body(&mut h, mode);
        h.click(Vec2::new(300.0, 300.0));

        let pass = frame_body(&mut h, mode);
        assert_eq!(
            pass.main_clicked, reaches_main,
            "{mode:?}: whether an outside click reaches Main",
        );
        assert_eq!(
            pass.dismissed, signals,
            "{mode:?}: whether it signals dismissal"
        );
    }
}

/// The key-scope claim is the other capture, and `None` drops it too: a host that can be clicked
/// but not typed into is just as dead. The body holds a button, as a toast's Undo, whose own
/// Space and Enter scope claims no layer. A disabled popup claims as an enabled one does.
#[test]
fn only_pass_through_leaves_the_keyboard_to_the_layers_below() {
    for (mode, disabled, main_reads_key) in [
        (Some(ClickOutside::Block), false, false),
        (Some(ClickOutside::Dismiss), false, false),
        (None, false, true),
        (Some(ClickOutside::Block), true, false),
        (Some(ClickOutside::Dismiss), true, false),
        (None, true, true),
    ] {
        let mut h = Harness::mono(SURFACE);
        let scene = |ui: &mut Ui| {
            Panel::vstack()
                .id(WidgetId::from_hash("main-bg"))
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    // Read from `Main`; `F5`, not Esc, which the popup itself consumes.
                    let saw = ui.shortcut_pressed(Key::F5);
                    Popup::new()
                        .anchor(Anchor::at_point(ANCHOR))
                        .id(WidgetId::from_hash("test-popup"))
                        .click_outside(mode)
                        .disabled(disabled)
                        .show(ui, |ui| {
                            Panel::vstack()
                                .id(WidgetId::from_hash("popup-content"))
                                .size((Sizing::fixed(BODY_W), Sizing::fixed(BODY_H)))
                                .show(ui, |ui| {
                                    Button::new()
                                        .id(WidgetId::from_hash("undo"))
                                        .label("Undo")
                                        .show(ui);
                                });
                        });
                    saw
                })
                .inner
        };
        h.frame(|ui| {
            scene(ui);
        });
        h.key(Key::F5);
        let saw = h.frame_value(scene);

        assert_eq!(
            saw, main_reads_key,
            "{mode:?}, disabled {disabled}: whether Main still reads the keyboard under the popup",
        );
    }
}

/// A text field inside a popup must be typeable. The `KeyFilter::ALL` scope is recorded on
/// `Layer::Popup`, the body's layer, and `Scopes::silences` cuts off only strictly lower layers;
/// `>=`, or hoisting the scope above the body, breaks typing.
#[test]
fn text_edit_inside_a_popup_receives_typing() {
    use crate::widgets::text_edit::TextEdit;

    let field = WidgetId::from_hash("popup-field");
    let mut buf = String::new();
    let scene = |ui: &mut Ui, buf: &mut String| {
        Popup::new()
            .anchor(Anchor::at_point(Vec2::ZERO))
            .id(WidgetId::from_hash("host"))
            .show(ui, |ui| {
                TextEdit::new(buf).id(field).show(ui);
            });
    };

    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| scene(ui, &mut buf));
    h.ui_mut().set_focus(field);
    h.frame(|ui| scene(ui, &mut buf));

    h.type_text("x");
    h.frame(|ui| scene(ui, &mut buf));

    assert_eq!(
        buf, "x",
        "the popup's keyboard capture must not swallow typing aimed at a \
         field inside its own body",
    );
}

/// Escape resolves to the innermost scope that claims it, so a focused field in a popup decides
/// whether one press closes the popup or only blurs the field. Both directions are pinned since
/// the failure is a swap.
#[test]
fn a_field_decides_whether_escape_closes_the_popup_around_it() {
    #[derive(Debug)]
    struct Escaped {
        dismissed: bool,
        focus: Option<WidgetId>,
    }

    /// One popup with one focused field, sent Escape. `falls_through` picks the archetype.
    fn open(falls_through: bool) -> Escaped {
        let field = WidgetId::from_hash("filter-field");
        let mut buf = String::new();
        let scene = |ui: &mut Ui, buf: &mut String| {
            Panel::vstack()
                .id(WidgetId::from_hash("main-bg"))
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    Popup::new()
                        .anchor(Anchor::at_point(ANCHOR))
                        .id(WidgetId::from_hash("filter-popup"))
                        .click_outside(ClickOutside::Dismiss)
                        .show(ui, |ui| {
                            TextEdit::new(buf)
                                .id(field)
                                .escape_falls_through(falls_through)
                                .show(ui);
                        })
                        .close
                        == Some(OverlayClose::Dismissed)
                })
                .inner
        };

        let mut h = Harness::mono(SURFACE);
        h.frame(|ui| {
            scene(ui, &mut buf);
        });
        h.ui_mut().set_focus(field);
        // Two settling frames: the scope resolves from the previous cascade.
        h.frame(|ui| {
            scene(ui, &mut buf);
        });
        h.frame(|ui| {
            scene(ui, &mut buf);
        });
        assert_eq!(h.ui().focused(), Some(field), "the field holds focus");

        h.key(Key::Escape);
        let dismissed = h.frame_value(|ui| scene(ui, &mut buf));
        Escaped {
            dismissed,
            focus: h.ui().focused(),
        }
    }

    use crate::primitives::input::keyboard::key::Key;
    use crate::widgets::text_edit::TextEdit;

    let field = WidgetId::from_hash("filter-field");

    let editing = open(false);
    assert!(
        !editing.dismissed,
        "an editing field's Esc must not close the popup"
    );
    assert_eq!(editing.focus, None, "…it blurs the field instead");

    let filter = open(true);
    assert!(filter.dismissed, "a filter field's Esc closes the popup");
    assert_eq!(
        filter.focus,
        Some(field),
        "…and the field never saw it, so focus is untouched",
    );
}
