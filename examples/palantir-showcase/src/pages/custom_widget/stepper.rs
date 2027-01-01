//! [`Stepper`]: `[ − ] value [ + ]`, written over palantir's public API alone.

use std::ops::RangeInclusive;

use palantir::glam::Vec2;
use palantir::widget::{AxisKeys, Leaf, On, Recorder, Travel, Widget, WidgetInput};
use palantir::{
    Align, Chrome, Configure, Corners, Engagement, LineCap, LineJoin, PointerButton, Response,
    RgbaF32, Sense, Shape, Stack, Stroke, Text, VAlign, WidgetId, WidgetsTheme, fmt,
};

/// How many steps Page Up and Page Down move.
const PAGE: i32 = 10;
const BUTTON: f32 = 32.0;
const RADIUS: f32 = 9.0;
/// Reserved, so the buttons hold still from one digit to three.
const VALUE_W: f32 = 40.0;
/// Room around the buttons for the focus ring, which paints inside the widget's rect.
const RING_ROOM: f32 = 3.0;
const GLYPH_INSET: f32 = 10.0;

/// What a click or a key asks of the value: a step, then into a range. Not the value it makes, so
/// two in one frame add up.
#[derive(Clone, Copy, Debug)]
pub struct Turn {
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

/// How the keys turn a stepper with the focus.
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

    const fn turn(self, travel: Travel) -> Turn {
        match travel {
            Travel::Steps(steps) => self.by(self.step.saturating_mul(steps)),
            Travel::Pages(pages) => self.by(self.step.saturating_mul(PAGE * pages)),
            Travel::Start => self.to(self.min),
            Travel::End => self.to(self.max),
        }
    }
}

impl Stepper {
    /// `#[track_caller]`, so two `Stepper::new(...)`s on different lines get distinct ids.
    #[track_caller]
    pub(crate) fn new(value: i32, range: RangeInclusive<i32>) -> Self {
        let (min, max) = range.into_inner();
        Self {
            widget: Widget::new(),
            value,
            keys: StepKeys {
                min,
                max: max.max(min),
                step: 1,
            },
        }
        .padding(RING_ROOM)
        .focusable(true)
        .input_scope(AxisKeys::SPIN_BUTTON.scope())
    }

    pub(crate) fn step(mut self, s: i32) -> Self {
        self.keys.step = s.max(1);
        self
    }

    pub(crate) fn show(mut self, ui: &mut Recorder) -> Response<Turn> {
        let keys = self.keys;
        let stepper = self
            .widget
            .respond(ui, keys, |keys, (): &mut (), input, ctx| {
                if let WidgetInput::Key(&press) = input {
                    let travel = AxisKeys::SPIN_BUTTON.travel(press);
                    ctx.events.extend(travel.map(|travel| keys.turn(travel)));
                }
            });
        let id = stepper.id;
        let button = |ui: &mut Recorder, name: &str, glyph: Glyph, by: i32| {
            let button = StepButton {
                id: id.with(name),
                glyph,
            }
            .show(ui);
            let turn = keys.by(by);
            stepper.handle(
                ui,
                On::Input(button.id),
                turn,
                |turn, (): &mut (), input, ctx| {
                    if let WidgetInput::Click(PointerButton::Left, _) = input {
                        ctx.events.push(*turn);
                    }
                },
            );
        };

        // Straight into the record store — no `String` is built at all.
        let label = fmt!(ui, "{}", self.value);

        // No fill of its own: the corners serve the framework's focus ring.
        let chrome = Chrome::rounded(RgbaF32::TRANSPARENT, RADIUS + RING_ROOM);
        let row = Stack::row().child_align(VAlign::Center).gap(8.0);
        self.widget.record(ui, Some(&chrome), row, |ui| {
            button(ui, "minus", Glyph::Minus, -keys.step);
            Text::new(label)
                .id(id.with("value"))
                .text_align(Align::CENTER)
                .min_width(VALUE_W)
                .show(ui);
            button(ui, "plus", Glyph::Plus, keys.step);
        });
        stepper
    }
}

/// One method earns the whole chained-setter vocabulary for the builder.
impl Configure for Stepper {
    fn configure(&mut self) -> &mut Widget {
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
    fn show(self, ui: &mut Recorder) -> Response {
        let Self { id, glyph } = self;
        let response = ui.response_for(id);
        // The theme's button looks, so the stepper follows a scheme switch as palantir's own
        // widgets do; only the corners are the stepper's.
        let theme = ui.theme_part::<WidgetsTheme>();
        let look = theme.button.unselected.pick(&response, Engagement::Pressed);
        let chrome = Chrome {
            corners: Corners::all(RADIUS),
            ..look.chrome.clone()
        };
        let ink = ui.theme().text.color;
        let widget = Widget::new().id(id).size(BUTTON).sense(Sense::CLICK);
        widget.record(ui, Some(&chrome), Leaf, |ui| {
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

fn paint_bar(ui: &mut Recorder, ink: RgbaF32, points: &[Vec2]) {
    ui.add_shape(
        Shape::polyline(points),
        Stroke::new(ink, 2.0)
            .with_cap(LineCap::Round)
            .with_join(LineJoin::Round),
    );
}

#[cfg(test)]
mod tests {
    use palantir::glam::{UVec2, Vec2};
    use palantir::{Configure, DrawnPaint, DrawnPath, Harness, Rect, TextShaper, WidgetId};

    use crate::pages::custom_widget::stepper::{StepKeys, Stepper};

    /// At the window's origin, past 3 px of room for the ring: a button of 32 with a bar 12 long
    /// at its middle, 8 px of gap, the number at the middle of its 40, 8 more, and a button with
    /// two bars. "42" of size 14 is 2 × 7 wide, so it starts 13 into the 40.
    #[test]
    fn a_stepper_draws_its_number_between_its_buttons() {
        let id = WidgetId::from_hash("stepper");
        let mut h = Harness::builder(UVec2::new(200, 60))
            .shaper(TextShaper::mono())
            .build();
        h.frame(|ui| {
            Stepper::new(42, 0..=100).id(id).show(ui);
        });

        let bars = |name: &str| -> Vec<Vec<Vec2>> {
            let drawn = h.drawn(id.with(name));
            let points = drawn.iter().filter_map(|drawn| match &drawn.paint {
                DrawnPaint::Stroke {
                    path: DrawnPath::Points(points),
                    ..
                } => Some(points.clone()),
                _ => None,
            });
            points.collect()
        };
        let bar = |from, to| vec![Vec2::from(from), Vec2::from(to)];
        assert_eq!(bars("minus"), [bar((13.0, 19.0), (25.0, 19.0))]);
        assert_eq!(
            bars("plus"),
            [
                bar((101.0, 19.0), (113.0, 19.0)),
                bar((107.0, 13.0), (107.0, 25.0)),
            ]
        );

        let value = h.drawn(id.with("value"));
        let [drawn] = value.as_slice() else {
            panic!("one run: {value:?}");
        };
        let DrawnPaint::Text { text, font, .. } = &drawn.paint else {
            panic!("the number is text: {drawn:?}");
        };
        assert_eq!(text, "42");
        assert_eq!(font.font_size, 14.0);
        assert_eq!(drawn.rect, Rect::new(56.0, 10.5, 14.0, 17.0));
    }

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
