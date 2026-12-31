//! The bar over every view: the app's name, a tab for each view of the work, the night's clock, and
//! the way to the settings.

use palantir::{
    Button, Chrome, Configure, Panel, SizeSpec, Sizing, Slider, TabItem, TabKey, TabStrip, Text,
    VAlign, WidgetsTheme, fmt,
};

use crate::action::{Action, Ui};
use crate::look::{Look, M};
use crate::night::{Clock, HOURS, Night, NightAction};
use crate::view::View;

pub(crate) fn show(ui: &mut Ui, shown: View, night: &Night) {
    let look = ui.theme_part::<Look>();
    let quiet = ui.theme_part::<WidgetsTheme>().menu_bar.title.clone();
    Panel::hstack()
        .id_salt("bar")
        .size(SizeSpec::FILL_W)
        .padding((M.space.xl, 0.0, M.space.lg, 0.0))
        .gap(M.space.lg)
        .chrome(Chrome::new(look.surround))
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            Text::new("First Light")
                .style(&look.text.strong)
                .margin(OVER)
                .show(ui);
            let tabs =
                View::TABS.map(|view| TabItem::new(TabKey::of(view), ui.intern(view.label())));
            TabStrip::new(&tabs)
                .selected_idx(View::TABS.iter().position(|&view| view == shown))
                .align(VAlign::Bottom)
                .show(ui, |ui, chip| chip.show_label(ui))
                .on_change(ui, |tab| Action::Show(View::TABS[tab]));
            clock(ui, &look, night);
            Button::new()
                .label(View::Settings.label())
                .style(&quiet)
                .margin(OVER)
                .selected(shown == View::Settings)
                .show(ui)
                .on_click(ui, |_| Action::Show(View::Settings));
        });
}

/// Play the night or stop it, drag to any hour of it, and read the hour.
fn clock(ui: &mut Ui, look: &Look, night: &Night) {
    if night.is_playing() {
        ui.request_repaint();
    }
    Panel::hstack()
        .id_salt("clock")
        .margin(OVER)
        .gap(M.space.md)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            let label = if night.is_playing() { "Pause" } else { "Play" };
            Button::new()
                .label(label)
                .min_size((PLAY_W, 0.0))
                .show(ui)
                .on_click(ui, |_| Action::Night(NightAction::Toggle));
            Slider::new(night.at(), 0.0..=f64::from(HOURS))
                .size((SLIDER_W, Sizing::HUG))
                .show(ui)
                .on_change(ui, |at| Action::Night(NightAction::Seek(at)));
            let Clock { hour, minute } = Clock::at(night.at());
            let hour = fmt!(ui, "{hour:02}:{minute:02}");
            Text::new(hour).style(&look.text.mono).show(ui);
        });
}

/// The play button's width, as wide for either label.
const PLAY_W: f32 = 64.0;
const SLIDER_W: f32 = 260.0;

/// What the strip keeps over its chips, so all beside them stands on one line with their labels.
const OVER: (f32, f32, f32, f32) = (0.0, M.space.xs, 0.0, 0.0);
