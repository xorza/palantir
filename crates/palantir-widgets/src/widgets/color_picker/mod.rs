//! The assembled color picker: the panel and its rows of controls.

pub(crate) mod color_picker_theme;

use crate::layouts::grid_cell::GridCell;
use crate::layouts::stack::Stack;
use crate::layouts::track::Track;
use std::iter;
use std::num::NonZeroU16;

use crate::domain;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::color_field::ColorField;
use crate::widgets::color_picker::color_picker_theme::ColorPickerTheme;
use crate::widgets::color_picker::picker_state::{Channel, Hand, PickerInput, PickerState, Shade};
use crate::widgets::color_picker::swatch_row::SwatchRow;
use crate::widgets::color_strip::ColorStrip;
use crate::widgets::color_swatch::ColorSwatch;
use crate::widgets::drag_value::DragValue;
use crate::widgets::edit::Edit;
use crate::widgets::grid::Grid;
use crate::widgets::panel::Panel;
use crate::widgets::radio_group::pip_look::PipLook;
use crate::widgets::radio_group::{RadioGroup, RadioLook};
use crate::widgets::texel_grid;
use crate::widgets::text::Text;
use crate::widgets::text_edit::TextEdit;
use crate::widgets::text_edit::text_event::TextEvent;
use crate::widgets::valid;
use palantir_core::widget::{ConfigureDefaults, HandlerCtx, On, Recorder, Widget, WidgetInput};
use palantir_core::{
    Axis, ColorModel, Configure, PointerButton, Recording, Response, RgbaF32, Sense, Sizing,
    WidgetId, Window,
};

mod history;
mod picker_state;
pub(crate) mod swatch_row;

/// A color picker: the saturation/value field, a hue bar, an optional alpha bar, a preview chip,
/// the channel values, the model switch and a swatch row.
///
/// An app wanting another layout builds it from [`ColorField`], [`ColorStrip`] and
/// [`ColorSwatch`].
///
/// # What writes what
///
/// Each control writes only the part of the color it owns; the picker never rebuilds the rest from
/// its axes. A wedge of sRGB around pure blue lies outside the Okhsv cube (see
/// [`ColorModel::Okhsv`]), so rebuilding on an opacity change would shift `#0000ff` to `#0037ff`. A
/// value brought back to the number its gesture began on brings back the color it began on, exactly.
///
/// Each color a gesture reaches is an [`on_change`](Response::on_change), and its end an
/// [`on_commit`](Response::on_commit) where the color left the one it began on ([`Edit`]). A press on
/// the field or a bar that ends the edit of a value acts after that edit's commit, so neither merges
/// into the other.
///
/// # Retained state
///
/// The axes, history and the hex field's draft are keyed off this widget's id. The axes are
/// retained because black has no hue and gray no saturation; they are read again from a color of the
/// app's own.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct ColorPicker<'a> {
    widget: Widget,
    body: PickerBody<'a>,
    style: Option<&'a ColorPickerTheme>,
}

#[derive(Debug)]
struct PickerBody<'a> {
    color: RgbaF32,
    alpha_on: bool,
    pinned: Option<ColorModel>,
    swatches: SwatchRow<'a>,
    texel_size: u32,
}

impl<'a> ColorPicker<'a> {
    /// A picker of `color`, as wide as its theme's field by default.
    ///
    /// # Panics
    ///
    /// Unless `color` is a [color](palantir_core::widget::domain::is_color).
    #[track_caller]
    pub fn new(color: RgbaF32) -> Self {
        Self {
            widget: Widget::new(),
            body: PickerBody {
                color: domain::color(color),
                alpha_on: false,
                pinned: None,
                swatches: SwatchRow::None,
                texel_size: texel_grid::TEXEL_SIZE,
            },
            style: None,
        }
    }

    /// Show the alpha bar and the opacity value. Off, the default, the panel keeps the
    /// color's own, whatever a swatch holds.
    pub const fn alpha(mut self, alpha: bool) -> Self {
        self.body.alpha_on = alpha;
        self
    }

    /// Pin the model instead of letting the user switch it; the switch hides.
    pub const fn model(mut self, model: ColorModel) -> Self {
        self.body.pinned = Some(model);
        self
    }

    /// The swatch row under the panel. [`SwatchRow::None`] by default.
    pub const fn swatches(mut self, row: SwatchRow<'a>) -> Self {
        self.body.swatches = row;
        self
    }

    /// The edge of one texel of the field and bars, in physical pixels; see
    /// [`ColorField::texel_size`].
    ///
    /// # Panics
    ///
    /// Panics unless `n` is a power of two from 1 to 16.
    #[track_caller]
    pub const fn texel_size(mut self, n: u32) -> Self {
        self.body.texel_size = domain::power_of_two_in(n, texel_grid::MAX_TEXEL_SIZE);
        self
    }

    /// Per-instance override of [`WidgetsTheme::color_picker`].
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a ColorPickerTheme>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// The color the picker was given.
    pub(crate) const fn color(&self) -> RgbaF32 {
        self.body.color
    }

    /// Record the panel.
    pub fn show(self, ui: &mut Recorder) -> Response<Edit<RgbaF32>> {
        // An `Rc` bump so rows can borrow styles across the `&mut Recorder` record.
        let theme = ui.theme_part::<WidgetsTheme>();
        let slot = self.style.unwrap_or(&theme.color_picker);
        let gap = domain::length_at_least(slot.gap, 0.0);

        // As wide as the field; every row is `FILL` inside, keeping the value
        // grid's columns a fixed width.
        let Self {
            widget,
            body,
            style,
        } = self;
        let mut widget = widget.default_width(domain::length_at_least(slot.field_width, 1.0));
        let response = widget.response(ui).making();
        let id = response.id;
        let disabled = response.disabled;
        widget.record(ui, None, Stack::col().gap(gap), |ui| {
            ui.with_state::<PickerState, _>(id, |ui, state| {
                state.begin(body.color, body.pinned, disabled);
                let panel = PanelRecord {
                    picker: response,
                    style,
                    theme: slot,
                    gap,
                    shown: state.shown,
                };
                panel.record(ui, &body, state);
            });
        });
        response
    }
}

/// The picker of a [`ColorButton`](crate::ColorButton), whose chip shows what the open panel does.
impl ColorPicker<'static> {
    /// What the panel `id` shows for the app's color `given`, which a live gesture may be ahead of.
    pub(crate) fn shown_color(window: &Window, id: WidgetId, given: RgbaF32) -> RgbaF32 {
        window
            .state::<PickerState>(id)
            .map_or(given, |state| state.reading(given).color)
    }
}

impl Configure for ColorPicker<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

/// Columns the value grid is built on. Four, so the hex field spans two and
/// every channel box matches the one above it.
const VALUE_COLS: usize = 4;

const LABEL_GAP: f32 = 2.0;

/// One channel's grid cell: its caption and where it sits. The caption carries the unit (`A %`,
/// `H °`) so the number gets the column's whole width.
#[derive(Clone, Copy, Debug)]
struct ValueCell {
    channel: Channel,
    caption: &'static str,
    cell: GridCell,
}

impl ValueCell {
    const fn at(channel: Channel, caption: &'static str, row: u16, col: u16) -> Self {
        Self {
            channel,
            caption,
            cell: GridCell::at(row, col),
        }
    }
}

/// Beside the hex field, where alpha is edited.
const OPACITY: ValueCell = ValueCell::at(Channel::Opacity, "A %", 0, 2);

/// In the place of [`OPACITY`] otherwise, completing H, S and V.
const VALUE: ValueCell = ValueCell::at(Channel::Value, "V %", 0, 2);

const VALUES: [ValueCell; 5] = [
    ValueCell::at(Channel::Hue, "H °", 0, 3),
    ValueCell::at(Channel::Red, "R", 1, 0),
    ValueCell::at(Channel::Green, "G", 1, 1),
    ValueCell::at(Channel::Blue, "B", 1, 2),
    ValueCell::at(Channel::Saturation, "S %", 1, 3),
];

/// One record of the panel of `picker`: what it shows, and the theme and gap every row wears,
/// checked once.
#[derive(Clone, Copy, Debug)]
struct PanelRecord<'a> {
    picker: Response<Edit<RgbaF32>>,
    /// What the app gave, for the color widgets of the panel, which check what they are given: the
    /// window's own look was checked as it loaded.
    style: Option<&'a ColorPickerTheme>,
    theme: &'a ColorPickerTheme,
    gap: f32,
    shown: Shade,
}

impl PanelRecord<'_> {
    fn record(self, ui: &mut Recorder, body: &PickerBody<'_>, state: &mut PickerState) {
        let id = self.picker.id;
        let field = id.with("field");
        self.watch_hand(ui, field);
        let coords = ColorField::new(self.shown.coords)
            .texel_size(body.texel_size)
            .style(self.style)
            .id(field)
            .show(ui);
        self.take(ui, &coords, PickerInput::Field);
        self.bars(ui, body);
        self.values_grid(ui, body.alpha_on);
        if body.pinned.is_none() {
            self.model_switch(ui);
        }
        self.swatch_row(ui, body, state);
    }

    fn bars(&self, ui: &mut Recorder, body: &PickerBody<'_>) {
        let Self {
            picker: Response { id, .. },
            style,
            theme,
            gap,
            shown,
        } = *self;
        let size = (
            Sizing::FILL,
            Sizing::fixed(domain::length_at_least(theme.bar_thickness, 1.0)),
        );
        let chip = domain::length_at_least(theme.chip_size, 1.0);
        Panel::hstack()
            .id(id.with("bars"))
            .gap(gap)
            .width(Sizing::FILL)
            .show(ui, |ui| {
                ColorSwatch::new(shown.color)
                    .style(style)
                    .id(id.with("preview"))
                    .sense(Sense::NONE)
                    .focusable(false)
                    .size(chip)
                    .show(ui);
                Panel::vstack()
                    .id(id.with("bar-stack"))
                    .gap(gap)
                    .width(Sizing::FILL)
                    .show(ui, |ui| {
                        let hue = id.with("hue");
                        self.watch_hand(ui, hue);
                        let bar = ColorStrip::hue(shown.coords)
                            .texel_size(body.texel_size)
                            .style(style)
                            .id(hue)
                            .size(size)
                            .show(ui);
                        self.take(ui, &bar, PickerInput::Hue);
                        if body.alpha_on {
                            let alpha = id.with("alpha");
                            self.watch_hand(ui, alpha);
                            let bar = ColorStrip::alpha(shown.color)
                                .texel_size(body.texel_size)
                                .style(style)
                                .id(alpha)
                                .size(size)
                                .show(ui);
                            self.take(ui, &bar, PickerInput::Alpha);
                        }
                    });
            });
    }

    /// The hex field and six channel values, in one grid of four equal columns, so a value box
    /// changing width under a drag does not read as the row rearranging.
    fn values_grid(&self, ui: &mut Recorder, alpha_on: bool) {
        let Self {
            picker: Response { id, .. },
            gap,
            ..
        } = *self;
        Grid::new()
            .id(id.with("values"))
            .cols(&[Track::FILL; VALUE_COLS])
            .rows(&[Track::HUG; 2])
            .gap(gap)
            .line_gap(gap)
            .width(Sizing::FILL)
            .show(ui, |grid| {
                let hex = GridCell::at(0, 0)
                    .with_span(NonZeroU16::MIN, const { NonZeroU16::new(2).unwrap() });
                grid.cell(hex, |ui| self.hex_cell(ui));
                let last = if alpha_on { OPACITY } else { VALUE };
                for value in iter::once(last).chain(VALUES) {
                    grid.cell(value.cell, |ui| self.value_cell(ui, value));
                }
            });
    }

    fn hex_cell(&self, ui: &mut Recorder) {
        let Self {
            picker,
            theme,
            shown,
            ..
        } = *self;
        let id = picker.id;
        let hex = id.with("hex");
        let bytes = shown.color.to_srgba8();
        let text = ui.intern_fmt(format_args!(
            "#{:02X}{:02X}{:02X}",
            bytes.r, bytes.g, bytes.b,
        ));
        let field = Panel::vstack()
            .id(id.with("hex-cell"))
            .gap(LABEL_GAP)
            .width(Sizing::FILL)
            .show(ui, |ui| {
                Text::new("HEX")
                    .style(&theme.label.apply(&ui.theme().text))
                    .id(id.with("hex-label"))
                    .show(ui);
                TextEdit::new(text)
                    .style(&theme.hex)
                    .id(hex)
                    .width(Sizing::FILL)
                    .show(ui)
            })
            .inner;
        picker.handle_events(ui, &field, hex, take_hex);
    }

    fn value_cell(&self, ui: &mut Recorder, value: ValueCell) {
        let theme = self.theme;
        let ValueCell {
            channel, caption, ..
        } = value;
        // Keyed on the channel letter alone: an id that moved with the unit would drop the widget's
        // state.
        let cell_id = self.picker.id.with(&caption[..1]);
        let value = cell_id.with("value");
        let number = Panel::vstack()
            .id(cell_id)
            .gap(LABEL_GAP)
            .width(Sizing::FILL)
            .show(ui, |ui| {
                Text::new(caption)
                    .style(&theme.label.apply(&ui.theme().text))
                    .id(cell_id.with("label"))
                    .show(ui);
                self.watch_hand(ui, value);
                DragValue::new(channel.number(&self.shown))
                    .range(0.0..=f64::from(channel.top()))
                    .style(&theme.value)
                    .id(value)
                    .width(Sizing::FILL)
                    .show(ui)
            })
            .inner;
        self.picker.handle_events(
            ui,
            &number,
            channel,
            |&mut channel, state: &mut PickerState, edit: &Edit<i64>, ctx| {
                state.update(PickerInput::Channel(channel, *edit), ctx.events);
            },
        );
    }

    fn model_switch(&self, ui: &mut Recorder) {
        let id = self.picker.id;
        let switch = RadioGroup::new(&self.shown.coords.model())
            .axis(Axis::X)
            .id(id.with("models"))
            .look(RadioLook::Pip(PipLook::default().with_gap(self.gap)))
            .width(Sizing::FILL)
            .show(ui, |ui, options| {
                for choice in ColorModel::ALL {
                    options.option(choice).label(model_label(choice)).show(ui);
                }
            });
        self.take(ui, &switch, PickerInput::Model);
    }

    /// The preset or history row. Clicking a swatch picks it outright, its opacity too where the
    /// panel edits one.
    fn swatch_row(&self, ui: &mut Recorder, body: &PickerBody<'_>, state: &mut PickerState) {
        let id = self.picker.id;
        let colors: &[RgbaF32] = match body.swatches {
            SwatchRow::None => return,
            SwatchRow::History => state.history.colors(),
            SwatchRow::Fixed(colors) => colors,
        };
        Panel::wrap_hstack()
            .id(id.with("swatches"))
            .gap(self.gap)
            .width(Sizing::FILL)
            .show(ui, |ui| {
                for (idx, color) in colors.iter().enumerate() {
                    let swatch = id.with("swatch").with(idx);
                    ColorSwatch::new(*color)
                        .style(self.style)
                        .id(swatch)
                        .show(ui);
                    let picked = PickerInput::Swatch {
                        color: *color,
                        alpha_on: body.alpha_on,
                    };
                    self.picker.handle(
                        ui,
                        On::Input(swatch),
                        picked,
                        |picked, state: &mut PickerState, input, ctx| {
                            if let WidgetInput::Click(PointerButton::Left, _) = input {
                                state.update(*picked, ctx.events);
                            }
                        },
                    );
                }
            });
    }

    /// Have the picker take each `V` its `part` makes, as the `case` of its input it is.
    fn take<V: Copy + 'static>(
        &self,
        ui: &mut Recorder,
        part: &Response<V>,
        case: fn(V) -> PickerInput,
    ) {
        self.picker.handle_events(
            ui,
            part,
            case,
            |case, state: &mut PickerState, event: &V, ctx| {
                state.update(case(*event), ctx.events);
            },
        );
    }

    /// Have the picker note how its `part` is moved, ahead of the part itself: its handler goes in
    /// before the part's own.
    fn watch_hand(&self, ui: &mut Recorder, part: WidgetId) {
        self.picker.handle(ui, On::Input(part), part, note_hand);
    }
}

/// Tell a key's step of `part` from a pointer's move of it or a typed value.
fn note_hand(
    part: &mut WidgetId,
    state: &mut PickerState,
    input: WidgetInput<'_>,
    ctx: &mut HandlerCtx<'_, Edit<RgbaF32>>,
) {
    let hand = match input {
        WidgetInput::Key(_) if !DragValue::is_editing(ctx.window, *part) => Hand::Nudges,
        _ => Hand::Picks,
    };
    state.update(PickerInput::Hand(hand), ctx.events);
}

/// Take the color typed in the field `hex`; a text that is no color is dropped.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "an `EventHandler` takes any event by reference"
)]
fn take_hex(
    hex: &mut WidgetId,
    state: &mut PickerState,
    event: &TextEvent,
    ctx: &mut HandlerCtx<'_, Edit<RgbaF32>>,
) {
    if matches!(event, TextEvent::Committed)
        && let Some(text) = TextEdit::draft(ctx.window, *hex)
        && let Ok(typed) = text.trim().parse::<RgbaF32>()
    {
        state.update(PickerInput::Hex(typed), ctx.events);
    }
}

/// What the model switch calls `model`: the picker's text, not the color model's.
const fn model_label(model: ColorModel) -> &'static str {
    match model {
        ColorModel::Okhsv => "Okhsv",
        ColorModel::Hsv => "HSV",
    }
}

#[cfg(test)]
mod tests;
