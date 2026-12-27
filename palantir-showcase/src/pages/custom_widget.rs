//! Authoring a widget from the published API only: `Stepper` (`[ − ] value [ + ]` over a
//! caller-owned `&mut i32`) is built as an outside crate would be.
//!
//! The showcase names only what `palantir` exports; its tests turn on `internals`, so the listing
//! beside the demo is what shows it reaches no further.

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::scaffold;
use crate::scaffold::api;
use crate::scaffold::kit::Kit;
use crate::scaffold::section::Section;
use crate::scaffold::tokens::M;
use crate::scaffold::{Col, RADIUS, ROW_GAP};
use palantir::glam::Vec2;
use palantir::widget::Recorder;
use palantir::widget::{Configurator, Widget};
use palantir::{
    AddedShape, Align, Chrome, Configure, Corners, DragValue, Engagement, Grid, Key, LineCap,
    LineJoin, Panel, PolylineShape, Response, RgbaF32, Sense, Shape, SizeSpec, Sizing, Stroke,
    Text, Track, VAlign, WidgetId, Window, fmt,
};

const BUTTON: f32 = 28.0;
/// Reserved, so the buttons hold still from one digit to three.
const VALUE_W: f32 = 34.0;
/// Fixed, so every stepper on the page starts at one x.
const LABEL_W: f32 = 62.0;
/// Room around the buttons for the focus ring, which paints inside the widget's rect.
const RING_ROOM: f32 = 3.0;
const GLYPH_INSET: f32 = 8.0;

#[derive(Debug)]
struct State {
    volume: i32,
    count: i32,
    lo: i64,
    hi: i64,
    step: i64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            volume: 50,
            count: 0,
            lo: 0,
            hi: 100,
            step: 5,
        }
    }
}

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &mut AppState) {
    app.with_page::<State, _>(|_, s| page(ui, k, s));
}

fn page(ui: &mut Ui, k: Kit, s: &mut State) {
    scaffold::cols(ui, |ui, col| match col {
        Col::Left => demo(ui, k, s),
        Col::Right => surface(ui, k),
    });
}

fn demo(ui: &mut Ui, k: Kit, s: &mut State) {
    Section::new("Stepper")
        .apis(&[
            api!(Widget::hstack),
            api!(Widget::shortcut_pressed as fn(&mut Widget, &mut Recorder, Key) -> bool),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Two instances over separate values. Click a sign, or Tab to a stepper and \
                 use ↑ ↓ Home End.",
            );
            scaffold::well(ui, k, |ui| {
                labeled(ui, k, "volume", |ui| {
                    Stepper::new(&mut s.volume)
                        .range(s.lo as i32, s.hi as i32)
                        .step(s.step as i32)
                        .show(ui);
                });
                labeled(ui, k, "count", |ui| {
                    Stepper::new(&mut s.count).range(-10, 10).show(ui);
                });
            });
        });

    Section::new("The call site").show(ui, k, |ui| {
        scaffold::note(
            ui,
            k,
            "The volume stepper's range and step: drag a value, and the stepper and the call \
             site below follow it.",
        );
        scaffold::row(ui, |ui| {
            type Knob = fn(&mut State) -> &mut i64;
            let knobs: [(_, _, _, Knob); 3] = [
                ("from", s.lo, -100.0..=0.0, |s| &mut s.lo),
                ("to", s.hi, 1.0..=200.0, |s| &mut s.hi),
                ("step", s.step, 1.0..=25.0, |s| &mut s.step),
            ];
            for (label, value, range, knob) in knobs {
                Text::new(label).style(&k.t.caption()).show(ui);
                DragValue::new(value)
                    .id_salt(label)
                    .range(range)
                    .size((Sizing::fixed(64.0), Sizing::HUG))
                    .show(ui)
                    .on_change(ui, move |v| Action::set(knob, v));
            }
        });
        scaffold::well(ui, k, |ui| {
            let range = fmt!(ui, "    .range({}, {})", s.lo, s.hi);
            let step = fmt!(ui, "    .step({})", s.step);
            let lines = [
                ui.intern("Stepper::new(&mut volume)"),
                range,
                step,
                ui.intern("    .show(ui);"),
            ];
            for (i, line) in lines.into_iter().enumerate() {
                Text::new(line)
                    .id_salt(i)
                    .style(&k.t.mono(k.t.ink))
                    .show(ui);
            }
        });
    });
}

type Body = fn(&mut Ui);

/// What an outside crate needs to write the same widget, each name checked by [`api!`].
fn surface(ui: &mut Ui, k: Kit) {
    let surface = [
        (api!(type Widget), "what it records, built and configured"),
        (api!(type Configure), "every shared setter, from one method"),
        (
            api!(Widget::resolve),
            "the stable id, resolved once and kept",
        ),
        (
            api!(Widget::record as fn(Widget, &mut Ui, Option<&Chrome>, Body)),
            "open the node, run the body, close it",
        ),
        (
            api!(Recorder::response_for),
            "last frame's hover, press and click",
        ),
        (
            api!(
                Recorder::add_shape
                    as for<'u> fn(
                        &'u mut Recorder,
                        PolylineShape<'static>,
                        Stroke,
                    ) -> Option<AddedShape<'u>>
            ),
            "paint custom geometry — the ± glyphs",
        ),
        (
            api!(Configure::focusable as fn(Stepper<'static>, bool) -> Stepper<'static>),
            "a Tab stop, with the framework's ring",
        ),
        (
            api!(Widget::shortcut_pressed as fn(&mut Widget, &mut Recorder, Key) -> bool),
            "↑ ↓ Home End, read as the widget",
        ),
        (
            api!(WidgetId::with as fn(WidgetId, &'static str) -> WidgetId),
            "key child nodes off the parent id",
        ),
        (api!(Window::theme), "the live theme its buttons wear"),
        (api!(type Response), "the value a caller chains on"),
    ];
    Section::new("The authoring surface it uses").show(ui, k, |ui| {
        scaffold::well(ui, k, |ui| {
            Grid::new()
                .cols([Track::HUG, Track::FILL])
                .rows(surface.map(|_| Track::HUG))
                .gap(ROW_GAP)
                .line_gap(M.space.md)
                .size(SizeSpec::FILL_W)
                .child_align(VAlign::Center)
                .show(ui, |ui| {
                    for (row, (item, what)) in (0..).zip(surface) {
                        Text::new(item)
                            .id_salt(("item", row))
                            .style(&k.t.mono(k.t.ink))
                            .grid_cell((row, 0))
                            .show(ui);
                        Text::new(what)
                            .id_salt(("what", row))
                            .style(&k.t.caption())
                            .grid_cell((row, 1))
                            .show(ui);
                    }
                });
        });
    });
}

#[track_caller]
fn labeled(ui: &mut Ui, k: Kit, label: &'static str, body: impl FnOnce(&mut Ui)) {
    Panel::hstack()
        .auto_id()
        .size(SizeSpec::FILL_W)
        .gap(ROW_GAP)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            Text::new(label)
                .style(&k.t.caption())
                .min_size((LABEL_W, 0.0))
                .show(ui);
            body(ui);
        });
}

#[derive(Debug)]
struct Stepper<'a> {
    widget: Widget,
    value: &'a mut i32,
    min: i32,
    max: i32,
    step: i32,
}

impl<'a> Stepper<'a> {
    /// `#[track_caller]`, so two `Stepper::new(...)`s on different lines get distinct ids.
    #[track_caller]
    fn new(value: &'a mut i32) -> Self {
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

    fn range(mut self, lo: i32, hi: i32) -> Self {
        self.min = lo;
        self.max = hi.max(lo);
        self
    }

    fn step(mut self, s: i32) -> Self {
        self.step = s.max(1);
        self
    }

    /// Move the value by `steps` into the range, also a value that starts outside it.
    fn turn(&mut self, steps: i32) {
        let moved = self.value.saturating_add(self.step.saturating_mul(steps));
        *self.value = moved.clamp(self.min, self.max);
    }

    fn show(mut self, ui: &mut Ui) -> Response {
        // Clicks apply before recording, so the new value paints this frame.
        let id = self.widget.resolve(ui);
        let minus_id = id.with("minus");
        let plus_id = id.with("plus");
        let minus = ui.response_for(minus_id);
        let plus = ui.response_for(plus_id);
        if minus.clicked() {
            self.turn(-1);
        }
        if plus.clicked() {
            self.turn(1);
        }
        if ui.is_focus_within(id) {
            // Sampled, not short-circuited: each read also subscribes its chord.
            let up = self.widget.shortcut_pressed(ui, Key::ArrowUp);
            let down = self.widget.shortcut_pressed(ui, Key::ArrowDown);
            let home = self.widget.shortcut_pressed(ui, Key::Home);
            let end = self.widget.shortcut_pressed(ui, Key::End);
            if up {
                self.turn(1);
            }
            if down {
                self.turn(-1);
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
        let chrome = Chrome::rounded(RgbaF32::TRANSPARENT, Corners::all(RADIUS + RING_ROOM));
        self.widget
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
            corners: Corners::all(RADIUS),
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

#[cfg(test)]
mod tests {
    use crate::pages::custom_widget::Stepper;

    /// A step lands in the range from inside it, past either end and from a value outside it, by
    /// 5 in 0..=100.
    #[test]
    fn a_step_stays_in_the_range() {
        for (from, steps, to) in [
            (50, 1, 55),
            (50, -1, 45),
            (98, 1, 100),
            (3, -1, 0),
            (500, -1, 100),
            (-500, 1, 0),
        ] {
            let mut value = from;
            Stepper::new(&mut value).range(0, 100).step(5).turn(steps);
            assert_eq!(value, to, "{from} by {steps}");
        }
    }
}
