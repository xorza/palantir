//! [`Stepper`]: `[ − ] value [ + ]` over the app's `i32`, built from the published API as an outside
//! crate would.

use palantir::glam::Vec2;
use palantir::widget::{Configurator, Widget};
use palantir::{
    Align, Chrome, Configure, Corners, Engagement, Key, LineCap, LineJoin, Response, RgbaF32,
    Sense, Shape, Sizing, Stroke, Text, Ui, VAlign, fmt,
};

use crate::look::tokens::M;

const BUTTON: f32 = 28.0;
/// Reserved, so the buttons hold still from one digit to three.
const VALUE_W: f32 = 34.0;
/// Room around the buttons for the focus ring, which paints inside the widget's rect.
const RING_ROOM: f32 = 3.0;
const GLYPH_INSET: f32 = 8.0;

#[derive(Debug)]
pub(crate) struct Stepper<'a> {
    widget: Widget,
    value: &'a mut i32,
    min: i32,
    max: i32,
    step: i32,
}

impl<'a> Stepper<'a> {
    /// `#[track_caller]`, so two `Stepper::new(...)`s on different lines get distinct ids.
    #[track_caller]
    pub(crate) fn new(value: &'a mut i32) -> Self {
        Self {
            widget: Widget::hstack(),
            value,
            min: i32::MIN,
            max: i32::MAX,
            step: 1,
        }
        .gap(M.space.sm)
        .padding(RING_ROOM)
        .child_align(VAlign::Center)
        .focusable(true)
    }

    pub(crate) fn range(mut self, lo: i32, hi: i32) -> Self {
        self.min = lo;
        self.max = hi.max(lo);
        self
    }

    pub(crate) fn step(mut self, s: i32) -> Self {
        self.step = s.max(1);
        self
    }

    pub(crate) fn show(self, ui: &mut Ui) -> Response {
        // Clicks apply before recording, so the new value paints this frame.
        let mut widget = self.widget;
        let id = widget.resolve(ui);
        let minus_id = id.with("minus");
        let plus_id = id.with("plus");
        let minus = ui.response_for(minus_id);
        let plus = ui.response_for(plus_id);
        if minus.clicked() {
            *self.value = self
                .value
                .saturating_sub(self.step)
                .clamp(self.min, self.max);
        }
        if plus.clicked() {
            *self.value = self
                .value
                .saturating_add(self.step)
                .clamp(self.min, self.max);
        }
        if ui.is_focus_within(id) {
            // Sampled, not short-circuited: each read also subscribes its chord.
            let up = widget.shortcut_pressed(ui, Key::ArrowUp);
            let down = widget.shortcut_pressed(ui, Key::ArrowDown);
            let home = widget.shortcut_pressed(ui, Key::Home);
            let end = widget.shortcut_pressed(ui, Key::End);
            if up {
                *self.value = self
                    .value
                    .saturating_add(self.step)
                    .clamp(self.min, self.max);
            }
            if down {
                *self.value = self
                    .value
                    .saturating_sub(self.step)
                    .clamp(self.min, self.max);
            }
            if home {
                *self.value = self.min;
            }
            if end {
                *self.value = self.max;
            }
        }

        // Straight into the record store — no `String` is built at all.
        let label = fmt!(ui, "{}", self.value);

        // No fill of its own: the corners serve the framework's focus ring.
        let chrome = Chrome::rounded(
            RgbaF32::TRANSPARENT,
            Corners::all(M.radius.card + RING_ROOM),
        );
        widget
            .show(ui, Some(&chrome), |ui| {
                StepButton {
                    response: minus,
                    glyph: Glyph::Minus,
                }
                .show(ui);
                Text::new(label)
                    .id(id.with("value"))
                    .text_align(Align::CENTER)
                    .min_size((VALUE_W, 0.0))
                    .show(ui);
                StepButton {
                    response: plus,
                    glyph: Glyph::Plus,
                }
                .show(ui);
            })
            .response
    }
}

/// One method earns the whole chained-setter vocabulary for the builder.
impl Configure for Stepper<'_> {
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
    response: Response,
    glyph: Glyph,
}

impl StepButton {
    fn show(self, ui: &mut Ui) {
        let Self { response, glyph } = self;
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
            .id(response.id)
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
