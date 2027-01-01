//! The layer each overlay records in.

use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use std::time::Duration;

use glam::Vec2;

use crate::widgets::block::Block;
use crate::widgets::button::Button;
use crate::widgets::menu::Menu;
use crate::widgets::modal::Modal;
use crate::widgets::popup::Popup;
use crate::widgets::popup::tests::support::SURFACE;
use crate::widgets::tooltip::Tooltip;
use palantir_core::{Anchor, Configure, Layer, Recording as _, Sense, WidgetId};

const TRIGGER: WidgetId = WidgetId::named("trigger");
const BODY: WidgetId = WidgetId::named("body");
const PLAIN: WidgetId = WidgetId::named("plain");

fn body(ui: &mut Ui) {
    Block::new()
        .id(BODY)
        .size(40.0)
        .sense(Sense::CLICK)
        .show(ui);
}

fn popup(ui: &mut Ui) {
    let popup = Popup::new()
        .auto_id()
        .anchor(Anchor::at_point(Vec2::splat(150.0)));
    popup.show(ui, body);
}

fn modal(ui: &mut Ui) {
    Modal::new().auto_id().show(ui, body);
}

fn menu(ui: &mut Ui) {
    Menu::for_id(TRIGGER).show(ui, body);
}

fn tooltip(ui: &mut Ui) {
    let trigger = Button::new("tip").id(TRIGGER).show(ui);
    let tooltip = Tooltip::on(&trigger, "a tip").id(BODY).sense(Sense::CLICK);
    tooltip.delay(Duration::ZERO).show(ui);
}

type Overlay = fn(&mut Ui);

/// Each overlay records in the layer that [`Layer`] names for it, neither above nor below: with a
/// plain layer of the same name over the same spot, the one recorded last is on top, both ways
/// round.
#[test]
fn each_overlay_records_in_its_own_layer() {
    let overlays: [(&str, Layer, Overlay); 4] = [
        ("popup", Layer::Popup, popup),
        ("modal", Layer::Modal, modal),
        ("menu", Layer::Menu, menu),
        ("tooltip", Layer::Tooltip, tooltip),
    ];
    for (label, layer, overlay) in overlays {
        let mut h = harness_kit::mono(SURFACE);
        h.hover(Vec2::splat(5.0));
        h.command(|commands| Menu::open_at(commands, TRIGGER, Vec2::splat(150.0)));
        h.prime(2, overlay);
        let at = h.center(BODY);
        let plain = |ui: &mut Ui| {
            ui.layer(layer).at(at - Vec2::splat(20.0)).show(|ui| {
                Block::new()
                    .id(PLAIN)
                    .size(40.0)
                    .sense(Sense::CLICK)
                    .show(ui);
            });
        };
        h.frame(|ui| {
            overlay(ui);
            plain(ui);
        });
        assert_eq!(h.hit_at(at), Some(PLAIN), "{label} first");
        h.frame(|ui| {
            plain(ui);
            overlay(ui);
        });
        assert_eq!(h.hit_at(at), Some(BODY), "{label} last");
    }
}
