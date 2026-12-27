//! Materials: palantir's stock materials over a page that keeps moving under them, and the same
//! material under a popup's and a context menu's panel.

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::scaffold;
use crate::scaffold::CELL_PADDING;
use crate::scaffold::api;
use crate::scaffold::demo_cell::DemoCell;
use crate::scaffold::kit::Kit;
use crate::scaffold::knob::Knob;
use crate::scaffold::section::Section;
use palantir::glam::Vec2;
use palantir::{
    Align, BackdropEffect, BackdropFallback, Border, Button, Chrome, Configure, Corners,
    EffectName, EffectPaint, GlyphFont, Gradient, Lens, Material, Menu, MenuItem, MenuTheme,
    MotionRole, Paint, PaintAnimation, Panel, PopupTheme, PopupTrigger, Rect, Response, RgbaF32,
    Shape, SizeSpec, Sizing, Switch, Text, Theme, WidgetId, fmt,
};
use std::time::Duration;

const CELL: f32 = 220.0;
/// The side a cell's padding leaves its body.
const INNER: f32 = CELL - 2.0 * CELL_PADDING;

pub(crate) fn popup_button() -> WidgetId {
    WidgetId::from_hash("materials-popup-button")
}

const LIVE_BOX: Rect = Rect::new(22.0, 52.0, 160.0, 100.0);

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &mut AppState) {
    Section::new("Looks")
        .apis(&[
            api!(Material::blur),
            api!(Material::frosted),
            api!(Material::glass),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Each box wears a stock material, a backdrop effect that shows the pixels \
                 painted before it under its fill, which colors them. The page under it turns, so \
                 each box blurs again every frame; a box over a still page costs nothing. With \
                 transparency reduced, each paints the theme's fallback instead.",
            );
            scaffold::tiles(ui, |ui| {
                look(
                    ui,
                    k,
                    "blur — σ 8",
                    Material::blur(8.0),
                    RgbaF32::TRANSPARENT,
                );
                look(
                    ui,
                    k,
                    "frosted — σ 16, filled",
                    Material::frosted(16.0),
                    RgbaF32::new(1.0, 1.0, 1.0, 0.18),
                );
                look(
                    ui,
                    k,
                    "glass — a dense lens, σ 1, filled",
                    Material::glass(Lens {
                        bezel: 32.0,
                        thickness: 28.0,
                        refractive_index: 1.6,
                        dispersion: 0.55,
                        ..Lens::WINDOW_GLASS
                    })
                    .with_backdrop_blur(1.0),
                    RgbaF32::new(1.0, 1.0, 1.0, 0.1),
                );
            });
        });

    Section::new("Reduced transparency")
        .apis(&[
            api!(Material::with_fallback as fn(Material, RgbaF32) -> Material),
            api!(type BackdropFallback),
            api!(
                EffectPaint::fallback
                    as fn(
                        EffectPaint<(), BackdropEffect>,
                        RgbaF32,
                    ) -> EffectPaint<(), BackdropEffect>
            ),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Pick Less on the rail's Transparency row: no capture, blur or effect runs, and \
                 each frosted box draws as a plain box of its fallback, its hairline kept. By \
                 default the theme's surface: its float color, as translucent as it can be and \
                 still hold the theme's text at 4.5:1 over any page. A box may name its own, a \
                 gradient or a tint here, as a scrim names its own dim.",
            );
            let frosted = Material::frosted(16.0);
            let fill = RgbaF32::new(1.0, 1.0, 1.0, 0.48);
            let tint = |color: RgbaF32| color.with_alpha(0.85);
            let own = Gradient::linear(0.125, [tint(k.t.accent), tint(k.t.raised)]);
            scaffold::tiles(ui, |ui| {
                look(
                    ui,
                    k,
                    "the theme's surface, the default",
                    frosted.clone(),
                    fill,
                );
                look(
                    ui,
                    k,
                    "its own: a gradient",
                    frosted.clone().with_fallback(own),
                    fill,
                );
                look(
                    ui,
                    k,
                    "its own: a tint",
                    frosted.with_fallback(k.t.accent.with_alpha(0.4)),
                    fill,
                );
            });
        });

    Section::new("On floats")
        .apis(&[
            api!(Theme::dress_floats),
            api!(PopupTrigger::on as fn(&'static Response) -> PopupTrigger<'static>),
        ])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "A popup and a context menu whose theme slot wears a frosted material under its \
                 panel, over the turning page. Click the button for the popup; right-click the \
                 page for the menu.",
            );
            chrome_demo(ui, k);
        });

    live(ui, k, app);
}

#[derive(Debug)]
struct LiveBackdrop {
    blur: f32,
    fill: f32,
    /// Whether the floor holds the ink; off, the label reads only as well as the page under it.
    hold: bool,
}

impl Default for LiveBackdrop {
    fn default() -> Self {
        Self {
            blur: 16.0,
            fill: 0.3,
            hold: true,
        }
    }
}

/// One frosted backdrop over the turning page, its text held to 4.5:1 by the floor.
fn live(ui: &mut Ui, k: Kit, app: &mut AppState) {
    Section::new("Live material")
        .apis(&[api!(Material::with_min_luminance_for)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Blur and fill one frosted box. The floor its dark ink and light fill call for \
                 lifts whatever shows through, so the label keeps 4.5:1 at any setting; switch it \
                 off to see the label sink into the dark stripes.",
            );
            app.with_page::<LiveBackdrop, _>(|_, l| {
                Knob {
                    label: "blur",
                    range: 0.0..=40.0,
                    step: 1.0,
                    unit: " px",
                }
                .show(ui, k, l.blur)
                .on_change(ui, |v| Action::set(|s: &mut LiveBackdrop| &mut s.blur, v));
                Knob {
                    label: "fill",
                    range: 0.0..=0.9,
                    step: 0.05,
                    unit: "",
                }
                .show(ui, k, l.fill)
                .on_change(ui, |v| Action::set(|s: &mut LiveBackdrop| &mut s.fill, v));
                let ink = RgbaF32::hex(0x14161a);
                let fill = RgbaF32::WHITE.with_alpha(l.fill);
                scaffold::row(ui, |ui| {
                    Switch::new(l.hold)
                        .label("Hold the ink")
                        .show(ui)
                        .on_change(ui, |v| Action::set(|s: &mut LiveBackdrop| &mut s.hold, v));
                });
                let frosted = Material::frosted(l.blur);
                let material = if l.hold {
                    frosted.with_min_luminance_for(ink, fill)
                } else {
                    frosted
                };
                let floor = match material.min_luminance {
                    Some(floor) => fmt!(ui, "the backdrop shows at luminance {floor:.3} or more"),
                    None => ui.intern("no floor: a dark stripe behind the label shows as dark"),
                };
                scaffold::readout(ui, k, "floor", floor);
                DemoCell::new("the knobs' backdrop")
                    .size(CELL, CELL)
                    .show(ui, k, |ui| {
                        Panel::canvas().size(SizeSpec::FILL).show(ui, |ui| {
                            page(ui, k, Vec2::splat(INNER));
                            ui.add_shape(
                                Shape::rect().at(LIVE_BOX).corners(Corners::all(14.0)),
                                Paint::from(fill).with_material(material),
                            );
                            ui.add_shape(
                                Shape::text("readable", GlyphFont::new(18.0)).at_origin(Vec2::new(
                                    LIVE_BOX.min.x + 16.0,
                                    LIVE_BOX.min.y + 36.0,
                                )),
                                ink,
                            );
                        });
                    });
            });
        });
}

fn look(ui: &mut Ui, k: Kit, label: &'static str, material: Material, fill: RgbaF32) {
    DemoCell::new(label).size(CELL, CELL).show(ui, k, |ui| {
        Panel::canvas()
            .id_salt(label)
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                page(ui, k, Vec2::splat(INNER));
                let corners = if material.effect.name() == EffectName::GLASS.name() {
                    50.0
                } else {
                    14.0
                };
                ui.add_shape(
                    Shape::rect().at(LIVE_BOX).corners(Corners::all(corners)),
                    Paint::from(fill)
                        .with_border(Border::new(RgbaF32::new(1.0, 1.0, 1.0, 0.25), 1.0))
                        .with_material(material),
                );
            });
    });
}

/// Colored bars and a turning cross, so a backdrop over it has detail to blur each frame.
fn page(ui: &mut Ui, k: Kit, size: Vec2) {
    for (i, color) in (0..12).zip(k.swatch.all().iter().cycle()) {
        let x = i as f32 * size.x / 12.0;
        ui.add_shape(
            Shape::rect().at(Rect::new(x, 0.0, size.x / 24.0, size.y)),
            *color,
        );
    }
    // Essential: the page turns under reduced motion too, as each backdrop shows it.
    let spin = PaintAnimation::turn(0.0, 1.0)
        .with_period(Duration::from_secs(8))
        .with_motion(MotionRole::Essential);
    let arm = size.min_element() * 0.8;
    let bar = size.min_element() * 0.12;
    for (w, h) in [(arm, bar), (bar, arm)] {
        let rect = Rect::new((size.x - w) / 2.0, (size.y - h) / 2.0, w, h);
        if let Some(shape) = ui.add_shape(Shape::rect().at(rect), RgbaF32::WHITE) {
            shape.animate(spin);
        }
    }
}

fn frosted_panel() -> Chrome {
    Chrome::rounded(RgbaF32::new(0.08, 0.09, 0.11, 0.45), Corners::all(10.0))
        .with_border(Border::new(RgbaF32::new(1.0, 1.0, 1.0, 0.12), 1.0))
}

const FROST: Material = Material::frosted(18.0);

/// A wide turning page with a button that opens a frosted popup, and a frosted context menu.
fn chrome_demo(ui: &mut Ui, k: Kit) {
    let size = Vec2::new(360.0, 220.0);
    let page = Panel::zstack()
        .id(WidgetId::from_hash("materials-chrome-page"))
        .size((Sizing::fixed(size.x), Sizing::fixed(size.y)))
        .child_align(Align::CENTER)
        .show(ui, |ui| {
            Panel::canvas()
                .size(SizeSpec::FILL)
                .show(ui, |ui| page(ui, k, size));
            let trigger = Button::new()
                .id(popup_button())
                .label("open popup")
                .show(ui);
            let popup = PopupTheme {
                panel: frosted_panel(),
                material: Some(FROST),
                ..ui.theme().popup.clone()
            };
            PopupTrigger::on(&trigger)
                .padding((14.0, 10.0))
                .style(&popup)
                .show(ui, |ui| {
                    Text::new("a frosted popup").style(&k.t.body()).show(ui);
                });
        })
        .response;
    let mut menu: MenuTheme = ui.theme().menu.clone();
    menu.panel = frosted_panel();
    menu.material = Some(FROST);
    Menu::context(&page).style(&menu).show(ui, |ui| {
        for label in ["Copy", "Paste", "Delete"] {
            MenuItem::new(label).id_salt(label).show(ui);
        }
    });
}
