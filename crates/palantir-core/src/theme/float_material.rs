//! [`FloatMaterial`]: the material a floating surface wears, bound so its ink reads.

use crate::primitives::color::RgbaF32;
use crate::primitives::math::domain;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::error::assert_paint;
use crate::primitives::paint::material::Material;
use crate::primitives::paint::material::ink_bound::{InkBound, fallback_alpha};

/// A float's [`Material`] without what each float gives it: [`Self::material`] under the
/// surface's own fill at [`Self::fill_alpha`], with its luminance bound and fallback derived from
/// the dimmest ink the surface paints.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FloatMaterial {
    /// The material, a stock one as [`Material::frosted`] or one over an app's effect; its
    /// luminance bounds and fallback give way to each float's.
    pub material: Material,
    /// The alpha of the surface's fill over the material; a fraction, and 1 shows nothing through.
    #[serde(deserialize_with = "crate::primitives::file::fraction")]
    pub fill_alpha: f32,
}

impl FloatMaterial {
    /// Dress `panel` and its theme slot's `material` in this material: the panel's solid fill at
    /// [`Self::fill_alpha`] over the effect, bound so `ink`, the dimmest ink the surface paints,
    /// reads at 4.5:1 over any backdrop (a ceiling for ink lighter than the fill, a floor for
    /// darker). The fallback is the solid fill at the least alpha that holds `ink` over any page.
    /// The float draws the material under its panel as a shape ([`MaterialPaint`](crate::MaterialPaint)).
    ///
    /// # Panics
    ///
    /// Unless `panel`'s fill is a solid color, the fill is a fraction under 1, `ink` holds 4.5:1
    /// on the fill made opaque, and an ink lighter than the fill is light enough for a ceiling,
    /// as [`Material::with_max_luminance_for`] and its floor twin require.
    #[track_caller]
    pub fn dress(&self, panel: &mut Chrome, material: &mut Option<Material>, ink: RgbaF32) {
        if let Err(refusal) = self.try_dress(panel, material, ink) {
            refusal.refuse();
        }
    }

    /// [`Self::dress`], or why it cannot, leaving `panel` and `material` as they were.
    pub(super) fn try_dress(
        &self,
        panel: &mut Chrome,
        material: &mut Option<Material>,
        ink: RgbaF32,
    ) -> Result<(), MaterialRefusal> {
        let solid = panel
            .paint
            .fill
            .as_solid()
            .ok_or(MaterialRefusal::FillNotSolid)?;
        let fill = solid.with_alpha(self.fill_alpha);
        let fallback = solid.with_alpha(fallback_alpha(ink, solid));
        let dressed = Material {
            max_luminance: None,
            min_luminance: None,
            ..self.material.clone()
        }
        .with_fallback(fallback)
        .holding(ink, fill)
        .map_err(MaterialRefusal::Ink)?;
        panel.paint.fill = fill.into();
        *material = Some(dressed);
        Ok(())
    }

    /// Panics unless the material holds its kinds, as a [`Material`] checks them where it
    /// enters, and [`Self::fill_alpha`] is a fraction.
    #[track_caller]
    pub(crate) const fn assert_valid(&self) {
        assert_paint(self.material.validate());
        assert!(
            domain::is_fraction(self.fill_alpha),
            "{}",
            domain::FRACTION_RULE
        );
    }
}

/// Why [`FloatMaterial::try_dress`] left a surface as it was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum MaterialRefusal {
    /// The surface's fill is a gradient, with no one color to fill by.
    FillNotSolid,
    /// No luminance bound holds the ink through the frost.
    Ink(InkBound),
}

impl MaterialRefusal {
    /// Panic with the reason, as a caller that promised the surface takes the material.
    #[track_caller]
    fn refuse(self) -> ! {
        match self {
            Self::FillNotSolid => panic!("a floating surface to dress has a solid fill"),
            Self::Ink(bound) => bound.refuse(),
        }
    }
}
