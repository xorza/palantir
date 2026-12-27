//! The assembled color picker: the panel and its rows of controls.

use std::convert::Infallible;
use std::num::NonZeroU16;
use std::rc::Rc;

use crate::primitives::color::RgbaF32;
use crate::primitives::color::color_coords::ColorCoords;
use crate::primitives::color::color_model::ColorModel;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::grid_cell::GridCell;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::layout::track::Track;
use crate::primitives::math::domain;
use crate::theme::color_picker::ColorPickerTheme;
use crate::ui::behavior::{Behavior, Hears, WidgetInput};
use crate::ui::commands::UiCommands;
use crate::ui::edit::Edit;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::ui::window::Window;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::configure::ConfigureDefaults;
use crate::widget_core::widget::Widget;
use crate::widgets::color_field::ColorField;
use crate::widgets::color_picker::picker_state::{Channel, Hand, PickerState, Shade};
use crate::widgets::color_picker::swatch_row::SwatchRow;
use crate::widgets::color_strip::ColorStrip;
use crate::widgets::color_surface;
use crate::widgets::color_swatch::ColorSwatch;
use crate::widgets::drag_value::DragValue;
use crate::widgets::grid::Grid;
use crate::widgets::panel::Panel;
use crate::widgets::radio_group::RadioGroup;
use crate::widgets::text::Text;
use crate::widgets::text_edit::TextEdit;
use crate::widgets::text_edit::text_event::TextEvent;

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
    /// A picker of `color`.
    ///
    /// # Panics
    ///
    /// Unless `color` is a [color](crate::widget::domain::is_color).
    #[track_caller]
    pub fn new(color: RgbaF32) -> Self {
        color.validate();
        Self {
            widget: Widget::vstack(),
            body: PickerBody {
                color,
                alpha_on: false,
                pinned: None,
                swatches: SwatchRow::None,
                texel_size: color_surface::TEXEL_SIZE,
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
        self.body.texel_size = domain::power_of_two_in(n, color_surface::MAX_TEXEL_SIZE);
        self
    }

    /// Per-instance override of [`Theme::color_picker`](crate::Theme::color_picker).
    pub fn style(mut self, s: impl Into<Option<&'a ColorPickerTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// The color the picker was given.
    pub(crate) const fn color(&self) -> RgbaF32 {
        self.body.color
    }

    /// Record the panel.
    pub fn show(self, ui: &mut Recorder) -> Response<Edit<RgbaF32>> {
        // An `Rc` bump so rows can borrow styles across the `&mut Recorder` record.
        let theme = Rc::clone(ui.theme());
        let slot = self.style.unwrap_or(&theme.color_picker);
        let gap = domain::length_at_least(slot.gap, 0.0);

        // As wide as the field; every row is `FILL` inside, keeping the value
        // grid's columns a fixed width.
        let Self { widget, body, .. } = self;
        let mut widget = widget.default_gap(gap).default_size((
            Sizing::fixed(domain::length_at_least(slot.field_width, 1.0)),
            Sizing::HUG,
        ));
        let response = widget.response(ui);
        let id = response.id;
        let disabled = response.disabled;
        widget.record(ui, None, |ui| {
            ui.with_state::<PickerState, _>(id, |ui, state| {
                state.begin(body.color, body.pinned, disabled);
                let panel = PanelRecord {
                    id,
                    theme: slot,
                    gap,
                    shown: state.shown,
                };
                panel.record(ui, &body, state);
            });
        });
        response.making()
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
    fn configure(&mut self) -> Configurator<'_> {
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

/// One record of the panel `id`: what it shows, and the theme and gap every row wears, checked once.
#[derive(Clone, Copy, Debug)]
struct PanelRecord<'a> {
    id: WidgetId,
    theme: &'a ColorPickerTheme,
    gap: f32,
    shown: Shade,
}

impl PanelRecord<'_> {
    fn record(self, ui: &mut Recorder, body: &PickerBody<'_>, state: &mut PickerState) {
        let id = self.id;
        let field = id.with("field");
        self.watch_hand(ui, field);
        ColorField::new(self.shown.coords)
            .texel_size(body.texel_size)
            .style(self.theme)
            .id(field)
            .show(ui);
        ui.hear(field, id, MovesAxes::Field);
        self.bars(ui, body);
        self.values_grid(ui, body.alpha_on);
        if body.pinned.is_none() {
            self.model_switch(ui);
        }
        self.swatch_row(ui, body, state);
    }

    fn bars(&self, ui: &mut Recorder, body: &PickerBody<'_>) {
        let Self {
            id,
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
            .size(SizeSpec::FILL_W)
            .show(ui, |ui| {
                ColorSwatch::new(shown.color)
                    .style(theme)
                    .id(id.with("preview"))
                    .sense(Sense::NONE)
                    .focusable(false)
                    .size((Sizing::fixed(chip), Sizing::fixed(chip)))
                    .show(ui);
                Panel::vstack()
                    .id(id.with("bar-stack"))
                    .gap(gap)
                    .size(SizeSpec::FILL_W)
                    .show(ui, |ui| {
                        let hue = id.with("hue");
                        self.watch_hand(ui, hue);
                        ColorStrip::hue(shown.coords)
                            .texel_size(body.texel_size)
                            .style(theme)
                            .id(hue)
                            .size(size)
                            .show(ui);
                        ui.hear(hue, id, MovesAxes::Hue);
                        if body.alpha_on {
                            let alpha = id.with("alpha");
                            self.watch_hand(ui, alpha);
                            ColorStrip::alpha(shown.color)
                                .texel_size(body.texel_size)
                                .style(theme)
                                .id(alpha)
                                .size(size)
                                .show(ui);
                            ui.hear(alpha, id, Fades);
                        }
                    });
            });
    }

    /// The hex field and six channel values, in one grid of four equal columns, so a value box
    /// changing width under a drag does not read as the row rearranging.
    fn values_grid(&self, ui: &mut Recorder, alpha_on: bool) {
        let Self { id, gap, .. } = *self;
        Grid::new()
            .id(id.with("values"))
            .cols([Track::FILL; VALUE_COLS])
            .rows([Track::HUG; 2])
            .gap(gap)
            .line_gap(gap)
            .size(SizeSpec::FILL_W)
            .show(ui, |ui| {
                self.hex_cell(ui);
                self.value_cell(ui, if alpha_on { OPACITY } else { VALUE });
                for cell in VALUES {
                    self.value_cell(ui, cell);
                }
            });
    }

    fn hex_cell(&self, ui: &mut Recorder) {
        let Self {
            id, theme, shown, ..
        } = *self;
        let hex = id.with("hex");
        let bytes = shown.color.to_srgba8();
        let text = ui.fmt(format_args!(
            "#{:02X}{:02X}{:02X}",
            bytes.r, bytes.g, bytes.b,
        ));
        Panel::vstack()
            .id(id.with("hex-cell"))
            .gap(LABEL_GAP)
            .grid_cell(GridCell::at(0, 0).with_span(NonZeroU16::MIN, NonZeroU16::new(2).unwrap()))
            .size(SizeSpec::FILL_W)
            .show(ui, |ui| {
                Text::new("HEX")
                    .style(&theme.label.apply(&ui.theme().text))
                    .id(id.with("hex-label"))
                    .show(ui);
                TextEdit::new(text)
                    .style(&theme.hex)
                    .id(hex)
                    .size(SizeSpec::FILL_W)
                    .show(ui);
            });
        ui.hear(hex, id, NamesHex { hex });
    }

    fn value_cell(&self, ui: &mut Recorder, cell: ValueCell) {
        let theme = self.theme;
        let ValueCell {
            channel,
            caption,
            cell,
        } = cell;
        // Keyed on the channel letter alone: an id that moved with the unit would drop the widget's
        // state.
        let cell_id = self.id.with(&caption[..1]);
        let value = cell_id.with("value");
        Panel::vstack()
            .id(cell_id)
            .gap(LABEL_GAP)
            .grid_cell(cell)
            .size(SizeSpec::FILL_W)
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
                    .size(SizeSpec::FILL_W)
                    .show(ui);
            });
        ui.hear(value, self.id, SetsChannel(channel));
    }

    fn model_switch(&self, ui: &mut Recorder) {
        let id = self.id;
        let switch = RadioGroup::new(&self.shown.coords.model())
            .axis(Axis::X)
            .id(id.with("models"))
            .gap(self.gap)
            .size(SizeSpec::FILL_W)
            .show(ui, |ui, options| {
                for choice in ColorModel::ALL {
                    options.option(choice).label(model_label(choice)).show(ui);
                }
            });
        ui.hear(switch.id, id, SwitchesModel);
    }

    /// The preset or history row. Clicking a swatch picks it outright, its opacity too where the
    /// panel edits one.
    fn swatch_row(&self, ui: &mut Recorder, body: &PickerBody<'_>, state: &mut PickerState) {
        let id = self.id;
        let colors: &[RgbaF32] = match body.swatches {
            SwatchRow::None => return,
            SwatchRow::History => state.history.colors(),
            SwatchRow::Fixed(colors) => colors,
        };
        Panel::wrap_hstack()
            .id(id.with("swatches"))
            .gap(self.gap)
            .size(SizeSpec::FILL_W)
            .show(ui, |ui| {
                for (idx, color) in colors.iter().enumerate() {
                    let swatch = id.with("swatch").with(idx);
                    ColorSwatch::new(*color)
                        .style(self.theme)
                        .id(swatch)
                        .show(ui);
                    let picks = PicksSwatch {
                        color: *color,
                        with_alpha: body.alpha_on,
                    };
                    ui.behave(swatch, id, picks);
                }
            });
    }

    /// Have the picker see what moves its `part`, ahead of the part itself: its behavior goes in
    /// before the part's own.
    fn watch_hand(&self, ui: &mut Recorder, part: WidgetId) {
        ui.behave(part, self.id, WatchesHand { part });
    }
}

/// Notes whether a key's step moves `part`, or a pointer or a typed value.
#[derive(Debug)]
struct WatchesHand {
    part: WidgetId,
}

impl Behavior for WatchesHand {
    type State = PickerState;
    type Event = Infallible;

    fn update(
        &mut self,
        state: &mut PickerState,
        input: WidgetInput<'_>,
        window: &Window,
        _: &mut UiCommands,
        _: &mut Vec<Infallible>,
    ) {
        state.by = match input {
            WidgetInput::Key(_) if !DragValue::is_editing(window, self.part) => Hand::Nudges,
            _ => Hand::Picks,
        };
    }
}

/// Moves the axes a surface owns.
#[derive(Clone, Copy, Debug)]
enum MovesAxes {
    /// The saturation and the value.
    Field,
    Hue,
}

impl Hears for MovesAxes {
    type Heard = Edit<ColorCoords>;
    type State = PickerState;
    type Event = Edit<RgbaF32>;

    fn hear(
        &mut self,
        state: &mut PickerState,
        edit: &Edit<ColorCoords>,
        _: &Window,
        _: &mut UiCommands,
        edits: &mut Vec<Edit<RgbaF32>>,
    ) {
        match *edit {
            Edit::Changed(at) => {
                let axes = state.shown.coords;
                let next = match self {
                    Self::Field => axes.with_saturation(at.saturation()).with_value(at.value()),
                    Self::Hue => axes.with_hue(at.hue()),
                };
                state.move_axes(next, edits);
            }
            Edit::Committed(_) => state.commit(state.by, edits),
        }
    }
}

/// Takes the opacity bar's.
#[derive(Debug)]
struct Fades;

impl Hears for Fades {
    type Heard = Edit<RgbaF32>;
    type State = PickerState;
    type Event = Edit<RgbaF32>;

    fn hear(
        &mut self,
        state: &mut PickerState,
        edit: &Edit<RgbaF32>,
        _: &Window,
        _: &mut UiCommands,
        edits: &mut Vec<Edit<RgbaF32>>,
    ) {
        match *edit {
            Edit::Changed(at) => state.fade(at.a, edits),
            Edit::Committed(_) => state.commit(state.by, edits),
        }
    }
}

/// Puts the number of a value in its channel.
#[derive(Debug)]
struct SetsChannel(Channel);

impl Hears for SetsChannel {
    type Heard = Edit<i64>;
    type State = PickerState;
    type Event = Edit<RgbaF32>;

    fn hear(
        &mut self,
        state: &mut PickerState,
        edit: &Edit<i64>,
        _: &Window,
        _: &mut UiCommands,
        edits: &mut Vec<Edit<RgbaF32>>,
    ) {
        match *edit {
            Edit::Changed(number) => state.set_channel(self.0, number, edits),
            Edit::Committed(_) => state.commit(state.by, edits),
        }
    }
}

/// Takes the color the hex field commits. A text that spells the color shown is no edit, as `#0000ff`
/// under `#0000FF`, and one that is no color is dropped.
#[derive(Debug)]
struct NamesHex {
    hex: WidgetId,
}

impl Hears for NamesHex {
    type Heard = TextEvent;
    type State = PickerState;
    type Event = Edit<RgbaF32>;

    fn hear(
        &mut self,
        state: &mut PickerState,
        event: &TextEvent,
        window: &Window,
        _: &mut UiCommands,
        edits: &mut Vec<Edit<RgbaF32>>,
    ) {
        if matches!(event, TextEvent::Committed)
            && let Some(text) = TextEdit::draft(window, self.hex)
            && let Ok(typed) = text.trim().parse::<RgbaF32>()
        {
            let shown = state.shown.color;
            let (new, old) = (typed.to_srgba8(), shown.to_srgba8());
            if (new.r, new.g, new.b) != (old.r, old.g, old.b) {
                state.name(typed.with_alpha(shown.a), edits);
                state.commit(Hand::Picks, edits);
            }
        }
    }
}

/// Takes a pick of the model switch, which is no edit.
#[derive(Debug)]
struct SwitchesModel;

impl Hears for SwitchesModel {
    type Heard = Edit<ColorModel>;
    type State = PickerState;
    type Event = Infallible;

    fn hear(
        &mut self,
        state: &mut PickerState,
        edit: &Edit<ColorModel>,
        _: &Window,
        _: &mut UiCommands,
        _: &mut Vec<Infallible>,
    ) {
        if let Edit::Committed(model) = *edit {
            state.show_in(model);
        }
    }
}

/// Picks the color of a clicked swatch.
#[derive(Debug)]
struct PicksSwatch {
    color: RgbaF32,
    with_alpha: bool,
}

impl Behavior for PicksSwatch {
    type State = PickerState;
    type Event = Edit<RgbaF32>;

    fn update(
        &mut self,
        state: &mut PickerState,
        input: WidgetInput<'_>,
        _: &Window,
        _: &mut UiCommands,
        edits: &mut Vec<Edit<RgbaF32>>,
    ) {
        if let WidgetInput::Click(PointerButton::Left, _) = input {
            let color = if self.with_alpha {
                self.color
            } else {
                self.color.with_alpha(state.shown.color.a)
            };
            state.name(color, edits);
            state.commit(Hand::Picks, edits);
        }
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
