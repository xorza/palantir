//! Materials: a player's card over a page that never stands still.

use std::time::Duration;

use palantir::glam::Vec2;
use palantir::{
    Align, Border, Button, Canvas, Chrome, Configure, Lens, Material, MaterialPaint, MotionRole,
    Paint, PaintAnimation, Panel, PopupTheme, PopupTrigger, Rect, RgbaF32, Shape, SizeSpec, Sizing,
    Text, WidgetId, WidgetsTheme,
};

use crate::action::Ui;
use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::stage::inspector::{Choice, Inspector, Number, choice, field};
use crate::stage::{self, Demo, Preset};

const INK: RgbaF32 = RgbaF32::hex(0x14161a);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Look {
    Blur,
    Frosted,
    Glass,
}
const LOOKS: [Choice<Look>; 3] = [
    choice!("Blur", Look::Blur),
    choice!("Frosted", Look::Frosted),
    choice!("Glass", Look::Glass),
];

#[derive(Debug)]
pub(crate) struct Materials {
    look: Look,
    blur: f32,
    bezel: f32,
    thickness: f32,
    dispersion: f32,
    fill: f32,
    radius: f32,
    readable: bool,
    fallback: RgbaF32,
}

impl Default for Materials {
    fn default() -> Self {
        Self {
            look: Look::Frosted,
            blur: 16.0,
            bezel: 32.0,
            thickness: 28.0,
            dispersion: 0.55,
            fill: 0.3,
            radius: 24.0,
            readable: true,
            fallback: RgbaF32::hex(0xdfe5ee),
        }
    }
}

impl Demo for Materials {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Light,
            seen_in: &[],
            apis: &[
                api!(Material::blur),
                api!(Material::frosted),
                api!(Material::glass),
                api!(Material::with_backdrop_blur),
                api!(Material::with_min_luminance_for),
                api!(Material::with_fallback as fn(Material, RgbaF32) -> Material),
                api!(Paint::with_material),
                api!(type PopupTheme),
            ],
        }),
        label: "Materials",
        blurb: "Blur, frost or bend what lies under a card or a popup; with less transparency, each paints its fallback.",
        gestures: &[],
        source: source!("src/demos/light/materials.rs"),
        prepare: stage::prepare::<Self>,
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Frosted",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Plain blur",
            set: |d| {
                *d = Self {
                    look: Look::Blur,
                    blur: 8.0,
                    fill: 0.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Glass",
            set: |d| {
                *d = Self {
                    look: Look::Glass,
                    blur: 1.0,
                    fill: 0.1,
                    radius: 60.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Unreadable",
            set: |d| {
                *d = Self {
                    blur: 4.0,
                    fill: 0.0,
                    readable: false,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&self, inspector: &mut Inspector<'_, Self>) {
        let px = |range| Number {
            range,
            step: 1.0,
            unit: " px",
        };
        let share = |range| Number {
            range,
            step: 0.05,
            unit: "",
        };
        inspector.choice(field!(look), &LOOKS);
        inspector.number(field!(blur), px(0.0..=40.0));
        inspector.number(field!(fill), share(0.0..=0.95));
        inspector.number(field!(radius), px(0.0..=80.0));
        inspector.flag(field!(readable));
        inspector.group("Glass");
        inspector.number(field!(bezel), px(0.0..=60.0));
        inspector.number(field!(thickness), px(0.0..=60.0));
        inspector.number(field!(dispersion), share(0.0..=1.0));
        inspector.group("With less transparency");
        inspector.color(field!(fallback));
    }

    fn stage(&self, ui: &mut Ui, _app: &AppState, _k: Kit) {
        let fill = RgbaF32::WHITE.with_alpha(self.fill);
        let mut material = match self.look {
            Look::Blur => Material::blur(self.blur),
            Look::Frosted => Material::frosted(self.blur),
            Look::Glass => Material::glass(Lens {
                bezel: self.bezel,
                thickness: self.thickness,
                dispersion: self.dispersion,
                ..Lens::WINDOW_GLASS
            })
            .with_backdrop_blur(self.blur),
        }
        .with_fallback(self.fallback);
        if self.readable {
            // What shows through is lifted until the ink holds 4.5:1 on it.
            material = material.with_min_luminance_for(INK, fill);
        }
        let paint = Paint::from(fill)
            .with_border(Border::new(RgbaF32::WHITE.with_alpha(0.25), 1.0))
            .with_material(material);
        page(ui);
        Panel::vstack()
            .size((300.0, Sizing::HUG))
            .padding(28.0)
            .gap(8.0)
            .show(ui, |ui| {
                let card = Shape::rect().corners(self.radius);
                ui.add_shape(card, paint.clone());
                playing(ui);
                popup(ui, self.radius, paint);
            });
    }
}

/// The page under the card: bars of color and a cross that turns.
fn page(ui: &mut Ui) {
    const BARS: [RgbaF32; 5] = [
        RgbaF32::hex(0x14b8a6),
        RgbaF32::hex(0xf97316),
        RgbaF32::hex(0x84cc16),
        RgbaF32::hex(0x8b5cf6),
        RgbaF32::hex(0xef4444),
    ];
    const BAR: f32 = 24.0;
    let id = WidgetId::from_hash("showcase::materials::page");
    let size = ui.tracked_size(id).unwrap_or_default();
    Canvas::new()
        .id(id)
        .size(SizeSpec::FILL)
        .show(ui, |canvas| {
            let mut x = BAR / 2.0;
            let ui = canvas.ui();
            for color in BARS.into_iter().cycle() {
                if x >= size.w {
                    break;
                }
                ui.add_shape(Shape::rect().at(Rect::new(x, 0.0, BAR, size.h)), color);
                x += 2.0 * BAR;
            }
            // Essential: the page turns under reduced motion too, as it is what the material shows.
            let turn = PaintAnimation::turn(0.0, 1.0)
                .with_period(Duration::from_secs(12))
                .with_motion(MotionRole::Essential);
            let middle = Vec2::new(size.w, size.h) / 2.0;
            let (arm, bar) = (size.h * 0.85, size.h * 0.12);
            for arms in [Vec2::new(arm, bar), Vec2::new(bar, arm)] {
                let min = middle - arms / 2.0;
                let rect = Rect::new(min.x, min.y, arms.x, arms.y);
                if let Some(shape) = ui.add_shape(Shape::rect().at(rect), RgbaF32::WHITE) {
                    shape.animate(turn);
                }
            }
        });
}

fn playing(ui: &mut Ui) {
    Text::new("Now playing")
        .color(INK)
        .font_size(M.text.caption)
        .show(ui);
    Text::new("Clair de lune")
        .color(INK)
        .font_size(26.0)
        .bold()
        .show(ui);
    Text::new("Claude Debussy, 1905").color(INK).show(ui);
}

pub(crate) fn popup_button() -> WidgetId {
    WidgetId::from_hash("showcase::materials::popup")
}

/// A button whose popup wears the card's own paint and material.
fn popup(ui: &mut Ui, radius: f32, card: MaterialPaint) {
    let trigger = Button::new()
        .id(popup_button())
        .label("Up next")
        .margin((0.0, M.space.md, 0.0, 0.0))
        .show(ui);
    let theme = PopupTheme {
        panel: Chrome::rounded(card.paint, radius.min(24.0)),
        material: Some(card.material),
        ..ui.theme_part::<WidgetsTheme>().popup.clone()
    };
    PopupTrigger::on(&trigger)
        .style(Some(&theme))
        .padding(M.space.xl)
        .gap(M.space.sm)
        .child_align(Align::LEFT)
        .show(ui, |ui| {
            for title in ["Rêverie", "Arabesque No. 1", "La mer"] {
                Text::new(title).id_salt(title).color(INK).show(ui);
            }
        });
}

#[cfg(test)]
mod tests {
    use palantir::glam::UVec2;
    use palantir::{Harness, PopupTrigger};

    use crate::demos::light::materials::popup_button;
    use crate::page::Page;
    use crate::shell::Shell;

    #[test]
    fn a_click_opens_the_popup() {
        let mut h = Harness::builder(UVec2::new(1000, 680))
            .mono()
            .actions()
            .build();
        let mut shell = Shell::open(Page::Materials, h.assets());
        h.frame_app(&mut shell);
        h.frame_app(&mut shell);
        assert!(!PopupTrigger::is_open(h.window(), popup_button()));
        let button = h.shown().response_for(popup_button()).layout_rect.unwrap();
        h.click(button.center());
        h.frame_app(&mut shell);
        h.frame_app(&mut shell);
        assert!(PopupTrigger::is_open(h.window(), popup_button()));
    }
}
