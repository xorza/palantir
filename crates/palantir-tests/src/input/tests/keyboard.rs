use std::convert::Infallible;

use crate::input::tests::{BUTTON_SURFACE, claiming, fixed_button, in_each_layer};
use palantir_core::parts::WindowParts;
use palantir_core::{
    Configure, FocusPolicy, InputEvent, Key, KeyFilter, KeyPress, KeyScope, KeyText, Layer,
    Modifiers, PointerButton, Recording, Shortcut, Ui, Visibility, WidgetId,
};
use palantir_host::Harness;
use palantir_widgets::{Block, Panel};

/// Each press reaches a row with the modifiers it came under.
#[test]
fn a_press_carries_the_modifiers_it_came_under() {
    let mut h = Harness::acting(glam::UVec2::new(200, 200));
    let rows = |ui: &mut Ui<KeyPress>| ui.on_keys(|press| press);
    h.frame(rows);
    h.on_input(InputEvent::KeyDown {
        key: Key::Char('b'),
        repeat: true,
        physical: Key::Other,
        text: KeyText::from_char('b'),
    });
    h.on_input(InputEvent::ModifiersChanged(Modifiers::CTRL));
    h.on_input(InputEvent::key_down(Key::Char('a')));
    let presses = h.acts(rows);
    let read: Vec<_> = presses.iter().map(|p| (p.key, p.mods, p.repeat)).collect();
    assert_eq!(
        read,
        [
            (Key::Char('b'), Modifiers::NONE, true),
            (Key::Char('a'), Modifiers::CTRL, false)
        ]
    );
}

/// A row for each layer that hears every press.
fn key_rows(ui: &mut Ui<Layer>) {
    in_each_layer(ui, |ui, layer| ui.on_keys(move |_| layer));
}

/// An overlay's claim silences the layers **strictly below** it and only those, while it is
/// recorded: one on `Layer::Popup` cuts `Main` off while its own layer and everything above keep
/// reading. A widget's own scope there, as a button's in a toast, cuts nothing off.
#[test]
fn a_claim_silences_the_layers_strictly_below_it() {
    type Scene = fn(&mut Ui<Layer>);

    let above = [Layer::Popup, Layer::Modal, Layer::Tooltip];
    let mut h = Harness::acting(glam::UVec2::new(200, 200));
    let scenes: [(Scene, bool); 4] = [
        (popup_with_claim, false),
        (popup_with_widget_scope, true),
        (popup_with_claim, false),
        (|_| {}, true),
    ];
    for (scene, main) in scenes {
        let scene = |ui: &mut Ui<Layer>| {
            scene(ui);
            key_rows(ui);
        };
        h.frame(scene);
        h.key(Key::Escape);
        let want: Vec<_> = main
            .then_some(Layer::Main)
            .into_iter()
            .chain(above)
            .collect();
        assert_eq!(h.acts(scene), want);
    }
}

/// A scope on a nested plane silences the plane it opened from, as one on a higher layer does:
/// the overlay opened last reads the keys, the one under it and `Main` read none.
#[test]
fn a_nested_overlays_scope_silences_its_opener() {
    let scene = |ui: &mut Ui<&'static str>| {
        ui.on_keys(|_| "main");
        popup_claim(ui, "outer", |ui| {
            ui.on_keys(|_| "outer");
            popup_claim(ui, "inner", |ui| ui.on_keys(|_| "inner"));
        });
    };
    let mut h = Harness::acting(glam::UVec2::new(200, 200));
    h.frame(scene);
    h.key(Key::Escape);
    assert_eq!(h.acts(scene), ["inner"]);
}

/// A layer's fallback grant is its **outermost** scope, not its last-recorded one: scopes record
/// in pre-order, so granting the nested one would hand an app root's accelerators to a text
/// field inside it and kill them mid-edit.
#[test]
fn the_layer_fallback_grant_is_the_outermost_scope() {
    let nested = |ui: &mut Ui<&'static str>| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .input_scope(KeyFilter::ALL)
            .size(60.0)
            .show(ui, |ui| {
                ui.on_shortcut(Key::Escape, |_| "root chord");
                ui.on_key(Key::Escape, |_| "root key");
                Panel::vstack()
                    .id(WidgetId::from_hash("inner"))
                    .input_scope(KeyFilter::ALL)
                    .size(20.0)
                    .show(ui, |ui| {
                        ui.on_shortcut(Key::Escape, |_| "inner chord");
                        ui.on_key(Key::Escape, |_| "inner key");
                    });
            });
    };
    let mut h = Harness::acting(glam::UVec2::new(200, 200));
    h.frame(nested);
    h.key(Key::Escape);
    assert_eq!(h.acts(nested), ["root chord", "root key"]);
}

/// A widget's scope takes the chords it names, with no class of keys beside them, and leaves every
/// other to the scope around it. A pass that names others routes by those, with the focus and the
/// nodes the same.
#[test]
fn a_scope_takes_the_chords_it_names() {
    const DUPLICATE: Shortcut = Shortcut::ctrl('D');
    const SAVE: Shortcut = Shortcut::ctrl('S');
    let editor = WidgetId::from_hash("editor");
    let scene = |ui: &mut Ui<&'static str>, chords: &'static [Shortcut]| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .input_scope(KeyFilter::ACCELERATOR)
            .show(ui, |ui| {
                ui.on_shortcut(DUPLICATE, |_| "app duplicate");
                ui.on_shortcut(SAVE, |_| "app save");
                Panel::vstack()
                    .id(editor)
                    .focusable(true)
                    .input_scope(KeyScope::default().chords(chords))
                    .size(20.0)
                    .show(ui, |ui| {
                        ui.on_shortcut(DUPLICATE, |_| "editor duplicate");
                        ui.on_shortcut(SAVE, |_| "editor save");
                    });
            });
    };
    let mut h = Harness::acting(glam::UVec2::new(200, 200));
    h.frame(|ui| scene(ui, &[SAVE]));
    h.ui_mut().set_focus(editor);
    for (chords, wants) in [
        (&[DUPLICATE][..], ["editor duplicate", "app save"]),
        (&[SAVE][..], ["app duplicate", "editor save"]),
        (&[SAVE, DUPLICATE][..], ["editor duplicate", "editor save"]),
        (&[DUPLICATE][..], ["editor duplicate", "app save"]),
    ] {
        h.frame(|ui| scene(ui, chords));
        for (key, want) in ['d', 's'].into_iter().zip(wants) {
            h.hold_modifiers(Modifiers::CTRL);
            h.key(Key::Char(key));
            assert_eq!(h.acts(|ui| scene(ui, chords)), [want], "{chords:?}");
        }
    }
}

/// One overlay closing must not unblock a layer another still holds, and the survivor must keep
/// *reading*, whichever of the two closed.
#[test]
fn closing_one_of_two_scopes_on_a_layer_leaves_it_blocked() {
    let claims = |ui: &mut Ui<&'static str>, ids: &[&'static str]| {
        ui.on_keys(|_| "main");
        for &id in ids {
            popup_claim(ui, id, |ui| ui.on_shortcut(Key::Escape, move |_| id));
        }
    };
    for survivor in ["first", "second"] {
        let mut h = Harness::acting(glam::UVec2::new(200, 200));
        h.frame(|ui| claims(ui, &["first", "second"]));
        h.frame(|ui| claims(ui, &[survivor]));
        h.key(Key::Escape);
        assert_eq!(h.acts(|ui| claims(ui, &[survivor])), [survivor]);
    }
}

/// A steady frame keeps last frame's routing; a focus move and a new scope each resolve again
/// once, a frame that only moves rects does not.
#[test]
fn scopes_resolve_again_only_when_their_inputs_change() {
    let scene = |ui: &mut Ui<Infallible>, extra: bool, width: f32| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .input_scope(KeyFilter::ALL)
            .size((width, 60.0))
            .show(ui, |ui| {
                Block::new()
                    .id(WidgetId::from_hash("editor"))
                    .focusable(true)
                    .size(10.0)
                    .show(ui);
                Block::new()
                    .id(WidgetId::from_hash("other"))
                    .size(10.0)
                    .show(ui);
                if extra {
                    Panel::vstack()
                        .id(WidgetId::from_hash("extra"))
                        .input_scope(KeyFilter::ALL)
                        .size(10.0)
                        .show(ui, |_| {});
                }
            });
    };
    let mut h = Harness::mono(glam::UVec2::new(200, 200));
    for _ in 0..3 {
        h.frame(|ui| scene(ui, false, 60.0));
    }
    let rebuilds = |h: &Harness| h.ui().input().scopes.rebuilds();
    let mut last = rebuilds(&h);
    let mut step = |h: &mut Harness, label: &str, want: u32, extra: bool| {
        h.frame(|ui| scene(ui, extra, 80.0));
        let now = rebuilds(h);
        assert_eq!(now - last, want, "{label}");
        last = now;
    };
    step(&mut h, "rects only", 0, false);
    step(&mut h, "steady", 0, false);
    h.ui_mut().set_focus(WidgetId::from_hash("editor"));
    step(&mut h, "focus moved", 1, false);
    step(&mut h, "steady after the move", 0, false);
    step(&mut h, "a scope recorded, read next frame", 0, true);
    step(&mut h, "the cascade holds the new scope", 1, true);
}

fn popup_claim<A: 'static>(ui: &mut Ui<A>, id: &'static str, body: impl FnOnce(&mut Ui<A>)) {
    ui.layer(Layer::Popup).show(|ui| {
        claiming(Panel::vstack().id(WidgetId::from_hash(id)).size(20.0)).show(ui, body);
    });
}

fn popup_with_claim<A: 'static>(ui: &mut Ui<A>) {
    popup_claim(ui, "overlay", |_| {});
}

/// A key's row at a record's root hears a press with no scope in the way; an overlay's claim
/// silences it.
#[test]
fn a_key_row_at_the_records_root_yields_to_an_overlays_claim() {
    for overlay in [false, true] {
        let scene = |ui: &mut Ui<Key>| {
            ui.on_key(Key::Escape, |press| press.key);
            if overlay {
                popup_with_claim(ui);
            }
        };
        let mut h = Harness::acting(BUTTON_SURFACE);
        h.frame(scene);
        h.key(Key::Escape);
        assert_eq!(h.acts(scene).len(), usize::from(!overlay), "{overlay}");
    }
}

fn popup_with_widget_scope(ui: &mut Ui<Layer>) {
    ui.layer(Layer::Popup).show(|ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("toast-button"))
            .input_scope(KeyFilter::SPACE.union(KeyFilter::ENTER))
            .size(20.0)
            .show(ui, |_| {});
    });
}

#[test]
fn focus_policy_routing() {
    let cases: &[(&str, FocusPolicy, bool)] = &[
        ("preserve_keeps_focus", FocusPolicy::PreserveOnMiss, true),
        ("clear_drops_focus", FocusPolicy::ClearOnMiss, false),
    ];
    let editable_id = WidgetId::from_hash("editable");
    let build = |ui: &mut Ui<Infallible>| {
        Panel::hstack().auto_id().show(ui, |ui| {
            fixed_button(WidgetId::from_hash("editable"))
                .focusable(true)
                .show(ui);
        });
    };
    for (label, policy, expect_focus) in cases {
        let mut h = Harness::mono(BUTTON_SURFACE);
        h.edit_settings(|settings| settings.focus_policy = *policy);
        h.frame(build);
        h.click(editable_id);
        assert_eq!(
            h.ui().focused(),
            Some(editable_id),
            "{label}: initial focus"
        );

        h.frame(build);
        let miss = glam::Vec2::new(180.0, 5.0);
        assert_eq!(h.hit_at(miss), None, "{label}: the press misses everything");
        h.press(miss, PointerButton::Left);
        h.release(PointerButton::Left);
        let expected = (*expect_focus).then_some(editable_id);
        assert_eq!(h.ui().focused(), expected, "{label}: after outside press");
    }
    assert_eq!(
        WindowParts::of(Harness::mono(BUTTON_SURFACE).ui())
            .settings()
            .focus_policy,
        FocusPolicy::ClearOnMiss
    );
}

/// Under `PreserveOnMiss` a press beside a Tab-focused button leaves its focus and hides its ring, so
/// that press asks for a frame, and the next, which hides nothing, does not.
#[test]
fn a_press_that_hides_the_ring_asks_for_a_frame() {
    let button = WidgetId::from_hash("editable");
    let build = |ui: &mut Ui<Infallible>| {
        Panel::hstack().auto_id().show(ui, |ui| {
            fixed_button(button).focusable(true).show(ui);
        });
    };
    let mut h = Harness::mono(BUTTON_SURFACE);
    h.edit_settings(|settings| settings.focus_policy = FocusPolicy::PreserveOnMiss);
    h.frame(build);
    h.key(Key::Tab);
    h.frame(build);
    assert_eq!(h.ui().focused(), Some(button));
    assert!(h.ui().input().focus_visible(), "Tab shows the ring");
    for asks in [true, false] {
        let pressed = h.press(glam::Vec2::new(180.0, 5.0), PointerButton::Left);
        h.release(PointerButton::Left);
        h.frame(build);
        assert_eq!(pressed.repaint_requested, asks);
        assert_eq!(h.ui().focused(), Some(button));
        assert!(!h.ui().input().focus_visible(), "a press hides the ring");
    }
}

#[test]
fn clicking_non_focusable_widget_preserves_focus_under_preserve_policy() {
    let surface = glam::UVec2::new(400, 80);
    let mut h = Harness::mono(surface);
    h.edit_settings(|settings| settings.focus_policy = FocusPolicy::PreserveOnMiss);
    let build = |ui: &mut Ui<Infallible>| {
        Panel::hstack().auto_id().show(ui, |ui| {
            fixed_button(WidgetId::from_hash("editable"))
                .focusable(true)
                .show(ui);
            fixed_button(WidgetId::from_hash("plain"))
                .focusable(false)
                .show(ui);
        });
    };
    h.frame(build);
    h.click(WidgetId::from_hash("editable"));
    assert_eq!(h.ui().focused(), Some(WidgetId::from_hash("editable")));

    h.frame(build);
    h.click(WidgetId::from_hash("plain"));
    assert_eq!(
        h.ui().focused(),
        Some(WidgetId::from_hash("editable")),
        "click on non-focusable widget must not steal focus",
    );
}

#[test]
fn focus_is_evicted_when_widget_disappears() {
    let mut h = Harness::mono(BUTTON_SURFACE);
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            fixed_button(WidgetId::from_hash("editable"))
                .focusable(true)
                .show(ui);
        });
    });
    h.click(glam::Vec2::new(50.0, 20.0));
    assert_eq!(h.ui().focused(), Some(WidgetId::from_hash("editable")));

    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |_ui| {});
    });
    assert_eq!(
        h.ui().focused(),
        None,
        "focused widget removed from tree must drop focus",
    );
}

#[test]
fn set_focus_bypasses_policy() {
    let mut h = Harness::mono(BUTTON_SURFACE);
    let id = WidgetId::from_hash("manual");
    h.ui_mut().set_focus(id);
    assert_eq!(h.ui().focused(), Some(id));
    h.ui_mut().clear_focus();
    assert_eq!(h.ui().focused(), None);
}

#[test]
fn invisible_or_disabled_focusable_refuses_focus() {
    // `disabled` or `invisible` combine in the cascade; pin both axes so a split cannot keep one
    // alive.

    #[derive(Debug)]
    enum Mode {
        Shown,
        Hidden,
        Disabled,
    }
    let editable = WidgetId::from_hash("editable");
    let cases: &[(&str, Mode, Option<WidgetId>)] = &[
        ("shown", Mode::Shown, Some(editable)),
        ("hidden", Mode::Hidden, None),
        ("disabled", Mode::Disabled, None),
    ];
    let record = |ui: &mut Ui<Infallible>, mode: &Mode| {
        Panel::hstack().auto_id().show(ui, |ui| {
            let b = fixed_button(editable).focusable(true);
            match mode {
                Mode::Shown => b.show(ui),
                Mode::Hidden => b.visibility(Visibility::Hidden).show(ui),
                Mode::Disabled => b.disabled(true).show(ui),
            };
        });
    };
    for (label, mode, expected) in cases {
        let mut h = Harness::mono(BUTTON_SURFACE);
        h.frame(|ui| record(ui, mode));
        h.click(glam::Vec2::new(50.0, 20.0));
        assert_eq!(h.ui().focused(), *expected, "case {label}");

        let mut h = Harness::mono(BUTTON_SURFACE);
        h.frame(|ui| record(ui, &Mode::Shown));
        h.click(glam::Vec2::new(50.0, 20.0));
        h.frame(|ui| record(ui, mode));
        assert_eq!(h.ui().focused(), *expected, "case {label}, after focus");
    }
}

/// A focus set after its widget recorded in the last pass takes the next frame, which shows its
/// ring and caret, and that one owes none. A focus set in each record on a widget that can take
/// none leaves the frame as it found it, so it asks for nothing.
#[test]
fn a_frame_shows_a_focus_its_own_record_moved() {
    let field = WidgetId::from_hash("field");
    let scene = |ui: &mut Ui<Infallible>, visibility: Visibility, asks: bool| {
        Panel::hstack().auto_id().show(ui, |ui| {
            fixed_button(field)
                .focusable(true)
                .visibility(visibility)
                .show(ui);
        });
        if asks {
            ui.set_focus(field);
        }
    };
    for (visibility, first, held) in [
        (Visibility::Visible, true, Some(field)),
        (Visibility::Hidden, false, None),
    ] {
        let mut h = Harness::mono(BUTTON_SURFACE);
        h.prime(2, |ui| scene(ui, visibility, false));
        let report = h.step(|ui| scene(ui, visibility, true));
        assert_eq!(report.repaint_requested, first, "{visibility:?}");
        assert_eq!(h.ui().focused(), held, "{visibility:?}");
        for frame in 1..=3 {
            let report = h.step(|ui| scene(ui, visibility, true));
            assert!(!report.repaint_requested, "{visibility:?}: frame {frame}");
        }
    }
}
