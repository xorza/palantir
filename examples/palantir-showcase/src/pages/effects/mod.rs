//! Effects: drawings the GPU works out pixel by pixel, from a function you write.

use std::time::Duration;

use palantir::{
    Align, Assets, BackdropEffect, BackdropReach, Block, Button, ButtonTheme, Chrome, Configure,
    EffectName, EffectPaint, EffectParams, EffectSource, FontWeight, PaintAnimation, Panel,
    PressEffect, PressParams, ReducedEffect, RgbaF32, Shape, SizeSpec, Sizing, Text, WidgetsTheme,
};

use crate::app::{Action, Showcase, Ui};
use crate::demo::{Demo, Source, knob, row};
use crate::style::{self, BLUE, DEMO_COLORS, INK_ON_COLOR, VIOLET};

const SOURCE: Source = Source {
    file: "pages/effects/mod.rs",
    text: include_str!("mod.rs"),
};
const WATER_SOURCE: Source = Source {
    file: "pages/effects/water.wgsl",
    text: include_str!("water.wgsl"),
};

#[derive(Debug)]
pub(crate) struct State {
    glow: f32,
    bend: f32,
    wavelength: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum Edit {
    Glow(f32),
    Bend(f32),
    Wavelength(f32),
}

impl State {
    /// Give palantir the effects, by the names their paints call them.
    pub(crate) fn load(assets: &mut Assets) -> Self {
        let aurora = EffectSource::new(include_str!("aurora.wgsl"))
            // Still, for a machine that saves its battery.
            .power_saver(ReducedEffect::Other(DUSK));
        // It bends what is under it, so palantir has to copy that much around it.
        let water = EffectSource::new(include_str!("water.wgsl"))
            .reach(|water: &Water| BackdropReach::Px(water.bend));
        for loaded in [
            assets.load_effect(DUSK, EffectSource::new(include_str!("dusk.wgsl"))),
            assets.load_effect(AURORA, aurora),
            assets.load_effect(RING, EffectSource::new(include_str!("ring.wgsl"))),
            assets.load_effect(WATER, water),
        ] {
            loaded.expect("the app's effects compile");
        }
        Self {
            glow: 8.0,
            bend: 6.0,
            wavelength: 36.0,
        }
    }

    pub(crate) const fn update(&mut self, edit: Edit) {
        match edit {
            Edit::Glow(glow) => self.glow = glow,
            Edit::Bend(bend) => self.bend = bend,
            Edit::Wavelength(wavelength) => self.wavelength = wavelength,
        }
    }
}

/// What the aurora's code reads. The fields are those of its `Params`, in the same order.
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
    /// How far the glow gets, where it has faded to nothing.
    reach: f32,
    /// The distance over which it falls to 1/e.
    glow: f32,
    pad0: f32,
    pad1: f32,
}

#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable, EffectParams)]
#[repr(C)]
struct Water {
    tint: RgbaF32,
    /// How far a ring bends what is under it.
    bend: f32,
    /// From one ring to the next.
    wavelength: f32,
    pad0: f32,
    pad1: f32,
}

const AURORA: EffectName<Sky> = EffectName::named("showcase.aurora").expect("the name fits");
const DUSK: EffectName<Sky> = EffectName::named("showcase.dusk").expect("the name fits");
const RING: EffectName<Ring> = EffectName::named("showcase.ring").expect("the name fits");
const WATER: EffectName<Water, BackdropEffect> =
    EffectName::named("showcase.water").expect("the name fits");

/// How long each effect takes to come back to its start, as its code has it too.
const AURORA_LOOP_S: u64 = 20;
const RING_LOOP_S: u64 = 6;
const WATER_LOOP_S: u64 = 4;

const SKY: Demo = Demo::new("A moving sky", SOURCE, "fn sky")
    .about("The app gives two colors, and the effect does the rest. It stands still while motion is reduced.")
    .whole(220.0);
const HALO: Demo = Demo::new("A ring around a card", SOURCE, "fn halo")
    .about("An effect may draw outside its shape.")
    .drawing(300.0, 240.0);
const PICTURE: Demo = Demo::new("Water over a picture", WATER_SOURCE, "fn effect")
    .about("This one reads what is painted under it. The code is the effect's own, in WGSL: it runs once for each pixel.")
    .drawing(340.0, 240.0);
const PRESSES: Demo = Demo::new("A press that spreads", SOURCE, "fn presses")
    .about("Palantir brings these two. Press and hold a button.");

pub(crate) fn show(ui: &mut Ui, app: &Showcase) {
    let state = &app.pages.effects;
    SKY.show(ui, app, sky);
    HALO.show_with(
        ui,
        app,
        |ui| halo(ui, state),
        |ui| {
            knob(ui, "Glow", state.glow, 2.0..=20.0, " px", |v| {
                Action::Effects(Edit::Glow(v))
            });
        },
    );
    PICTURE.show_with(
        ui,
        app,
        |ui| picture(ui, state),
        |ui| {
            knob(ui, "Bend", state.bend, 0.0..=16.0, " px", |v| {
                Action::Effects(Edit::Bend(v))
            });
            knob(
                ui,
                "Wavelength",
                state.wavelength,
                12.0..=80.0,
                " px",
                |v| Action::Effects(Edit::Wavelength(v)),
            );
        },
    );
    PRESSES.show(ui, app, presses);
}

fn sky(ui: &mut Ui) {
    let colors = Sky {
        low: RgbaF32::hex(0x0b1424),
        high: RgbaF32::hex(0x37b59a),
    };
    let clock = PaintAnimation::clock().with_period(Duration::from_secs(AURORA_LOOP_S));
    if let Some(shape) = ui.add_shape(Shape::rect(), EffectPaint::new(AURORA, colors)) {
        shape.animate(clock);
    }
}

fn halo(ui: &mut Ui, state: &State) {
    let reach = 4.0 * state.glow;
    let ring = Ring {
        color_a: BLUE,
        color_b: VIOLET,
        reach,
        glow: state.glow,
        pad0: 0.0,
        pad1: 0.0,
    };
    let clock = PaintAnimation::clock().with_period(Duration::from_secs(RING_LOOP_S));
    Panel::zstack()
        .size((180.0, 120.0))
        .align(Align::CENTER)
        .show(ui, |ui| {
            let card = Shape::rect().corners(18.0);
            if let Some(shape) = ui.add_shape(card, EffectPaint::new(RING, ring).outside(reach)) {
                shape.animate(clock);
            }
            ui.add_shape(card, RgbaF32::hex(0x26333a));
        });
}

fn picture(ui: &mut Ui, state: &State) {
    let water = Water {
        tint: BLUE.with_alpha(0.18),
        bend: state.bend,
        wavelength: state.wavelength,
        pad0: 0.0,
        pad1: 0.0,
    };
    let clock = PaintAnimation::clock().with_period(Duration::from_secs(WATER_LOOP_S));
    Panel::hstack().size(SizeSpec::FILL).show(ui, |ui| {
        for (stripe, color) in DEMO_COLORS.into_iter().enumerate() {
            Block::new()
                .id_salt(stripe)
                .size(SizeSpec::FILL)
                .chrome(Chrome::new(color))
                .show(ui);
        }
    });
    Text::new("Water")
        .font_size(72.0)
        .weight(FontWeight::BOLD)
        .color(INK_ON_COLOR)
        .align(Align::CENTER)
        .show(ui);
    Panel::zstack()
        .id_salt("water")
        .size(SizeSpec::FILL)
        .show(ui, |ui| {
            if let Some(shape) = ui.add_shape(Shape::rect(), EffectPaint::new(WATER, water)) {
                shape.animate(clock);
            }
        });
}

fn presses(ui: &mut Ui) {
    let flat = pressed_by(ui, EffectName::RIPPLE, 225);
    let sparkle = pressed_by(ui, EffectName::SPARKLE, 450);
    row(ui, |ui| {
        let size = (Sizing::fixed(180.0), Sizing::fixed(52.0));
        Button::new().label("Flat").style(&flat).size(size).show(ui);
        Button::new()
            .label("Sparkling")
            .style(&sparkle)
            .size(size)
            .show(ui);
    });
}

/// The theme's button, whose press spreads by `effect` over `enter_ms`.
fn pressed_by(ui: &mut Ui, effect: EffectName<PressParams>, enter_ms: u64) -> ButtonTheme {
    let ink = style::colors(ui).ink;
    let mut theme = ui.theme_part::<WidgetsTheme>().button.clone();
    theme.defaults.press = Some(PressEffect {
        effect,
        color: ink.with_alpha(0.2),
        highlight: ink.with_alpha(0.55),
        enter: Duration::from_millis(enter_ms),
        exit: Duration::from_millis(300),
    });
    theme
}

#[cfg(test)]
mod tests {
    use crate::pages::effects::{AURORA_LOOP_S, RING_LOOP_S, WATER_LOOP_S};

    /// Each effect's code comes back to its start when its clock does.
    #[test]
    fn each_effect_loops_with_its_clock() {
        for (wgsl, loop_s) in [
            (include_str!("aurora.wgsl"), AURORA_LOOP_S),
            (include_str!("ring.wgsl"), RING_LOOP_S),
            (include_str!("water.wgsl"), WATER_LOOP_S),
        ] {
            let line = format!("const LOOP_S: f32 = {loop_s}.0;");
            assert!(wgsl.contains(&line), "{line} in {wgsl}");
        }
    }
}
