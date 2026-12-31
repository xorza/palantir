//! [`Recipe`]: every setting of the developed picture, and the tables a texel is read through.

use palantir::glam::Vec3;
use palantir::{RgbaF32, SrgbaU8};

use crate::develop::curve::Curve;

/// What is done to the raw light, in the order the fields stand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Recipe {
    /// In stops: each doubles the light.
    pub(super) exposure: f32,
    /// −1, bluer, to 1, more orange.
    pub(super) warmth: f32,
    pub(super) contrast: f32,
    pub(super) highlights: f32,
    pub(super) shadows: f32,
    /// One for all three channels, then one for each.
    pub(super) curves: [Curve; Channel::ALL.len()],
    /// 0 leaves gray, 1 the colors as they are.
    pub(super) saturation: f32,
    /// Laid into the shadows, as strong as its alpha.
    pub(super) tint: RgbaF32,
}

impl Default for Recipe {
    fn default() -> Self {
        Self {
            exposure: 0.0,
            warmth: 0.0,
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            curves: [Curve::default(); _],
            saturation: 1.0,
            tint: RgbaF32::hexa(0x3a78_a000),
        }
    }
}

/// A setting and the value it takes; the curves bend by a [press and a
/// drag](crate::develop::DevelopAction).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RecipeChange {
    Exposure(f32),
    Warmth(f32),
    Contrast(f32),
    Highlights(f32),
    Shadows(f32),
    Saturation(f32),
    Tint(RgbaF32),
}

impl Recipe {
    pub(super) const fn set(&mut self, change: RecipeChange) {
        match change {
            RecipeChange::Exposure(exposure) => self.exposure = exposure,
            RecipeChange::Warmth(warmth) => self.warmth = warmth,
            RecipeChange::Contrast(contrast) => self.contrast = contrast,
            RecipeChange::Highlights(highlights) => self.highlights = highlights,
            RecipeChange::Shadows(shadows) => self.shadows = shadows,
            RecipeChange::Saturation(saturation) => self.saturation = saturation,
            RecipeChange::Tint(tint) => self.tint = tint,
        }
    }
}

/// What a curve bends.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Channel {
    All,
    Red,
    Green,
    Blue,
}

impl Channel {
    pub(super) const ALL: [Self; 4] = [Self::All, Self::Red, Self::Green, Self::Blue];

    pub(super) const fn label(self) -> &'static str {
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

/// A texel's raw light, as the step of a [`Tables`] table each channel is read at. The steps go by
/// the light's square root, which puts more of them where a print is dark.
#[derive(Clone, Copy, Debug)]
pub(super) struct RawTexel {
    steps: [u16; 3],
}

impl RawTexel {
    const STEPS: usize = 4096;
    /// The light the last step stands for.
    const LIGHT_MAX: f32 = 8.0;

    #[expect(clippy::cast_sign_loss, reason = "a root is never below 0")]
    pub(super) fn of(light: Vec3) -> Self {
        let share = (light / Self::LIGHT_MAX).clamp(Vec3::ZERO, Vec3::ONE);
        let last = (Self::STEPS - 1) as f32;
        let steps = share
            .to_array()
            .map(|share| (share.sqrt() * last + 0.5) as u16);
        Self { steps }
    }
}

/// What a [`Recipe`] makes of each channel's raw light, worked out once a change instead of once a
/// texel: only what crosses the channels is left to do there.
#[derive(Debug)]
pub(super) struct Tables {
    channels: [Vec<f32>; 3],
    saturation: f32,
    tint: Vec3,
    tint_strength: f32,
}

impl Tables {
    pub(super) const fn new() -> Self {
        Self {
            channels: [const { Vec::new() }; 3],
            saturation: 1.0,
            tint: Vec3::ZERO,
            tint_strength: 0.0,
        }
    }

    pub(super) fn set(&mut self, recipe: &Recipe) {
        let [all, own @ ..] = &recipe.curves;
        let light = recipe.exposure.exp2();
        let warm = (0.6 * recipe.warmth).exp2();
        let gains = [light * warm, light, light / warm];
        for ((table, curve), gain) in self.channels.iter_mut().zip(own).zip(gains) {
            table.clear();
            table.extend((0..RawTexel::STEPS).map(|step| {
                let root = step as f32 / (RawTexel::STEPS - 1) as f32;
                let tone = toned(gain * RawTexel::LIGHT_MAX * root * root, recipe);
                curve.at(all.at(tone))
            }));
        }
        self.saturation = recipe.saturation;
        let tint = recipe.tint.to_srgba8();
        self.tint = Vec3::new(f32::from(tint.r), f32::from(tint.g), f32::from(tint.b)) / 255.0;
        self.tint_strength = recipe.tint.a;
    }

    /// The print of `raw`, encoded, each channel 0 to 1.
    pub(super) fn print(&self, raw: RawTexel) -> Vec3 {
        let [red, green, blue] = &self.channels;
        let [r, g, b] = raw.steps.map(usize::from);
        let toned = Vec3::new(red[r], green[g], blue[b]);
        let luma = toned.dot(LUMA);
        let color = Vec3::splat(luma) + self.saturation * (toned - luma);
        let dark = 1.0 - luma;
        let color = color.lerp(self.tint, self.tint_strength * dark * dark);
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
pub(super) fn bytes(print: Vec3) -> SrgbaU8 {
    let [r, g, b] = (255.0 * print + 0.5)
        .to_array()
        .map(|channel| channel as u8);
    SrgbaU8::rgb(r, g, b)
}

#[cfg(test)]
mod tests {
    use palantir::RgbaF32;
    use palantir::glam::{Vec2, Vec3};

    use crate::develop::curve::Curve;
    use crate::develop::recipe::{RawTexel, Recipe, RecipeChange, Tables};

    fn printed(recipe: &Recipe, raw: Vec3) -> Vec3 {
        let mut tables = Tables::new();
        tables.set(recipe);
        tables.print(RawTexel::of(raw))
    }

    /// Each change sets its own setting and no other.
    #[test]
    fn each_change_sets_its_own_setting() {
        let stock = Recipe::default();
        let tint = RgbaF32::srgb(0.0, 0.0, 1.0);
        #[rustfmt::skip]
        let each = [
            (RecipeChange::Exposure(0.5), Recipe { exposure: 0.5, ..stock }),
            (RecipeChange::Warmth(0.5), Recipe { warmth: 0.5, ..stock }),
            (RecipeChange::Contrast(0.5), Recipe { contrast: 0.5, ..stock }),
            (RecipeChange::Highlights(0.5), Recipe { highlights: 0.5, ..stock }),
            (RecipeChange::Shadows(0.5), Recipe { shadows: 0.5, ..stock }),
            (RecipeChange::Saturation(0.5), Recipe { saturation: 0.5, ..stock }),
            (RecipeChange::Tint(tint), Recipe { tint, ..stock }),
        ];
        for (change, expected) in each {
            let mut recipe = stock;
            recipe.set(change);
            assert_eq!(recipe, expected, "{change:?}");
        }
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
        let gray = with(|r| r.saturation = 0.0);
        assert!((gray.max_element() - gray.min_element()) < 1e-6, "{gray}");
        let blue = with(|r| r.tint = RgbaF32::srgb(0.0, 0.0, 1.0));
        assert!(blue.z > plain.z, "{blue}");
        let red_out = with(|r| {
            r.curves[1] = Curve::through(&[Vec2::ZERO, Vec2::X]);
            r.saturation = 1.0;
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
}
