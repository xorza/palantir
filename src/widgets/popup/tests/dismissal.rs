//! What closes a popup, and how long it takes to settle.

use crate::host::harness::Harness;
use crate::internals::bound::Bound;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::drag_state::DragState;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::anchor::Anchor;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::scene::layer::Layer;
use crate::ui::Ui;
use crate::ui::overlay_close::OverlayClose;
use crate::widget_core::click_outside::ClickOutside;
use crate::widget_core::configure::Configure;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::panel::Panel;
use crate::widgets::popup::Popup;
use crate::widgets::popup::tests::support::{
    ANCHOR, BODY_H, BODY_W, DISMISSED, Heard, SURFACE, heard,
};
use glam::Vec2;

#[test]
fn click_inside_popup_does_not_dismiss() {
    let inside = Vec2::new(ANCHOR.x + BODY_W * 0.5, ANCHOR.y + BODY_H * 0.5);
    let got = heard(ClickOutside::Dismiss, |h| {
        h.click(inside);
    });
    assert_eq!(got, [], "neither a dismissal nor a click of Main");
}

/// Every pointer button dismisses, not just the primary: a right-click elsewhere must drop a
/// context menu rather than be absorbed by the barrier. Under `Block` none does, and either way
/// the panel under the popup hears no click.
#[test]
fn an_outside_click_dismisses_on_any_button_unless_blocked() {
    for (click_outside, want) in [
        (ClickOutside::Dismiss, &DISMISSED[..]),
        (ClickOutside::Block, &[]),
    ] {
        for button in PointerButton::ALL {
            let got = heard(click_outside, |h| {
                h.press(Vec2::new(300.0, 300.0), button);
                h.release(button);
            });
            assert_eq!(got, want, "{click_outside:?}, {button:?}");
        }
    }
}

#[test]
fn escape_dismisses_dismiss_popup_but_not_block() {
    let escape = |h: &mut Harness<Heard>| {
        h.key(Key::Escape);
    };
    assert_eq!(heard(ClickOutside::Dismiss, escape), DISMISSED);
    assert_eq!(heard(ClickOutside::Block, escape), []);
}

/// A click closes the popup ahead of the record of its own frame, which shows none, and the next
/// Escape and the next click reach what was under it.
#[test]
fn a_dismissed_popup_is_gone_in_its_frame_and_gives_the_input_back() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Scene {
        open: bool,
        main_clicks: u32,
        main_escapes: u32,
    }
    let main = WidgetId::from_hash("main-bg");
    let mut app = Bound::new(
        Scene {
            open: true,
            main_clicks: 0,
            main_escapes: 0,
        },
        move |ui, &scene| {
            Panel::vstack()
                .id(main)
                .size(SizeSpec::FILL)
                .sense(Sense::CLICK)
                .show(ui, |ui| {
                    ui.on_shortcut(Key::Escape, move |_| Scene {
                        main_escapes: scene.main_escapes + 1,
                        ..scene
                    });
                    if scene.open {
                        Popup::new()
                            .anchor(Anchor::at_point(ANCHOR))
                            .id(WidgetId::from_hash("test-popup"))
                            .show(ui, |ui| {
                                Panel::vstack()
                                    .id(WidgetId::from_hash("popup-content"))
                                    .size((Sizing::fixed(BODY_W), Sizing::fixed(BODY_H)))
                                    .show(ui, |_| {});
                            })
                            .response
                            .on_close(ui, move |_| Scene {
                                open: false,
                                ..scene
                            });
                    }
                })
                .response
                .on_click(ui, move |_| Scene {
                    main_clicks: scene.main_clicks + 1,
                    ..scene
                });
        },
    );
    let outside = Vec2::new(300.0, 300.0);
    for escape in [false, true] {
        let mut h = Harness::acting(SURFACE);
        app.value = Scene {
            open: true,
            main_clicks: 0,
            main_escapes: 0,
        };
        h.frame_app(&mut app);
        h.frame_app(&mut app);
        if escape {
            h.key(Key::Escape);
        } else {
            h.click(outside);
        }
        h.frame_app(&mut app);
        let closed = Scene {
            open: false,
            main_clicks: 0,
            main_escapes: 0,
        };
        assert_eq!(app.value, closed, "escape {escape}");
        let records = h.ui().tree(Layer::Popup).records.len();
        assert_eq!(records, 0, "escape {escape}: gone in the same frame");

        h.key(Key::Escape);
        h.click(outside);
        h.frame_app(&mut app);
        let under = Scene {
            open: false,
            main_clicks: 1,
            main_escapes: 1,
        };
        assert_eq!(app.value, under, "escape {escape}: the next go to Main");
    }
}

/// A click that closes a popup and one on what was beneath it, both within one frame, both land.
#[test]
fn a_click_that_closes_and_the_one_after_it_both_land() {
    let at = Vec2::new(300.0, 300.0);
    let mut app = Bound::new((true, false), |ui, &(open, clicked)| {
        Panel::vstack()
            .auto_id()
            .size(SizeSpec::FILL)
            .sense(Sense::CLICK)
            .show(ui, |ui| {
                if open {
                    Popup::new()
                        .id(WidgetId::from_hash("test-popup"))
                        .show(ui, |_| {})
                        .response
                        .on_close(ui, move |_| (false, clicked));
                }
            })
            .response
            .on_click(ui, move |_| (open, true));
    });
    let mut h = Harness::acting(SURFACE);
    h.frame_app(&mut app);
    h.click(at);
    h.click(at);
    h.frame_app(&mut app);
    assert_eq!(app.value, (false, true));
}

/// A row closes the overlay it sits in through the scope, with no handle: a clicked row in a bare
/// popup inside another popup closes the inner popup alone.
#[test]
fn a_clicked_row_closes_the_overlay_it_sits_in() {
    let row = WidgetId::from_hash("row");
    let mut h = Harness::acting(SURFACE);
    let mut record = |ui: &mut Ui<&'static str>| {
        Popup::new()
            .anchor(Anchor::at_point(Vec2::new(10.0, 10.0)))
            .id(WidgetId::from_hash("outer"))
            .show(ui, |ui| {
                Popup::new()
                    .anchor(Anchor::at_point(Vec2::new(200.0, 200.0)))
                    .id(WidgetId::from_hash("inner"))
                    .show(ui, |ui| {
                        MenuItem::new("Row").id(row).show(ui);
                    })
                    .response
                    .on_close(ui, |_| "inner");
            })
            .response
            .on_close(ui, |_| "outer");
    };
    h.frame(&mut record);
    let at = h.center_of(row);
    h.click(at);
    h.frame(&mut record);
    assert_eq!(h.take_actions(), ["inner"]);
}

/// Where a press that slips lifts, and how it ends.
#[derive(Clone, Copy, Debug)]
struct Slip {
    label: &'static str,
    from: Vec2,
    to: Vec2,
    canceled: bool,
    dismisses: bool,
}

/// A press outside is a click however far it slips, while it lifts outside too: from the barrier to
/// the barrier it dismisses, a popup and a modal alike; onto the panel, from it, or cut off by the
/// system it does not. A slider under the barrier hears no part of it.
#[test]
fn a_press_outside_that_slips_still_dismisses() {
    use crate::primitives::input::input_event::InputEvent;
    use crate::widgets::block::Block;
    use crate::widgets::modal::Modal;

    let under = WidgetId::from_hash("under");
    let content = WidgetId::from_hash("content");
    // Both bodies cover the center; the corners are the barrier's.
    let [corner, center] = [Vec2::new(20.0, 20.0), Vec2::new(200.0, 200.0)];
    let slipped = corner + Vec2::new(10.0, 0.0);
    let case = |label, from, to, canceled, dismisses| Slip {
        label,
        from,
        to,
        canceled,
        dismisses,
    };
    for modal in [false, true] {
        for slip in [
            case("outside to outside", corner, slipped, false, true),
            case("outside to the panel", corner, center, false, false),
            case("the panel to outside", center, corner, false, false),
            case("canceled", corner, slipped, true, false),
        ] {
            let what = format!("modal {modal}, {}", slip.label);
            let record = |ui: &mut Ui<OverlayClose>| {
                let edge = Block::new()
                    .id(under)
                    .size(SizeSpec::FILL)
                    .sense(Sense::CLICK.union(Sense::DRAG))
                    .show(ui)
                    .left;
                let body = |ui: &mut Ui<OverlayClose>| {
                    Block::new().id(content).size(100.0).show(ui);
                };
                let shown = if modal {
                    Modal::new().show(ui, body)
                } else {
                    Popup::new()
                        .anchor(Anchor::at_point(Vec2::new(150.0, 150.0)))
                        .show(ui, body)
                };
                shown.response.on_close(ui, |how| how);
                edge.held() || edge.clicked() || edge.drag != DragState::None
            };
            let mut h = Harness::acting(SURFACE);
            h.prime(2, |ui| {
                record(ui);
            });
            h.press(slip.from, PointerButton::Left);
            assert!(!h.frame_value(record), "{what}: the press");
            h.hover(slip.to);
            assert!(!h.frame_value(record), "{what}: the slip");
            assert_eq!(h.take_actions(), [], "{what}: before it lifts");
            if slip.canceled {
                h.on_input(InputEvent::PointerCanceled(PointerButton::Left));
            } else {
                h.release(PointerButton::Left);
            }
            let want = slip.dismisses.then_some(OverlayClose::Dismissed);
            assert!(!h.frame_value(record), "{what}: the end");
            assert_eq!(h.take_actions(), Vec::from_iter(want), "{what}");
        }
    }
}
