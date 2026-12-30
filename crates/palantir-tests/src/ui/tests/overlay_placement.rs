//! Anchored side-layer placement through the published surface, as an outside widget would use it.

use glam::{UVec2, Vec2};

use crate::internals::oracle::Oracle;
use palantir_core::internals::Ui;
use palantir_core::suite_internals::{layer, panic_probe};
use palantir_core::{Anchor, Configure, Layer, OverlayClose, Recording, Rect, SizeSpec, WidgetId};
use palantir_host::Harness;
use palantir_widgets::{Block, Panel, Popup};

const SURFACE: UVec2 = UVec2::new(400, 300);
const BODY_W: f32 = 120.0;
const BODY_H: f32 = 100.0;

fn body(ui: &mut Ui) {
    Panel::vstack()
        .id(WidgetId::from_hash("overlay-body"))
        .size((BODY_W, BODY_H))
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
    use palantir_widgets::Button;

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
    use palantir_core::{ClickOutside, Key, Visibility};
    use palantir_widgets::{Button, Modal};

    let [below, inside] = ["in-main", "in-popup"].map(WidgetId::from_hash);
    for visibility in [
        Visibility::Visible,
        Visibility::Hidden,
        Visibility::Collapsed,
    ] {
        let seen = visibility.is_visible();
        let mut h = Harness::acting(SURFACE);
        let record = |ui: &mut palantir_core::Ui<&'static str>| {
            Panel::zstack().auto_id().show(ui, |ui| {
                Button::new()
                    .id(below)
                    .size(80.0)
                    .show(ui)
                    .on_click(ui, |_| "click");
                ui.on_shortcut(Key::F5, |_| "key");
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
        };
        h.prime(2, record);
        h.click(Vec2::new(20.0, 20.0));
        h.frame(record);
        h.key(Key::F5);
        h.frame(record);
        let reached: &[&str] = if seen { &[] } else { &["click", "key"] };
        assert_eq!(
            h.take_actions(),
            reached,
            "{visibility:?}: what reaches Main"
        );
        let hits = h.ui().cascade().hit_ids().any(|id| id == inside);
        assert_eq!(hits, seen, "{visibility:?}: the button takes hits");

        // An Escape dismisses the popup a person sees, and none in a hidden or collapsed owner.
        let mut h = Harness::acting(SURFACE);
        let record = |ui: &mut palantir_core::Ui<OverlayClose>| {
            Panel::vstack()
                .id(WidgetId::from_hash("owner"))
                .visibility(visibility)
                .show(ui, |ui| {
                    Popup::new()
                        .id(WidgetId::from_hash("popup"))
                        .show(ui, |_| {})
                        .response
                        .on_close(ui, |how| how);
                });
        };
        h.prime(2, record);
        h.key(Key::Escape);
        h.frame(record);
        let want = seen.then_some(OverlayClose::Dismissed);
        let got = h.take_actions();
        assert_eq!(got, Vec::from_iter(want), "{visibility:?}: Escape");

        // A dialog nobody sees closes no popup open before it.
        let mut h = Harness::acting(SURFACE);
        let record = |ui: &mut palantir_core::Ui<OverlayClose>, dialog: bool| {
            Popup::new()
                .id(WidgetId::from_hash("open-before"))
                .show(ui, |_| {})
                .response
                .on_close(ui, |how| how);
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
        };
        h.prime(2, |ui| record(ui, false));
        h.prime(2, |ui| record(ui, true));
        let got = h.take_actions();
        assert_eq!(got, Vec::from_iter(want), "{visibility:?}: the dialog");
    }
}

/// An overlay opens on the frame a person first sees it: one its owner hid opens as the owner turns
/// visible, there alone, and a dialog that opens so closes the menu open before it.
#[test]
fn an_overlay_opens_as_its_hidden_owner_turns_visible() {
    use palantir_core::Visibility;
    use palantir_widgets::Modal;

    for hidden in [Visibility::Hidden, Visibility::Collapsed] {
        let mut h = Harness::acting(SURFACE);
        // Whether the dialog closed the menu, which the app shows on.
        let mut frame = |visibility: Visibility| {
            h.prime(2, |ui| {
                Popup::new()
                    .id(WidgetId::from_hash("menu"))
                    .on_layer(Layer::Menu)
                    .show(ui, |_| {})
                    .response
                    .on_close(ui, |how| how);
                Panel::vstack()
                    .id(WidgetId::from_hash("owner"))
                    .visibility(visibility)
                    .show(ui, |ui| {
                        Modal::new()
                            .id(WidgetId::from_hash("dialog"))
                            .show(ui, |_| {});
                    });
            });
            h.take_actions()
        };
        let closed = [OverlayClose::Dismissed];
        assert_eq!(frame(hidden), [], "{hidden:?}: first");
        assert_eq!(frame(hidden), [], "{hidden:?}: at rest");
        assert_eq!(frame(Visibility::Visible), closed, "{hidden:?}: seen");
        assert_eq!(frame(Visibility::Visible), [], "{hidden:?}: after");
        assert_eq!(frame(hidden), [], "{hidden:?}: hidden again");
        assert_eq!(frame(Visibility::Visible), closed, "{hidden:?}: again");
    }
}

/// `Layer::Main` is no overlay: a scope there would record as ordinary content and drop its
/// placement, so both doors to a layer refuse it, and every other layer opens.
#[test]
fn main_is_refused_as_an_overlay_layer() {
    let mut h = Harness::mono(SURFACE);
    panic_probe::assert_panics_with(layer::MAIN_IS_NO_OVERLAY, || {
        h.frame(|ui| {
            ui.layer(Layer::Main).at(Vec2::new(10.0, 10.0)).show(body);
        });
    });
    panic_probe::assert_panics_with(layer::MAIN_IS_NO_OVERLAY, || {
        Popup::new().on_layer(Layer::Main)
    });
    for layer in layer::PAINT_ORDER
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

/// A run where only an overlay moves restores the measure of the rest, content floors included: a
/// pane over a wrap stack of 40 px blocks can shrink to one block, wherever the popup is. Its size
/// is capped, so its offer is the same at each place.
#[test]
fn a_moved_overlay_keeps_the_content_floors_of_the_rest() {
    let pane = WidgetId::from_hash("pane");
    let mut h = Harness::mono(SURFACE);
    let mut oracle = Oracle::default();
    for x in [10.0, 10.0, 40.0, 40.0, 70.0] {
        let report = h.frame_recorded(|ui: &mut Ui| {
            Panel::vstack()
                .auto_id()
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    Panel::zstack()
                        .id(pane)
                        .size(SizeSpec::FILL)
                        .show(ui, |ui| {
                            Panel::wrap_hstack().auto_id().show(ui, |ui| {
                                for idx in 0..6 {
                                    Block::new().id_salt(idx).size((40.0, 20.0)).show(ui);
                                }
                            });
                        });
                });
            ui.layer(Layer::Popup)
                .at(Vec2::new(x, 10.0))
                .max_size((150.0, 120.0))
                .show(body);
        });
        oracle.check_frame(&h, &report, &format!("popup at {x}"));
        let floor = h.ui().content_floor(pane).expect("the pane is laid out");
        assert_eq!(floor.w, 40.0, "popup at {x}");
    }
}
