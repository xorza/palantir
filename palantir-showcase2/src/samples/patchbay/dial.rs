//! [`Dial`]: a knob to turn, a widget of the sample's own made with palantir's published API.

use std::f32::consts::PI;

use palantir::glam::Vec2;
use palantir::widget::{Behavior, Configurator, Widget, WidgetInput};
use palantir::{
    Chrome, Configure, Corners, DragPhase, Key, KeyFilter, LineCap, PointerButton, Rect, Response,
    Sense, Shape, Size, Stroke, UiCommands, Window,
};

use crate::action::Ui;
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
pub(super) struct Dial {
    widget: Widget,
    value: f32,
    size: f32,
}

impl Dial {
    #[track_caller]
    pub(super) fn new(value: f32, size: f32) -> Self {
        Self {
            widget: Widget::leaf(),
            value,
            size,
        }
        .size(size)
        .sense(Sense::DRAG)
        .focusable(true)
        .input_scope(KeyFilter::CARET)
    }

    /// Record it; its response makes the value it is turned to.
    pub(super) fn show(self, ui: &mut Ui, k: Kit) -> Response<f32> {
        let mut dial = self.widget;
        let response = dial.respond(ui, Turn { value: self.value });
        let share = self.value;
        let round = Chrome::rounded(k.t.raised, Corners::all(0.5 * self.size));
        dial.record(ui, Some(&round), |ui| {
            let width = 0.1 * self.size;
            let side = self.size - 2.0 * width;
            let arc = Rect::from_center_size(Vec2::splat(0.5 * self.size), Size::new(side, side));
            let ring = |ink| Stroke::new(ink, width).with_cap(LineCap::Round);
            ui.add_shape(Shape::arc(FROM, SWEEP).at(arc), ring(k.t.border));
            ui.add_shape(Shape::arc(FROM, share * SWEEP).at(arc), ring(k.t.ink));
        });
        response
    }
}

/// How a dial at `value` answers.
#[derive(Debug)]
struct Turn {
    value: f32,
}

/// The value the drag began at, which its whole travel turns from.
#[derive(Clone, Copy, Debug, Default)]
struct Held {
    value: f32,
}

impl Behavior for Turn {
    type State = Held;
    type Event = f32;

    fn update(
        &mut self,
        held: &mut Held,
        input: WidgetInput<'_>,
        _: &Window,
        _: &mut UiCommands,
        turned: &mut Vec<f32>,
    ) {
        let to = match input {
            WidgetInput::Drag(PointerButton::Left, drag) => {
                if drag.phase == DragPhase::Started {
                    held.value = self.value;
                }
                held.value - drag.travel.y / TRAVEL
            }
            WidgetInput::Key(press) if press.key == Key::ArrowUp => self.value + STEP,
            WidgetInput::Key(press) if press.key == Key::ArrowDown => self.value - STEP,
            _ => return,
        };
        self.value = to.clamp(0.0, 1.0);
        turned.push(self.value);
    }
}

impl Configure for Dial {
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}
