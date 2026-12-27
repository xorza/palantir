//! The one button a harness test drives, and the positions on and off it.

use crate::host::harness::*;
use crate::input::test_internals::{Heard, listen};
use crate::primitives::input::interaction::response::Response;
use crate::primitives::layout::sizing::Sizing;
use crate::widget_core::configure::Configure;
use crate::widgets::button::Button;
use crate::widgets::panel::Panel;

pub(super) const SURFACE: UVec2 = UVec2::new(200, 120);

pub(super) fn target() -> WidgetId {
    WidgetId::from_hash("harness-target")
}

/// A 100×40 button that drags as well, at the surface origin, so a press at (50, 20) lands
/// inside it and (150, 100) does not.
pub(super) fn button<A: 'static>(ui: &mut Ui<A>) {
    place(ui, |_, _| {});
}

/// [`button`] with a row for each edge of the pointer.
pub(super) fn heard(ui: &mut Ui<Heard>) {
    place(ui, |button, ui| _ = listen(button, ui));
}

fn place<A: 'static>(ui: &mut Ui<A>, rows: impl FnOnce(Response, &mut Ui<A>)) {
    Panel::hstack().auto_id().show(ui, |ui| {
        let button = Button::new()
            .id(target())
            .label("x")
            .size((Sizing::fixed(100.0), Sizing::fixed(40.0)))
            .sense(Sense::CLICK | Sense::DRAG)
            .show(ui);
        rows(button, ui);
    });
}

pub(super) const INSIDE: Vec2 = Vec2::new(50.0, 20.0);

pub(super) const OUTSIDE: Vec2 = Vec2::new(150.0, 100.0);
