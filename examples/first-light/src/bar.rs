//! The bar over every view: the app's name, a tab for each view of the work, and the way to the
//! settings.

use palantir::{
    Button, Chrome, Configure, Panel, SizeSpec, TabItem, TabKey, TabStrip, Text, VAlign,
    WidgetsTheme,
};

use crate::action::{Action, Ui};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::view::View;

pub(crate) fn show(ui: &mut Ui, k: Kit, shown: View) {
    let quiet = ui.theme_part::<WidgetsTheme>().menu_bar.title.clone();
    Panel::hstack()
        .id_salt("bar")
        .size(SizeSpec::FILL_W)
        .padding((M.space.xl, 0.0, M.space.lg, 0.0))
        .gap(M.space.lg)
        .chrome(Chrome::new(k.t.surround))
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            // The strip keeps this over its chips, so the labels beside them stand on one line.
            let over = (0.0, M.space.xs, 0.0, 0.0);
            Text::new("First Light")
                .style(&k.t.strong())
                .margin(over)
                .show(ui);
            let tabs =
                View::TABS.map(|view| TabItem::new(TabKey::of(view), ui.intern(view.label())));
            TabStrip::new(&tabs)
                .selected_idx(View::TABS.iter().position(|&view| view == shown))
                .align(VAlign::Bottom)
                .show(ui, |ui, chip| chip.show_label(ui))
                .on_change(ui, |tab| Action::Show(View::TABS[tab]));
            Button::new()
                .label(View::Settings.label())
                .style(&quiet)
                .margin(over)
                .selected(shown == View::Settings)
                .show(ui)
                .on_click(ui, |_| Action::Show(View::Settings));
        });
}
