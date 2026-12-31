//! Authoring from the published API only, as an outside crate would: a widget, `Stepper`
//! (`[ − ] value [ + ]` over an `i32` of its caller's), and two panels, `Waterfall` and `Gallery`.
//!
//! The showcase names only what `palantir` exports; its tests turn on `internals`, so the listing
//! beside the demo is what shows it reaches no further.

use std::ops::RangeInclusive;

use bytemuck::{NoUninit, Pod, Zeroable};
use palantir::glam::Vec2;
use palantir::widget::{
    Layout, Leaf, MeasureCtx, Measured, On, PlaceCtx, Recorder, Room, Widget, WidgetInput,
};
use palantir::{
    AddedShape, Align, Axis, Chrome, Configure, Corners, DragValue, Engagement, Grid, Key,
    KeyFilter, LineCap, LineJoin, Panel, PointerButton, PolylineShape, Rect, Response, RgbaF32,
    Sense, Shape, Size, SizeSpec, Sizing, Stack, Stroke, Text, TextWrap, Track, VAlign, WidgetId,
    WidgetsTheme, Window, fmt,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::scaffold;
use crate::scaffold::api;
use crate::scaffold::kit::Kit;
use crate::scaffold::section::Section;
use crate::scaffold::tokens::M;
use crate::scaffold::{Col, RADIUS, ROW_GAP};

const BUTTON: f32 = 28.0;
/// Reserved, so the buttons hold still from one digit to three.
const VALUE_W: f32 = 34.0;
/// Fixed, so every stepper on the page starts at one x.
const LABEL_W: f32 = 62.0;
/// Room around the buttons for the focus ring, which paints inside the widget's rect.
const RING_ROOM: f32 = 3.0;
const GLYPH_INSET: f32 = 8.0;

#[derive(Debug)]
pub(crate) struct State {
    volume: i32,
    count: i32,
    lo: i64,
    hi: i64,
    step: i64,
    columns: i64,
    gap: i64,
    row_height: i64,
    picture_gap: i64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            volume: 50,
            count: 0,
            lo: 0,
            hi: 100,
            step: 5,
            columns: 3,
            gap: 8,
            row_height: 96,
            picture_gap: 8,
        }
    }
}

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &AppState) {
    page(ui, k, &app.pages.custom_widget);
}

fn volume_id() -> WidgetId {
    WidgetId::from_hash("showcase::custom_widget::volume")
}

fn waterfall_id() -> WidgetId {
    WidgetId::from_hash("showcase::custom_widget::waterfall")
}

fn note_id(idx: usize) -> WidgetId {
    WidgetId::from_hash(("showcase::custom_widget::note", idx))
}

fn gallery_id() -> WidgetId {
    WidgetId::from_hash("showcase::custom_widget::gallery")
}

fn picture_id(idx: usize) -> WidgetId {
    WidgetId::from_hash(("showcase::custom_widget::picture", idx))
}

fn page(ui: &mut Ui, k: Kit, s: &State) {
    scaffold::cols(ui, |ui, col| match col {
        Col::Left => {
            demo(ui, k, s);
            waterfall(ui, k, s);
            gallery(ui, k, s);
        }
        Col::Right => surface(ui, k),
    });
}

fn demo(ui: &mut Ui, k: Kit, s: &State) {
    Section::new("Stepper")
        .apis(&[api!(type Widget), api!(type WidgetInput)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Two instances over separate values. Click a sign, or Tab to a stepper and \
                 use ↑ ↓ Home End.",
            );
            scaffold::well(ui, k, |ui| {
                labeled(ui, k, "volume", |ui| {
                    Stepper::new(s.volume)
                        .id(volume_id())
                        .range(s.lo as i32, s.hi as i32)
                        .step(s.step as i32)
                        .show(ui)
                        .on_event(ui, |turn| {
                            Action::knob(move |pages| turn.apply(&mut pages.custom_widget.volume))
                        });
                });
                labeled(ui, k, "count", |ui| {
                    Stepper::new(s.count)
                        .range(-10, 10)
                        .show(ui)
                        .on_event(ui, |turn| {
                            Action::knob(move |pages| turn.apply(&mut pages.custom_widget.count))
                        });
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
        knobs(
            ui,
            k,
            [
                ("from", s.lo, -100.0..=0.0, |s| &mut s.lo),
                ("to", s.hi, 1.0..=200.0, |s| &mut s.hi),
                ("step", s.step, 1.0..=25.0, |s| &mut s.step),
            ],
        );
        scaffold::well(ui, k, |ui| {
            let range = fmt!(ui, "    .range({}, {})", s.lo, s.hi);
            let step = fmt!(ui, "    .step({})", s.step);
            let lines = [
                ui.intern("Stepper::new(volume)"),
                range,
                step,
                ui.intern("    .show(ui)"),
                ui.intern("    .on_event(ui, Action::Volume);"),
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

/// A panel of the page's own, each note under the column that ends first.
fn waterfall(ui: &mut Ui, k: Kit, s: &State) {
    Section::new("Waterfall")
        .apis(&[
            api!(type Layout),
            api!(Widget::record as fn(_, _, _, Waterfall, fn(&mut Ui))),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "A panel of its own: each note goes under the column that ends first. Resize the \
                 window, and the notes wrap again and change columns.",
            );
            // Three columns 16 apart still hold the longest word in the narrowest window.
            knobs(
                ui,
                k,
                [
                    ("columns", s.columns, 1.0..=3.0, |s| &mut s.columns),
                    ("gap", s.gap, 0.0..=16.0, |s| &mut s.gap),
                ],
            );
            scaffold::well(ui, k, |ui| {
                let panel = Widget::new().id(waterfall_id()).size(SizeSpec::FILL_W);
                let layout = Waterfall {
                    columns: u32::try_from(s.columns).expect("the knob starts at 1"),
                    gap: s.gap as f32,
                };
                panel.record(ui, None, layout, |ui| {
                    let colors = [k.swatch.teal, k.swatch.orange, k.swatch.lime];
                    for (idx, note) in NOTES.into_iter().enumerate() {
                        Panel::zstack()
                            .id(note_id(idx))
                            .size(SizeSpec::FILL_W)
                            .padding(M.space.md)
                            .chrome(scaffold::swatch_chrome(colors[idx % colors.len()]))
                            .show(ui, |ui| {
                                Text::new(note)
                                    .style(&scaffold::on_swatch_style())
                                    .text_wrap(TextWrap::WrapWithOverflow)
                                    .show(ui);
                            });
                    }
                });
            });
        });
}

/// A panel of the page's own, each row of pictures as wide as the panel.
fn gallery(ui: &mut Ui, k: Kit, s: &State) {
    Section::new("Gallery")
        .apis(&[
            api!(type Layout),
            api!(Gallery::with_list as fn(_, [f32; 9]) -> _),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Another: it reads the shapes of its pictures from a list, and keeps where each \
                 row ends from the measure to the place. Resize the window, and the rows fill it \
                 again.",
            );
            knobs(
                ui,
                k,
                [
                    ("row height", s.row_height, 48.0..=160.0, |s| {
                        &mut s.row_height
                    }),
                    ("gap", s.picture_gap, 0.0..=16.0, |s| &mut s.picture_gap),
                ],
            );
            scaffold::well(ui, k, |ui| {
                let panel = Widget::new().id(gallery_id()).size(SizeSpec::FILL_W);
                let layout = Gallery {
                    row_height: s.row_height as f32,
                    gap: s.picture_gap as f32,
                };
                let aspects = PICTURES.map(|picture| picture.aspect);
                panel.record(ui, None, layout.with_list(aspects), |ui| {
                    let colors = [k.swatch.teal, k.swatch.orange, k.swatch.lime];
                    for (idx, picture) in PICTURES.into_iter().enumerate() {
                        Panel::zstack()
                            .id(picture_id(idx))
                            .size(SizeSpec::FILL)
                            .chrome(scaffold::swatch_chrome(colors[idx % colors.len()]))
                            .child_align(Align::CENTER)
                            .show(ui, |ui| {
                                Text::new(picture.label)
                                    .style(&scaffold::on_swatch_style())
                                    .show(ui);
                            });
                    }
                });
            });
        });
}

/// Of many lengths, so of many heights in one width.
const NOTES: [&str; 7] = [
    "1. Measured in the width of a column.",
    "2. Then placed under the column that ends first, whichever of them that is.",
    "3. Short.",
    "4. A stock wrapping row would start a new line under the tallest note of the last.",
    "5. The panel is as tall as its longest column.",
    "6. Short too.",
    "7. All of it by the trait the stock stacks use.",
];

#[derive(Clone, Copy, Debug)]
struct Picture {
    label: &'static str,
    /// Its width over its height.
    aspect: f32,
}

impl Picture {
    const fn new(label: &'static str, aspect: f32) -> Self {
        Self { label, aspect }
    }
}

const PICTURES: [Picture; 9] = [
    Picture::new("3:2", 1.5),
    Picture::new("1:1", 1.0),
    Picture::new("3:4", 0.75),
    Picture::new("2:1", 2.0),
    Picture::new("5:4", 1.25),
    Picture::new("3:2", 1.5),
    Picture::new("3:4", 0.75),
    Picture::new("1:1", 1.0),
    Picture::new("2:1", 2.0),
];

/// A knob of the page: its name, its value, its range and the field it sets.
type Knob = (
    &'static str,
    i64,
    RangeInclusive<f64>,
    fn(&mut State) -> &mut i64,
);

#[track_caller]
fn knobs<const N: usize>(ui: &mut Ui, k: Kit, knobs: [Knob; N]) {
    scaffold::row(ui, |ui| {
        for (label, value, range, knob) in knobs {
            Text::new(label).style(&k.t.caption()).show(ui);
            DragValue::new(value)
                .id_salt(label)
                .range(range)
                .size((64.0, Sizing::HUG))
                .show(ui)
                .on_change(ui, move |v| {
                    Action::knob(move |pages| *knob(&mut pages.custom_widget) = v)
                });
        }
    });
}

type Body = fn(&mut Ui);

/// What an outside crate needs to write the same three, each name checked by [`api!`].
fn surface(ui: &mut Ui, k: Kit) {
    let surface = [
        (api!(type Widget), "what it records, built and configured"),
        (api!(type Configure), "every shared setter, from one method"),
        (
            api!(Widget::resolve),
            "the stable id, resolved once and kept",
        ),
        (
            api!(Widget::record as fn(_, _, _, Leaf, Body)),
            "open the node, run the body, close it",
        ),
        (
            api!(Recorder::response_for),
            "the hover and the press its buttons show",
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
            api!(Configure::focusable as fn(Stepper, bool) -> Stepper),
            "a Tab stop, with the framework's ring",
        ),
        (
            api!(type WidgetInput),
            "what ↑ ↓ Home End do, ahead of the record",
        ),
        (
            api!(type On),
            "a button's click, heard as the stepper's own",
        ),
        (
            api!(WidgetId::with as fn(WidgetId, &'static str) -> WidgetId),
            "key child nodes off the parent id",
        ),
        (api!(Window::theme), "the live theme its buttons wear"),
        (api!(type Response), "what the app takes the turns from"),
        (
            api!(type Layout),
            "how the waterfall and the gallery lay out",
        ),
    ];
    Section::new("The authoring surface they use").show(ui, k, |ui| {
        scaffold::well(ui, k, |ui| {
            Grid::new()
                .cols(&[Track::HUG, Track::FILL])
                .rows(&surface.map(|_| Track::HUG))
                .gap(ROW_GAP)
                .line_gap(M.space.md)
                .size(SizeSpec::FILL_W)
                .child_align(VAlign::Center)
                .show(ui, |grid| {
                    for (row, (item, what)) in (0..).zip(surface) {
                        grid.cell((row, 0), |ui| {
                            Text::new(item)
                                .id_salt(("item", row))
                                .style(&k.t.mono(k.t.ink))
                                .show(ui)
                        });
                        grid.cell((row, 1), |ui| {
                            Text::new(what)
                                .id_salt(("what", row))
                                .style(&k.t.caption())
                                .text_wrap(TextWrap::WrapWithOverflow)
                                .show(ui)
                        });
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

/// What a click or a key asks of the value: a step, then into a range. Not the value it makes, so
/// two in one frame add up.
#[derive(Clone, Copy, Debug)]
struct Turn {
    by: i32,
    min: i32,
    max: i32,
}

impl Turn {
    /// Move `value` into the range too, one that started outside it.
    fn apply(self, value: &mut i32) {
        *value = value.saturating_add(self.by).clamp(self.min, self.max);
    }
}

#[derive(Debug)]
struct Stepper {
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

    /// What `key` asks; `None` for one that is none of the stepper's.
    const fn turn(self, key: Key) -> Option<Turn> {
        Some(match key {
            Key::ArrowUp => self.by(self.step),
            Key::ArrowDown => self.by(-self.step),
            Key::Home => self.to(self.min),
            Key::End => self.to(self.max),
            _ => return None,
        })
    }
}

impl Stepper {
    /// `#[track_caller]`, so two `Stepper::new(...)`s on different lines get distinct ids.
    #[track_caller]
    fn new(value: i32) -> Self {
        Self {
            widget: Widget::new(),
            value,
            keys: StepKeys {
                min: i32::MIN,
                max: i32::MAX,
                step: 1,
            },
        }
        .padding(RING_ROOM)
        .focusable(true)
        .input_scope(KeyFilter::CARET)
    }

    fn range(mut self, lo: i32, hi: i32) -> Self {
        self.keys.min = lo;
        self.keys.max = hi.max(lo);
        self
    }

    fn step(mut self, s: i32) -> Self {
        self.keys.step = s.max(1);
        self
    }

    fn show(mut self, ui: &mut Recorder) -> Response<Turn> {
        let keys = self.keys;
        let stepper = self
            .widget
            .respond(ui, keys, |keys, (): &mut (), input, ctx| {
                if let WidgetInput::Key(press) = input {
                    ctx.events.extend(keys.turn(press.key));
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
        let row = Stack::row().child_align(VAlign::Center).gap(M.space.sm);
        self.widget.record(ui, Some(&chrome), row, |ui| {
            button(ui, "minus", Glyph::Minus, -keys.step);
            Text::new(label)
                .id(id.with("value"))
                .text_align(Align::CENTER)
                .min_size((VALUE_W, 0.0))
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

/// Columns of one width; each child goes under the column that ends first.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct Waterfall {
    columns: u32,
    gap: f32,
}

impl Waterfall {
    fn gaps(self) -> f32 {
        self.gap * (self.columns - 1) as f32
    }

    fn column_width(self, width: f32) -> f32 {
        (width - self.gaps()) / self.columns as f32
    }

    /// Every column empty, whatever an earlier run left.
    fn restart(self, ends: &mut Vec<f32>) {
        ends.clear();
        ends.resize(self.columns as usize, 0.0);
    }

    /// Where a child of `height` goes: its column, and how far down that one ends so far.
    fn next(self, ends: &mut [f32], height: f32) -> (usize, f32) {
        let mut first = 0;
        for (column, end) in ends.iter().enumerate() {
            if *end < ends[first] {
                first = column;
            }
        }
        let top = ends[first];
        ends[first] += height + self.gap;
        (first, top)
    }
}

impl Layout for Waterfall {
    type List = ();
    type Kept = ();
    /// How far down each column ends.
    type Work = Vec<f32>;

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let MeasureCtx {
            work: ends,
            children,
            ..
        } = ctx;
        self.restart(ends);
        let column = self.column_width(children.offer(Axis::X));
        let (mut widest, mut height) = (0.0_f32, 0.0_f32);
        for idx in 0..children.count() {
            let child = children.measure(idx, column, Room::ALL).size;
            let (_, top) = self.next(ends, child.h);
            widest = widest.max(child.w);
            height = height.max(top + child.h);
        }
        // Not the offer, which has no bound where a parent asks what the panel would like.
        Size::new(widest * self.columns as f32 + self.gaps(), height).into()
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let PlaceCtx {
            size,
            work: ends,
            children,
            ..
        } = ctx;
        self.restart(ends);
        let width = self.column_width(size.w);
        for idx in 0..children.count() {
            let height = children.measured(idx).size.h;
            let (column, top) = self.next(ends, height);
            let left = column as f32 * (width + self.gap);
            let slot = Rect::new(left, top, width, height);
            children.place(idx, children.fit(idx, slot, Align::default()));
        }
    }
}

/// Rows of pictures, each row as tall as makes it fill the width. Its list holds the width of each
/// picture over its height.
#[repr(C)]
#[derive(Clone, Copy, Debug, NoUninit)]
struct Gallery {
    /// The tallest a row gets, as a last one that does not fill the width.
    row_height: f32,
    gap: f32,
}

/// A row as the measure broke it, for the place to size again in the width the panel got.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Row {
    /// The picture after its last.
    end: u32,
    /// Its pictures' widths over their heights, added up: its width at a height of 1.
    aspect: f32,
}

impl Gallery {
    fn gaps(self, pictures: usize) -> f32 {
        self.gap * (pictures - 1) as f32
    }

    /// The height at which so many pictures, side by side `aspect` wide at a height of 1, fill
    /// `width`.
    fn filling_height(self, width: f32, pictures: usize, aspect: f32) -> f32 {
        (width - self.gaps(pictures)).max(0.0) / aspect
    }
}

impl Layout for Gallery {
    type List = [f32];
    type Kept = Vec<Row>;
    type Work = ();

    fn measure(&self, ctx: MeasureCtx<'_, '_, Self>) -> Measured {
        let MeasureCtx {
            list: aspects,
            kept: rows,
            children,
            ..
        } = ctx;
        let width = children.offer(Axis::X);
        let mut size = Size::ZERO;
        let (mut start, mut aspect) = (0, 0.0);
        for end in 1..=children.count() {
            aspect += aspects[end - 1];
            let filling = self.filling_height(width, end - start, aspect);
            if filling > self.row_height && end < children.count() {
                continue;
            }
            // Only a full row has a height, so its pictures are measured now, not as they come.
            let height = filling.min(self.row_height);
            for (idx, picture) in (start..end).zip(&aspects[start..end]) {
                children.measure(idx, height * picture, height);
            }
            let above = if rows.is_empty() { 0.0 } else { self.gap };
            size.w = size.w.max(height * aspect + self.gaps(end - start));
            size.h += above + height;
            rows.push(Row {
                end: u32::try_from(end).expect("a gallery holds fewer pictures than that"),
                aspect,
            });
            (start, aspect) = (end, 0.0);
        }
        size.into()
    }

    fn place(&self, ctx: PlaceCtx<'_, '_, Self>) {
        let PlaceCtx {
            size,
            list: aspects,
            kept: rows,
            children,
            ..
        } = ctx;
        let (mut start, mut top) = (0, 0.0);
        for row in rows {
            let end = row.end as usize;
            let height = self
                .filling_height(size.w, end - start, row.aspect)
                .min(self.row_height);
            let mut left = 0.0;
            for (idx, picture) in (start..end).zip(&aspects[start..end]) {
                let width = height * picture;
                children.place(idx, Rect::new(left, top, width, height));
                left += width + self.gap;
            }
            top += height + self.gap;
            start = end;
        }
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
    use palantir::{AgentWindow, Harness, Key};

    use crate::pages::custom_widget::{
        NOTES, PICTURES, StepKeys, gallery_id, note_id, picture_id, volume_id, waterfall_id,
    };
    use crate::shell::Shell;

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

    /// The volume opens at 50 with a step of 5: "+" twice and "−" once make 55, and with the focus
    /// End, then ↑ and ↓ in one frame, make 100, held at the end, and 95.
    #[test]
    fn the_volume_steps_by_click_and_by_key() {
        let mut h = Harness::builder(UVec2::new(1000, 680))
            .mono()
            .actions()
            .build();
        let page = Shell::page_idx("Custom widget").expect("the tour has the page");
        let mut shell = Shell::open(page, h.assets());
        h.session(&mut shell).settle().unwrap();
        let volume = |shell: &Shell| shell.app.pages.custom_widget.volume;
        for (sign, to) in [("plus", 55), ("plus", 60), ("minus", 55)] {
            h.click(volume_id().with(sign));
            h.frame_app(&mut shell);
            assert_eq!(volume(&shell), to, "{sign}");
        }
        h.command(|commands| commands.focus(volume_id()));
        h.frame_app(&mut shell);
        for key in [Key::End, Key::ArrowUp, Key::ArrowDown] {
            h.key(key);
        }
        h.frame_app(&mut shell);
        assert_eq!(volume(&shell), 95);
    }

    /// Each note stands under the end of the column that ended first, as wide as the column: with
    /// three of them 16 apart too, the narrowest the knobs give in a window of 1000 px.
    #[test]
    fn each_note_goes_under_the_column_that_ends_first() {
        let mut h = Harness::builder(UVec2::new(1000, 680)).actions().build();
        let page = Shell::page_idx("Custom widget").expect("the tour has the page");
        let mut shell = Shell::open(page, h.assets());
        for (columns, gap) in [(1_u8, 0_u8), (2, 8), (3, 16)] {
            let state = &mut shell.app.pages.custom_widget;
            state.columns = columns.into();
            state.gap = gap.into();
            h.session(&mut shell).settle().unwrap();
            let rect = |id| h.shown().response_for(id).layout_rect.unwrap();
            let panel = rect(waterfall_id());
            let (count, gap) = (f32::from(columns), f32::from(gap));
            let width = (panel.size.w - gap * (count - 1.0)) / count;
            let mut ends = vec![0.0_f32; columns.into()];
            for idx in 0..NOTES.len() {
                let note = rect(note_id(idx));
                let first = ends.iter().copied().fold(f32::INFINITY, f32::min);
                let column = ends.iter().position(|end| *end == first).unwrap();
                let at = Vec2::new(column as f32 * (width + gap), first);
                let off = (note.min - panel.min - at).abs().max_element();
                assert!(
                    off < 0.01,
                    "{columns} columns, note {}: off by {off}",
                    idx + 1
                );
                assert!(
                    (note.size.w - width).abs() < 0.01,
                    "{columns} columns, note {}",
                    idx + 1
                );
                ends[column] += note.size.h + gap;
            }
        }
    }

    /// In a window of 1100 px the panel is 320 wide. A row takes pictures until filling it makes it
    /// no taller than asked:
    ///
    /// - 56 tall, none between: 1.5 + 1 + 0.75 + 2 = 5.25 would be 61 tall, so a fifth of 1.25
    ///   comes in, 320 / 6.5. The last four, 5.25 again, stay at 56 and end short.
    /// - 96 tall, 8 between: (320 - 16) / 3.25, (320 - 8) / 3.25, which is 96 to the bit,
    ///   304 / 3.25 again, and the last, which alone would be 160, at 96.
    /// - 176 tall, 16 between: rows of two, 304 over 2.5, 2.75, 2.75 and 1.75, and the last, which
    ///   fills the panel alone at 320 / 2.
    #[test]
    fn each_row_of_pictures_fills_the_panel() {
        struct Case {
            row_height: i64,
            gap: u8,
            /// The pictures and the height of each row.
            rows: &'static [(usize, f32)],
        }

        let mut h = Harness::builder(UVec2::new(1100, 680)).actions().build();
        let page = Shell::page_idx("Custom widget").expect("the tour has the page");
        let mut shell = Shell::open(page, h.assets());
        let cases = [
            Case {
                row_height: 56,
                gap: 0,
                rows: &[(5, 320.0 / 6.5), (4, 56.0)],
            },
            Case {
                row_height: 96,
                gap: 8,
                rows: &[
                    (3, 304.0 / 3.25),
                    (2, 312.0 / 3.25),
                    (3, 304.0 / 3.25),
                    (1, 96.0),
                ],
            },
            Case {
                row_height: 176,
                gap: 16,
                rows: &[
                    (2, 304.0 / 2.5),
                    (2, 304.0 / 2.75),
                    (2, 304.0 / 2.75),
                    (2, 304.0 / 1.75),
                    (1, 320.0 / 2.0),
                ],
            },
        ];
        // A division and the sums after it round.
        let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
        for Case {
            row_height,
            gap,
            rows,
        } in cases
        {
            let state = &mut shell.app.pages.custom_widget;
            state.row_height = row_height;
            state.picture_gap = gap.into();
            h.session(&mut shell).settle().unwrap();
            let rect = |id| h.shown().response_for(id).layout_rect.unwrap();
            let panel = rect(gallery_id());
            assert_eq!(panel.size.w, 320.0);
            let gap = f32::from(gap);
            let (mut idx, mut top) = (0, 0.0);
            for &(count, height) in rows {
                let mut left = 0.0;
                for _ in 0..count {
                    let picture = rect(picture_id(idx));
                    let wide = height * PICTURES[idx].aspect;
                    let at = picture.min - panel.min;
                    let what = format!("{row_height} tall, picture {idx}: {picture:?}");
                    assert!(near(at.x, left), "{what}");
                    assert!(near(at.y, top), "{what}");
                    assert!(near(picture.size.w, wide), "{what}");
                    assert!(near(picture.size.h, height), "{what}");
                    left += wide + gap;
                    idx += 1;
                }
                top += height + gap;
            }
            assert_eq!(idx, PICTURES.len());
            assert!(
                near(panel.size.h, top - gap),
                "{row_height} tall: {panel:?}"
            );
        }
    }
}
