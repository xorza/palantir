//! The chip that opens a color picker popup.

use std::rc::Rc;

use crate::primitives::color::RgbaF32;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::math::domain;
use crate::theme::color_picker::ColorPickerTheme;
use crate::ui::behavior::Hears;
use crate::ui::commands::UiCommands;
use crate::ui::edit::Edit;
use crate::ui::recorder::Recorder;
use crate::ui::window::Window;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::configure::ConfigureDefaults;
use crate::widgets::color_picker::ColorPicker;
use crate::widgets::color_swatch::ColorSwatch;
use crate::widgets::popup::popup_trigger::PopupTrigger;
use crate::widgets::popup::trigger_row::{Opening, TriggerRow};

/// The picker the panel of a button last showed.
#[derive(Clone, Copy, Debug)]
struct OpenPanel(WidgetId);

/// Hands on what the panel makes as the button's own.
#[derive(Debug)]
struct PassesOn;

impl Hears for PassesOn {
    type Heard = Edit<RgbaF32>;
    type State = ();
    type Event = Edit<RgbaF32>;

    fn hear(
        &mut self,
        (): &mut (),
        edit: &Edit<RgbaF32>,
        _: &Window,
        _: &mut UiCommands,
        edits: &mut Vec<Edit<RgbaF32>>,
    ) {
        edits.push(*edit);
    }
}

/// A color chip that opens a [`ColorPicker`] popup when clicked.
///
/// The picker is configured as usual and handed over whole. Click outside or Esc closes it;
/// there is no revert, since every gesture inside already committed. The popup is the trigger's
/// [`PopupTrigger::popup_id`], and the picker defaults to `id.with("picker")`.
///
/// ```
/// # use palantir::{ColorButton, ColorPicker, RgbaF32, SwatchRow, Ui};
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
    /// the picker wins.
    #[track_caller]
    pub fn new(picker: ColorPicker<'a>) -> Self {
        Self {
            swatch: ColorSwatch::new(picker.color()),
            picker,
            style: None,
        }
    }

    /// Per-instance override of [`Theme::color_picker`](crate::Theme::color_picker) for the chip and
    /// the popup. The picker keeps the style it was handed with.
    pub fn style(mut self, s: impl Into<Option<&'a ColorPickerTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// Records the button.
    #[track_caller]
    pub fn show(self, ui: &mut Recorder) -> Response<Edit<RgbaF32>> {
        // `Rc` bump so the popup can borrow chrome across the `&mut Recorder` the chip's record takes.
        let theme = Rc::clone(ui.theme());
        let slot = self.style.unwrap_or(&theme.color_picker);
        let side = domain::length_at_least(slot.chip_size, 1.0);
        let mut swatch = self.swatch;
        let id = swatch.resolve(ui);
        let picker = self.picker.default_id(id.with("picker"));
        // An open panel may be ahead of an app that takes a color only on its commit.
        let shown = match ui.state(id) {
            Some(&OpenPanel(panel)) if ColorButton::is_open(ui, id) => {
                ColorPicker::shown_color(ui, panel, picker.color())
            }
            _ => picker.color(),
        };
        let response = swatch
            .color(shown)
            .style(slot)
            .default_size((Sizing::fixed(side), Sizing::fixed(side)))
            .show(ui);
        PopupTrigger::on(&response)
            .style(&slot.popup)
            .show_as::<_, ColorButton<'static>, _>(ui, |ui| {
                let panel = picker.show(ui).id;
                ui.set_state(id, OpenPanel(panel));
                ui.hear(panel, id, PassesOn);
            });
        response.making()
    }
}

/// Driving a color button's panel from outside, by the button's id.
impl ColorButton<'static> {
    /// Open the panel of the color button `id`, e.g. from a keyboard shortcut.
    pub fn open(commands: &mut UiCommands, id: WidgetId) {
        TriggerRow::<Self>::open(commands, id, Opening::Below);
    }

    /// Close the panel of the color button `id`.
    pub fn close(commands: &mut UiCommands, id: WidgetId) {
        TriggerRow::<Self>::close(commands, id);
    }

    /// Whether the panel of the color button `id` is open. Allocates no row.
    pub fn is_open(window: &Window, id: WidgetId) -> bool {
        TriggerRow::<Self>::is_open(window, id)
    }
}

impl Configure for ColorButton<'_> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.swatch.configure()
    }
}

#[cfg(test)]
mod tests;
