//! The one button a harness test drives, and the positions on and off it.

use crate::host::harness::*;
use palantir_core::suite_internals::{Heard, listen};
use palantir_core::{Configure, Response, Sense};
use palantir_widgets::{Button, Panel};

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
            .size((100.0, 40.0))
            .sense(Sense::CLICK | Sense::DRAG)
            .show(ui);
        rows(button, ui);
    });
}

pub(super) const INSIDE: Vec2 = Vec2::new(50.0, 20.0);

pub(super) const OUTSIDE: Vec2 = Vec2::new(150.0, 100.0);
