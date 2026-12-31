//! Home: the cube, and the four pages to start with.

use palantir::glam::Vec2;
use palantir::{
    Align, Border, Button, ButtonTheme, Canvas, Chrome, Configure, Corners, FontWeight, GlyphFont,
    Gradient, Material, Paint, Panel, Rect, RgbaF32, Sense, Shadow, Shape, SizeSpec, Sizing, Text,
    TextWrap, WidgetId, WidgetsTheme,
};

use crate::app::{Action, Showcase, Ui};
use crate::pages::{self, gpu_view, materials};
use crate::style::{self, GREY, INK_ON_COLOR, ORANGE, RED, VIOLET};

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    Panel::zstack()
        .id_salt("hero")
        .size((Sizing::FILL, 480.0))
        .show(ui, |ui| {
            Panel::zstack()
                .size(SizeSpec::FILL)
                .max_size((640.0, f32::INFINITY))
                .align(Align::RIGHT)
                .show(ui, |ui| gpu_view::view(ui, &app.pages.gpu_view));
            let accent = style::accent_button(&app.look.palette(ui.color_scheme()));
            greeting(ui, &accent);
        });
    // Four in a line, or two over two where the window is too narrow.
    let is_wide = ui.display().logical_size().w >= 1360.0;
    Panel::vstack()
        .id_salt("tiles")
        .size(SizeSpec::FILL_W)
        .gap(20.0)
        .show(ui, |ui| {
            for tiles in TILES.chunks(if is_wide { 4 } else { 2 }) {
                Panel::hstack()
                    .id_salt(tiles[0].page)
                    .size(SizeSpec::FILL_W)
                    .gap(20.0)
                    .show(ui, |ui| {
                        for tile in tiles {
                            tile.show(ui);
                        }
                    });
            }
        });
}

fn greeting(ui: &mut Ui, accent: &ButtonTheme) {
    let colors = style::colors(ui);
    Panel::vstack()
        .size(SizeSpec::FILL)
        .max_size((560.0, f32::INFINITY))
        .padding((0.0, 76.0, 0.0, 0.0))
        .show(ui, |ui| {
            style::glass(ui, "greeting", (Sizing::FILL, Sizing::HUG), 28.0, |ui| {
                Panel::vstack()
                    .size(SizeSpec::FILL_W)
                    .padding(38.0)
                    .gap(14.0)
                    .show(ui, |ui| {
                        Text::new("palantir")
                            .font_size(72.0)
                            .weight(FontWeight::BLACK)
                            .line_height_factor(1.0)
                            .show(ui);
                        Text::new(
                            "A GUI library for Rust. Each page here shows one part of it, live, over \
                             the code that draws it.",
                        )
                        .font_size(20.0)
                        .color(colors.dim)
                        .size(SizeSpec::FILL_W)
                        .text_wrap(TextWrap::WrapWithOverflow)
                        .show(ui);
                        Panel::hstack()
                            .gap(12.0)
                            .margin((0.0, 10.0, 0.0, 0.0))
                            .show(ui, |ui| {
                                Button::new()
                                    .label("Start with controls")
                                    .style(accent)
                                    .show(ui)
                                    .on_click(ui, |_| Action::Open(pages::named("Controls")));
                                Button::new()
                                    .label("See this cube's code")
                                    .show(ui)
                                    .on_click(ui, |_| Action::Open(pages::named("GPU view")));
                            });
                    });
            });
        });
}

/// A page to start with, over a still drawing of what it is about.
#[derive(Clone, Copy, Debug)]
struct Tile {
    page: &'static str,
    about: &'static str,
    draw: fn(&mut Ui),
}

const DRAWING: f32 = 156.0;

const TILES: [Tile; 4] = [
    Tile {
        page: "Controls",
        about: "Buttons, switches, sliders, forms",
        draw: controls,
    },
    Tile {
        page: "Materials",
        about: "Blur, frost and glass that bends",
        draw: glass,
    },
    Tile {
        page: "Effects",
        about: "Your own shaders, on any shape",
        draw: ring,
    },
    Tile {
        page: "Shadows",
        about: "Drop, inset, colored and stacked",
        draw: shadow,
    },
];

impl Tile {
    fn show(&self, ui: &mut Ui) {
        let id = WidgetId::from_hash(("showcase::home::tile", self.page));
        let lift = if ui.response_for(id).is_hovered() {
            1.0
        } else {
            0.0
        };
        let page = self.page;
        Panel::vstack()
            .id(id)
            .size(SizeSpec::FILL_W)
            .sense(Sense::CLICK)
            .focusable(true)
            .show(ui, |ui| {
                style::card(ui, "card", SizeSpec::FILL_W, 14.0, |ui| {
                    let glow = RgbaF32::WHITE.with_alpha(0.03 * lift);
                    ui.add_shape(Shape::rect().corners(14.0), glow);
                    Panel::zstack()
                        .size((Sizing::FILL, DRAWING))
                        .child_align(Align::CENTER)
                        .show(ui, self.draw);
                    Panel::vstack()
                        .id_salt("words")
                        .size(SizeSpec::FILL_W)
                        .padding((18.0, 14.0, 18.0, 16.0))
                        .gap(2.0)
                        .show(ui, |ui| {
                            Text::new(self.page)
                                .font_size(16.0)
                                .weight(FontWeight::SEMI_BOLD)
                                .show(ui);
                            Text::new(self.about)
                                .font_size(14.0)
                                .color(style::colors(ui).dim)
                                .show(ui);
                        });
                });
            })
            .response
            .on_click(ui, move |_| Action::Open(pages::named(page)));
    }
}

/// Drawn, as a click on one of the real ones would not open the page.
fn controls(ui: &mut Ui) {
    let accent = ui.theme().focus_ring.color;
    let on_accent = ui.theme_part::<WidgetsTheme>().switch.toggle.indicator;
    let ink = style::colors(ui).ink;
    let track = ink.with_alpha(0.3);
    Canvas::new().size((214.0, 60.0)).show(ui, |canvas| {
        let ui = canvas.ui();
        let pill = |x: f32, width: f32| {
            Shape::rect()
                .at(Rect::new(x, 0.0, width, 26.0))
                .corners(13.0)
        };
        let knob = |x: f32, y: f32, radius: f32| {
            Shape::circle().at(Rect::new(
                x - radius,
                y - radius,
                2.0 * radius,
                2.0 * radius,
            ))
        };
        ui.add_shape(pill(0.0, 46.0), accent);
        ui.add_shape(knob(33.0, 13.0, 10.0), on_accent);
        ui.add_shape(pill(60.0, 46.0), track);
        ui.add_shape(knob(73.0, 13.0, 10.0), ink);
        ui.add_shape(pill(124.0, 90.0).corners(9.0), accent);
        ui.add_shape(
            Shape::rect()
                .at(Rect::new(0.0, 46.0, 214.0, 4.0))
                .corners(2.0),
            track,
        );
        ui.add_shape(
            Shape::rect()
                .at(Rect::new(0.0, 46.0, 136.0, 4.0))
                .corners(2.0),
            accent,
        );
        ui.add_shape(knob(136.0, 48.0, 9.0), ink);
    });
}

fn glass(ui: &mut Ui) {
    ui.add_shape(
        Shape::rect().corners(Corners::new(14.0, 14.0, 0.0, 0.0)),
        materials::wheel(),
    );
    Canvas::new().size((230.0, 100.0)).show(ui, |canvas| {
        let ui = canvas.ui();
        let word = Shape::text("Glass", GlyphFont::new(92.0).with_weight(FontWeight::BLACK));
        ui.add_shape(word.at_origin(Vec2::new(-10.0, -8.0)), INK_ON_COLOR);
        let pane = Paint::from(RgbaF32::WHITE.with_alpha(0.12))
            .with_border(Border::new(RgbaF32::WHITE.with_alpha(0.5), 1.0))
            .with_material(Material::blur(6.0));
        ui.add_shape(
            Shape::rect()
                .at(Rect::new(80.0, 5.0, 134.0, 90.0))
                .corners(14.0),
            pane,
        );
    });
}

fn ring(ui: &mut Ui) {
    let accent = ui.theme().focus_ring.color;
    Canvas::new().size(106.0).show(ui, |canvas| {
        let ui = canvas.ui();
        let edge = Shape::rect()
            .at(Rect::new(0.0, 0.0, 106.0, 106.0))
            .corners(14.0);
        ui.add_shape(edge, Shadow::drop(accent.with_alpha(0.6), Vec2::ZERO, 7.0));
        let colors = [accent, ORANGE, RED, VIOLET, accent];
        ui.add_shape(edge, Gradient::conic(Vec2::splat(0.5), 0.0, colors));
        let inside = Shape::rect()
            .at(Rect::new(3.0, 3.0, 100.0, 100.0))
            .corners(11.0);
        ui.add_shape(inside, RgbaF32::hex(0x303236));
    });
}

fn shadow(ui: &mut Ui) {
    let ground = Corners::new(14.0, 14.0, 0.0, 0.0);
    ui.add_shape(Shape::rect().corners(ground), GREY);
    let drop = Shadow::drop(RgbaF32::BLACK.with_alpha(0.4), Vec2::new(0.0, 10.0), 10.0);
    Panel::zstack()
        .size((126.0, 78.0))
        .chrome(Chrome::rounded(RgbaF32::hex(0xf2f2f7), 14.0).with_shadow(drop))
        .show(ui, |_| {});
}
