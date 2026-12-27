//! The assembled color picker: the panel and its rows of controls.

use crate::primitives::color::RgbaF32;
use crate::primitives::color::color_model::ColorModel;
use crate::primitives::color::srgba_u8::SrgbaU8;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::axis::Axis;
use crate::primitives::layout::grid_cell::GridCell;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::layout::track::Track;
use crate::primitives::math::domain;
use crate::theme::color_picker::ColorPickerTheme;
use crate::ui::behavior::Hears;
use crate::ui::commands::UiCommands;
use crate::ui::edit::Edit;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::configure::ConfigureDefaults;
use crate::widget_core::value_response::ValueResponse;
use crate::widget_core::widget::Widget;
use crate::widgets::color_field::ColorField;
use crate::widgets::color_picker::picker_state::{CellWrite, PickerState, SurfacePart, Writes};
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
use std::convert::Infallible;
use std::num::NonZeroU16;
use std::rc::Rc;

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
/// A press on the field or a bar that ends the edit of a value acts after that edit's commit, so
/// neither merges into the other.
///
/// # Retained state
///
/// The axes, history and the hex field's draft are keyed off this widget's id. The axes are
/// retained because black has no hue and gray no saturation; they are re-derived when the bound
/// color changes from outside.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct ColorPicker<'a> {
    widget: Widget,
    body: PickerBody<'a>,
    style: Option<&'a ColorPickerTheme>,
}

#[derive(Debug)]
struct PickerBody<'a> {
    color: &'a mut RgbaF32,
    alpha_on: bool,
    pinned: Option<ColorModel>,
    swatches: SwatchRow<'a>,
    texel_size: u32,
}

impl<'a> ColorPicker<'a> {
    /// A picker bound to `color`.
    ///
    /// # Panics
    ///
    /// Unless `color` is a [color](crate::widget::domain::is_color).
    #[track_caller]
    pub fn new(color: &'a mut RgbaF32) -> Self {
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

    /// Show the alpha bar and the opacity value. Off, the default, the panel keeps the bound
    /// color's opacity, whatever a swatch holds.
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

    /// The bound color before `show`, for a [`ColorButton`](crate::ColorButton) chip.
    pub(crate) const fn color(&self) -> RgbaF32 {
        *self.body.color
    }

    /// Record the panel and report what it did to the bound color.
    pub fn show(self, ui: &mut Recorder) -> ValueResponse {
        self.show_panel(ui).edit
    }

    /// [`Self::show`], with the color the panel ends on.
    pub(crate) fn show_panel(self, ui: &mut Recorder) -> ShownPanel {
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
        let panel = PanelLook { theme: slot, gap };
        let edits = widget.record(ui, None, |ui| {
            ui.with_state::<PickerState, _>(id, |ui, state| body.record(ui, state, id, panel))
        });
        ShownPanel {
            edit: ValueResponse {
                response,
                changed: edits.changed,
                committed: edits.committed,
            },
            color: edits.color,
        }
    }
}

/// What [`ColorPicker::show_panel`] returns.
#[derive(Clone, Debug)]
pub(crate) struct ShownPanel {
    pub(crate) edit: ValueResponse,
    /// The color the bound one was left at, which a caller may not adopt before the commit.
    pub(crate) color: RgbaF32,
}

impl Configure for ColorPicker<'_> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}

#[derive(Clone, Copy, Debug)]
struct PanelEdits {
    changed: bool,
    committed: bool,
    color: RgbaF32,
}

/// The theme every row wears, and its gap, checked once.
#[derive(Clone, Copy, Debug)]
struct PanelLook<'a> {
    theme: &'a ColorPickerTheme,
    gap: f32,
}

/// Columns the value grid is built on. Four, so the hex field spans two and
/// every channel box matches the one above it.
const VALUE_COLS: usize = 4;

const LABEL_GAP: f32 = 2.0;

/// One channel's grid cell: its caption, where it sits, and the top of its
/// `0..=top` drag. The caption carries the unit (`A %`, `H °`) so the number gets
/// the column's whole width.
#[derive(Clone, Copy, Debug)]
struct ValueCell {
    caption: &'static str,
    cell: GridCell,
    top: f32,
}

const OPACITY: ValueCell = ValueCell {
    caption: "A %",
    cell: GridCell::at(0, 2),
    top: 100.0,
};

const VALUE: ValueCell = ValueCell {
    caption: "V %",
    cell: GridCell::at(0, 2),
    top: 100.0,
};

const HUE: ValueCell = ValueCell {
    caption: "H °",
    cell: GridCell::at(0, 3),
    top: 360.0,
};

const SATURATION: ValueCell = ValueCell {
    caption: "S %",
    cell: GridCell::at(1, 3),
    top: 100.0,
};

const CHANNELS: [ValueCell; 3] = [
    ValueCell {
        caption: "R",
        cell: GridCell::at(1, 0),
        top: 255.0,
    },
    ValueCell {
        caption: "G",
        cell: GridCell::at(1, 1),
        top: 255.0,
    },
    ValueCell {
        caption: "B",
        cell: GridCell::at(1, 2),
        top: 255.0,
    },
];

/// The id of the chip and the inline editor of `cell`, in the picker `id`. Keyed on the channel
/// letter alone: an id that moved with the unit would drop the widget's state.
fn value_id(id: WidgetId, cell: &ValueCell) -> WidgetId {
    id.with(&cell.caption[..1]).with("value")
}

/// Whether the hex field or a value's inline editor of the picker `id` ends its session in this
/// pass.
fn editor_ends(ui: &Recorder, id: WidgetId) -> bool {
    TextEdit::session_ending(ui, id.with("hex"))
        || [&OPACITY, &VALUE, &HUE, &SATURATION]
            .into_iter()
            .chain(&CHANNELS)
            .any(|cell| TextEdit::session_ending(ui, value_id(id, cell)))
}

/// The color the panel shows: the bound one unless an axis moved this frame.
/// Built from the axes alone it would show their clamped reading (`#0000ff`
/// seeds Okhsv at s = v = 1, which is `#0037ff`).
fn shown(state: &PickerState, bound: RgbaF32, writes: &Writes) -> RgbaF32 {
    let color = if writes.axes {
        state.coords.to_color()
    } else {
        bound
    };
    color.with_alpha(writes.alpha)
}

/// The number a chip whose range ends at `top` shows for `value`, a fraction of it.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a rounded fraction of a chip's top, at most 360"
)]
fn number_of(value: f32, top: f32) -> i64 {
    (value * top).round() as i64
}

/// The fraction `number` names: `settled` itself where it reads as `number`, so a scrub back keeps
/// the digits the chip hides.
fn named(number: i64, top: f32, settled: f32) -> f32 {
    if number_of(settled, top) == number {
        settled
    } else {
        number as f32 / top
    }
}

/// `shown` with its RGB `channel` at `byte`, the settled color's own value where that reads as
/// `byte`, as [`named`].
const fn with_channel(shown: RgbaF32, settled: RgbaF32, channel: usize, byte: u8) -> RgbaF32 {
    let bytes = settled.to_srgba8();
    let mut rgb = [shown.r, shown.g, shown.b];
    rgb[channel] = if [bytes.r, bytes.g, bytes.b][channel] == byte {
        [settled.r, settled.g, settled.b][channel]
    } else {
        RgbaF32::from_srgba8(SrgbaU8::rgb(byte, byte, byte)).r
    };
    let [r, g, b] = rgb;
    RgbaF32::new(r, g, b, shown.a)
}

fn same_rgb(a: SrgbaU8, b: SrgbaU8) -> bool {
    (a.r, a.g, a.b) == (b.r, b.g, b.b)
}

impl PickerBody<'_> {
    fn record(
        self,
        ui: &mut Recorder,
        state: &mut PickerState,
        id: WidgetId,
        PanelLook { theme, gap }: PanelLook<'_>,
    ) -> PanelEdits {
        let Self {
            color,
            alpha_on,
            pinned,
            swatches,
            texel_size,
        } = self;
        let bar = domain::length_at_least(theme.bar_thickness, 1.0);
        let chip = domain::length_at_least(theme.chip_size, 1.0);

        let picked = state.picked_model.take();
        let model = pinned.or(picked).unwrap_or_else(|| state.coords.model());
        let given = *color;
        let mut writes = state.begin(color, model);
        let ends = editor_ends(ui, id);
        if !ends && let Some(held) = state.held.take() {
            writes.write(state, held);
        }

        let mut axes = state.coords;
        let field = ColorField::new(&mut axes)
            .texel_size(texel_size)
            .style(theme)
            .id(id.with("field"))
            .show(ui);
        writes.surface(state, ends, &field, SurfacePart::Field(axes));

        let bound = *color;
        let drawn = state.coords;
        let preview = shown(state, bound, &writes);
        Panel::hstack()
            .id(id.with("bars"))
            .gap(gap)
            .size(SizeSpec::FILL_W)
            .show(ui, |ui| {
                ColorSwatch::new(preview)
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
                        let mut axes = state.coords;
                        let hue = ColorStrip::hue(&mut axes)
                            .texel_size(texel_size)
                            .style(theme)
                            .id(id.with("hue"))
                            .size((Sizing::FILL, Sizing::fixed(bar)))
                            .show(ui);
                        writes.surface(state, ends, &hue, SurfacePart::Hue(axes.hue()));
                        if alpha_on {
                            let mut translucent = preview;
                            let strip = ColorStrip::alpha(&mut translucent)
                                .texel_size(texel_size)
                                .style(theme)
                                .id(id.with("alpha"))
                                .size((Sizing::FILL, Sizing::fixed(bar)))
                                .show(ui);
                            let part = SurfacePart::Alpha(translucent.a);
                            writes.surface(state, ends, &strip, part);
                        }
                    });
            });

        let readout = shown(state, bound, &writes);
        let mut rows = Rows {
            state,
            id,
            theme,
            gap,
            writes,
        };
        rows.values_grid(ui, alpha_on, readout);
        if pinned.is_none() {
            rows.model_switch(ui);
        }
        rows.swatch_row(ui, alpha_on, swatches);

        let Rows { state, writes, .. } = rows;
        let committed = state.finish(color, writes);
        // The field and the preview record before the controls that move them.
        if state.held.is_some() || state.coords != drawn || *color != preview {
            ui.request_relayout();
        }
        PanelEdits {
            changed: *color != given,
            committed,
            color: *color,
        }
    }
}

#[derive(Debug)]
struct Rows<'a> {
    state: &'a mut PickerState,
    id: WidgetId,
    theme: &'a ColorPickerTheme,
    gap: f32,
    writes: Writes,
}

impl Rows<'_> {
    /// The hex field and six channel values, in one grid of four equal columns, so a value box
    /// changing width under a drag does not read as the row rearranging.
    #[expect(
        clippy::cast_sign_loss,
        reason = "the channel is clamped to 0..=255 before the cast"
    )]
    fn values_grid(&mut self, ui: &mut Recorder, alpha_on: bool, shown: RgbaF32) {
        let id = self.id;
        let theme = self.theme;
        let gap = self.gap;
        let quantized = shown.to_srgba8();
        let hex_id = id.with("hex");
        let shown_hex = ui.fmt(format_args!(
            "#{:02X}{:02X}{:02X}",
            quantized.r, quantized.g, quantized.b,
        ));

        let mut rgb = [
            i64::from(quantized.r),
            i64::from(quantized.g),
            i64::from(quantized.b),
        ];
        let mut opacity = number_of(self.writes.alpha, OPACITY.top);
        let mut hue = number_of(self.state.coords.hue(), HUE.top);
        let mut saturation = number_of(self.state.coords.saturation(), SATURATION.top);
        let mut value = number_of(self.state.coords.value(), VALUE.top);
        let settled = self.state.settled.color;
        let settled_coords = self.state.settled_coords();

        Grid::new()
            .id(id.with("values"))
            .cols([Track::FILL; VALUE_COLS])
            .rows([Track::HUG; 2])
            .gap(gap)
            .line_gap(gap)
            .size(SizeSpec::FILL_W)
            .show(ui, |ui| {
                Panel::vstack()
                    .id(id.with("hex-cell"))
                    .gap(LABEL_GAP)
                    .grid_cell(
                        GridCell::at(0, 0).with_span(NonZeroU16::MIN, NonZeroU16::new(2).unwrap()),
                    )
                    .size(SizeSpec::FILL_W)
                    .show(ui, |ui| {
                        Text::new("HEX")
                            .style(&theme.label.apply(&ui.theme().text))
                            .id(id.with("hex-label"))
                            .show(ui);
                        let hex = TextEdit::buffered(shown_hex)
                            .style(&theme.hex)
                            .id(hex_id)
                            .size(SizeSpec::FILL_W)
                            .show(ui);
                        // A draft parsing to the color already shown is no edit, as `#0000ff`
                        // under `#0000FF`.
                        if let Some(typed) = hex.committed_text
                            && let Ok(parsed) = typed.trim().parse::<RgbaF32>()
                            && !same_rgb(parsed.to_srgba8(), quantized)
                        {
                            self.writes.exact = Some(parsed.with_alpha(self.writes.alpha));
                            self.writes.committed = true;
                            self.writes.remember = true;
                        }
                    });

                // The cell beside the hex field shows opacity where alpha is
                // edited and the value axis otherwise, completing H, S and V.
                if alpha_on {
                    let r = self.value_cell(ui, OPACITY, &mut opacity);
                    if r.edit.changed {
                        self.writes.alpha = named(opacity, OPACITY.top, settled.a);
                        self.writes.alpha_moved = true;
                    }
                    self.writes.typed(&r);
                } else {
                    let r = self.value_cell(ui, VALUE, &mut value);
                    if r.edit.changed {
                        let value = named(value, VALUE.top, settled_coords.value());
                        self.state.coords = self.state.coords.with_value(value);
                        self.writes.axes = true;
                    }
                    self.writes.typed(&r);
                }

                let r = self.value_cell(ui, HUE, &mut hue);
                if r.edit.changed {
                    let hue = named(hue, HUE.top, settled_coords.hue());
                    self.state.coords = self.state.coords.with_hue(hue);
                    self.writes.axes = true;
                }
                self.writes.typed(&r);

                for (channel, cell) in CHANNELS.into_iter().enumerate() {
                    let r = self.value_cell(ui, cell, &mut rgb[channel]);
                    if r.edit.changed {
                        let byte = rgb[channel].clamp(0, 255) as u8;
                        self.writes.exact = Some(
                            with_channel(shown, settled, channel, byte)
                                .with_alpha(self.writes.alpha),
                        );
                    }
                    self.writes.typed(&r);
                }

                let r = self.value_cell(ui, SATURATION, &mut saturation);
                if r.edit.changed {
                    let saturation = named(saturation, SATURATION.top, settled_coords.saturation());
                    self.state.coords = self.state.coords.with_saturation(saturation);
                    self.writes.axes = true;
                }
                self.writes.typed(&r);
            });
    }

    fn value_cell(&self, ui: &mut Recorder, cell: ValueCell, value: &mut i64) -> CellWrite {
        let theme = self.theme;
        let value_id = value_id(self.id, &cell);
        let cell_id = self.id.with(&cell.caption[..1]);
        // Read before the show, which closes an editor on its commit.
        let editing = DragValue::is_editing(ui, value_id);
        let mut edit = Panel::vstack()
            .id(cell_id)
            .gap(LABEL_GAP)
            .grid_cell(cell.cell)
            .size(SizeSpec::FILL_W)
            .show(ui, |ui| {
                Text::new(cell.caption)
                    .style(&theme.label.apply(&ui.theme().text))
                    .id(cell_id.with("label"))
                    .show(ui);
                DragValue::new(value)
                    .range(0.0..=f64::from(cell.top))
                    .style(&theme.value)
                    .id(value_id)
                    .size(SizeSpec::FILL_W)
                    .show(ui)
            })
            .inner;
        let open = DragValue::is_editing(ui, value_id);
        let reverted = editing && !open && !edit.committed && !edit.response.disabled;
        edit.changed &= !reverted;
        CellWrite {
            edit,
            pick: editing || edit.response.left.released(),
            reverted,
            live: open || edit.response.left.held(),
        }
    }

    fn model_switch(&self, ui: &mut Recorder) {
        let id = self.id;
        let gap = self.gap;
        let shown = self.state.coords.model();
        let switch = RadioGroup::new(&shown)
            .axis(Axis::X)
            .id(id.with("models"))
            .gap(gap)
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
    fn swatch_row(&mut self, ui: &mut Recorder, alpha_on: bool, swatches: SwatchRow<'_>) {
        let id = self.id;
        let theme = self.theme;
        let colors: &[RgbaF32] = match swatches {
            SwatchRow::None => return,
            SwatchRow::History => self.state.history.colors(),
            SwatchRow::Fixed(colors) => colors,
        };
        let mut picked = None;
        Panel::wrap_hstack()
            .id(id.with("swatches"))
            .gap(self.gap)
            .size(SizeSpec::FILL_W)
            .show(ui, |ui| {
                for (idx, color) in colors.iter().enumerate() {
                    if ColorSwatch::new(*color)
                        .style(theme)
                        .id(id.with("swatch").with(idx))
                        .show(ui)
                        .left
                        .clicked()
                    {
                        picked = Some(*color);
                    }
                }
            });
        if let Some(color) = picked {
            let color = if alpha_on {
                color
            } else {
                color.with_alpha(self.writes.alpha)
            };
            self.writes.exact = Some(color);
            self.writes.alpha = color.a;
            self.writes.committed = true;
            self.writes.remember = true;
        }
    }
}

/// Takes a pick of the model switch.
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
        _: &mut UiCommands,
        _: &mut Vec<Infallible>,
    ) {
        if let Edit::Committed(model) = *edit {
            state.picked_model = Some(model);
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
