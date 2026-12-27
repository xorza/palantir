//! [`Dial`]: a knob to turn, a widget of the sample's own made with palantir's published API.

use palantir::Recording;
use std::f32::consts::PI;

use crate::action::Ui;
use palantir::glam::Vec2;
use palantir::widget::{Configurator, Widget};
use palantir::{Chrome, Configure, Corners, Key, LineCap, Rect, Sense, Shape, Size, Stroke};

use crate::look::kit::Kit;

/// The arc it turns through, open at its foot.
const SWEEP: f32 = 1.5 * PI;
const FROM: f32 = 0.75 * PI;
/// Pixels of a drag from one end to the other.
const TRAVEL: f32 = 160.0;
/// What an arrow key turns it by.
const STEP: f32 = 0.05;

/// A value of 0 to 1, turned by a drag up and down or by the arrow keys.
#[derive(Debug)]
#[must_use]
pub(super) struct Dial<'a> {
    widget: Widget,
    value: &'a mut f32,
    size: f32,
}

impl<'a> Dial<'a> {
    #[track_caller]
    pub(super) fn new(value: &'a mut f32, size: f32) -> Self {
        Self {
            widget: Widget::leaf(),
            value,
            size,
        }
        .size(size)
        .sense(Sense::DRAG)
        .focusable(true)
    }

    pub(super) fn show(self, ui: &mut Ui, k: Kit) {
        let mut dial = self.widget;
        let id = dial.resolve(ui);
        // The value the press found, which a drag's whole travel turns from.
        let drag = dial.response(ui).left.drag;
        let held = ui.with_state::<Held, _>(id, |_, held| {
            if drag.started() {
                held.value = *self.value;
            }
            held.value
        });
        if let Some(delta) = drag.delta() {
            *self.value = held - delta.y / TRAVEL;
        }
        if ui.is_focus_within(id) {
            let up = dial.shortcut_pressed(ui, Key::ArrowUp);
            let down = dial.shortcut_pressed(ui, Key::ArrowDown);
            *self.value += STEP * (f32::from(up) - f32::from(down));
        }
        *self.value = self.value.clamp(0.0, 1.0);
        let share = *self.value;
        let round = Chrome::rounded(k.t.raised, Corners::all(0.5 * self.size));
        dial.record(ui, Some(&round), |ui| {
            let width = 0.1 * self.size;
            let side = self.size - 2.0 * width;
            let arc = Rect::from_center_size(Vec2::splat(0.5 * self.size), Size::new(side, side));
            let ring = |ink| Stroke::new(ink, width).with_cap(LineCap::Round);
            ui.add_shape(Shape::arc(FROM, SWEEP).at(arc), ring(k.t.border));
            ui.add_shape(Shape::arc(FROM, share * SWEEP).at(arc), ring(k.t.ink));
        });
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Held {
    value: f32,
}

impl Configure for Dial<'_> {
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}
