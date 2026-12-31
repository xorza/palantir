//! [`Recipe`]: every setting of the developed picture, the presets, and the tables a texel is read
//! through.

use std::array;

use palantir::SrgbaU8;
use palantir::glam::Vec3;

use crate::curve::Curve;

/// What is done to the raw light. All of it at 0 leaves the picture as it came.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Recipe {
    /// In stops: each doubles the light.
    pub(crate) exposure: f32,
    /// −1, bluer, to 1, more orange.
    pub(crate) warmth: f32,
    pub(crate) contrast: f32,
    pub(crate) highlights: f32,
    pub(crate) shadows: f32,
    /// One for all three channels, then one for each, as [`Channel::ALL`] has them.
    pub(crate) curves: [Curve; Channel::ALL.len()],
    /// −1 leaves gray, 1 doubles the colors.
    pub(crate) saturation: f32,
}

/// A setting of a [`Recipe`] that is one number and rests at 0.
#[derive(Clone, Copy, Debug)]
pub enum Setting {
    Exposure,
    Contrast,
    Highlights,
    Shadows,
    Warmth,
    Saturation,
}

impl Setting {
    pub(crate) const ALL: [Self; 6] = [
        Self::Exposure,
        Self::Contrast,
        Self::Highlights,
        Self::Shadows,
        Self::Warmth,
        Self::Saturation,
    ];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Exposure => "Exposure",
            Self::Contrast => "Contrast",
            Self::Highlights => "Highlights",
            Self::Shadows => "Shadows",
            Self::Warmth => "Warmth",
            Self::Saturation => "Saturation",
        }
    }

    /// How far it goes either way.
    pub(crate) const fn reach(self) -> f64 {
        match self {
            Self::Exposure => 3.0,
            _ => 1.0,
        }
    }
}

impl Recipe {
    pub(crate) const fn setting_mut(&mut self, setting: Setting) -> &mut f32 {
        match setting {
            Setting::Exposure => &mut self.exposure,
            Setting::Contrast => &mut self.contrast,
            Setting::Highlights => &mut self.highlights,
            Setting::Shadows => &mut self.shadows,
            Setting::Warmth => &mut self.warmth,
            Setting::Saturation => &mut self.saturation,
        }
    }
}

/// A recipe to start from.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Preset {
    Plain,
    Ember,
    Glacier,
    Silver,
}

impl Preset {
    pub(crate) const ALL: [Self; 4] = [Self::Plain, Self::Ember, Self::Glacier, Self::Silver];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Plain => "Plain",
            Self::Ember => "Ember",
            Self::Glacier => "Glacier",
            Self::Silver => "Silver",
        }
    }

    pub(crate) fn recipe(self) -> Recipe {
        let plain = Recipe::default();
        match self {
            Self::Plain => plain,
            Self::Ember => Recipe {
                exposure: 0.35,
                warmth: 0.55,
                contrast: 0.35,
                saturation: 0.45,
                ..plain
            },
            Self::Glacier => Recipe {
                exposure: 0.2,
                warmth: -0.8,
                highlights: -0.4,
                shadows: 0.3,
                saturation: -0.1,
                ..plain
            },
            Self::Silver => Recipe {
                contrast: 0.6,
                shadows: 0.4,
                saturation: -1.0,
                ..plain
            },
        }
    }
}

/// What a curve bends.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum Channel {
    #[default]
    All,
    Red,
    Green,
    Blue,
}

impl Channel {
    pub(crate) const ALL: [Self; 4] = [Self::All, Self::Red, Self::Green, Self::Blue];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Red => "R",
            Self::Green => "G",
            Self::Blue => "B",
        }
    }
}

/// Rec. 709's weights of the encoded channels.
const LUMA: Vec3 = Vec3::new(0.2126, 0.7152, 0.0722);

/// The steps of a [`Tables`] table. They go by the light's square root, which puts more of them
/// where a print is dark.
const STEPS: usize = 4096;
/// The light the last step stands for.
const LIGHT_MAX: f32 = 8.0;

/// What a [`Recipe`] makes of each channel's light, worked out once a print instead of once a texel:
/// only what crosses the channels is left to do there.
#[derive(Debug)]
pub(crate) struct Tables {
    channels: [Vec<f32>; 3],
    saturation: f32,
}

impl Tables {
    pub(crate) fn of(recipe: &Recipe) -> Self {
        let [all, own @ ..] = &recipe.curves;
        let light = recipe.exposure.exp2();
        let warm = (0.6 * recipe.warmth).exp2();
        let gains = [light * warm, light, light / warm];
        let table = |channel: usize| {
            let steps = 0..STEPS;
            let tone = steps.map(|step| {
                let root = step as f32 / (STEPS - 1) as f32;
                let tone = toned(gains[channel] * LIGHT_MAX * root * root, recipe);
                own[channel].at(all.at(tone))
            });
            tone.collect()
        };
        Self {
            channels: array::from_fn(table),
            saturation: recipe.saturation,
        }
    }

    /// The print of `light`, encoded, each channel 0 to 1.
    #[expect(clippy::cast_sign_loss, reason = "a root is never below 0")]
    pub(crate) fn print(&self, light: Vec3) -> Vec3 {
        let share = (light / LIGHT_MAX).clamp(Vec3::ZERO, Vec3::ONE);
        let last = (STEPS - 1) as f32;
        let [r, g, b] = share
            .to_array()
            .map(|share| (share.sqrt() * last + 0.5) as usize);
        let [red, green, blue] = &self.channels;
        let toned = Vec3::new(red[r], green[g], blue[b]);
        let luma = toned.dot(LUMA);
        let color = Vec3::splat(luma) + (1.0 + self.saturation) * (toned - luma);
        color.clamp(Vec3::ZERO, Vec3::ONE)
    }
}

/// The encoded tone of a channel's `light`, as a screen shows it, under the recipe's contrast,
/// highlights and shadows. A recipe that sets none changes nothing, so a picture opens as it came.
fn toned(light: f32, recipe: &Recipe) -> f32 {
    let shown = light.min(1.0);
    let tone = if shown <= 0.003_130_8 {
        12.92 * shown
    } else {
        1.055 * shown.powf(1.0 / 2.4) - 0.055
    };
    let smooth = |from: f32, to: f32, x: f32| {
        let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let tone = tone + recipe.contrast * (smooth(0.0, 1.0, tone) - tone);
    let tone = tone + 0.28 * recipe.highlights * smooth(0.4, 1.0, tone);
    let tone = tone + 0.9 * recipe.shadows * tone * (1.0 - smooth(0.0, 0.6, tone));
    tone.clamp(0.0, 1.0)
}

/// `print`'s bytes.
#[expect(clippy::cast_sign_loss, reason = "a print is 0 to 1")]
pub(crate) fn bytes(print: Vec3) -> SrgbaU8 {
    let [r, g, b] = (255.0 * print + 0.5)
        .to_array()
        .map(|channel| channel as u8);
    SrgbaU8::rgb(r, g, b)
}

#[cfg(test)]
mod tests {
    use palantir::glam::{Vec2, Vec3};

    use crate::curve::Curve;
    use crate::recipe::{Preset, Recipe, Tables};

    fn printed(recipe: &Recipe, raw: Vec3) -> Vec3 {
        Tables::of(recipe).print(raw)
    }

    /// Each setting does its own thing to a dim orange and leaves what it should not touch.
    #[test]
    fn each_setting_does_what_its_name_says() {
        let raw = Vec3::new(0.3, 0.15, 0.05);
        let plain = printed(&Recipe::default(), raw);
        assert!(plain.x > plain.y, "{plain}");
        assert!(plain.y > plain.z, "{plain}");
        let with = |set: fn(&mut Recipe)| {
            let mut recipe = Recipe::default();
            set(&mut recipe);
            printed(&recipe, raw)
        };
        assert!(with(|r| r.exposure = 1.0).cmpgt(plain).all());
        assert!(with(|r| r.shadows = 1.0).y > plain.y);
        let warm = with(|r| r.warmth = 1.0);
        assert!(warm.x > plain.x, "{warm}");
        assert!(warm.z < plain.z, "{warm}");
        let gray = with(|r| r.saturation = -1.0);
        assert!((gray.max_element() - gray.min_element()) < 1e-6, "{gray}");
        let vivid = with(|r| r.saturation = 0.5);
        assert!(vivid.x > plain.x, "{vivid}");
        assert!(vivid.z < plain.z, "{vivid}");
        let red_out = with(|r| {
            r.curves[1] = Curve::through(&[Vec2::ZERO, Vec2::X]);
        });
        assert_eq!(red_out.x, 0.0);
        assert_eq!(red_out.y, plain.y, "one channel's curve leaves the others");
        // The two that act where the print is bright.
        let bright = Vec3::splat(2.0);
        let held = printed(
            &Recipe {
                highlights: -1.0,
                ..Recipe::default()
            },
            bright,
        );
        assert!(held.cmplt(printed(&Recipe::default(), bright)).all());
        assert_eq!(
            printed(
                &Recipe {
                    contrast: 1.0,
                    ..Recipe::default()
                },
                Vec3::ZERO
            ),
            Vec3::ZERO
        );
    }

    /// Plain is the picture as it came, and no two presets are one.
    #[test]
    fn each_preset_is_its_own() {
        assert_eq!(Preset::Plain.recipe(), Recipe::default());
        for (idx, preset) in Preset::ALL.into_iter().enumerate() {
            let recipe = preset.recipe();
            let same = |other: Preset| other.recipe() == recipe;
            assert_eq!(Preset::ALL.into_iter().position(same), Some(idx));
        }
    }
}
