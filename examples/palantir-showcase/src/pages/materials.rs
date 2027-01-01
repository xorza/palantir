//! Materials: what a pane does to the picture under it.

use palantir::glam::Vec2;
use palantir::widget::Recorder;
use palantir::{
    Align, Border, Button, Configure, FontWeight, Gradient, Lens, Material, Menu, MenuItem, Paint,
    Panel, PopupTrigger, Preference, Reduction, RgbaF32, Shape, Sizing, Switch, Text, TextWrap,
    WidgetId,
};

use crate::app::{self, Action, Showcase};
use crate::demo::{CONTROLS_WIDTH, Demo, Source, choice, knob, note};
use crate::look;
use crate::style::{BLUE, GREEN, INK_ON_COLOR, ORANGE, RED, VIOLET};

type Ui = palantir::Ui<Edit>;

pub(crate) const POPUP_BUTTON: WidgetId = WidgetId::named("showcase::materials::popup");

const SOURCE: Source = Source {
    file: "pages/materials.rs",
    text: include_str!("materials.rs"),
};

#[derive(Debug)]
pub(crate) struct State {
    kind: Kind,
    blur: f32,
    fill: f32,
    is_held: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Blur,
    Frosted,
    Glass,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    Kind(Kind),
    Blur(f32),
    Fill(f32),
    Held(bool),
}

impl Default for State {
    fn default() -> Self {
        Self {
            kind: Kind::Frosted,
            blur: 16.0,
            fill: 0.3,
            is_held: true,
        }
    }
}

impl State {
    pub(crate) const fn update(&mut self, edit: Edit) {
        match edit {
            Edit::Kind(kind) => {
                self.kind = kind;
                // Glass bends what it shows, which a blur would hide.
                self.blur = match kind {
                    Kind::Blur | Kind::Frosted => 16.0,
                    Kind::Glass => 1.0,
                };
            }
            Edit::Blur(blur) => self.blur = blur,
            Edit::Fill(fill) => self.fill = fill,
            Edit::Held(on) => self.is_held = on,
        }
    }
}

/// The word in the picture of `demo`.
fn letters(demo: Demo) -> WidgetId {
    WidgetId::from_hash(("showcase::materials::letters", demo.title))
}

const PANE: Demo = Demo::new("A pane over a picture", SOURCE, "fn pane").whole(340.0);
const FLOATS: Demo = Demo::new("On a popup and a menu", SOURCE, "fn floats")
    .about("The theme gives both a material. Press the button, or right-click the picture.")
    .whole(260.0);
const PLAIN: Demo = Demo::new("With less transparency", SOURCE, "fn plain")
    .about("A person can ask the system for less. Then nothing blurs, and a pane paints a plain color you name.")
    .whole(260.0);

/// The last switch sets what is the whole app's, so the map is around the rest alone.
pub(crate) fn show(ui: &mut app::Ui, app: &Showcase) {
    const KINDS: [(Kind, &str); 3] = [
        (Kind::Blur, "Blur"),
        (Kind::Frosted, "Frosted"),
        (Kind::Glass, "Glass"),
    ];
    let state = &app.pages.materials;
    let width = app::page_width(ui);
    ui.map(Action::Materials, |ui| {
        PANE.show_with(
            ui,
            |ui| {
                picture(ui, PANE, width - CONTROLS_WIDTH);
                pane(ui, state);
            },
            |ui| {
                choice(ui, "Material", state.kind, &KINDS, Edit::Kind);
                knob(ui, "Blur", state.blur, 0.0..=40.0, " px", Edit::Blur);
                knob(ui, "Fill", state.fill, 0.0..=0.9, "", Edit::Fill);
                Switch::new(state.is_held)
                    .label("Keep the text readable")
                    .show(ui)
                    .on_change(ui, Edit::Held);
            },
        );
        FLOATS.show(ui, |ui| {
            picture(ui, FLOATS, width);
            floats(ui);
        });
    });
    let less = Preference::Fixed(Reduction::Reduced);
    let is_less = app.window.preferences.transparency == less;
    PLAIN.show_with(
        ui,
        |ui| {
            picture(ui, PLAIN, width - CONTROLS_WIDTH);
            plain(ui);
        },
        |ui| {
            Switch::new(is_less)
                .label("Less transparency")
                .show(ui)
                .on_change(ui, move |on| {
                    let pick = if on {
                        less
                    } else {
                        look::PREFERENCES.transparency
                    };
                    Action::Look(look::Edit::Transparency(pick))
                });
            note(
                ui,
                "This asks it of the whole app, as the settings of the system do.",
            );
        },
    );
}

/// What the panes lie on, `width` wide: a wheel of color, and letters whose edges show what a pane does
/// to them.
fn picture(ui: &mut Recorder, demo: Demo, width: f32) {
    // The word is four times as wide as its font is high, and leaves some room at both ends.
    let font_size = (width / 4.4).clamp(20.0, 220.0);
    ui.add_shape(Shape::rect(), wheel());
    Text::new("palantir")
        .id(letters(demo))
        .font_size(font_size)
        .weight(FontWeight::BLACK)
        .color(INK_ON_COLOR)
        .align(Align::CENTER)
        .show(ui);
}

/// The demo colors, in the order of their hues.
pub(crate) fn wheel() -> Gradient {
    Gradient::conic(
        Vec2::splat(0.5),
        0.0,
        [RED, ORANGE, GREEN, BLUE, VIOLET, RED],
    )
}

fn pane(ui: &mut Ui, state: &State) {
    let fill = INK_ON_COLOR.with_alpha(state.fill);
    let mut material = match state.kind {
        Kind::Blur => Material::blur(state.blur),
        Kind::Frosted => Material::frosted(state.blur),
        Kind::Glass => Material::glass(Lens {
            bezel: 32.0,
            thickness: 28.0,
            ..Lens::WINDOW_GLASS
        })
        .with_backdrop_blur(state.blur),
    };
    if state.is_held {
        // Whatever is under it shows dark enough to read white text over.
        material = material.with_max_luminance_for(RgbaF32::WHITE, fill);
    }
    let paint = Paint::from(fill)
        .with_border(Border::new(RgbaF32::WHITE.with_alpha(0.25), 1.0))
        .with_material(material);
    Panel::vstack()
        .size((Sizing::FILL, 190.0))
        .max_size((400.0, 190.0))
        .margin((72.0, 0.0))
        .align(Align::CENTER)
        .padding(28.0)
        .gap(8.0)
        .show(ui, |ui| {
            ui.add_shape(Shape::rect().corners(28.0), paint);
            words(
                ui,
                "A pane",
                "It shows what lies under it, and its text stays readable over any picture.",
            );
        });
}

fn words(ui: &mut Recorder, title: &'static str, text: &'static str) {
    Text::new(title)
        .font_size(26.0)
        .weight(FontWeight::BOLD)
        .color(RgbaF32::WHITE)
        .show(ui);
    Text::new(text)
        .color(RgbaF32::WHITE)
        .width(Sizing::FILL)
        .text_wrap(TextWrap::WrapWithOverflow)
        .show(ui);
}

fn floats(ui: &mut Ui) {
    let area = Panel::zstack().size(Sizing::FILL).show(ui, |ui| {
        let button = Button::new("Open a popup")
            .id(POPUP_BUTTON)
            .align(Align::CENTER)
            .show(ui);
        PopupTrigger::on(&button).padding(16.0).show(ui, |ui| {
            Text::new("Frosted, by the theme").show(ui);
        });
    });
    Menu::context(&area).show(ui, |ui| {
        for name in ["Copy", "Paste", "Delete"] {
            MenuItem::new(name).id_salt(name).show(ui);
        }
    });
}

fn plain(ui: &mut Recorder) {
    let material = Material::frosted(16.0).with_fallback(RgbaF32::hex(0x26282c));
    let paint = Paint::from(INK_ON_COLOR.with_alpha(0.4))
        .with_border(Border::new(RgbaF32::WHITE.with_alpha(0.25), 1.0))
        .with_material(material.with_max_luminance(0.1));
    Panel::zstack()
        .size((Sizing::FILL, 150.0))
        .max_size((400.0, 150.0))
        .margin((72.0, 0.0))
        .align(Align::CENTER)
        .show(ui, |ui| {
            ui.add_shape(Shape::rect().corners(28.0), paint);
        });
}

#[cfg(test)]
mod tests {
    use palantir::glam::UVec2;
    use palantir::{AgentWindow, Harness};

    use crate::app::Showcase;
    use crate::demo::CONTROLS_WIDTH;
    use crate::pages;
    use crate::pages::materials::{FLOATS, PANE, PLAIN, letters};
    use crate::rail;

    /// The word fits its picture in every window, with some room at both ends. A page is the window less
    /// the rail and 32 px at each side, and 1280 px at most, in the middle of what the rail leaves.
    #[test]
    fn the_word_fits_the_picture() {
        for window in [1000, 1440, 1710, 2560] {
            let mut h = Harness::builder(UVec2::new(window, 2400)).actions().build();
            let mut app = Showcase::open(pages::named("Materials"), h.assets());
            h.session(&mut app).settle().unwrap();
            let room = window as f32 - rail::WIDTH;
            let page = (room - 64.0).min(1280.0);
            let left = rail::WIDTH + (room - page) / 2.0;
            let stage = page - CONTROLS_WIDTH;
            for (demo, width) in [(PANE, stage), (FLOATS, page), (PLAIN, stage)] {
                let word = h.layout_rect(letters(demo)).expect("the word shows");
                let ends = [word.min.x - left, left + width - word.max().x];
                for end in ends {
                    assert!(end >= 0.03 * width, "{window}: {ends:?} of {width}");
                }
            }
        }
    }
}
