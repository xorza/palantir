use crate::host::harness::Harness;
use crate::input::Input;
use crate::input::tests::{
    BUTTON_SURFACE, Sample, Stream, claiming, fixed_button, forged_focus, sample_layers,
};
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::focus_policy::FocusPolicy;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_text::KeyText;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::scroll_targets::ScrollTargets;
use crate::primitives::input::watch::KeyboardWake;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::layout::visibility::Visibility;
use crate::scene::layer::Layer;
use crate::ui::app::App;
use crate::ui::commands::Commands;
use crate::ui::frame::Frame;
use crate::ui::internals::Ui;
use crate::ui::recorder::Recording;
use crate::ui::window::Window;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::panel::Panel;
use std::convert::Infallible;
use std::vec;
#[test]
fn keyboard_events_do_not_perturb_scroll_state() {
    let mut state = Input::shown();
    let target = WidgetId::from_hash("scroll");
    state.pointer.targets.scroll = ScrollTargets::both(target);
    state.feed(InputEvent::Scroll(WheelDelta::pixels(glam::Vec2::new(
        3.0, 5.0,
    ))));
    let before_scroll = state.pointer.target_deltas.clone();
    state.feed(InputEvent::key_down(Key::ArrowLeft));
    state.feed(InputEvent::ModifiersChanged(Modifiers::NONE));
    assert_eq!(state.pointer.target_deltas, before_scroll);
}

#[test]
fn keydown_pushes_onto_frame_keys_with_current_modifiers() {
    let mut state = Input::shown();
    state.set_focus(forged_focus());

    state.feed(InputEvent::KeyDown {
        key: Key::Char('b'),
        repeat: true,
        physical: Key::Other,
        text: KeyText::from_char('b'),
    });
    state.feed(InputEvent::ModifiersChanged(Modifiers::CTRL));
    state.feed(InputEvent::key_down(Key::Char('a')));

    let presses = state.edges.presses();
    assert_eq!(presses.len(), 2);
    assert_eq!(presses[0].key, Key::Char('b'));
    assert!(!presses[0].mods.contains(Modifiers::CTRL));
    assert!(presses[0].repeat);
    assert_eq!(presses[1].key, Key::Char('a'));
    assert!(presses[1].mods.contains(Modifiers::CTRL));
    assert!(!presses[1].repeat);
}

/// An app that declares **no scope at all** reads every chord: routing a chord to "the scope the
/// reader speaks for" would silence `shortcut_pressed` for every consumer that never calls
/// `input_scope`. A read outside every scope gets each press no scope claims, and with no scope
/// none is claimed.
#[test]
fn a_tree_with_no_scopes_still_reads_every_chord() {
    let mut h = Harness::mono(glam::UVec2::new(200, 200));
    let bare = |ui: &mut Ui| {
        Block::new()
            .id(WidgetId::from_hash("plain"))
            .size((Sizing::fixed(20.0), Sizing::fixed(20.0)))
            .show(ui);
    };
    h.frame(bare);
    press_escape(&mut h);
    let pressed = h.frame_value(|ui| {
        bare(ui);
        ui.shortcut_pressed(Key::Escape)
    });
    assert!(pressed, "no scopes declared must not gate the chord out");
}

/// An overlay's claim silences the layers **strictly below** it and only those: one on
/// `Layer::Popup` cuts `Main` off while its own layer and everything above keep reading. A
/// widget's own scope there, as a button's in a toast, cuts nothing off.
#[test]
fn a_claim_silences_the_layers_strictly_below_it() {
    for claims in [true, false] {
        let scene = if claims {
            popup_with_claim
        } else {
            popup_with_widget_scope
        };
        let main_reads = usize::from(!claims);
        let mut h = Harness::mono(glam::UVec2::new(200, 200));
        // The scope is declared during the first record; its path resolves at the next.
        h.frame(scene);
        press_escape(&mut h);
        let seen = sample_layers(&mut h, Stream::Keyboard, scene).layers;

        assert_eq!(seen[Layer::Popup.idx()], 1, "the scope's own layer reads");
        assert_eq!(
            seen[Layer::Main.idx()],
            main_reads,
            "Main under a claim reads nothing"
        );
        assert_eq!(seen[Layer::Modal.idx()], 1);
        assert_eq!(seen[Layer::Tooltip.idx()], 1);
    }
}

/// A scope on a nested plane silences the plane it opened from, as one on a higher layer does:
/// the overlay opened last reads the keys, the one under it and `Main` read none.
#[test]
fn a_nested_overlays_scope_silences_its_opener() {
    let record = |ui: &mut Ui| {
        let mut seen = [0; 3];
        seen[0] = ui.keyboard_events(KeyboardWake::NONE).len();
        popup_claim(ui, "outer", |ui| {
            seen[1] = ui.keyboard_events(KeyboardWake::NONE).len();
            popup_claim(ui, "inner", |ui| {
                seen[2] = ui.keyboard_events(KeyboardWake::NONE).len();
            });
        });
        seen
    };
    let mut h = Harness::mono(glam::UVec2::new(200, 200));
    h.frame(|ui| {
        record(ui);
    });
    press_escape(&mut h);
    assert_eq!(h.frame_value(record), [0, 0, 1], "main, outer, inner");
}

/// The raw key stream holds a press with nothing focused only for a reader that watches
/// `KeyboardWake::KEY`; a read with no wake gets none.
#[test]
fn reading_the_key_stream_with_a_key_wake_keeps_unfocused_presses() {
    for (wake, want) in [(KeyboardWake::KEY, 1), (KeyboardWake::NONE, 0)] {
        let mut h = Harness::mono(glam::UVec2::new(200, 200));
        let read = |ui: &mut Ui| ui.keyboard_events(wake).len();
        let _ = h.frame_value(read);
        h.key(Key::Char('a'));
        assert_eq!(h.frame_value(read), want, "{wake:?}");
    }
}

#[test]
fn a_scope_that_stops_recording_reopens_the_stream() {
    let mut h = Harness::mono(glam::UVec2::new(200, 200));
    h.frame(popup_with_claim);
    press_escape(&mut h);
    assert_eq!(
        sample_layers(&mut h, Stream::Keyboard, popup_with_claim).layers[Layer::Main.idx()],
        0
    );

    h.frame(|_| {});
    press_escape(&mut h);
    assert_eq!(
        sample_layers(&mut h, Stream::Keyboard, |_| {}).layers[Layer::Main.idx()],
        1
    );
}

/// A layer's fallback grant is its **outermost** scope, not its last-recorded one: scopes record
/// in pre-order, so granting the nested one would hand an app root's accelerators to a text
/// field inside it and kill them mid-edit.
#[test]
fn the_layer_fallback_grant_is_the_outermost_scope() {
    let mut h = Harness::mono(glam::UVec2::new(200, 200));
    let nested = |ui: &mut Ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .input_scope(KeyFilter::ALL)
            .size((Sizing::fixed(60.0), Sizing::fixed(60.0)))
            .show(ui, |ui| {
                let at_root = [
                    ui.shortcut_pressed(Key::Escape),
                    ui.key_pressed(Key::Escape),
                ];
                let at_inner = Panel::vstack()
                    .id(WidgetId::from_hash("inner"))
                    .input_scope(KeyFilter::ALL)
                    .size((Sizing::fixed(20.0), Sizing::fixed(20.0)))
                    .show(ui, |ui| {
                        [
                            ui.shortcut_pressed(Key::Escape),
                            ui.key_pressed(Key::Escape),
                        ]
                    })
                    .inner;
                [at_root, at_inner]
            })
            .inner
    };
    h.frame(|ui| {
        nested(ui);
    });
    press_escape(&mut h);
    let [at_root, at_inner] = h.frame_value(nested);

    assert_eq!(
        at_root, [true; 2],
        "the outermost scope owns the layer's fallback grant"
    );
    assert_eq!(
        at_inner, [false; 2],
        "the nested scope must not shadow its container"
    );
}

/// One overlay closing must not unblock a layer another still holds, and the survivor must keep
/// *reading*. Both orders run, since only one catches a scan reading the stale cascade raw:
/// closing `first` leaves the grant on `second`, which passes by luck; closing `second` leaves
/// the grant on the gone scope and `first` reads nothing.
#[test]
fn closing_one_of_two_scopes_on_a_layer_leaves_it_blocked() {
    for closed in ["first", "second"] {
        let survivor = if closed == "first" { "second" } else { "first" };
        let mut h = Harness::mono(glam::UVec2::new(200, 200));
        let two = |ui: &mut Ui| {
            let mut read_by_survivor = false;
            for id in ["first", "second"] {
                popup_claim(ui, id, |ui| {
                    if id == survivor {
                        read_by_survivor = ui.shortcut_pressed(Key::Escape);
                    }
                });
            }
            read_by_survivor
        };
        h.frame(|ui| {
            two(ui);
        });
        press_escape(&mut h);
        h.frame(|ui| {
            two(ui);
            ui.withdraw_input_scope(WidgetId::from_hash(closed));
        });

        press_escape(&mut h);
        let Sample {
            layers: seen,
            value: read_by_survivor,
        } = sample_layers(&mut h, Stream::Keyboard, two);
        assert_eq!(
            seen[Layer::Main.idx()],
            0,
            "closing {closed}: the surviving scope keeps the layer blocked",
        );
        assert!(
            read_by_survivor,
            "closing {closed}: {survivor} must own the chord its closed sibling held",
        );
    }
}

/// A `withdraw_input_scope` takes effect at the next resolution, like a focus move: reads after
/// it in the same pass get the answer reads before it got. Nested scopes `root` around `inner`,
/// with a read at `root` and two inside `inner` either side of the release. With no focus anchor
/// the grant falls to `root`; with focus inside `inner` it is `inner`. After the release `inner`
/// is withdrawn, `root` holds the grant and every read lands.
#[test]
fn a_close_takes_effect_at_the_next_resolution() {
    #[derive(Debug, Default)]
    struct Reads {
        at_root: bool,
        inner_before: bool,
        inner_after: bool,
    }
    let nested = |ui: &mut Ui, focus_inside: bool, closes: bool| {
        let mut reads = Reads::default();
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .input_scope(KeyFilter::ALL)
            .size((Sizing::fixed(60.0), Sizing::fixed(60.0)))
            .show(ui, |ui| {
                reads.at_root = ui.shortcut_pressed(Key::Escape);
                Panel::vstack()
                    .id(WidgetId::from_hash("inner"))
                    .input_scope(KeyFilter::ALL)
                    .size((Sizing::fixed(20.0), Sizing::fixed(20.0)))
                    .show(ui, |ui| {
                        if focus_inside {
                            Block::new()
                                .id(WidgetId::from_hash("editor"))
                                .size(10.0)
                                .show(ui);
                        }
                        reads.inner_before = ui.shortcut_pressed(Key::Escape);
                        if closes {
                            ui.withdraw_input_scope(WidgetId::from_hash("inner"));
                        }
                        reads.inner_after = ui.shortcut_pressed(Key::Escape);
                    });
            });
        reads
    };
    for focus_inside in [false, true] {
        let mut h = Harness::mono(glam::UVec2::new(200, 200));
        h.frame(|ui| {
            nested(ui, focus_inside, false);
        });
        press_escape(&mut h);
        let closing = h.frame_value(|ui| nested(ui, focus_inside, true));
        assert_eq!(
            (closing.inner_before, closing.at_root),
            (focus_inside, !focus_inside),
            "focus inside inner = {focus_inside}: the grant goes to inner only when focus anchors it",
        );
        assert_eq!(
            closing.inner_after, closing.inner_before,
            "focus inside inner = {focus_inside}: a read after the release in the same pass \
             must get the answer the read before it got",
        );
        press_escape(&mut h);
        let next = h.frame_value(|ui| nested(ui, focus_inside, false));
        assert!(
            next.at_root && next.inner_before && next.inner_after,
            "focus inside inner = {focus_inside}: on the next frame inner is withdrawn, \
             so root holds the grant and every read lands",
        );
    }
}

/// A steady frame keeps last frame's routing; a focus move, a new scope or a withdrawal each
/// resolve again once, a frame that only moves rects does not.
#[test]
fn scopes_resolve_again_only_when_their_inputs_change() {
    let scene = |ui: &mut Ui, extra: bool, width: f32, closes: bool| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .input_scope(KeyFilter::ALL)
            .size((Sizing::fixed(width), Sizing::fixed(60.0)))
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
                if closes {
                    ui.withdraw_input_scope(WidgetId::from_hash("root"));
                }
            });
    };
    let mut h = Harness::mono(glam::UVec2::new(200, 200));
    for _ in 0..3 {
        h.frame(|ui| scene(ui, false, 60.0, false));
    }
    let rebuilds = |h: &Harness| h.ui().input().scopes.rebuilds();
    let mut last = rebuilds(&h);
    let mut step = |h: &mut Harness, label: &str, want: u32, extra: bool, closes: bool| {
        h.frame(|ui| scene(ui, extra, 80.0, closes));
        let now = rebuilds(h);
        assert_eq!(now - last, want, "{label}");
        last = now;
    };
    step(&mut h, "rects only", 0, false, false);
    step(&mut h, "steady", 0, false, false);
    h.ui_mut().set_focus(WidgetId::from_hash("editor"));
    step(&mut h, "focus moved", 1, false, false);
    step(&mut h, "steady after the move", 0, false, false);
    step(&mut h, "a scope recorded, read next frame", 0, true, false);
    step(&mut h, "the cascade holds the new scope", 1, true, false);
    step(&mut h, "a withdrawal, read next frame", 0, true, true);
    step(&mut h, "the withdrawal resolved", 1, true, false);
}

/// Feed an Escape the keyboard wake-gate will deliver, focused on the fixture's `editor` block:
/// the gate drops an unsubscribed chord with nothing focused and `settle` evicts focus on
/// unrecorded widgets.
fn press_escape(h: &mut Harness) {
    h.ui_mut().set_focus(WidgetId::from_hash("editor"));
    h.key(Key::Escape);
}

fn popup_claim(ui: &mut Ui, id: &'static str, body: impl FnOnce(&mut Ui)) {
    ui.layer(Layer::Popup).show(|ui| {
        claiming(
            Panel::vstack()
                .id(WidgetId::from_hash(id))
                .size((Sizing::fixed(20.0), Sizing::fixed(20.0))),
        )
        .show(ui, body);
    });
}

fn popup_with_claim(ui: &mut Ui) {
    popup_claim(ui, "overlay", |_| {});
}

#[derive(Debug)]
struct RootReads {
    overlay: bool,
    read: Option<bool>,
}

impl App for RootReads {
    type Action = Infallible;

    fn update(&mut self, _: &Window, _: vec::Drain<'_, Infallible>, _: &mut Commands<Infallible>) {}

    fn record(&mut self, frame: Frame<'_, Infallible>) {
        let ui = frame.keep();
        let read = ui.key_pressed(Key::Escape);
        self.read.get_or_insert(read);
        if self.overlay {
            popup_with_claim(ui);
        }
    }
}

/// A key read at a record's root sees a press with no scope in the way; an overlay's claim
/// silences it.
#[test]
fn a_key_read_at_the_records_root_yields_to_an_overlays_claim() {
    for (overlay, seen) in [(false, true), (true, false)] {
        let mut h = Harness::mono(BUTTON_SURFACE);
        let mut app = RootReads {
            overlay,
            read: None,
        };
        h.frame_app(&mut app);
        h.ui_mut().request_repaint();
        h.frame_app(&mut app);
        h.key_down(Key::Escape);
        h.ui_mut().request_repaint();
        app.read = None;
        h.frame_app(&mut app);
        assert_eq!(app.read, Some(seen), "overlay {overlay}");
    }
}

fn popup_with_widget_scope(ui: &mut Ui) {
    ui.layer(Layer::Popup).show(|ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("toast-button"))
            .input_scope(KeyFilter::SPACE.union(KeyFilter::ENTER))
            .size((Sizing::fixed(20.0), Sizing::fixed(20.0)))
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
    let build = |ui: &mut Ui| {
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
        Harness::mono(BUTTON_SURFACE).ui().settings().focus_policy,
        FocusPolicy::ClearOnMiss
    );
}

/// Under `PreserveOnMiss` a press beside a Tab-focused button leaves its focus and hides its ring, so
/// that press asks for a frame, and the next, which hides nothing, does not.
#[test]
fn a_press_that_hides_the_ring_asks_for_a_frame() {
    let button = WidgetId::from_hash("editable");
    let build = |ui: &mut Ui| {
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
    let build = |ui: &mut Ui| {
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
    let record = |ui: &mut Ui, mode: &Mode| {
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
    let scene = |ui: &mut Ui, visibility: Visibility, asks: bool| {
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

#[test]
fn post_record_clears_keys_but_preserves_modifiers() {
    let mut state = Input::shown();
    state.set_focus(forged_focus());
    state.feed(InputEvent::ModifiersChanged(Modifiers::SHIFT));
    state.feed(InputEvent::key_down(Key::ArrowLeft));
    let buf_cap_before = state.edges.press_capacity();

    let _ = state.settle();

    assert!(state.edges.presses().is_empty());
    assert_eq!(state.edges.press_capacity(), buf_cap_before);
    assert!(state.keyboard.modifiers.contains(Modifiers::SHIFT));
}
