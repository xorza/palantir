//! Keyboard focus: where Tab and Shift+Tab land and in which domain, scopes that keep the press, the focus ring, overlays.

use std::cell::Cell;

use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::host::harness::test_internals::Taking;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::sense::Sense;
use crate::primitives::input::shortcut::{Shortcut, ShortcutMods};
use crate::scene::layer::Layer;
use crate::ui;
use crate::ui::commands::Commands;
use crate::ui::internals::Ui;
use crate::ui::recorder::Recording;
use crate::ui::window::Window;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::button::Button;
use crate::widgets::panel::Panel;

const SURFACE: UVec2 = UVec2::new(200, 200);

fn id(name: &str) -> WidgetId {
    WidgetId::from_hash(name)
}

fn stop<A>(ui: &mut ui::Ui<A>, name: &str) {
    Block::new().id(id(name)).focusable(true).show(ui);
}

#[derive(Clone, Copy, Debug)]
struct Overlays {
    popup: bool,
    modal: bool,
    menu: bool,
}

const NONE: Overlays = Overlays {
    popup: false,
    modal: false,
    menu: false,
};

/// `Main` holds, in record order: `a`; `b` at index −1; `c`; a disabled stop; a focusable non-stop; `d`: Tab order
/// `b, a, c, d`. Each overlay holds two stops of its own.
fn scene(overlays: Overlays) -> impl FnMut(&mut Ui) {
    move |ui: &mut Ui| {
        Panel::vstack().auto_id().show(ui, |ui| {
            stop(ui, "a");
            Block::new()
                .id(id("b"))
                .focusable(true)
                .tab_idx(-1)
                .show(ui);
            stop(ui, "c");
            Block::new()
                .id(id("disabled"))
                .focusable(true)
                .disabled(true)
                .show(ui);
            Block::new()
                .id(id("no-stop"))
                .focusable(true)
                .tab_stop(false)
                .show(ui);
            stop(ui, "d");
        });
        for (open, layer, names) in [
            (overlays.popup, Layer::Popup, ["p1", "p2"]),
            (overlays.modal, Layer::Modal, ["m1", "m2"]),
            (overlays.menu, Layer::Menu, ["u1", "u2"]),
        ] {
            if open {
                ui.layer(layer).show(|ui| {
                    Panel::vstack().auto_id().show(ui, |ui| {
                        for name in names {
                            stop(ui, name);
                        }
                    });
                });
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Press {
    Tab(&'static str),
    Back(&'static str),
}

/// One Tab (or Shift+Tab) press and a recorded frame; the trickle queue admits one command key per frame.
fn press(h: &mut Harness, back: bool, record: &mut impl FnMut(&mut Ui)) {
    tab(h, back);
    h.frame(&mut *record);
}

fn tab<A: 'static>(h: &mut Harness<A>, back: bool) {
    h.hold_modifiers(if back {
        Modifiers::SHIFT
    } else {
        Modifiers::NONE
    });
    h.key(Key::Tab);
}

#[derive(Debug)]
struct Walk {
    label: &'static str,
    overlays: Overlays,
    from: Option<&'static str>,
    presses: &'static [Press],
}

#[test]
fn tab_walks_the_stops_of_its_domain_in_order() {
    use Press::{Back, Tab};
    let walks = [
        Walk {
            label: "Main in index order, then record order, wrapping",
            overlays: NONE,
            from: None,
            presses: &[Tab("b"), Tab("a"), Tab("c"), Tab("d"), Tab("b")],
        },
        Walk {
            label: "Shift+Tab walks back and wraps",
            overlays: NONE,
            from: Some("a"),
            presses: &[Back("b"), Back("d"), Back("c")],
        },
        Walk {
            label: "Shift+Tab from nothing enters at the last",
            overlays: NONE,
            from: None,
            presses: &[Back("d")],
        },
        Walk {
            label: "Tab from a control that is no stop goes on from where it stands",
            overlays: NONE,
            from: Some("no-stop"),
            presses: &[Tab("d")],
        },
        Walk {
            label: "Shift+Tab from it goes back from there",
            overlays: NONE,
            from: Some("no-stop"),
            presses: &[Back("c")],
        },
        Walk {
            label: "a popup without focus takes no Tab",
            overlays: Overlays {
                popup: true,
                ..NONE
            },
            from: Some("c"),
            presses: &[Tab("d"), Tab("b")],
        },
        Walk {
            label: "a popup holding focus traps it",
            overlays: Overlays {
                popup: true,
                ..NONE
            },
            from: Some("p1"),
            presses: &[Tab("p2"), Tab("p1"), Back("p2")],
        },
        Walk {
            label: "a modal pulls focus in from behind it",
            overlays: Overlays {
                modal: true,
                ..NONE
            },
            from: Some("a"),
            presses: &[Tab("m1"), Tab("m2"), Tab("m1")],
        },
        Walk {
            label: "a modal outranks a popup holding focus",
            overlays: Overlays {
                popup: true,
                modal: true,
                ..NONE
            },
            from: Some("p1"),
            presses: &[Back("m2")],
        },
        Walk {
            label: "a menu holding focus traps it above a modal",
            overlays: Overlays {
                popup: false,
                modal: true,
                menu: true,
            },
            from: Some("u1"),
            presses: &[Tab("u2"), Tab("u1")],
        },
    ];
    for walk in walks {
        let mut h = Harness::mono(SURFACE);
        let mut record = scene(walk.overlays);
        h.frame(&mut record);
        if let Some(from) = walk.from {
            h.ui_mut().set_focus(id(from));
        }
        h.frame(&mut record);
        for (step, &press_once) in walk.presses.iter().enumerate() {
            let (back, want) = match press_once {
                Tab(want) => (false, want),
                Back(want) => (true, want),
            };
            press(&mut h, back, &mut record);
            assert_eq!(
                h.ui().focused(),
                Some(id(want)),
                "{}: press {step}",
                walk.label
            );
        }
    }
}

/// A popup that takes the keys takes Tab: from the control it opened over, or from no focus, Tab
/// enters it and stays in it, and Escape gives the focus back. One that takes none lets Tab walk
/// what is behind it.
#[test]
fn tab_enters_the_popup_that_blocks_and_escape_gives_focus_back() {
    use crate::widget_core::click_outside::ClickOutside;
    use crate::widgets::popup::Popup;

    for (blocks, from, presses, after) in [
        (
            true,
            Some("c"),
            &[(false, "p1"), (false, "p2"), (false, "p1"), (true, "p2")][..],
            Some("c"),
        ),
        (true, None, &[(false, "p1")], None),
        (true, None, &[(true, "p2")], None),
        (false, Some("c"), &[(false, "d"), (false, "a")], Some("a")),
    ] {
        let label = format!("blocks {blocks}, from {from:?}");
        let mut app = Taking::replacing(true, move |ui, &open| {
            Panel::vstack().auto_id().show(ui, |ui| {
                for name in ["a", "c", "d"] {
                    stop(ui, name);
                }
            });
            if open {
                Popup::new()
                    .id(id("popup"))
                    .click_outside(blocks.then_some(ClickOutside::Dismiss))
                    .show(ui, |ui| {
                        stop(ui, "p1");
                        stop(ui, "p2");
                    })
                    .response
                    .on_close(ui, |_| false);
            }
        });
        let mut h = Harness::acting(SURFACE);
        h.frame_app(&mut app);
        if let Some(from) = from {
            h.ui_mut().set_focus(id(from));
        }
        h.frame_app(&mut app);
        for (step, &(back, want)) in presses.iter().enumerate() {
            tab(&mut h, back);
            h.frame_app(&mut app);
            assert_eq!(h.ui().focused(), Some(id(want)), "{label}: press {step}");
        }
        h.hold_modifiers(Modifiers::NONE);
        h.key(Key::Escape);
        h.frame_app(&mut app);
        assert_eq!(h.ui().focused(), after.map(id), "{label}: after Escape");
    }
}

/// A control out of the Tab order still takes focus from a press, as `tab_stop(false)` promises:
/// Tab passes it by, and a click on it lands.
#[test]
fn a_click_focuses_a_control_out_of_the_tab_order() {
    let mut record = |ui: &mut Ui| {
        Panel::vstack().auto_id().show(ui, |ui| {
            stop(ui, "a");
            Block::new()
                .id(id("aside"))
                .size((40.0, 20.0))
                .sense(Sense::CLICK)
                .focusable(true)
                .tab_stop(false)
                .show(ui);
            stop(ui, "b");
        });
    };
    let mut h = Harness::mono(SURFACE);
    h.frame(&mut record);
    h.ui_mut().set_focus(id("a"));
    h.frame(&mut record);
    press(&mut h, false, &mut record);
    assert_eq!(h.ui().focused(), Some(id("b")), "Tab passes the control by");
    let at = h.center_of(id("aside"));
    h.click(at);
    h.frame(&mut record);
    assert_eq!(h.ui().focused(), Some(id("aside")), "a click focuses it");
    press(&mut h, false, &mut record);
    assert_eq!(h.ui().focused(), Some(id("b")), "Tab goes on from it");
}

/// A left press focuses its target or a focusable ancestor of it, and nothing it covers: an
/// unfocusable sibling drawn over a field, or a dialog's scrim over `Main`, leaves no focus. The
/// dialog gives the focus its scrim took back to the holder from before the press.
#[test]
fn a_press_focuses_its_target_or_an_ancestor_alone() {
    use crate::widget_core::click_outside::ClickOutside;
    use crate::widgets::modal::Modal;

    let record = |cover: bool, dialog: bool| {
        move |ui: &mut Ui| {
            Panel::zstack().auto_id().show(ui, |ui| {
                Panel::zstack()
                    .id(id("parent"))
                    .focusable(true)
                    .sense(Sense::CLICK)
                    .size(100.0)
                    .show(ui, |ui| {
                        Block::new()
                            .id(id("child"))
                            .sense(Sense::CLICK)
                            .size(50.0)
                            .show(ui);
                    });
                if cover {
                    Block::new()
                        .id(id("cover"))
                        .sense(Sense::CLICK)
                        .size(50.0)
                        .show(ui);
                }
                stop(ui, "holder");
            });
            if dialog {
                Modal::new()
                    .id(id("dialog"))
                    .click_outside(ClickOutside::Block)
                    .show(ui, |_| {});
            }
        }
    };
    for (cover, dialog, want) in [
        (false, false, Some(id("parent"))),
        (true, false, None),
        (false, true, None),
    ] {
        let label = format!("cover {cover}, dialog {dialog}");
        let mut h = Harness::mono(SURFACE);
        h.frame(record(cover, dialog));
        h.ui_mut().set_focus(id("holder"));
        h.frame(record(cover, dialog));
        assert_eq!(h.ui().focused(), Some(id("holder")), "{label}: premise");
        h.click(Vec2::new(10.0, 10.0));
        h.frame(record(cover, dialog));
        assert_eq!(h.ui().focused(), want, "{label}");
        if dialog {
            h.frame(record(cover, false));
            assert_eq!(h.ui().focused(), Some(id("holder")), "{label}: closed");
        }
    }
}

/// Tab with no focus asks for a frame where there is a stop to go to, and for none where the
/// focusable nodes are no stops.
#[test]
fn tab_wakes_a_frame_only_for_a_stop() {
    for (is_stop, wakes) in [(true, true), (false, false)] {
        let mut h = Harness::mono(SURFACE);
        h.frame(|ui| {
            Block::new()
                .id(id("only"))
                .focusable(true)
                .tab_stop(is_stop)
                .show(ui);
        });
        let asked = h.key_down(Key::Tab).repaint_requested;
        assert_eq!(asked, wakes, "a stop: {is_stop}");
    }
}

/// The key an app moves focus by is not the new holder's too: Space or Enter taken by a row that
/// focuses a button clicks nothing, and the next one does.
#[test]
fn the_key_that_focuses_a_button_does_not_click_it() {
    #[derive(Clone, Copy)]
    enum Act {
        Focus,
        Click,
    }
    for key in [Key::Char(' '), Key::Enter] {
        let clicks = Cell::new(0);
        let mut app = Taking::new(
            (),
            |(), act, _: &Window, commands: &mut Commands<Act>| match act {
                Act::Focus => commands.focus(id("button")),
                Act::Click => clicks.set(clicks.get() + 1),
            },
            |ui, ()| {
                Panel::vstack().auto_id().show(ui, |ui| {
                    if ui.focused().is_none() {
                        ui.on_key(key, |_| Act::Focus);
                    }
                    Button::new()
                        .id(id("button"))
                        .show(ui)
                        .on_click(ui, |_| Act::Click);
                });
            },
        );
        let mut h = Harness::acting(SURFACE);
        h.frame_app(&mut app);
        for want in [0, 1] {
            h.key(key);
            h.settled(&mut app);
            assert_eq!(clicks.get(), want, "{key:?}");
            assert_eq!(h.ui().focused(), Some(id("button")), "{key:?} {want}");
        }
    }
}

/// A scope on the focus path that takes `FOCUS` keeps Tab; one that does not (`ACCELERATOR` alone)
/// leaves it to traversal.
#[test]
fn a_scope_that_takes_focus_keeps_tab() {
    for (filter, keeps) in [
        (KeyFilter::ACCELERATOR | KeyFilter::FOCUS, true),
        (KeyFilter::ACCELERATOR, false),
    ] {
        let record = |ui: &mut Ui<()>| {
            Panel::vstack()
                .id(id("root"))
                .input_scope(filter)
                .show(ui, |ui| {
                    stop(ui, "a");
                    stop(ui, "b");
                    ui.on_shortcut(Shortcut::new(ShortcutMods::NONE, Key::Tab), |_| ());
                });
        };
        let mut h = Harness::acting(SURFACE);
        h.frame(record);
        h.ui_mut().set_focus(id("a"));
        h.frame(record);
        h.key(Key::Tab);
        let taken = !h.acts(record).is_empty();
        assert_eq!(taken, keeps, "{filter:?}: the root takes Tab");
        let want = if keeps { "a" } else { "b" };
        assert_eq!(h.ui().focused(), Some(id(want)), "{filter:?}: focus");
    }
}

/// The focus ring shows only for keyboard focus (a Tab move, not a pointer press) and never moves the layout.
#[test]
fn the_focus_ring_shows_only_for_keyboard_focus() {
    use crate::primitives::color::RgbaF32;
    use crate::primitives::input::sense::Sense;
    use crate::primitives::paint::border::Border;
    use crate::primitives::paint::chrome::Chrome;
    use crate::shape::paint::lowered_ring::LoweredRing;

    let mut record = |ui: &mut Ui| {
        Panel::vstack().auto_id().show(ui, |ui| {
            Block::new()
                .id(id("a"))
                .size((60.0, 20.0))
                .padding(3.0)
                .sense(Sense::CLICK)
                .focusable(true)
                .chrome(Chrome::rounded(RgbaF32::WHITE, 4.0))
                .show(ui);
            Block::new()
                .id(id("b"))
                .size((60.0, 20.0))
                .sense(Sense::CLICK)
                .focusable(true)
                .show(ui);
        });
    };
    let rings = |h: &Harness| {
        ["a", "b"].map(|name| {
            let node = h.node_of(id(name)).expect("recorded").node;
            h.ui()
                .tree(Layer::Main)
                .chrome(node)
                .is_some_and(|row| row.ring)
        })
    };
    let padding = |h: &Harness| {
        let node = h.node_of(id("a")).expect("recorded").node;
        h.ui().tree(Layer::Main).records.layout()[node.idx()].padding
    };

    let mut h = Harness::mono(SURFACE);
    h.frame(&mut record);
    let unringed = padding(&h);

    press(&mut h, false, &mut record);
    assert_eq!(rings(&h), [true, false], "Tab rings the stop it reaches");
    let theme = &h.ui().theme().focus_ring;
    assert_eq!(
        h.ui().tree(Layer::Main).focus_ring,
        LoweredRing::lower(Border::new(theme.color, theme.width), theme.inner),
    );
    assert_eq!(padding(&h), unringed, "the ring moves no layout");

    let b = h.center_of(id("b"));
    h.click(b);
    h.frame(&mut record);
    assert_eq!(h.ui().focused(), Some(id("b")));
    assert_eq!(
        rings(&h),
        [false, false],
        "a press that moves focus drops the ring"
    );

    press(&mut h, false, &mut record);
    assert_eq!(rings(&h), [true, false], "Tab brings it back");
    h.ui_mut().set_focus(id("b"));
    h.frame(&mut record);
    assert_eq!(
        rings(&h),
        [false, true],
        "set_focus keeps the keyboard's ring"
    );
}

fn dialog_scene(open: bool, stops: bool) -> impl FnMut(&mut Ui) {
    use crate::widgets::modal::Modal;
    move |ui: &mut Ui| {
        Panel::vstack().auto_id().show(ui, |ui| {
            stop(ui, "a");
            stop(ui, "b");
        });
        if open {
            Modal::new().id(id("dialog")).show(ui, |ui| {
                if stops {
                    stop(ui, "m1");
                    stop(ui, "m2");
                }
            });
        }
    }
}

/// A dialog takes focus as it appears and returns it to its opener as it closes; focus moved elsewhere while open
/// stays there, and a dialog with no stop moves nothing.
#[test]
fn a_dialog_takes_focus_as_it_opens_and_gives_it_back() {
    let mut h = Harness::mono(SURFACE);
    h.frame(dialog_scene(false, true));
    h.ui_mut().set_focus(id("a"));
    h.frame(dialog_scene(false, true));

    h.frame(dialog_scene(true, true));
    assert_eq!(
        h.ui().focused(),
        Some(id("m1")),
        "the opening frame moves focus in"
    );
    press(&mut h, false, &mut dialog_scene(true, true));
    assert_eq!(
        h.ui().focused(),
        Some(id("m2")),
        "a later frame does not ask again"
    );
    h.frame(dialog_scene(false, true));
    assert_eq!(h.ui().focused(), Some(id("a")), "closing gives it back");

    h.frame(dialog_scene(true, true));
    h.ui_mut().set_focus(id("b"));
    h.frame(dialog_scene(true, true));
    press(&mut h, false, &mut dialog_scene(true, true));
    assert_eq!(h.ui().focused(), Some(id("m1")));
    h.frame(dialog_scene(false, true));
    assert_eq!(
        h.ui().focused(),
        Some(id("a")),
        "back to the widget it opened from"
    );

    h.ui_mut().set_focus(id("a"));
    h.frame(dialog_scene(true, true));
    assert_eq!(h.ui().focused(), Some(id("m1")));
    h.ui_mut().set_focus(id("b"));
    h.frame(dialog_scene(true, true));
    h.frame(dialog_scene(false, true));
    assert_eq!(
        h.ui().focused(),
        Some(id("b")),
        "a focus moved away is not overridden"
    );

    h.ui_mut().set_focus(id("a"));
    h.frame(dialog_scene(true, false));
    assert_eq!(
        h.ui().focused(),
        Some(id("a")),
        "a dialog without a stop moves nothing"
    );
    h.frame(dialog_scene(false, false));
    assert_eq!(h.ui().focused(), Some(id("a")));
}

/// A dialog that still records but is hidden or collapsed is not open: it is no topmost dialog,
/// gives focus back to its opener, and leaves Tab to `Main`.
#[test]
fn a_hidden_dialog_is_not_open() {
    use crate::primitives::layout::visibility::Visibility;
    for hidden in [Visibility::Hidden, Visibility::Collapsed] {
        let record = |visibility: Visibility| {
            move |ui: &mut Ui| {
                Panel::vstack().auto_id().show(ui, |ui| {
                    stop(ui, "a");
                    stop(ui, "b");
                });
                ui.layer(Layer::Modal).show(|ui| {
                    Panel::vstack()
                        .id(id("dialog"))
                        .visibility(visibility)
                        .show(ui, |ui| stop(ui, "m1"));
                });
            }
        };
        let mut h = Harness::mono(SURFACE);
        h.frame(record(hidden));
        h.ui_mut().set_focus(id("a"));
        h.frame(record(hidden));
        h.frame(record(Visibility::Visible));
        assert_eq!(
            h.ui().focused(),
            Some(id("m1")),
            "{hidden:?}: shown, it opens"
        );
        h.frame(record(hidden));
        assert_eq!(h.ui().focused(), Some(id("a")), "{hidden:?}: given back");
        assert_eq!(h.ui().cascade().modal_root(), None, "{hidden:?}");
        press(&mut h, false, &mut record(hidden));
        assert_eq!(
            h.ui().focused(),
            Some(id("b")),
            "{hidden:?}: Tab walks Main"
        );
    }
}

fn popup_scene(open: bool) -> impl FnMut(&mut Ui) {
    move |ui: &mut Ui| {
        Panel::vstack().auto_id().show(ui, |ui| {
            Block::new().id(id("a")).focusable(true).size(20.0).show(ui);
        });
        if open {
            ui.layer(Layer::Popup).show(|ui| {
                Panel::vstack().auto_id().show(ui, |ui| {
                    Block::new()
                        .id(id("p1"))
                        .focusable(true)
                        .sense(Sense::CLICK)
                        .size(20.0)
                        .show(ui);
                });
            });
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Entry {
    Pointer,
    Program,
}

/// Focus that enters an overlay by a press or from the app, not only by the keyboard, returns
/// where it came from as the overlay closes, as WAI-ARIA asks of a popup whatever opened it.
#[test]
fn focus_entering_an_overlay_by_any_path_returns_as_it_closes() {
    for entry in [Entry::Pointer, Entry::Program] {
        let mut h = Harness::mono(SURFACE);
        h.frame(popup_scene(false));
        h.ui_mut().set_focus(id("a"));
        h.frame(popup_scene(true));
        match entry {
            Entry::Pointer => {
                h.click(id("p1"));
            }
            Entry::Program => h.ui_mut().set_focus(id("p1")),
        }
        h.frame(popup_scene(true));
        assert_eq!(h.ui().focused(), Some(id("p1")), "{entry:?}: focus entered");
        h.frame(popup_scene(false));
        assert_eq!(h.ui().focused(), Some(id("a")), "{entry:?}: and came back");
    }
}

/// Arrows along an arrow group walk and wrap its stops, and End and Home go to its last and first;
/// across it, or with a modifier, they move nothing. A scope inside the group that takes them keeps
/// them; one on the group's own node (an overlay's claim) does not.
#[test]
fn arrows_walk_an_arrow_group() {
    use crate::primitives::layout::axis::Axis;

    let group = |own_scope: KeyFilter| {
        move |ui: &mut Ui| {
            Panel::vstack()
                .id(id("group"))
                .arrow_focus(Axis::Y)
                .input_scope(own_scope)
                .show(ui, |ui| {
                    stop(ui, "a");
                    stop(ui, "b");
                    Block::new()
                        .id(id("field"))
                        .focusable(true)
                        .input_scope(KeyFilter::CARET)
                        .show(ui);
                });
        }
    };
    let arrow = |h: &mut Harness, mods: Modifiers, key: Key, record: &mut dyn FnMut(&mut Ui)| {
        h.hold_modifiers(mods);
        h.key(key);
        h.frame(&mut *record);
    };
    for own in [KeyFilter::NONE, KeyFilter::ALL.difference(KeyFilter::FOCUS)] {
        let mut record = group(own);
        let mut h = Harness::mono(SURFACE);
        h.frame(&mut record);
        h.ui_mut().set_focus(id("a"));
        h.frame(&mut record);
        for (mods, key, want) in [
            (Modifiers::NONE, Key::ArrowDown, "b"),
            (Modifiers::NONE, Key::ArrowRight, "b"),
            (Modifiers::SHIFT, Key::ArrowDown, "b"),
            (Modifiers::NONE, Key::Home, "a"),
            (Modifiers::NONE, Key::Home, "a"),
            (Modifiers::SHIFT, Key::End, "a"),
            (Modifiers::NONE, Key::ArrowDown, "b"),
            (Modifiers::NONE, Key::ArrowUp, "a"),
            (Modifiers::NONE, Key::End, "field"),
            (Modifiers::NONE, Key::Home, "field"),
            (Modifiers::NONE, Key::ArrowDown, "field"),
        ] {
            arrow(&mut h, mods, key, &mut record);
            assert_eq!(
                h.ui().focused(),
                Some(id(want)),
                "{own:?}: {mods:?} {key:?}"
            );
        }
        h.ui_mut().set_focus(id("a"));
        h.frame(&mut record);
        for (mods, key, want) in [
            (Modifiers::NONE, Key::ArrowUp, "field"),
            (Modifiers::NONE, Key::ArrowDown, "field"),
        ] {
            arrow(&mut h, mods, key, &mut record);
            assert_eq!(
                h.ui().focused(),
                Some(id(want)),
                "{own:?}: {mods:?} {key:?}"
            );
        }
    }
}

/// A key that moves focus in an arrow group, typed behind Space, waits, so Space clicks the button
/// it was pressed on and the key then moves focus.
#[test]
fn a_key_that_moves_focus_behind_space_leaves_the_press_with_its_button() {
    use crate::primitives::layout::axis::Axis;

    let record = |ui: &mut Ui<&'static str>| {
        Panel::vstack()
            .auto_id()
            .arrow_focus(Axis::Y)
            .show(ui, |ui| {
                for name in ["a", "b"] {
                    Button::new()
                        .id(id(name))
                        .show(ui)
                        .on_click(ui, move |_| name);
                }
            });
    };
    for (from, key, to) in [
        ("a", Key::ArrowDown, "b"),
        ("b", Key::Home, "a"),
        ("a", Key::End, "b"),
    ] {
        let mut h = Harness::acting(SURFACE);
        h.frame(record);
        h.ui_mut().set_focus(id(from));
        h.frame(record);
        h.type_text(" ");
        h.key(key);
        h.prime(3, record);
        assert_eq!(h.take_actions(), [from], "Space on {from}, then {key:?}");
        assert_eq!(
            h.ui().focused(),
            Some(id(to)),
            "Space on {from}, then {key:?}"
        );
    }
}

/// A popup opened inside a dialog records above it and traps Tab as a popup does; the dialog's
/// own stops are out of reach until it closes.
#[test]
fn a_popup_nested_in_a_dialog_traps_tab() {
    let record = |ui: &mut Ui| {
        ui.layer(Layer::Modal).show(|ui| {
            Panel::vstack().auto_id().show(ui, |ui| {
                stop(ui, "m1");
                stop(ui, "m2");
                ui.layer(Layer::Popup).show(|ui| {
                    Panel::vstack().auto_id().show(ui, |ui| {
                        stop(ui, "p1");
                        stop(ui, "p2");
                    });
                });
            });
        });
    };
    let mut h = Harness::mono(SURFACE);
    h.frame(record);
    h.ui_mut().set_focus(id("p1"));
    h.frame(record);
    for want in ["p2", "p1"] {
        press(&mut h, false, &mut { record });
        assert_eq!(h.ui().focused(), Some(id(want)));
    }
}

/// A dialog opened from inside a dialog takes focus as it appears, traps Tab on its own stops, and
/// gives focus back to the outer dialog's stop as it closes: the topmost dialog is the one on the
/// highest plane.
#[test]
fn a_dialog_in_a_dialog_takes_focus_and_gives_it_back() {
    let record = |inner: bool| {
        move |ui: &mut Ui| {
            ui.layer(Layer::Modal).show(|ui| {
                Panel::vstack().auto_id().show(ui, |ui| {
                    stop(ui, "m1");
                    stop(ui, "m2");
                    if inner {
                        ui.layer(Layer::Modal).show(|ui| {
                            Panel::vstack().auto_id().show(ui, |ui| {
                                stop(ui, "i1");
                                stop(ui, "i2");
                            });
                        });
                    }
                });
            });
        }
    };
    let mut h = Harness::mono(SURFACE);
    h.frame(record(false));
    h.frame(record(false));
    assert_eq!(
        h.ui().focused(),
        Some(id("m1")),
        "the outer dialog took focus"
    );
    press(&mut h, false, &mut record(false));
    assert_eq!(h.ui().focused(), Some(id("m2")));

    h.frame(record(true));
    assert_eq!(
        h.ui().focused(),
        Some(id("i1")),
        "the inner dialog takes focus"
    );
    for want in ["i2", "i1"] {
        press(&mut h, false, &mut record(true));
        assert_eq!(
            h.ui().focused(),
            Some(id(want)),
            "Tab stays in the inner dialog"
        );
    }
    h.frame(record(false));
    assert_eq!(
        h.ui().focused(),
        Some(id("m2")),
        "closing gives focus back to its opener"
    );
}

/// `set_focus_within` enters a subtree at either end of its Tab order, as a list opened by Home or End
/// lands: the first stop or the last, at the end of the frame that asks.
#[test]
fn focus_within_lands_on_either_end_of_a_subtree() {
    use crate::primitives::input::tab_end::TabEnd;
    let mut h = Harness::mono(UVec2::new(200, 200));
    let mut record = |ui: &mut Ui| {
        stop(ui, "outside");
        Panel::vstack().id(id("group")).show(ui, |ui| {
            for name in ["x", "y", "z"] {
                stop(ui, name);
            }
        });
    };
    h.frame(&mut record);
    for (end, lands) in [(TabEnd::Last, "z"), (TabEnd::First, "x")] {
        h.ui_mut().set_focus_within(id("group"), end);
        h.frame(&mut record);
        assert_eq!(h.ui().focused(), Some(id(lands)), "{end:?}");
    }
}
