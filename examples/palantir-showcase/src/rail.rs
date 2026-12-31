//! The rail: every page, by its group. While something is searched it lists what that finds.

use palantir::{
    Align, Axis, BarMode, Button, ButtonTheme, Chrome, Configure, FontWeight, Panel, Scroll,
    Sizing, Text, TextStyleOverrides, WidgetId,
};

use crate::app::{Action, Showcase, Ui};
use crate::pages::{HOME, PAGES};
use crate::style;

pub(crate) const WIDTH: f32 = 232.0;

pub(crate) fn list_id() -> WidgetId {
    WidgetId::from_hash("showcase::rail::list")
}

pub(crate) fn item_id(page: usize) -> WidgetId {
    WidgetId::from_hash(("showcase::rail", PAGES[page].name))
}

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    let colors = style::colors(ui);
    Panel::vstack()
        .id_salt("rail")
        .size((WIDTH, Sizing::FILL))
        .padding((12.0, 12.0, 0.0, 0.0))
        .gap(4.0)
        .chrome(Chrome::new(colors.rail))
        .show(ui, |ui| {
            let bold = TextStyleOverrides::NONE
                .with_font_size(19.0)
                .with_weight(FontWeight::BOLD);
            Button::new()
                .id(item_id(HOME))
                .label("palantir")
                .style(&style::flat_button(ui, 8.0, bold))
                .text_align(Align::LEFT)
                .size((Sizing::FILL, 34.0))
                .margin((0.0, 0.0, 12.0, 0.0))
                .show(ui)
                .on_click(ui, |_| Action::Open(HOME));
            let style = style::flat_button(ui, 8.0, TextStyleOverrides::NONE.with_font_size(14.0));
            Scroll::vertical()
                .id(list_id())
                .size((Sizing::FILL, Sizing::FILL))
                .bar_mode(BarMode::Overlay)
                .padding((0.0, 0.0, 12.0, 12.0))
                .arrow_focus(Axis::Y)
                .show(ui, |ui| {
                    let mut group = None;
                    for page in app.found() {
                        if group != PAGES[page].group {
                            group = PAGES[page].group;
                            let name = group.map_or("", |group| group.name());
                            Text::new(name)
                                .id_salt(name)
                                .font_size(12.0)
                                .weight(FontWeight::SEMI_BOLD)
                                .color(colors.dim)
                                .margin((12.0, 9.0, 0.0, 3.0))
                                .show(ui);
                        }
                        item(ui, app, page, &style);
                    }
                    if group.is_none() {
                        Text::new("No page has that")
                            .color(colors.dim)
                            .margin((12.0, 9.0, 0.0, 0.0))
                            .show(ui);
                    }
                });
        });
}

fn item(ui: &mut Ui, app: &Showcase, page: usize, style: &ButtonTheme) {
    Button::new()
        .id(item_id(page))
        .label(PAGES[page].name)
        .style(style)
        .selected(page == app.page)
        .text_align(Align::LEFT)
        .size((Sizing::FILL, 27.0))
        .show(ui)
        .on_click(ui, move |_| Action::Open(page));
}
