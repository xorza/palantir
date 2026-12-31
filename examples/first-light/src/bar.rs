//! The bar over every view: the app's name, the three views, and the way to the settings.

use palantir::{
    Axis, Button, Configure, HAlign, Panel, RadioGroup, RadioLook, Sizing, Text, VAlign,
};

use crate::app::{Action, Ui, View};
use crate::look;

pub(crate) fn show(ui: &mut Ui, shown: View, sheet_open: bool) {
    Panel::hstack()
        .width(Sizing::FILL)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            Text::new("First Light")
                .style(&look::HEAD)
                .width(Sizing::FILL)
                .margin((8.0, 0.0, 0.0, 0.0))
                .show(ui);
            RadioGroup::new(&shown)
                .look(RadioLook::Segment(None))
                .axis(Axis::X)
                .size((300.0, 40.0))
                .show(ui, |ui, options| {
                    for view in View::ALL {
                        options.option(view).label(view.label()).show(ui);
                    }
                })
                .on_change(ui, Action::Show);
            // As wide as the name, so the views stand in the middle.
            Panel::vstack().width(Sizing::FILL).show(ui, |ui| {
                Button::new("Settings")
                    .height(40.0)
                    .selected(sheet_open)
                    .align(HAlign::Right)
                    .show(ui)
                    .on_click(ui, |_| Action::ToggleSheet);
            });
        });
}
