//! The chip that opens a color picker popup.

use crate::domain;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::color_picker::ColorPicker;
use crate::widgets::color_picker::color_picker_theme::ColorPickerTheme;
use crate::widgets::color_swatch::ColorSwatch;
use crate::widgets::edit::Edit;
use crate::widgets::popup::popup_trigger::PopupTrigger;
use crate::widgets::popup::trigger_row::{Opening, TriggerKind};
use crate::widgets::valid;
use palantir_core::widget::{ConfigureDefaults, Recorder, Widget};
use palantir_core::{Configure, Recording, Response, RgbaF32, UiCommands, WidgetId, Window};

/// The picker the panel of a button last showed.
#[derive(Clone, Copy, Debug, Default)]
struct OpenPanel(Option<WidgetId>);

const KIND: TriggerKind = TriggerKind::of::<ColorButton<'static>>();

/// A color chip that opens a [`ColorPicker`] popup when clicked.
///
/// The picker is configured as usual and handed over whole. Click outside or Esc closes it;
/// there is no revert, since every gesture inside already committed. The popup is
/// [`ColorButton::panel_id`], and the picker defaults to `id.with("picker")`.
///
/// ```
/// # use palantir_core::{RgbaF32, Ui};
/// # use palantir_widgets::{ColorButton, ColorPicker, SwatchRow};
/// # enum Action { Tint(RgbaF32) }
/// # fn f(ui: &mut Ui<Action>, color: RgbaF32) {
/// let picker = ColorPicker::new(color).alpha(true).swatches(SwatchRow::History);
/// ColorButton::new(picker).show(ui).on_change(ui, Action::Tint);
/// # }
/// ```
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct ColorButton<'a> {
    /// The chip: a swatch of the picker's color at the theme's `chip_size`.
    swatch: ColorSwatch<'a>,
    picker: ColorPicker<'a>,
    style: Option<&'a ColorPickerTheme>,
}

impl<'a> ColorButton<'a> {
    /// A chip that opens `picker`. The picker's id defaults to `id.with("picker")`; one set on
    /// the picker wins. The chip is by default a square of its theme's swatch size.
    #[track_caller]
    pub fn new(picker: ColorPicker<'a>) -> Self {
        Self {
            swatch: ColorSwatch::new(picker.color()),
            picker,
            style: None,
        }
    }

    /// Per-instance override of [`WidgetsTheme::color_picker`] for the
    /// chip and the popup. The picker keeps the style it was handed with.
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a ColorPickerTheme>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// Records the button.
    #[track_caller]
    pub fn show(self, ui: &mut Recorder) -> Response<Edit<RgbaF32>> {
        // `Rc` bump so the popup can borrow chrome across the `&mut Recorder` the chip's record takes.
        let theme = ui.theme_part::<WidgetsTheme>();
        let slot = self.style.unwrap_or(&theme.color_picker);
        let side = domain::length_at_least(slot.chip_size, 1.0);
        let mut swatch = self.swatch;
        let id = swatch.resolve(ui);
        let picker = self.picker.default_id(id.with("picker"));
        // An open panel may be ahead of an app that takes a color only on its commit.
        let shown = match ui.state(id) {
            Some(&OpenPanel(Some(panel))) if ColorButton::is_open(ui, id) => {
                ColorPicker::shown_color(ui, panel, picker.color())
            }
            _ => picker.color(),
        };
        let response = swatch
            .color(shown)
            .style(self.style)
            .default_size(side)
            .show(ui);
        let response = response.making();
        PopupTrigger::on(&response)
            .id(ColorButton::panel_id(id))
            .style(&slot.popup)
            .show_as(ui, KIND, |ui: &mut Recorder| {
                let panel = picker.show(ui);
                ui.with_state::<OpenPanel, _>(id, |_, open| open.0 = Some(panel.id));
                response.pass_events(ui, &panel);
            });
        response
    }
}

/// Driving a color button's panel from outside, by the button's id.
impl ColorButton<'static> {
    /// The popup of the color button `id`, apart from one a [`PopupTrigger`] hangs on the button.
    pub fn panel_id(id: WidgetId) -> WidgetId {
        id.with("panel")
    }

    /// Open the panel of the color button `id`, e.g. from a keyboard shortcut.
    pub fn open(commands: &mut UiCommands, id: WidgetId) {
        KIND.open(commands, id, Opening::Below);
    }

    /// Close the panel of the color button `id`.
    pub fn close(commands: &mut UiCommands, id: WidgetId) {
        KIND.close(commands, id);
    }

    /// Whether the panel of the color button `id` is open. Allocates no row.
    pub fn is_open(window: &Window, id: WidgetId) -> bool {
        KIND.is_open(window, id)
    }
}

impl Configure for ColorButton<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.swatch.configure()
    }
}

#[cfg(test)]
mod tests;
