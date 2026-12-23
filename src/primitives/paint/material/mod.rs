//! [`Material`]: a backdrop effect a box wears under its fill, and what holds its ink legible.
//!
//! # Decisions
//!
//! - **A material is a backdrop effect with its own parameters.** [`Material::new`] takes any
//!   backdrop effect's name and a value of its own parameter type, laid out inline as
//!   [`MaterialEffect`], as Flutter's `BackdropFilter` takes `ImageFilter.blur` or
//!   `ImageFilter.shader`, Android's `RenderEffect` a blur or a runtime shader, and Skia's
//!   `SkImageFilters` `Blur` or `RuntimeShader`. Frosted and glass are the stock effects
//!   ([`EffectName::FROSTED`](crate::EffectName::FROSTED), `GLASS`). Refused: one input type every
//!   effect reads; a shared allocation of the parameters, which every material built in a frame
//!   would pay; a closed enum of looks, whose looks are no effects.
//! - **It is named `Material`**, the platform term: Apple's materials, Fluent's Acrylic and Mica
//!   materials. Refused: `BackdropFilter`, as it names an effect and no filter; `Pane`, a dock's
//!   region; `Backdrop`, the pixels under a shape.
//! - **A material is a shape's.** A [`MaterialPaint`](crate::MaterialPaint) makes a rect, a
//!   circle or a triangle show the pixels painted before it in paint order, through the effect,
//!   under its own fill, its border over both, as CSS pairs `backdrop-filter` with
//!   `background-color` over the border box. Refused: a material as a `Brush` (WinUI's
//!   `AcrylicBrush`, SwiftUI's `Material`), which every text and stroke taking a brush would have
//!   to refuse; "glass cannot sample glass", as SwiftUI rules.
//! - **The capture blurs, the effect looks.** `backdrop_blur` is the σ of the capture's one
//!   downsampled blur, a Gaussian σ in logical px as [`Shadow::blur`](crate::Shadow) and CSS
//!   `blur()` take it, whatever the effect; [`Material::blur`] is the frost at saturation 1 and no
//!   grain. One effect is worn at many σ, so σ is the material's, as Android chains a blur
//!   `RenderEffect` into a runtime shader's and Flutter composes `ImageFilter.blur` inside
//!   `ImageFilter.shader`. Refused: a blur inside each effect; σ among the effect's parameters,
//!   which palantir must read to plan the capture before any effect runs; a stock effect for the
//!   blur alone, which a tween to a frost could not blend.
//! - **A material reads past its edge.** The blur is the exact convolution of what is painted
//!   around the box, so content glows in before it slides under a bar, and the effect reads as
//!   far past the box as its source declares ([`EffectSource::reach`](crate::EffectSource::reach)),
//!   the stock glass as far as its lens bends a ray. Refused: CSS's in-bounds read with mirrored
//!   edges and Android's clamped edges, which paint invented content there.
//! - **Palantir holds the ink legible, around any effect.** `max_luminance` caps the relative
//!   luminance of what the effect shows, before the fill, by scaling the color, so its hue and
//!   chroma hold. The ground under a box's text is then at most
//!   `(1 − α)·max_luminance + α·fill` whatever is painted behind it, and an author derives the
//!   ceiling from the contrast its inks need, as WCAG 1.4.3 measures it, or has
//!   [`Material::with_max_luminance_for`] derive it. Fluent's acrylic serves the same need with a
//!   luminosity layer (`AcrylicBrush::TintLuminosityOpacity`,
//!   <https://learn.microsoft.com/windows/winui/api/microsoft.ui.xaml.media.acrylicbrush>).
//!   `min_luminance` is its mirror for dark ink over light glass: it lifts what the effect shows
//!   by a neutral. The bounds, the fill, the dither and the border are palantir's stage around the
//!   effect, so an app's effect keeps them too. Refused: the luminosity blend and CSS
//!   `brightness()`, which compress or scale the dark range too; a fill alone, opaque enough to
//!   hold the bound over white.
//! - **Linear light.** The capture, the blur and the composite run in linear light, as the rest
//!   of the pipeline blends, so a blur keeps the energy of bright detail. Refused: blurring
//!   sRGB-encoded values to imitate a browser's look.
//! - **The default themes frost their floats.** The stock menus, popups, tooltips and modal wear
//!   `Metrics::float_material`, each its theme slot's `material` under its panel, as WinUI's
//!   flyouts wear acrylic.
//! - **Reduced transparency draws a material's box as a plain box.** While transparency is
//!   reduced, by the system's setting or `UiPreferences::transparency`, no capture, blur or effect
//!   runs: the box's fill and material give way to [`Material::fallback`], its border and shadow
//!   as they are, one draw of the plain box pipeline, as WinUI's acrylic turns into its
//!   `FallbackColor`
//!   (<https://learn.microsoft.com/windows/apps/design/style/acrylic>), and a CSS author restyles
//!   `background` under `prefers-reduced-transparency`. By default the fallback is the theme's
//!   surface, `Theme::material_fallback`, its float surface translucent at the least alpha that
//!   holds its text at 4.5:1 over any page ([`fallback_alpha`](ink_bound::fallback_alpha)); a
//!   float's is its own panel at the least alpha that holds its own ink; a scrim names its own
//!   dim. Refused: the fallback under the fill in the material's own draw, a stage branch, slot
//!   lanes and a stock no-op effect; two draws, whose antialiased edges composite twice; the effect
//!   over the window's ground, which drifted from the theme's colors; a transparent default, which
//!   leaves a box's ink unheld; a switch in the theme, as the choice is the person's or the
//!   system's, as CSS's `prefers-reduced-transparency` is.
//! - **A tween snaps the effect and blends the rest**, as a theme transition snaps a
//!   [`PressEffect`](crate::PressEffect): two materials over one effect blend their parameters
//!   lane by lane. An absent material blends through the target at rest ([`Material::at_rest`]),
//!   its parameters kept, as no effect names a neutral for them.

pub(crate) mod backdrop_reach;
pub(crate) mod ink_bound;
pub(crate) mod lens_optics;
pub(crate) mod material_effect;
pub(crate) mod material_paint;

use crate::primitives::brush::Brush;
use crate::primitives::color::RgbaF32;
use crate::primitives::effect::backdrop_fallback::BackdropFallback;
use crate::primitives::effect::effect_kind::BackdropEffect;
use crate::primitives::effect::effect_name::EffectName;
use crate::primitives::effect::effect_params::EffectParams;
use crate::primitives::effect::frosted_params::FrostedParams;
use crate::primitives::effect::glass_params::GlassParams;
use crate::primitives::effect::lens::Lens;
use crate::primitives::math::animatable::{Animatable, PX_SETTLE_EPS};
use crate::primitives::math::domain;
use crate::primitives::math::lerp::Lerp;
use crate::primitives::math::nan::NanCheck;
use crate::primitives::paint::material::ink_bound::{InkBound, ceiling_for, floor_for};
use crate::primitives::paint::material::material_effect::MaterialEffect;

/// A backdrop effect a box wears under its fill: the pixels painted before it in paint order,
/// blurred by the capture's σ, shown through the effect, held within its luminance bounds, under
/// the box's fill, as CSS pairs `backdrop-filter` with `background-color`.
///
/// The theme form of a backdrop effect, plain data a theme file saves and a transition blends; an
/// [`EffectPaint`](crate::EffectPaint) draws any effect at run time. A material reads past its
/// edge, so glass over glass is exact. It costs a capture and a blur on each frame where something
/// painted before it changes under it, and nothing on a frame where nothing does.
///
/// Checked where it enters a shape or a theme: `backdrop_blur` is a
/// [length](crate::widget::domain::is_length), each luminance bound a
/// [factor](crate::widget::domain::is_factor) and a [lane](crate::widget::domain::is_lane), each
/// parameter finite, and the fallback holds its own checks. The effect must be loaded where the
/// box records: a backdrop effect that binds no image and takes as many lanes as the material
/// holds.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
#[must_use]
pub struct Material {
    /// The backdrop effect that shows what the material reads, with its parameters.
    pub effect: MaterialEffect,
    /// The σ in logical px the pixels under the box are blurred by before the effect reads them;
    /// 0 reads them sharp.
    #[serde(
        default,
        deserialize_with = "crate::primitives::file::length",
        skip_serializing_if = "is_sharp"
    )]
    pub backdrop_blur: f32,
    /// The highest relative luminance the material shows under its fill, if any: a brighter pixel
    /// is scaled down to it, its hue and chroma kept. The lane it packs into rounds it down, never
    /// up; an 8-bit target then stores each channel within one encoded step of the composite,
    /// half a step of dither and half of the rounding to a byte.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::primitives::file::optional_lane_factor"
    )]
    pub max_luminance: Option<f32>,
    /// The lowest relative luminance the material shows under its fill, if any: a darker pixel is
    /// lifted to it by a neutral, so a black backdrop reaches it too. The lane it packs into
    /// rounds it up, never down. Applied after [`Self::max_luminance`], so it wins where the two
    /// cross.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::primitives::file::optional_lane_factor"
    )]
    pub min_luminance: Option<f32>,
    /// What the box paints in place of its fill while transparency is reduced.
    #[serde(default, skip_serializing_if = "BackdropFallback::is_theme_surface")]
    pub fallback: BackdropFallback,
}

impl Material {
    /// `effect` reading `params`, laid out as [`MaterialEffect`]: sharp, with no luminance bound,
    /// falling back to the theme's surface while transparency is reduced.
    ///
    /// # Panics
    ///
    /// At compile time, unless every field of `U` is f32 lanes and they fit
    /// [`MaterialEffect::MAX_LANES`].
    pub const fn new<U: EffectParams>(effect: EffectName<U, BackdropEffect>, params: U) -> Self {
        Self {
            effect: MaterialEffect::new(effect, params),
            backdrop_blur: 0.0,
            max_luminance: None,
            min_luminance: None,
            fallback: BackdropFallback::ThemeSurface,
        }
    }

    /// The pixels behind blurred by σ `sigma` logical px, as CSS `backdrop-filter: blur()`:
    /// [`EffectName::FROSTED`] at saturation 1 and no grain.
    pub const fn blur(sigma: f32) -> Self {
        Self::new(
            EffectName::FROSTED,
            FrostedParams {
                saturation: 1.0,
                noise: 0.0,
            },
        )
        .with_backdrop_blur(sigma)
    }

    /// Frosted glass: the pixels behind blurred by σ `sigma` logical px, read through
    /// [`FrostedParams::DEFAULT`]: [`EffectName::FROSTED`].
    pub const fn frosted(sigma: f32) -> Self {
        Self::new(EffectName::FROSTED, FrostedParams::DEFAULT).with_backdrop_blur(sigma)
    }

    /// Clear glass: the pixels behind, sharp, seen through `lens`, with no saturation or grain:
    /// [`EffectName::GLASS`]; [`Self::with_backdrop_blur`] frosts it.
    pub const fn glass(lens: Lens) -> Self {
        Self::new(EffectName::GLASS, GlassParams::new(lens))
    }

    /// This material with the pixels under the box blurred by σ `sigma` logical px.
    pub const fn with_backdrop_blur(mut self, sigma: f32) -> Self {
        self.backdrop_blur = sigma;
        self
    }

    /// This material falling back to `fallback` while transparency is reduced, in place of the
    /// theme's surface: the box's fill then, with no material.
    pub fn with_fallback(mut self, fallback: impl Into<Brush>) -> Self {
        self.fallback = BackdropFallback::Brush(fallback.into());
        self
    }

    /// This material with what it shows held to at most `luminance`, a relative luminance.
    pub const fn with_max_luminance(mut self, luminance: f32) -> Self {
        self.max_luminance = Some(luminance);
        self
    }

    /// This material with the [`max_luminance`](Self::max_luminance) that holds `ink`, the
    /// dimmest ink painted on the box, at WCAG's 4.5:1 over any backdrop under `fill`, the box's
    /// fill with its alpha, as an 8-bit target stores the composite. Palantir derives it, as the
    /// bound depends on the dither the composite adds.
    ///
    /// The brightest ground `ink` holds 4.5:1 on is `g = (Y(ink) + 0.05) / 4.5 − 0.05`; a step of
    /// the 8-bit target lowers it to `g'`, what the composite may reach before the target stores
    /// it higher. The ground over a backdrop at the ceiling `c` is `(1 − α)·c + α·Y(fill)`, both
    /// in linear light; so `c = (g' − α·Y(fill)) / (1 − α)`.
    ///
    /// # Panics
    ///
    /// Unless `fill`'s alpha is a fraction under 1, `ink` holds its contrast on `fill` made
    /// opaque, and `ink` is light enough that the bound is exact: a luminance of about 0.237 or
    /// more, a grey of `#868686` or lighter.
    #[track_caller]
    pub fn with_max_luminance_for(self, ink: RgbaF32, fill: RgbaF32) -> Self {
        self.max_luminance_for(ink, fill)
            .unwrap_or_else(|refusal| refusal.refuse())
    }

    /// [`Self::with_max_luminance_for`], or why it cannot hold `ink`.
    pub(crate) fn max_luminance_for(&self, ink: RgbaF32, fill: RgbaF32) -> Result<Self, InkBound> {
        Ok(self.clone().with_max_luminance(ceiling_for(ink, fill)?))
    }

    /// This material with what it shows held to at least `luminance`, a relative luminance.
    pub const fn with_min_luminance(mut self, luminance: f32) -> Self {
        self.min_luminance = Some(luminance);
        self
    }

    /// This material with the [`min_luminance`](Self::min_luminance) that holds `ink`, the
    /// brightest ink painted on the box, at WCAG's 4.5:1 over any backdrop under `fill`, as an
    /// 8-bit target stores the composite. The mirror of [`Self::with_max_luminance_for`].
    ///
    /// The darkest ground `ink` holds 4.5:1 on is `g = 4.5 · (Y(ink) + 0.05) − 0.05`; a step of
    /// the 8-bit target raises it to `g'`, what the composite must reach for the target to store
    /// it no lower. The ground over a backdrop at the floor `f` is `(1 − α)·f + α·Y(fill)`, so
    /// `f = (g' − α·Y(fill)) / (1 − α)`, and 0 where the fill alone clears it.
    ///
    /// Any ink takes a floor: the darkest ground an ink holds 4.5:1 on is at least
    /// `4.5 · 0.05 − 0.05 = 0.175`, past where the bound stops being exact.
    /// # Panics
    ///
    /// Unless `fill`'s alpha is a fraction under 1, and `ink` holds its contrast on `fill` made
    /// opaque.
    #[track_caller]
    pub fn with_min_luminance_for(self, ink: RgbaF32, fill: RgbaF32) -> Self {
        self.min_luminance_for(ink, fill)
            .unwrap_or_else(|refusal| refusal.refuse())
    }

    /// [`Self::with_min_luminance_for`], or why it cannot hold `ink`.
    pub(crate) fn min_luminance_for(&self, ink: RgbaF32, fill: RgbaF32) -> Result<Self, InkBound> {
        Ok(self.clone().with_min_luminance(floor_for(ink, fill)?))
    }

    /// The bound that holds `ink` at 4.5:1 over any backdrop under `fill`: a ceiling for lighter
    /// ink, a floor for darker, or why neither can.
    pub(crate) fn holding(&self, ink: RgbaF32, fill: RgbaF32) -> Result<Self, InkBound> {
        if ink.luminance() > fill.luminance() {
            self.max_luminance_for(ink, fill)
        } else {
            self.min_luminance_for(ink, fill)
        }
    }

    /// This material with no blur and no bound, which an absent material blends through. Its
    /// effect, parameters and fallback stay, as no effect names a neutral for its parameters.
    pub const fn at_rest(self) -> Self {
        Self {
            backdrop_blur: 0.0,
            max_luminance: None,
            min_luminance: None,
            ..self
        }
    }

    /// Whether `backdrop_blur` is a length, each luminance bound a factor and a lane, each
    /// parameter finite and the fallback valid.
    #[inline]
    pub(crate) const fn is_valid(&self) -> bool {
        // An absent bound checks as 0, a factor; by hand, as `Option::unwrap_or` is not `const`.
        const fn bound(luminance: Option<f32>) -> f32 {
            match luminance {
                Some(luminance) => luminance,
                None => 0.0,
            }
        }
        domain::are_length_lanes([
            self.backdrop_blur,
            bound(self.max_luminance),
            bound(self.min_luminance),
        ]) & self.effect.is_valid()
            & self.fallback.is_valid()
    }

    /// Panics unless [`Self::is_valid`].
    #[inline]
    #[track_caller]
    pub(crate) const fn validate(&self) {
        domain::lane(domain::length(self.backdrop_blur));
        if let Some(luminance) = self.max_luminance {
            domain::lane(domain::factor(luminance));
        }
        if let Some(luminance) = self.min_luminance {
            domain::lane(domain::factor(luminance));
        }
        assert!(
            self.effect.is_valid(),
            "a material's parameters must be finite"
        );
        self.fallback.validate();
    }

    /// Coerces a blend overshooting below a floor back into its kind: the blur a length, the floor
    /// a factor.
    pub(crate) const fn coerce(&mut self) {
        self.backdrop_blur = domain::raised_to(self.backdrop_blur, 0.0);
        if let Some(luminance) = &mut self.min_luminance {
            *luminance = domain::raised_to(*luminance, 0.0);
        }
    }
}

/// The blur, the fallback and, where both ends name one effect, the parameters blend; otherwise
/// the effect and its parameters switch at `t = 0.5`. An absent floor blends through 0, which lifts
/// nothing; the ceiling switches at `t = 0.5`, as no bound is no lane value. The blend is coerced
/// into the material's domain.
impl Lerp for Material {
    #[inline]
    fn lerp(a: &Self, b: &Self, t: f32) -> Self {
        if t == 0.0 {
            return a.clone();
        }
        if t == 1.0 {
            return b.clone();
        }
        let snap = if t < 0.5 { a } else { b };
        let effect = if a.effect.blends_with(&b.effect) {
            a.effect.zip(&b.effect, |a, b| f32::lerp(&a, &b, t))
        } else {
            snap.effect
        };
        let mut blend = Self {
            effect,
            backdrop_blur: f32::lerp(&a.backdrop_blur, &b.backdrop_blur, t),
            max_luminance: snap.max_luminance,
            min_luminance: match (a.min_luminance, b.min_luminance) {
                (None, None) => None,
                (a, b) => Some(f32::lerp(&a.unwrap_or(0.0), &b.unwrap_or(0.0), t)),
            },
            fallback: BackdropFallback::lerp(&a.fallback, &b.fallback, t),
        };
        blend.coerce();
        blend
    }
}

/// An absent material blends through the other end at rest ([`Material::at_rest`]).
impl Lerp for Option<Material> {
    #[inline]
    fn lerp(a: &Self, b: &Self, t: f32) -> Self {
        if t == 0.0 {
            return a.clone();
        }
        if t == 1.0 {
            return b.clone();
        }
        match (a, b) {
            (None, None) => None,
            (Some(a), Some(b)) => Some(Material::lerp(a, b, t)),
            (Some(a), None) => Some(Material::lerp(a, &a.clone().at_rest(), t)),
            (None, Some(b)) => Some(Material::lerp(&b.clone().at_rest(), b, t)),
        }
    }
}

/// The blur and each parameter lane spring; the rest takes the target at once.
impl Animatable for Option<Material> {
    #[inline]
    fn sub(&self, other: &Self) -> Self {
        let (a, b) = match (self, other) {
            (None, None) => return None,
            (Some(a), Some(b)) => (a.clone(), b.clone()),
            (Some(a), None) => (a.clone(), a.clone().at_rest()),
            (None, Some(b)) => (b.clone().at_rest(), b.clone()),
        };
        Some(Material {
            backdrop_blur: a.backdrop_blur - b.backdrop_blur,
            effect: a.effect.zip(&b.effect, |a, b| a - b),
            ..a
        })
    }
    #[inline]
    fn add(&self, other: &Self) -> Self {
        let Some(offset) = other else {
            return self.clone();
        };
        let base = self.clone().unwrap_or_else(|| offset.clone().at_rest());
        Some(Material {
            backdrop_blur: base.backdrop_blur + offset.backdrop_blur,
            effect: base.effect.zip(&offset.effect, |a, b| a + b),
            ..base
        })
    }
    #[inline]
    fn scale(&self, k: f32) -> Self {
        self.clone().map(|m| Material {
            backdrop_blur: m.backdrop_blur * k,
            effect: m.effect.map(|lane| lane * k),
            ..m
        })
    }
    #[inline]
    fn magnitude_squared(&self) -> f32 {
        self.as_ref().map_or(0.0, |m| {
            m.backdrop_blur * m.backdrop_blur
                + m.effect
                    .params()
                    .iter()
                    .map(|lane| lane * lane)
                    .sum::<f32>()
        })
    }
    /// The blur a length in logical pixels, each lane a plain number.
    #[inline]
    fn settle_distance_squared(&self) -> f32 {
        self.as_ref().map_or(0.0, |m| {
            let blur = m.backdrop_blur / PX_SETTLE_EPS;
            let lanes = m.effect.params().iter();
            blur * blur + lanes.map(Animatable::settle_distance_squared).sum::<f32>()
        })
    }
    #[inline]
    fn zero() -> Self {
        None
    }
    #[inline]
    fn from_motion(motion: Self) -> Self {
        motion.map(|mut m| {
            m.coerce();
            m
        })
    }
    /// A retarget onto a material over another effect snaps the effect, as a tween does, and the
    /// velocity's lanes start from rest. The blur keeps springing.
    #[inline]
    fn normalize_for_spring(&mut self, target: &Self, velocity: &mut Self) {
        let (Some(value), Some(target)) = (self.as_mut(), target) else {
            return;
        };
        if value.effect.blends_with(&target.effect) {
            return;
        }
        value.effect = target.effect;
        if let Some(velocity) = velocity {
            velocity.effect = target.effect.map(|_| 0.0);
        }
    }
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's `skip_serializing_if` hands the field by reference"
)]
pub(crate) fn is_sharp(sigma: &f32) -> bool {
    *sigma == 0.0
}

impl NanCheck for Material {
    fn has_nan(&self) -> bool {
        self.backdrop_blur.is_nan()
            || self.max_luminance.is_some_and(f32::is_nan)
            || self.min_luminance.is_some_and(f32::is_nan)
            || self.effect.has_nan()
            || self.fallback.has_nan()
    }
}

#[cfg(test)]
mod tests;
