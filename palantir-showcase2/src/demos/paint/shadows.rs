//! Shadows: a weather card lifted off a bright desk, and how far its shadow reaches.

use crate::action::Ui;
use palantir::glam::Vec2;
use palantir::{
    Align, Axis, Chrome, Configure, FontFamily, Justify, Panel, RgbaF32, Shadow, ShadowKind,
    SizeSpec, Sizing, Text, fmt,
};

use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::look::tokens::M;
use crate::stage::inspector::{Choice, Inspector, Number, choice};
use crate::stage::{self, Demo, Preset, ruler};

/// A bright desk in either scheme, as a dark shadow does not read on a dark ground.
const DESK: RgbaF32 = RgbaF32::hex(0xc8ccd2);
const PAPER: RgbaF32 = RgbaF32::hex(0xf6f7fa);
const INK: RgbaF32 = RgbaF32::hex(0x14161a);
const INK_DIM: RgbaF32 = RgbaF32::hex(0x4b5563);
const CARD_W: f32 = 250.0;
/// What the ruler takes beside the card.
const RULER_W: f32 = 90.0;
const KINDS: [Choice<ShadowKind>; 2] = [
    choice!("Drop", ShadowKind::Drop),
    choice!("Inset", ShadowKind::Inset),
];

#[derive(Debug)]
pub(crate) struct Shadows {
    offset: f32,
    blur: f32,
    spread: f32,
    alpha: f32,
    color: RgbaF32,
    kind: ShadowKind,
    radius: f32,
    fill: f32,
}

impl Default for Shadows {
    fn default() -> Self {
        Self {
            offset: 18.0,
            blur: 20.0,
            spread: 0.0,
            alpha: 0.35,
            color: RgbaF32::BLACK,
            kind: ShadowKind::Drop,
            radius: 16.0,
            fill: 1.0,
        }
    }
}

impl Demo for Shadows {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Paint,
            seen_in: &[],
            apis: &[
                api!(ShadowKind::Drop),
                api!(ShadowKind::Inset),
                api!(Chrome::with_shadow),
            ],
        }),
        label: "Shadows",
        blurb: "Lift a surface off the page. A widget wears its shadow in its chrome; a shape takes one as paint.",
        gestures: &[],
        source: source!("src/demos/paint/shadows.rs"),
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Floating",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Raised",
            set: |d| {
                *d = Self {
                    offset: 4.0,
                    blur: 8.0,
                    alpha: 0.2,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "At rest",
            set: |d| {
                *d = Self {
                    offset: 1.0,
                    blur: 2.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Hard edge",
            set: |d| {
                *d = Self {
                    offset: 8.0,
                    blur: 0.0,
                    alpha: 1.0,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Tucked under",
            set: |d| {
                *d = Self {
                    offset: 24.0,
                    blur: 12.0,
                    spread: -12.0,
                    alpha: 0.5,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Halo",
            set: |d| {
                *d = Self {
                    offset: 0.0,
                    blur: 18.0,
                    spread: 4.0,
                    alpha: 0.7,
                    color: RgbaF32::hex(0x3b82f6),
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Pressed in",
            set: |d| {
                *d = Self {
                    offset: 3.0,
                    blur: 8.0,
                    alpha: 0.45,
                    kind: ShadowKind::Inset,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Under glass",
            set: |d| {
                *d = Self {
                    offset: 8.0,
                    blur: 12.0,
                    alpha: 0.5,
                    fill: 0.4,
                    ..Self::default()
                }
            },
        },
    ];

    fn knobs(&mut self, inspector: &mut Inspector<'_>) {
        let px = |range| Number {
            range,
            step: 1.0,
            unit: " px",
        };
        let share = Number {
            range: 0.0..=1.0,
            step: 0.05,
            unit: "",
        };
        inspector.group("Shadow");
        inspector.number("offset", &mut self.offset, px(0.0..=40.0));
        inspector.number("blur", &mut self.blur, px(0.0..=40.0));
        inspector.number("spread", &mut self.spread, px(-20.0..=20.0));
        inspector.number("alpha", &mut self.alpha, share.clone());
        inspector.color("color", &mut self.color);
        inspector.choice("kind", &mut self.kind, &KINDS);
        inspector.group("Card");
        inspector.number("radius", &mut self.radius, px(0.0..=40.0));
        inspector.number("fill", &mut self.fill, share);
    }

    fn stage(&mut self, ui: &mut Ui, _app: &mut AppState, _k: Kit) {
        let shadow = Shadow {
            color: self.color.with_alpha(self.alpha),
            offset: Vec2::new(0.0, self.offset),
            blur: self.blur,
            spread: self.spread,
            kind: self.kind,
        };
        let card = Chrome::rounded(PAPER.with_alpha(self.fill), self.radius).with_shadow(shadow);
        desk(ui, shadow, |ui| {
            Panel::vstack()
                .size((Sizing::fixed(CARD_W), Sizing::HUG))
                .padding(24.0)
                .gap(10.0)
                .chrome(card)
                .show(ui, weather);
        });
    }
}

/// The desk under the card, and a ruler from the card's lower edge to the end of its shadow.
fn desk(ui: &mut Ui, shadow: Shadow, card: impl FnOnce(&mut Ui)) {
    // A Gaussian reads as gone two σ out, which is all of CSS's `blur-radius`.
    let reach = match shadow.kind {
        ShadowKind::Drop => (shadow.offset.y + shadow.spread + 2.0 * shadow.blur).max(0.0),
        ShadowKind::Inset => 0.0,
    };
    Panel::vstack()
        .size(SizeSpec::FILL)
        .justify(Justify::Center)
        .child_align(Align::CENTER)
        .chrome(Chrome::new(DESK))
        .show(ui, |ui| {
            let below = |salt: &'static str| {
                Panel::hstack()
                    .id_salt(salt)
                    .size((Sizing::fixed(CARD_W + 2.0 * RULER_W), Sizing::fixed(reach)))
                    .padding((CARD_W + RULER_W + M.space.sm, 0.0, 0.0, 0.0))
                    .gap(M.space.sm)
            };
            // As much room above as the ruler takes below, so the card stays in the middle.
            below("above").show(ui, |_| {});
            card(ui);
            below("below").show(ui, |ui| {
                if reach > 0.0 {
                    ruler::bracket(ui, Axis::Y, INK, Sizing::fixed(reach));
                    let text = fmt!(ui, "reach {reach:.0}");
                    Text::new(text)
                        .color(INK)
                        .family(FontFamily::MONO)
                        .font_size(M.text.caption)
                        .show(ui);
                }
            });
        });
}

fn weather(ui: &mut Ui) {
    let line = |ui: &mut Ui, name: &'static str, value: &'static str| {
        Panel::hstack()
            .id_salt(name)
            .size(SizeSpec::FILL_W)
            .justify(Justify::SpaceBetween)
            .show(ui, |ui| {
                for text in [name, value] {
                    Text::new(text).id_salt(text).color(INK).show(ui);
                }
            });
    };
    Text::new("Tonight, 21:40")
        .color(INK_DIM)
        .font_size(M.text.caption)
        .show(ui);
    Text::new("Dome open")
        .color(INK)
        .font_size(24.0)
        .bold()
        .show(ui);
    line(ui, "Seeing", "1.4″");
    line(ui, "Humidity", "41%");
}
