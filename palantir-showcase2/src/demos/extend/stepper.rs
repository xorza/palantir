//! [`Stepper`]: `[ − ] value [ + ]` over the app's `i32`, built from the published API as an outside
//! crate would.

use palantir::glam::Vec2;
use palantir::widget::{Behavior, Configurator, Widget, WidgetInput};
use palantir::{
    Align, Chrome, Configure, Corners, Engagement, Key, KeyFilter, LineCap, LineJoin, Response,
    RgbaF32, Sense, Shape, Sizing, Stroke, Text, UiCommands, VAlign, WidgetId, Window, fmt,
};

use crate::action::{Action, Ui};
use crate::look::tokens::M;

const BUTTON: f32 = 28.0;
/// Reserved, so the buttons hold still from one digit to three.
const VALUE_W: f32 = 34.0;
/// Room around the buttons for the focus ring, which paints inside the widget's rect.
const RING_ROOM: f32 = 3.0;
const GLYPH_INSET: f32 = 8.0;

/// What a click or a key asks of the value: a step, then into a range. Not the value it makes, so
/// two in one frame add up.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Turn {
    by: i32,
    min: i32,
    max: i32,
}

impl Turn {
    /// Move `value` into the range too, one that started outside it.
    pub(crate) fn apply(self, value: &mut i32) {
        *value = value.saturating_add(self.by).clamp(self.min, self.max);
    }
}

#[derive(Debug)]
pub(crate) struct Stepper {
    widget: Widget,
    value: i32,
    keys: StepKeys,
}

/// How the arrows, Home and End turn a stepper with the focus.
#[derive(Clone, Copy, Debug)]
struct StepKeys {
    min: i32,
    max: i32,
    step: i32,
}

impl StepKeys {
    const fn by(self, by: i32) -> Turn {
        let Self { min, max, .. } = self;
        Turn { by, min, max }
    }

    const fn to(self, end: i32) -> Turn {
        Turn {
            by: 0,
            min: end,
            max: end,
        }
    }
}

impl Behavior for StepKeys {
    type State = ();
    type Event = Turn;

    fn update(
        &mut self,
        (): &mut (),
        input: WidgetInput<'_>,
        _: &Window,
        _: &mut UiCommands,
        turns: &mut Vec<Turn>,
    ) {
        if let WidgetInput::Key(press) = input {
            turns.push(match press.key {
                Key::ArrowUp => self.by(self.step),
                Key::ArrowDown => self.by(-self.step),
                Key::Home => self.to(self.min),
                Key::End => self.to(self.max),
                _ => return,
            });
        }
    }
}

impl Stepper {
    /// `#[track_caller]`, so two `Stepper::new(...)`s on different lines get distinct ids.
    #[track_caller]
    pub(crate) fn new(value: i32) -> Self {
        Self {
            widget: Widget::hstack(),
            value,
            keys: StepKeys {
                min: i32::MIN,
                max: i32::MAX,
                step: 1,
            },
        }
        .gap(M.space.sm)
        .padding(RING_ROOM)
        .child_align(VAlign::Center)
        .focusable(true)
        .input_scope(KeyFilter::CARET)
    }

    pub(crate) fn range(mut self, lo: i32, hi: i32) -> Self {
        self.keys.min = lo;
        self.keys.max = hi.max(lo);
        self
    }

    pub(crate) fn step(mut self, s: i32) -> Self {
        self.keys.step = s.max(1);
        self
    }

    /// Record it. `map` makes the app's action of each turn.
    pub(crate) fn show(
        mut self,
        ui: &mut Ui,
        map: impl Fn(Turn) -> Action + Copy + 'static,
    ) -> Response<Turn> {
        let keys = self.keys;
        let response = self
            .widget
            .respond(ui, keys)
            .on_event(ui, move |&turn| map(turn));
        let id = response.id;
        let button = |ui: &mut Ui, name: &str, glyph: Glyph, by: i32| {
            StepButton {
                id: id.with(name),
                glyph,
            }
            .show(ui)
            .on_click(ui, move |_| map(keys.by(by)));
        };

        // Straight into the record store — no `String` is built at all.
        let label = fmt!(ui, "{}", self.value);

        // No fill of its own: the corners serve the framework's focus ring.
        let chrome = Chrome::rounded(
            RgbaF32::TRANSPARENT,
            Corners::all(M.radius.card + RING_ROOM),
        );
        self.widget.record(ui, Some(&chrome), |ui| {
            button(ui, "minus", Glyph::Minus, -keys.step);
            Text::new(label)
                .id(id.with("value"))
                .text_align(Align::CENTER)
                .min_size((VALUE_W, 0.0))
                .show(ui);
            button(ui, "plus", Glyph::Plus, keys.step);
        });
        response
    }
}

/// One method earns the whole chained-setter vocabulary for the builder.
impl Configure for Stepper {
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}

#[derive(Clone, Copy, Debug)]
enum Glyph {
    Minus,
    Plus,
}

#[derive(Debug)]
struct StepButton {
    id: WidgetId,
    glyph: Glyph,
}

impl StepButton {
    fn show(self, ui: &mut Ui) -> Response {
        let Self { id, glyph } = self;
        let response = ui.response_for(id);
        // The theme's button looks, so the stepper follows a scheme switch as palantir's own
        // widgets do; only the corners are the stepper's.
        let look = ui
            .theme()
            .button
            .unselected
            .pick(&response, Engagement::Pressed);
        let chrome = Chrome {
            corners: Corners::all(M.radius.card),
            ..look.chrome.clone()
        };
        let ink = ui.theme().text.color;
        let widget = Widget::leaf()
            .id(id)
            .size((Sizing::fixed(BUTTON), Sizing::fixed(BUTTON)))
            .sense(Sense::CLICK);
        widget.record(ui, Some(&chrome), |ui| {
            let mid = BUTTON / 2.0;
            let far = BUTTON - GLYPH_INSET;
            paint_bar(ui, ink, &[Vec2::new(GLYPH_INSET, mid), Vec2::new(far, mid)]);
            if matches!(glyph, Glyph::Plus) {
                paint_bar(ui, ink, &[Vec2::new(mid, GLYPH_INSET), Vec2::new(mid, far)]);
            }
        });
        response
    }
}

fn paint_bar(ui: &mut Ui, ink: RgbaF32, points: &[Vec2]) {
    ui.add_shape(
        Shape::polyline(points),
        Stroke::new(ink, 2.0)
            .with_cap(LineCap::Round)
            .with_join(LineJoin::Round),
    );
}

#[cfg(test)]
mod tests {
    use crate::demos::extend::stepper::StepKeys;

    /// A step lands in the range from inside it, past either end and from a value outside it, by
    /// 5 in 0..=100; Home and End give the ends.
    #[test]
    fn a_step_stays_in_the_range() {
        let keys = StepKeys {
            min: 0,
            max: 100,
            step: 5,
        };
        for (from, turn, to) in [
            (50, keys.by(5), 55),
            (50, keys.by(-5), 45),
            (98, keys.by(5), 100),
            (3, keys.by(-5), 0),
            (500, keys.by(-5), 100),
            (-500, keys.by(5), 0),
            (50, keys.to(0), 0),
            (50, keys.to(100), 100),
        ] {
            let mut value = from;
            turn.apply(&mut value);
            assert_eq!(value, to, "{from} by {turn:?}");
        }
    }
}
