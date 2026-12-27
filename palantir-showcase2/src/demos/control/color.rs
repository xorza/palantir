//! Color: a lamp, and the panel, the parts or the chip that sets its light.

use palantir::glam::Vec2;
use palantir::{
    Align, Button, ColorButton, ColorCoords, ColorField, ColorModel, ColorPicker, ColorStrip,
    ColorSwatch, Configure, Gradient, Panel, RgbaF32, Shape, Sizing, SwatchRow, VAlign,
};

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::page::Page;
use crate::shell::shell_action::ShellAction;
use crate::stage::inspector::{Choice, Inspector, choice, field};
use crate::stage::{self, Demo, Preset};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Panel,
    Parts,
    Chip,
}
const PARTS: [Choice<Part>; 3] = [
    choice!("Panel", Part::Panel),
    choice!("Parts", Part::Parts),
    choice!("Chip", Part::Chip),
];
const MODELS: [Choice<ColorModel>; 2] = [
    choice!("Okhsv", ColorModel::Okhsv),
    choice!("HSV", ColorModel::Hsv),
];
const ROWS: [Choice<Row>; 3] = [
    choice!("None", Row::None),
    choice!("History", Row::History),
    choice!("The app's", Row::Fixed),
];

const TEXELS: [Choice<u32>; 3] = [choice!("1 px", 1), choice!("4 px", 4), choice!("16 px", 16)];

/// Whose swatches the panel shows.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    None,
    History,
    Fixed,
}

/// Lamps by the color of their light: candle, bulb, noon, shade, sodium.
const LAMPS: [RgbaF32; 5] = [
    RgbaF32::hex(0xffb46b),
    RgbaF32::hex(0xffd6aa),
    RgbaF32::hex(0xfff9fd),
    RgbaF32::hex(0xb3ccff),
    RgbaF32::hex(0xffa54f),
];

#[derive(Debug)]
pub(crate) struct ColorDemo {
    part: Part,
    alpha: bool,
    model: ColorModel,
    row: Row,
    texel: u32,
    light: RgbaF32,
    /// The parts' own state, which keeps a hue that gray has none of.
    coords: ColorCoords,
}

impl Default for ColorDemo {
    fn default() -> Self {
        let light = LAMPS[0];
        Self {
            part: Part::Panel,
            alpha: true,
            model: ColorModel::Okhsv,
            row: Row::Fixed,
            texel: 1,
            light,
            coords: ColorCoords::from_color(light, ColorModel::Okhsv, 0.0),
        }
    }
}

impl Demo for ColorDemo {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Control,
            seen_in: &[Page::Develop],
            apis: &[
                api!(ColorPicker::new),
                api!(ColorPicker::alpha),
                api!(ColorPicker::swatches),
                api!(ColorField::texel_size),
                api!(ColorStrip::hue),
                api!(ColorButton::new),
                api!(ColorSwatch::new),
            ],
        }),
        label: "Color",
        blurb: "A whole panel, its parts for a layout of your own, or a chip that opens the panel.",
        gestures: &[Gesture::Act("drag"), Gesture::Act("click")],
        source: source!("src/demos/control/color.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Panel",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Bare panel",
            set: |d| {
                *d = Self {
                    alpha: false,
                    row: Row::None,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Parts",
            set: |d| {
                *d = Self {
                    part: Part::Parts,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Chip",
            set: |d| {
                *d = Self {
                    part: Part::Chip,
                    row: Row::History,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        inspector.choice(field!(part), &PARTS);
        inspector.group("Panel and chip");
        inspector.flag(field!(alpha));
        inspector.choice(field!(model), &MODELS);
        inspector.choice(field!(row), &ROWS);
        inspector.group("Parts");
        inspector.choice(field!(texel), &TEXELS);
    }

    fn stage(&self, ui: &mut Ui, _app: &AppState, k: Kit) {
        let swatches = match self.row {
            Row::None => SwatchRow::None,
            Row::History => SwatchRow::History,
            Row::Fixed => SwatchRow::Fixed(&LAMPS),
        };
        lamp_beside(ui, k, self.light, |ui| match self.part {
            Part::Parts => parts(ui, self.coords, self.texel),
            part => {
                let picker = ColorPicker::new(self.light)
                    .alpha(self.alpha)
                    .model(self.model)
                    .swatches(swatches);
                let set = match part {
                    Part::Chip => ColorButton::new(picker).show(ui),
                    _ => picker.show(ui),
                };
                set.on_change(ui, Self::light_with);
            }
        });
        let accent = self.light.with_alpha(1.0);
        Button::new()
            .label("Use as accent")
            .align(CORNER)
            .margin(12.0)
            .show(ui)
            .on_click(ui, move |_| {
                Action::Shell(ShellAction::SetSeed(Some(accent)))
            });
    }
}

impl ColorDemo {
    fn light_with(light: RgbaF32) -> Action {
        stage::change(move |app: &mut Self| {
            app.light = light;
            let hue = app.coords.hue();
            app.coords = ColorCoords::from_color(light, ColorModel::Okhsv, hue);
        })
    }
}

const CORNER: Align = Align::BOTTOM_RIGHT;

/// The field, its hue and a swatch, laid out by the app.
fn parts(ui: &mut Ui, coords: ColorCoords, texel: u32) {
    let shine = |coords: ColorCoords| {
        stage::change(move |app: &mut ColorDemo| {
            app.coords = coords;
            app.light = coords.to_color();
        })
    };
    Panel::vstack().gap(M.space.sm).show(ui, |ui| {
        ColorField::new(coords)
            .texel_size(texel)
            .size((Sizing::fixed(220.0), Sizing::fixed(160.0)))
            .show(ui)
            .on_change(ui, shine);
        Panel::hstack()
            .gap(M.space.sm)
            .child_align(VAlign::Center)
            .show(ui, |ui| {
                ColorStrip::hue(coords)
                    .size((Sizing::fixed(180.0), Sizing::fixed(14.0)))
                    .show(ui)
                    .on_change(ui, shine);
                ColorSwatch::new(coords.to_color()).size(32.0).show(ui);
            });
    });
}

/// The lamp, its light fading out to nothing, beside what sets it.
fn lamp_beside(ui: &mut Ui, k: Kit, light: RgbaF32, controls: impl FnOnce(&mut Ui)) {
    Panel::hstack()
        .gap(M.space.xl)
        .child_align(VAlign::Center)
        .show(ui, |ui| {
            Panel::canvas()
                .size((Sizing::fixed(160.0), Sizing::fixed(220.0)))
                .show(ui, |ui| {
                    let out = [
                        light,
                        light.with_alpha(light.a * 0.3),
                        light.with_alpha(0.0),
                    ];
                    let glow = Gradient::radial(Vec2::splat(0.5), Vec2::splat(0.5), out);
                    let at = |x, y, w, h| palantir::Rect::new(x, y, w, h);
                    ui.add_shape(Shape::circle().at(at(0.0, 0.0, 160.0, 160.0)), glow);
                    ui.add_shape(Shape::circle().at(at(56.0, 56.0, 48.0, 48.0)), light);
                    ui.add_shape(Shape::rect().at(at(77.0, 104.0, 6.0, 100.0)), k.t.ink_faint);
                    ui.add_shape(Shape::rect().at(at(50.0, 204.0, 60.0, 6.0)), k.t.ink_faint);
                });
            controls(ui);
        });
}
