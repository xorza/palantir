//! Drop shadows pushed as a rect shape's paint and as widget chrome
//! (`Chrome { paint: Paint { shadow } }`), side by side. Tiles sit on a bright surface;
//! black-on-dark shadows don't read.

use crate::action::{Action, Ui};
use crate::app_state::AppState;
use crate::scaffold;
use crate::scaffold::CELL_PADDING;
use crate::scaffold::api;
use crate::scaffold::demo_cell::{DemoCell, Surface};
use crate::scaffold::kit::Kit;
use crate::scaffold::knob::Knob;
use crate::scaffold::section::Section;
use palantir::glam::Vec2;
use palantir::{
    Block, Chrome, Configure, Corners, Panel, Rect, RgbaF32, Shadow, Shape, SizeSpec, Sizing,
};

const CARD: Rect = Rect::new(22.0, 28.0, 124.0, 86.0);
const CARD_INK: RgbaF32 = RgbaF32::hex(0xf2f2f7);

fn card_corners() -> Corners {
    Corners::all(12.0)
}

pub(crate) fn build(ui: &mut Ui, k: Kit, app: &mut AppState) {
    live(ui, k, app);
    Section::new("Elevation")
        .apis(&[api!(Shadow::drop)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "A drop shadow pushed as a shape under a rounded card, from a button at rest up \
             to a floating panel, and the zero-blur case.",
            );
            scaffold::tiles(ui, |ui| {
                DemoCell::new("tight — a button at rest")
                    .surface(Surface::LightWell)
                    .show(ui, k, tight);
                DemoCell::new("soft — elevation 2")
                    .surface(Surface::LightWell)
                    .show(ui, k, soft);
                DemoCell::new("elevated — offset 12, blur 20")
                    .surface(Surface::LightWell)
                    .show(ui, k, elevated);
                DemoCell::new("sharp — no blur")
                    .surface(Surface::LightWell)
                    .show(ui, k, sharp);
            });
        });

    Section::new("Color and stacking")
        .apis(&[api!(Shadow::with_spread)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "A colored glow with no offset, and three shadows stacked in record order, \
                 as a CSS box-shadow list stacks them.",
            );
            scaffold::tiles(ui, |ui| {
                DemoCell::new("glow — colored, spread 2")
                    .surface(Surface::LightWell)
                    .show(ui, k, glow);
                DemoCell::new("stacked — three layers")
                    .surface(Surface::LightWell)
                    .show(ui, k, stacked);
            });
        });

    Section::new("Shape or chrome")
        .apis(&[api!(Chrome::with_shadow), api!(Shadow::inset)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Each pair paints one shadow two ways: pushed as a shape with the card, and \
                 set on a widget's Chrome, which paints a drop shadow under its fill and \
                 an inset one over it, as CSS does. The two should match.",
            );
            scaffold::tiles(ui, |ui| {
                DemoCell::new("soft — shape")
                    .surface(Surface::LightWell)
                    .show(ui, k, soft);
                DemoCell::new("soft — chrome")
                    .surface(Surface::LightWell)
                    .show(ui, k, |ui| {
                        chrome_card(ui, chrome(soft_shadow()));
                    });
                DemoCell::new("inset — shape")
                    .surface(Surface::LightWell)
                    .show(ui, k, inset);
                DemoCell::new("inset — chrome")
                    .surface(Surface::LightWell)
                    .show(ui, k, |ui| {
                        chrome_card(ui, chrome(inset_shadow()));
                    });
                DemoCell::new("translucent fill — chrome")
                    .surface(Surface::LightWell)
                    .show(ui, k, |ui| {
                        chrome_card(ui, chrome_translucent());
                    });
            });
        });
}

fn card_shadow(ui: &mut Ui, s: Shadow) {
    ui.add_shape(Shape::rect().at(CARD).corners(card_corners()), s);
}

fn card_fill(ui: &mut Ui) {
    ui.add_shape(Shape::rect().at(CARD).corners(card_corners()), CARD_INK);
}

/// Painted more than once, so the shape and chrome routes use identical parameters.
const fn soft_shadow() -> Shadow {
    Shadow::drop(
        RgbaF32::srgba(0.0, 0.0, 0.0, 0.20),
        Vec2::new(0.0, 4.0),
        8.0,
    )
}

const fn elevated_shadow() -> Shadow {
    Shadow::drop(
        RgbaF32::srgba(0.0, 0.0, 0.0, 0.28),
        Vec2::new(0.0, 12.0),
        20.0,
    )
}

const fn inset_shadow() -> Shadow {
    Shadow::inset(
        RgbaF32::srgba(0.0, 0.0, 0.0, 0.45),
        Vec2::new(0.0, 3.0),
        8.0,
    )
}

/// Standard soft drop shadow — Material Design "elevation 2".
fn soft(ui: &mut Ui) {
    card_shadow(ui, soft_shadow());
    card_fill(ui);
}

/// Heavier drop, larger blur — "elevation 8" look.
fn elevated(ui: &mut Ui) {
    card_shadow(ui, elevated_shadow());
    card_fill(ui);
}

/// Tight, dense shadow hugging the shape — UI button rest state.
fn tight(ui: &mut Ui) {
    card_shadow(
        ui,
        Shadow::drop(
            RgbaF32::srgba(0.0, 0.0, 0.0, 0.35),
            Vec2::new(0.0, 1.0),
            2.0,
        ),
    );
    card_fill(ui);
}

/// σ = 0 sharp drop; should match the rounded-rect SDF shifted by `offset`.
fn sharp(ui: &mut Ui) {
    card_shadow(
        ui,
        Shadow::drop(RgbaF32::srgba(0.0, 0.0, 0.0, 1.0), Vec2::new(6.0, 6.0), 0.0),
    );
    card_fill(ui);
}

/// Colored glow, zero offset — bloom feel.
fn glow(ui: &mut Ui) {
    card_shadow(
        ui,
        Shadow::drop(RgbaF32::srgba(0.4, 0.6, 1.0, 0.6), Vec2::ZERO, 18.0).with_spread(2.0),
    );
    card_fill(ui);
}

/// Inset shadow — interior darkening, pressed-button feel.
fn inset(ui: &mut Ui) {
    card_fill(ui);
    card_shadow(ui, inset_shadow());
}

/// Multi-shadow stack, pushed deepest first; the composer batches them into one draw.
fn stacked(ui: &mut Ui) {
    for (dy, blur, alpha) in [(18.0, 24.0, 0.18), (8.0, 10.0, 0.22), (1.0, 2.0, 0.30)] {
        card_shadow(
            ui,
            Shadow::drop(
                RgbaF32::srgba(0.0, 0.0, 0.0, alpha),
                Vec2::new(0.0, dy),
                blur,
            ),
        );
    }
    card_fill(ui);
}

/// The card via `Chrome`: drop shadow emitted before the chrome rect, inset after. Placed on
/// [`CARD`] exactly, so it lines up with its shape twin.
fn chrome_card(ui: &mut Ui, chrome: Chrome) {
    Panel::canvas().size(SizeSpec::FILL).show(ui, |ui| {
        Block::new()
            .at((CARD.min.x - CELL_PADDING, CARD.min.y - CELL_PADDING))
            .size((Sizing::fixed(CARD.size.w), Sizing::fixed(CARD.size.h)))
            .chrome(chrome)
            .show(ui);
    });
}

fn chrome(shadow: Shadow) -> Chrome {
    Chrome::rounded(CARD_INK, card_corners()).with_shadow(shadow)
}

/// Semi-transparent fill: the drop shadow is clipped inside the casting box (as CSS does).
fn chrome_translucent() -> Chrome {
    Chrome::rounded(CARD_INK.with_alpha(0.4), card_corners()).with_shadow(Shadow::drop(
        RgbaF32::srgba(0.0, 0.0, 0.0, 0.5),
        Vec2::new(0.0, 6.0),
        12.0,
    ))
}

#[derive(Debug)]
struct LiveShadow {
    offset: f32,
    blur: f32,
    spread: f32,
    alpha: f32,
}

impl Default for LiveShadow {
    fn default() -> Self {
        Self {
            offset: 6.0,
            blur: 12.0,
            spread: 0.0,
            alpha: 0.3,
        }
    }
}

fn live(ui: &mut Ui, k: Kit, app: &mut AppState) {
    Section::new("Live shadow")
        .apis(&[api!(Shadow::drop), api!(Shadow::with_spread)])
        .show(ui, k, |ui| {
            scaffold::note(
                ui,
                k,
                "Move the light: offset, blur, spread and darkness of one card's shadow.",
            );
            app.with_page::<LiveShadow, _>(|_, l| {
                type Field = fn(&mut LiveShadow) -> &mut f32;
                let knobs: [(_, Field, _, _, _, _); 4] = [
                    (
                        "offset",
                        |l| &mut l.offset,
                        l.offset,
                        0.0..=24.0,
                        1.0,
                        " px",
                    ),
                    ("blur", |l| &mut l.blur, l.blur, 0.0..=32.0, 1.0, " px"),
                    (
                        "spread",
                        |l| &mut l.spread,
                        l.spread,
                        -8.0..=8.0,
                        1.0,
                        " px",
                    ),
                    ("darkness", |l| &mut l.alpha, l.alpha, 0.0..=1.0, 0.05, ""),
                ];
                for (label, field, value, range, step, unit) in knobs {
                    Knob {
                        label,
                        range,
                        step,
                        unit,
                    }
                    .show(ui, k, value)
                    .on_change(ui, move |v| Action::set(field, v));
                }
                let shadow = Shadow::drop(
                    RgbaF32::BLACK.with_alpha(l.alpha),
                    Vec2::new(0.0, l.offset),
                    l.blur,
                )
                .with_spread(l.spread);
                DemoCell::new("the knobs' shadow")
                    .surface(Surface::LightWell)
                    .show(ui, k, |ui| {
                        card_shadow(ui, shadow);
                        card_fill(ui);
                    });
            });
        });
}
