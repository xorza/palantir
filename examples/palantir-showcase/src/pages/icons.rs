//! Icons: SVGs drawn sharp at any size, their color, and the pointer's own shapes.

use palantir::{
    Align, Assets, ColorButton, ColorPicker, Configure, CursorIcon, IconHandle, IconPaint, IconSet,
    IconTable, Panel, RgbaF32, Sense, Shape, Text,
};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, figure, knob, row, tray};
use crate::style::{self, ORANGE};

const SOURCE: Source = Source {
    file: "pages/icons.rs",
    text: include_str!("icons.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    /// Held, as its icons go with it.
    _set: IconSet,
    save: IconHandle,
    folder: IconHandle,
    file: IconHandle,
    wide: IconHandle,
    size: f32,
    color: RgbaF32,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    Size(f32),
    Color(RgbaF32),
}

impl State {
    pub(crate) fn load(assets: &mut Assets) -> Self {
        let table = IconTable::from_svgs([
            ("save", SAVE_SVG),
            ("folder", FOLDER_SVG),
            ("file", FILE_SVG),
            ("wide", WIDE_SVG),
        ]);
        let set = assets.load_icons(table.expect("the app's icons are SVGs"));
        let icon = |name| set.by_name(name).expect("the table has the icon");
        Self {
            save: icon("save"),
            folder: icon("folder"),
            file: icon("file"),
            wide: icon("wide"),
            _set: set,
            size: 96.0,
            color: ORANGE,
        }
    }

    pub(crate) const fn update(&mut self, edit: Edit) {
        match edit {
            Edit::Size(size) => self.size = size,
            Edit::Color(color) => self.color = color,
        }
    }
}

const ONE: Demo = Demo::new("Size and color", SOURCE, "fn one")
    .about("Each size is drawn from the SVG anew, so its edges stay sharp. An icon of one color takes yours.")
    .drawing(160.0, 160.0);
const SIZES: Demo = Demo::new("From small to large", SOURCE, "fn sizes").figures();
const ART: Demo = Demo::new("What an SVG may hold", SOURCE, "fn art").figures();
const FADED: Demo = Demo::new("Turned off", SOURCE, "fn faded")
    .about("An icon of many colors keeps them. It can lose their hue, and fade.")
    .figures();
const POINTERS: Demo = Demo::new("The pointer", SOURCE, "fn pointers")
    .about("Move over each: the system shows its own shape for the name.");

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    let state = &app.pages.icons;
    ONE.show_with(
        ui,
        app,
        |ui| one(ui, state),
        |ui| {
            knob(ui, "Size", state.size, 12.0..=160.0, " px", |v| {
                Action::Icons(Edit::Size(v))
            });
            row(ui, |ui| {
                Text::new("Color").color(style::colors(ui).dim).show(ui);
                ColorButton::new(ColorPicker::new(state.color))
                    .show(ui)
                    .on_change(ui, |color| Action::Icons(Edit::Color(color)));
            });
        },
    );
    SIZES.show(ui, app, |ui| sizes(ui, state));
    ART.show(ui, app, |ui| art(ui, state));
    FADED.show(ui, app, |ui| faded(ui, state));
    POINTERS.show(ui, app, pointers);
}

fn one(ui: &mut Ui, state: &State) {
    Panel::zstack()
        .size(state.size)
        .align(Align::CENTER)
        .show(ui, |ui| {
            ui.add_shape(Shape::rect(), IconPaint::new(state.file).tint(state.color));
        });
}

fn sizes(ui: &mut Ui, state: &State) {
    for (size, caption) in [
        (16.0, "16 px"),
        (24.0, "24 px"),
        (32.0, "32 px"),
        (48.0, "48 px"),
        (96.0, "96 px"),
    ] {
        figure(ui, caption, (size, size), |ui| {
            ui.add_shape(Shape::rect(), IconPaint::new(state.save));
        });
    }
}

fn art(ui: &mut Ui, state: &State) {
    for (icon, caption) in [
        (state.save, "Gradients and a clip"),
        (state.folder, "A soft shadow"),
        (state.wide, "Twice as wide as high"),
    ] {
        figure(ui, caption, (110.0, 110.0), |ui| {
            ui.add_shape(Shape::rect(), IconPaint::new(icon));
        });
    }
}

fn faded(ui: &mut Ui, state: &State) {
    let half = RgbaF32::WHITE.with_alpha(0.5);
    let icon = IconPaint::new(state.save);
    for (paint, caption) in [
        (icon, "As it is"),
        (icon.tint(half), "Faded"),
        (icon.desaturate(true), "Without hue"),
        (icon.desaturate(true).tint(half), "Both"),
    ] {
        figure(ui, caption, (80.0, 80.0), |ui| {
            ui.add_shape(Shape::rect(), paint);
        });
    }
}

fn pointers(ui: &mut Ui) {
    row(ui, |ui| {
        for (cursor, name) in [
            (CursorIcon::Pointer, "Pointer"),
            (CursorIcon::Text, "Text"),
            (CursorIcon::Grab, "Grab"),
            (CursorIcon::Grabbing, "Grabbing"),
            (CursorIcon::Move, "Move"),
            (CursorIcon::Crosshair, "Crosshair"),
            (CursorIcon::EwResize, "EwResize"),
            (CursorIcon::NsResize, "NsResize"),
            (CursorIcon::NotAllowed, "NotAllowed"),
        ] {
            let area = Panel::zstack()
                .id_salt(name)
                .size((112.0, 48.0))
                .child_align(Align::CENTER)
                .sense(Sense::HOVER)
                .chrome(tray(ui))
                .show(ui, |ui| {
                    Text::new(name).show(ui);
                });
            if area.response.is_hovered() {
                ui.request_cursor(cursor);
            }
        }
    });
}

/// Flat fills over a gradient, inside a clip path.
const SAVE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
<defs>
<linearGradient id="b" x1="0" y1="0" x2="0" y2="1">
<stop offset="0" stop-color="#5b9cf8"/><stop offset="1" stop-color="#1b4fa8"/>
</linearGradient>
<clipPath id="c"><rect x="2" y="2" width="20" height="20" rx="2.5"/></clipPath>
</defs>
<g clip-path="url(#c)">
<path d="M2 4a2 2 0 0 1 2-2h13l5 5v13a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2Z" fill="url(#b)"/>
<rect x="7" y="2" width="10" height="7" fill="#e8eefc"/>
<rect x="13" y="3" width="2" height="5" fill="#31456b"/>
<rect x="6" y="13" width="12" height="9" fill="#f7faff"/>
<rect x="8" y="15.5" width="8" height="1.4" fill="#9fb4d8"/>
<rect x="8" y="18" width="8" height="1.4" fill="#9fb4d8"/>
</g></svg>"##;

/// With a soft shadow, a filter: 10 to 20 times as slow to raster as the others, once for each size.
const FOLDER_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
<defs>
<filter id="s" x="-40%" y="-40%" width="180%" height="180%">
<feGaussianBlur in="SourceAlpha" stdDeviation="0.7"/><feOffset dy="0.7" result="o"/>
<feMerge><feMergeNode in="o"/><feMergeNode in="SourceGraphic"/></feMerge>
</filter>
<radialGradient id="g" cx="35%" cy="28%" r="85%">
<stop offset="0" stop-color="#ffdc93"/><stop offset="1" stop-color="#e08a1f"/>
</radialGradient>
</defs>
<g filter="url(#s)">
<path d="M3 6a2 2 0 0 1 2-2h4.5l2 2H19a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z" fill="url(#g)"/>
<path d="M3 18.2 6.2 11H22l-3.2 7.2Z" fill="#ffefcb"/>
</g></svg>"##;

/// Of one color, so it takes the whole color it is drawn in, and not its alpha alone.
const FILE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
<path d="M6 2h8l5 5v15H6Z" fill="none" stroke="#fff" stroke-width="1.8" stroke-linejoin="round"/>
<path d="M14 2v5h5" fill="none" stroke="#fff" stroke-width="1.8" stroke-linejoin="round"/>
<path d="M12 11v7M8.5 14.5h7" fill="none" stroke="#fff" stroke-width="1.8" stroke-linecap="round"/>
</svg>"##;

/// Twice as wide as high.
const WIDE_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 16">
<rect width="32" height="16" rx="3" fill="#2b3c5e"/>
<circle cx="8" cy="8" r="4" fill="#6ee7c8"/><circle cx="20" cy="8" r="4" fill="#f0a5d0"/>
<rect x="26" y="4" width="3" height="8" rx="1.5" fill="#facc15"/>
</svg>"##;
