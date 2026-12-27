//! The anchored body a popup test records, and the main-panel probe under it.

use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::anchor::Anchor;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::ui::Ui;
use crate::ui::overlay_close::OverlayClose;
use crate::widget_core::click_outside::ClickOutside;
use crate::widget_core::configure::Configure;
use crate::widgets::panel::Panel;
use crate::widgets::popup::Popup;

pub(super) const SURFACE: UVec2 = UVec2::new(400, 400);

pub(super) const ANCHOR: Vec2 = Vec2::new(50.0, 50.0);

pub(super) const BODY_W: f32 = 100.0;

pub(super) const BODY_H: f32 = 60.0;

/// What a scene here gives: a press on the panel under the popup, or the popup closing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Heard {
    Main,
    Closed(OverlayClose),
}

pub(super) const DISMISSED: [Heard; 1] = [Heard::Closed(OverlayClose::Dismissed)];

/// A clickable `Main` panel with a popup over it.
pub(super) fn record_body(ui: &mut Ui<Heard>, config: Option<ClickOutside>) {
    Panel::vstack()
        .id(WidgetId::from_hash("main-bg"))
        .size(SizeSpec::FILL)
        .sense(Sense::CLICK)
        .show(ui, |ui| {
            Popup::new()
                .anchor(Anchor::at_point(ANCHOR))
                .id(WidgetId::from_hash("test-popup"))
                .click_outside(config)
                .padding(4.0)
                .show(ui, |ui| {
                    Panel::vstack()
                        .id(WidgetId::from_hash("popup-content"))
                        .size((Sizing::fixed(BODY_W), Sizing::fixed(BODY_H)))
                        .show(ui, |_| {});
                })
                .response
                .on_close(ui, Heard::Closed);
        })
        .response
        .on_click(ui, |_| Heard::Main);
}

/// What `act` on a popup of `config`, open for a frame, gave.
pub(super) fn heard(
    config: impl Into<Option<ClickOutside>>,
    act: impl FnOnce(&mut Harness<Heard>),
) -> Vec<Heard> {
    let config = config.into();
    let mut h = Harness::acting(SURFACE);
    h.frame(|ui| record_body(ui, config));
    act(&mut h);
    h.frame(|ui| record_body(ui, config));
    h.take_actions()
}
