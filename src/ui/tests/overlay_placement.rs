//! Anchored side-layer placement through the published surface, as an outside widget would use it.

use crate::host::harness::Harness;
use crate::internals::panic_probe;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::layout::anchor::Anchor;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::scene::layer::Layer;
use crate::ui::internals::Ui;
use crate::ui::recorder::Recording;
use crate::widget_core::configure::Configure;
use crate::widget_core::overlay_response::OverlayClose;
use crate::widgets::panel::Panel;
use crate::widgets::popup::Popup;
use glam::{UVec2, Vec2};

const SURFACE: UVec2 = UVec2::new(400, 300);
const BODY_W: f32 = 120.0;
const BODY_H: f32 = 100.0;

fn body(ui: &mut Ui) {
    Panel::vstack()
        .id(WidgetId::from_hash("overlay-body"))
        .size((Sizing::fixed(BODY_W), Sizing::fixed(BODY_H)))
        .show(ui, |_| {});
}

fn placed(mut place: impl FnMut(&mut Ui)) -> Rect {
    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("main-bg"))
            .size(SizeSpec::FILL)
            .show(ui, &mut place);
    });
    let root = h.ui().tree(Layer::Popup).roots[0].first_node.idx();
    h.ui().plane_layout(Layer::Popup).rect[root]
}

/// `Anchor`'s three answers for a 120x100 body on a 400x300 surface:
///
/// - Anchor `(20, 30, 100, 20)`, no gap: fits below, top = `30 + 20 = 50`, cross axis starts at `20`.
/// - Same with gap 8: `58`; the gap is the only difference, so it reaches the resolver.
/// - Anchor `(20, 250, 100, 20)`: below would end at `370`, past the surface, so it flips above:
///   `250 - 100 = 150`.
#[test]
fn an_anchored_layer_takes_the_gap_and_flips_to_fit() {
    let cases: &[(Rect, f32, Vec2)] = &[
        (
            Rect::new(20.0, 30.0, 100.0, 20.0),
            0.0,
            Vec2::new(20.0, 50.0),
        ),
        (
            Rect::new(20.0, 30.0, 100.0, 20.0),
            8.0,
            Vec2::new(20.0, 58.0),
        ),
        (
            Rect::new(20.0, 250.0, 100.0, 20.0),
            0.0,
            Vec2::new(20.0, 150.0),
        ),
    ];
    for &(anchor, gap, expected) in cases {
        let rect = placed(|ui| {
            ui.layer(Layer::Popup)
                .anchor(Anchor::below(anchor).with_gap(gap))
                .show(body);
        });
        assert_eq!(rect.min, expected, "anchor {anchor:?} gap {gap}");
        assert_eq!(rect.size.w, BODY_W, "anchor {anchor:?} gap {gap}");
        assert_eq!(rect.size.h, BODY_H, "anchor {anchor:?} gap {gap}");
    }
}

/// `at` doesn't flip: the near-bottom point that made `anchor` flip leaves a fixed layer hanging
/// off the surface.
#[test]
fn a_fixed_layer_stays_where_it_was_put() {
    let rect = placed(|ui| {
        ui.layer(Layer::Popup).at(Vec2::new(20.0, 250.0)).show(body);
    });
    assert_eq!(rect.min, Vec2::new(20.0, 250.0));
}

/// A side layer raised in a disabled scope is disabled with it: a popup button from a disabled
/// panel reads disabled on frame 1 and its cascade row is disabled, so a click does nothing. One
/// from an enabled panel stays live.
#[test]
fn a_layer_raised_from_a_disabled_scope_is_disabled() {
    use crate::widgets::button::Button;

    for disabled in [true, false] {
        let mut h = Harness::mono(SURFACE);
        let record = |h: &mut Harness| {
            h.frame_value(|ui| {
                let mut read = false;
                Panel::vstack()
                    .id(WidgetId::from_hash("owner"))
                    .size(SizeSpec::FILL)
                    .disabled(disabled)
                    .show(ui, |ui| {
                        ui.layer(Layer::Popup).at(Vec2::new(40.0, 40.0)).show(|ui| {
                            let response = Button::new()
                                .id(WidgetId::from_hash("in-popup"))
                                .label("go")
                                .show(ui);
                            read = response.disabled;
                        });
                    });
                read
            })
        };
        assert_eq!(record(&mut h), disabled, "first frame, disabled {disabled}");
        assert_eq!(
            record(&mut h),
            disabled,
            "through the cascade, disabled {disabled}"
        );
    }
}

/// A side layer raised in a hidden or collapsed scope is gone with it and shows again with it: its
/// button takes no hits, its barrier over the surface takes no press and no key from `Main`,
/// and its dialog closes no menu.
#[test]
fn a_layer_raised_from_an_unseen_scope_is_gone() {
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::layout::visibility::Visibility;
    use crate::widget_core::click_outside::ClickOutside;
    use crate::widgets::button::Button;
    use crate::widgets::modal::Modal;

    let [below, inside] = ["in-main", "in-popup"].map(WidgetId::from_hash);
    for visibility in [
        Visibility::Visible,
        Visibility::Hidden,
        Visibility::Collapsed,
    ] {
        let seen = visibility.is_visible();
        let mut h = Harness::mono(SURFACE);
        let record = |ui: &mut Ui| {
            let mut read = (false, false);
            Panel::zstack().auto_id().show(ui, |ui| {
                read.0 = Button::new().id(below).size(80.0).show(ui).clicked();
                read.1 = ui.shortcut_pressed(Key::F5);
                Panel::vstack()
                    .id(WidgetId::from_hash("owner"))
                    .visibility(visibility)
                    .show(ui, |ui| {
                        Popup::new()
                            .id(WidgetId::from_hash("popup"))
                            .click_outside(ClickOutside::Block)
                            .show(ui, |ui| {
                                Button::new().id(inside).size(40.0).show(ui);
                            });
                    });
            });
            read
        };
        h.frame_value(record);
        h.frame_value(record);
        h.click(Vec2::new(20.0, 20.0));
        let clicked = h.frame_value(record).0;
        h.key(Key::F5);
        let pressed = h.frame_value(record).1;
        let read = (clicked, pressed);
        assert_eq!(read, (!seen, !seen), "{visibility:?}: what reaches Main");
        let hits = h.ui().cascade().hit_ids().any(|id| id == inside);
        assert_eq!(hits, seen, "{visibility:?}: the button takes hits");

        // An Escape dismisses the popup a person sees, and none in a hidden or collapsed owner.
        let mut h = Harness::mono(SURFACE);
        let record = |ui: &mut Ui| {
            Panel::vstack()
                .id(WidgetId::from_hash("owner"))
                .visibility(visibility)
                .show(ui, |ui| {
                    Popup::new()
                        .id(WidgetId::from_hash("popup"))
                        .show(ui, |_| {})
                        .close
                })
                .inner
        };
        h.frame_value(record);
        h.frame_value(record);
        h.key(Key::Escape);
        let want = seen.then_some(OverlayClose::Dismissed);
        assert_eq!(h.frame_value(record), want, "{visibility:?}: Escape");

        // A dialog nobody sees closes no popup open before it.
        let mut h = Harness::mono(SURFACE);
        let record = |ui: &mut Ui, dialog: bool| {
            let closed = Popup::new()
                .id(WidgetId::from_hash("open-before"))
                .show(ui, |_| {})
                .closed();
            Panel::vstack()
                .id(WidgetId::from_hash("owner"))
                .visibility(visibility)
                .show(ui, |ui| {
                    if dialog {
                        Modal::new()
                            .id(WidgetId::from_hash("dialog"))
                            .show(ui, |_| {});
                    }
                });
            closed
        };
        h.prime(2, |ui| {
            record(ui, false);
        });
        let mut closed = false;
        h.frame(|ui| closed |= record(ui, true));
        assert_eq!(closed, seen, "{visibility:?}: the dialog closes the popup");
    }
}

/// An overlay opens on the frame a person first sees it: one its owner hid opens as the owner turns
/// visible, there alone, and a dialog that opens so closes the menu open before it.
#[test]
fn an_overlay_opens_as_its_hidden_owner_turns_visible() {
    use crate::primitives::layout::visibility::Visibility;
    use crate::widgets::modal::Modal;

    for hidden in [Visibility::Hidden, Visibility::Collapsed] {
        let mut h = Harness::mono(SURFACE);
        let mut menu_open = true;
        // Whether the dialog opened, over the passes of a frame, and whether the menu stays open.
        let mut frame = |visibility: Visibility| {
            let mut opened = false;
            h.frame(|ui| {
                if menu_open {
                    menu_open = !Popup::new()
                        .id(WidgetId::from_hash("menu"))
                        .layer(Layer::Menu)
                        .show(ui, |_| {})
                        .closed();
                }
                Panel::vstack()
                    .id(WidgetId::from_hash("owner"))
                    .visibility(visibility)
                    .show(ui, |ui| {
                        opened |= Modal::new()
                            .id(WidgetId::from_hash("dialog"))
                            .show(ui, |_| {})
                            .opened;
                    });
            });
            (opened, menu_open)
        };
        assert_eq!(frame(hidden), (false, true), "{hidden:?}: first");
        assert_eq!(frame(hidden), (false, true), "{hidden:?}: at rest");
        assert_eq!(
            frame(Visibility::Visible),
            (true, false),
            "{hidden:?}: seen"
        );
        assert_eq!(
            frame(Visibility::Visible),
            (false, false),
            "{hidden:?}: after"
        );
        assert_eq!(frame(hidden), (false, false), "{hidden:?}: hidden again");
        assert_eq!(
            frame(Visibility::Visible),
            (true, false),
            "{hidden:?}: again"
        );
    }
}

/// `Layer::Main` is no overlay: a scope there would record as ordinary content and drop its
/// placement, so both doors to a layer refuse it, and every other layer opens.
#[test]
fn main_is_refused_as_an_overlay_layer() {
    let mut h = Harness::mono(SURFACE);
    panic_probe::assert_panics_with(Layer::MAIN_IS_NO_OVERLAY, || {
        h.frame(|ui| {
            ui.layer(Layer::Main).at(Vec2::new(10.0, 10.0)).show(body);
        });
    });
    panic_probe::assert_panics_with(Layer::MAIN_IS_NO_OVERLAY, || {
        Popup::new().layer(Layer::Main)
    });
    for layer in Layer::PAINT_ORDER
        .into_iter()
        .filter(|&layer| layer != Layer::Main)
    {
        let mut h = Harness::mono(SURFACE);
        h.frame(|ui| {
            ui.layer(layer).at(Vec2::new(10.0, 10.0)).show(body);
        });
        assert_eq!(h.ui().tree(layer).roots.len(), 1, "{layer:?}");
    }
}
