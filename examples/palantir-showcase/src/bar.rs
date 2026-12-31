//! The bar that floats over every page: where a person is, the search, and how the app looks.

use palantir::{
    Assets, Button, ColorScheme, Configure, Corners, Fit, FontWeight, IconHandle, IconPaint,
    IconSet, IconTable, Panel, Preference, Rect, RgbaF32, Shape, SizeSpec, Sizing, Spacing, Text,
    TextEdit, TextStyleOverrides, Tooltip, VAlign, WidgetId, WidgetsTheme,
};

use crate::app::{Action, Showcase, Ui};
use crate::look::{self, Edit};
use crate::pages::PAGES;
use crate::style;

pub(crate) const HEIGHT: f32 = 52.0;
const CONTROL: f32 = 36.0;

pub(crate) fn search_id() -> WidgetId {
    WidgetId::from_hash("showcase::bar::search")
}

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    style::glass(ui, "bar", (Sizing::FILL, HEIGHT), HEIGHT / 2.0, |ui| {
        Panel::hstack()
            .size(SizeSpec::FILL)
            .padding((20.0, 0.0, 8.0, 0.0))
            .gap(12.0)
            .child_align(VAlign::Center)
            .show(ui, |ui| {
                place(ui, app.page);
                search(ui, app);
                scheme_button(ui, &app.icons);
                let label = style::flat_button(ui, CONTROL / 2.0, TextStyleOverrides::NONE);
                let look = Button::new()
                    .label("Look")
                    .style(&label)
                    .size((64.0, CONTROL))
                    .show(ui);
                look::sheet(ui, app, &look);
            });
    });
}

/// The group and the name of the page.
fn place(ui: &mut Ui, page: usize) {
    let page = &PAGES[page];
    Panel::hstack()
        .id_salt("place")
        .size(SizeSpec::FILL_W)
        .show(ui, |ui| {
            if let Some(group) = page.group {
                Text::new(group.name()).font_size(15.0).show(ui);
                Text::new("  /  ").font_size(15.0).show(ui);
            }
            Text::new(page.name)
                .font_size(15.0)
                .weight(FontWeight::SEMI_BOLD)
                .show(ui);
        });
}

/// Enter opens the first page it finds; Escape empties it.
fn search(ui: &mut Ui, app: &Showcase) {
    let mut style = ui.theme_part::<WidgetsTheme>().text_edit.clone();
    let looks = &mut style.looks;
    for look in [&mut looks.normal, &mut looks.hovered, &mut looks.active] {
        look.chrome.corners = Corners::all(CONTROL / 2.0);
    }
    let ink = style::colors(ui).dim;
    Panel::zstack()
        .id_salt("search")
        .size((280.0, CONTROL))
        .show(ui, |ui| {
            TextEdit::new(&app.search)
                .id(search_id())
                .placeholder("Find a page  (Ctrl K)")
                .style(&style)
                .padding(Spacing::new(36.0, 8.0, 14.0, 8.0))
                .size(SizeSpec::FILL)
                .show(ui)
                .on_change(ui, Action::Search)
                .on_end(ui, Action::EndSearch);
            icon(ui, app.icons.find, Rect::new(12.0, 10.0, 16.0, 16.0), ink);
        });
}

/// Turn to the other scheme.
fn scheme_button(ui: &mut Ui, icons: &Icons) {
    let (sign, other, about) = match ui.color_scheme() {
        ColorScheme::Dark => (icons.sun, ColorScheme::Light, "Turn the light on"),
        ColorScheme::Light => (icons.moon, ColorScheme::Dark, "Turn the light off"),
    };
    let ink = style::colors(ui).ink;
    let round = style::flat_button(ui, CONTROL / 2.0, TextStyleOverrides::NONE);
    let button = Button::new()
        .id_salt("scheme")
        .style(&round)
        .padding(0.0)
        .size(CONTROL)
        .show_with(ui, |ui, _| {
            icon(ui, sign, Rect::new(9.0, 9.0, 18.0, 18.0), ink);
        })
        .response;
    button.on_click(ui, move |_| {
        Action::Look(Edit::Scheme(Preference::Fixed(other)))
    });
    Tooltip::on(&button, about).show(ui);
}

fn icon(ui: &mut Ui, icon: IconHandle, at: Rect, ink: RgbaF32) {
    ui.add_shape(
        Shape::rect().at(at),
        IconPaint::new(icon).fit(Fit::Fill).tint(ink),
    );
}

#[derive(Debug)]
pub(crate) struct Icons {
    #[expect(dead_code, reason = "held so its icons stay loaded")]
    set: IconSet,
    find: IconHandle,
    sun: IconHandle,
    moon: IconHandle,
}

impl Icons {
    pub(crate) fn load(assets: &mut Assets) -> Self {
        let icons = [("find", FIND_SVG), ("sun", SUN_SVG), ("moon", MOON_SVG)];
        let table = IconTable::from_svgs(icons).expect("each is a readable SVG");
        let set = assets.load_icons(table);
        let handle = |name| set.by_name(name).expect("the set holds it");
        Self {
            find: handle("find"),
            sun: handle("sun"),
            moon: handle("moon"),
            set,
        }
    }
}

const FIND_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
<circle cx="10.5" cy="10.5" r="6.5" fill="none" stroke="#fff" stroke-width="2"/>
<path d="M15.5 15.5l5 5" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round"/>
</svg>"##;

const SUN_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
<circle cx="12" cy="12" r="4" fill="none" stroke="#fff" stroke-width="2"/>
<path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round"/>
</svg>"##;

const MOON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
<path d="M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z" fill="none" stroke="#fff" stroke-width="2" stroke-linejoin="round"/>
</svg>"##;
