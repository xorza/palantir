//! Shaders: the app's own effects, each a WGSL `fn effect` beside this file, and the stock press
//! ripples.

use std::time::Duration;

use palantir::{
    Align, BackdropEffect, BackdropReach, Button, Chrome, ColorEffect, Configure, Corners,
    EffectKind, EffectName, EffectPaint, EffectParams, EffectSource, Justify, PaintAnimation,
    Panel, PressEffect, PressParams, Rect, ReducedEffect, RgbaF32, Shape, SizeSpec, Sizing, Text,
    Ui, WidgetId,
};

use crate::app_state::AppState;
use crate::entry::{Entry, Feature, Gesture, Group, PageKind, api, source};
use crate::look::kit::Kit;
use crate::stage::inspector::{Choice, Inspector, Number, choice};
use crate::stage::{self, Demo, Preset};

#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable, EffectParams)]
#[repr(C)]
struct Sky {
    low: RgbaF32,
    high: RgbaF32,
}

#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable, EffectParams)]
#[repr(C)]
struct Ring {
    color_a: RgbaF32,
    color_b: RgbaF32,
    /// The halo's reach, logical px, where the glow has faded to nothing.
    reach: f32,
    /// The distance over which the glow falls to 1/e.
    glow: f32,
    pad: [f32; 2],
}

#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable, EffectParams)]
#[repr(C)]
struct Water {
    tint: RgbaF32,
    /// How far a ring bends what is under it, logical px.
    amplitude: f32,
    /// The distance between two rings.
    wavelength: f32,
    pad: [f32; 2],
}

const AURORA: EffectName<Sky> = EffectName::named("showcase2.aurora").expect("the name fits");
const DUSK: EffectName<Sky> = EffectName::named("showcase2.dusk").expect("the name fits");
const RING: EffectName<Ring> = EffectName::named("showcase2.ring").expect("the name fits");
const WATER: EffectName<Water, BackdropEffect> =
    EffectName::named("showcase2.water").expect("the name fits");

#[derive(Clone, Copy, Debug, PartialEq)]
enum Effect {
    Aurora,
    Halo,
    Water,
    Ripple,
    Sparkle,
}
const EFFECTS: [Choice<Effect>; 5] = [
    choice!("Aurora", Effect::Aurora),
    choice!("Halo", Effect::Halo),
    choice!("Water", Effect::Water),
    choice!("Press ripple", Effect::Ripple),
    choice!("Press sparkle", Effect::Sparkle),
];

#[derive(Debug)]
pub(crate) struct Shaders {
    effect: Effect,
    low: RgbaF32,
    high: RgbaF32,
    reach: f32,
    glow: f32,
    amplitude: f32,
    wavelength: f32,
}

impl Default for Shaders {
    fn default() -> Self {
        Self {
            effect: Effect::Aurora,
            low: RgbaF32::hex(0x0b1026),
            high: RgbaF32::hex(0x2dd4a7),
            reach: 48.0,
            glow: 12.0,
            amplitude: 6.0,
            wavelength: 40.0,
        }
    }
}

impl Demo for Shaders {
    const ENTRY: &'static Entry = &Entry {
        kind: PageKind::Feature(Feature {
            group: Group::Light,
            seen_in: &[],
            apis: &[
                api!(Ui::load_effect::<Sky, ColorEffect>),
                api!(EffectPaint::outside as fn(EffectPaint<Ring>, f32) -> EffectPaint<Ring>),
                api!(
                    EffectSource::power_saver
                        as fn(EffectSource<Sky>, ReducedEffect<Sky>) -> EffectSource<Sky>
                ),
                api!(EffectName::RIPPLE as EffectName<PressParams>),
                api!(EffectName::SPARKLE as EffectName<PressParams>),
            ],
        }),
        label: "Shaders",
        blurb: "A WGSL function as a paint: inside a shape, around it, or over what lies under it.",
        gestures: &[Gesture::Act("press")],
        source: source!("src/demos/light/shaders/mod.rs"),
        show: stage::show::<Self>,
    };
    const PRESETS: &'static [Preset<Self>] = &[
        Preset {
            name: "Aurora",
            set: |d| *d = Self::default(),
        },
        Preset {
            name: "Halo",
            set: |d| {
                *d = Self {
                    effect: Effect::Halo,
                    low: RgbaF32::hex(0x3b82f6),
                    high: RgbaF32::hex(0xf0598c),
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Water",
            set: |d| {
                *d = Self {
                    effect: Effect::Water,
                    low: RgbaF32::hexa(0x1a73_b32e),
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Press ripple",
            set: |d| {
                *d = Self {
                    effect: Effect::Ripple,
                    ..Self::default()
                }
            },
        },
        Preset {
            name: "Press sparkle",
            set: |d| {
                *d = Self {
                    effect: Effect::Sparkle,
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
        inspector.choice("effect", &mut self.effect, &EFFECTS);
        inspector.color("low", &mut self.low);
        inspector.color("high", &mut self.high);
        inspector.group("Halo");
        inspector.number("reach", &mut self.reach, px(8.0..=80.0));
        inspector.number("glow", &mut self.glow, px(1.0..=40.0));
        inspector.group("Water");
        inspector.number("amplitude", &mut self.amplitude, px(0.0..=20.0));
        inspector.number("wavelength", &mut self.wavelength, px(12.0..=120.0));
    }

    fn stage(&mut self, ui: &mut Ui, _app: &mut AppState, k: Kit) {
        load(ui);
        let pad = [0.0; 2];
        match self.effect {
            Effect::Aurora => {
                let (low, high) = (self.low, self.high);
                loop_every(ui, 20, 0.0, EffectPaint::new(AURORA, Sky { low, high }));
            }
            Effect::Halo => card(ui, k, |ui| {
                let ring = Ring {
                    color_a: self.low,
                    color_b: self.high,
                    reach: self.reach,
                    glow: self.glow,
                    pad,
                };
                let halo = EffectPaint::new(RING, ring).outside(self.reach);
                loop_every(ui, 6, CARD_RADIUS, halo);
            }),
            Effect::Water => {
                stones(ui);
                let water = Water {
                    tint: self.low,
                    amplitude: self.amplitude,
                    wavelength: self.wavelength,
                    pad,
                };
                loop_every(ui, 4, 0.0, EffectPaint::new(WATER, water));
            }
            Effect::Ripple => press(ui, k, EffectName::RIPPLE),
            Effect::Sparkle => press(ui, k, EffectName::SPARKLE),
        }
    }
}

/// Paint the widget under way, its corners at `radius`, with `paint`, whose clock starts over every
/// `seconds`: the `LOOP_S` of its WGSL, where its waves join.
fn loop_every<U: EffectParams, K: EffectKind>(
    ui: &mut Ui,
    seconds: u64,
    radius: f32,
    paint: EffectPaint<U, K>,
) {
    let shape = ui.add_shape(Shape::rect().corners(Corners::all(radius)), paint);
    if let Some(shape) = shape {
        shape.animate(PaintAnimation::clock().with_period(Duration::from_secs(seconds)));
    }
}

/// Load the demo's effects, once a window.
fn load(ui: &Ui) {
    if ui.has_effect(AURORA) {
        return;
    }
    let dusk = EffectSource::new(include_str!("dusk.wgsl"));
    let aurora =
        EffectSource::new(include_str!("aurora.wgsl")).power_saver(ReducedEffect::Other(DUSK));
    let ring = EffectSource::new(include_str!("ring.wgsl"));
    // A wave bends each read by its amplitude at most, so the backdrop reaches as far.
    let water = EffectSource::new(include_str!("water.wgsl"))
        .reach(|water: &Water| BackdropReach::Px(water.amplitude));
    for loaded in [
        ui.load_effect(DUSK, dusk),
        ui.load_effect(AURORA, aurora),
        ui.load_effect(RING, ring),
        ui.load_effect(WATER, water),
    ] {
        loaded.expect("the page's effects meet the contract");
    }
}

const CARD_RADIUS: f32 = 20.0;

fn card(ui: &mut Ui, k: Kit, halo: impl FnOnce(&mut Ui)) {
    Panel::vstack()
        .size((Sizing::fixed(260.0), Sizing::fixed(160.0)))
        .child_align(Align::CENTER)
        .justify(Justify::Center)
        .chrome(Chrome::rounded(k.t.raised, Corners::all(CARD_RADIUS)))
        .show(ui, |ui| {
            halo(ui);
            Text::new("Recording").style(&k.t.title()).show(ui);
        });
}

/// What lies under the water: a floor of tiles.
fn stones(ui: &mut Ui) {
    const TILE: f32 = 56.0;
    const GAP: f32 = 6.0;
    const TONES: [RgbaF32; 4] = [
        RgbaF32::hex(0x2563a8),
        RgbaF32::hex(0x3b82c4),
        RgbaF32::hex(0x1e4e86),
        RgbaF32::hex(0x5aa0d8),
    ];
    let id = WidgetId::from_hash("showcase::shaders::floor");
    let size = ui.tracked_size(id).unwrap_or_default();
    Panel::canvas().id(id).size(SizeSpec::FILL).show(ui, |ui| {
        let mut y = GAP;
        let mut row = 0;
        while y < size.h {
            let mut x = GAP;
            for tone in TONES.iter().cycle().skip(row) {
                if x >= size.w {
                    break;
                }
                let tile = Shape::rect().at(Rect::new(x, y, TILE, TILE));
                ui.add_shape(tile.corners(Corners::all(8.0)), *tone);
                x += TILE + GAP;
            }
            y += TILE + GAP;
            // Three on, of four tones, so no two rows match and none repeats its neighbor.
            row = (row + 3) % TONES.len();
        }
    });
}

/// A button whose theme draws `effect` at each press, from where it was pressed.
fn press(ui: &mut Ui, k: Kit, effect: EffectName<PressParams>) {
    let mut theme = ui.theme().button.clone();
    theme.defaults.press = Some(PressEffect {
        effect,
        color: k.t.ink.with_alpha(0.2),
        // Android's own, 141 of 255.
        highlight: k.t.ink.with_alpha(141.0 / 255.0),
        enter: Duration::from_millis(450),
        exit: Duration::from_millis(375),
    });
    Button::new()
        .label("Press and hold")
        .style(&theme)
        .size((280.0, 120.0))
        .show(ui);
}

#[cfg(test)]
mod tests {
    use crate::demos::light::shaders::Shaders;
    use crate::stage::Demo;

    /// Each effect's WGSL loops over the seconds after which its paint's clock starts over.
    #[test]
    fn each_wgsl_loops_over_its_clock() {
        for (wgsl, seconds) in [
            (include_str!("aurora.wgsl"), 20),
            (include_str!("ring.wgsl"), 6),
            (include_str!("water.wgsl"), 4),
        ] {
            let held = format!("const LOOP_S: f32 = {seconds}.0;");
            assert!(wgsl.contains(&held), "{held} in {wgsl}");
            let played = format!("loop_every(ui, {seconds}, ");
            assert!(Shaders::ENTRY.source.text.contains(&played), "{played}");
        }
    }
}
