//! The type, geometry and motion steps every theme recipe draws from, beside the
//! [`Palette`](crate::Palette)'s colors. [`Metrics::DEFAULT`] is a 4 px grid on the Fluent 2 type
//! ramp.

use crate::animation::animation_spec::AnimationSpec;
use crate::primitives::paint::material::Material;
use crate::primitives::value_check;
use crate::theme::float_material::FloatMaterial;
use crate::theme::theme_slots::{ThemeSlot, ThemeSlots, ThemeText};
use crate::theme::theme_value_error::ThemeValueError;
use glam::Vec2;

/// The type, spacing, rounding, line, shadow, float material and transition steps the recipes of a
/// theme read. A widget's intrinsic sizes (a toggle's box, a scrollbar's thickness, a tab's width
/// bounds) stay in its recipe.
///
/// Kept beside the palette rather than in it, as egui keeps `Style::spacing` beside
/// `Style::visuals`.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metrics {
    /// Font sizes, by how loud the text is.
    pub text: TextSteps,
    /// Paddings, gaps and margins.
    pub space: SpaceSteps,
    /// Corner radii, by what a surface is.
    pub radius: RadiusSteps,
    /// Line widths, by what a line is.
    pub stroke: StrokeSteps,
    /// Where the shadow of a surface over the others falls, and how soft it is. Its color is the
    /// palette's [`shadow`](crate::Palette::shadow), as a light ground wants a fainter one.
    pub float_shadow: ShadowGeometry,
    /// The material a surface over the others wears (menu, popup, color picker's popup, tooltip,
    /// modal). `None` keeps them opaque. A float whose ink cannot hold 4.5:1 over any backdrop
    /// through the material stays opaque. One material for every float, as WinUI's flyouts, menus
    /// and tooltips wear acrylic (<https://learn.microsoft.com/windows/apps/design/style/acrylic>)
    /// and macOS's menus and popovers vibrancy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub float_material: Option<FloatMaterial>,
    /// What a control's state change runs under: a button, a menu-bar title, a menu row, a tab
    /// chip. A file that leaves it out reads [`AnimationSpec::SNAP`].
    #[serde(default, skip_serializing_if = "AnimationSpec::is_instant")]
    pub transition: AnimationSpec,
}

/// The font sizes, by prominence rather than by the surface that uses one.
#[derive(
    Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize, palantir_derive::Lerp,
)]
#[serde(deny_unknown_fields)]
pub struct TextSteps {
    /// Secondary text and dense surfaces: a tooltip, a caption over a group, a field's help.
    #[serde(deserialize_with = "crate::primitives::file::font_size")]
    pub caption: f32,
    /// The ambient text every widget reads: a button's label, a menu row, a field.
    #[serde(deserialize_with = "crate::primitives::file::font_size")]
    pub body: f32,
    /// A heading: a pane's or a dialog's title.
    #[serde(deserialize_with = "crate::primitives::file::font_size")]
    pub title: f32,
}

/// Each step, smallest first.
impl ThemeSlots for TextSteps {
    fn each_slot(&self, visit: &mut dyn FnMut(ThemeSlot<'_>)) {
        for step in [self.caption, self.body, self.title] {
            visit(ThemeSlot::Size(step));
        }
    }

    fn each_text_mut(&mut self, visit: &mut dyn FnMut(ThemeText<'_>)) {
        for step in [&mut self.caption, &mut self.body, &mut self.title] {
            visit(ThemeText::Size(step));
        }
    }

    #[inline]
    fn check_values(&self) -> Result<(), ThemeValueError> {
        [self.caption, self.body, self.title]
            .into_iter()
            .try_for_each(value_check::font_size)
            .map_err(ThemeValueError::from)
    }
}

/// The spacing steps, smallest first.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    serde::Serialize,
    serde::Deserialize,
    palantir_derive::Lerp,
    palantir_derive::ThemeSlots,
)]
#[serde(deny_unknown_fields)]
pub struct SpaceSteps {
    /// The densest rows: a subtitle under its title, a chip's vertical inset.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub xxs: f32,
    /// Inside a dense cluster: a control's vertical inset, a menu's padding, the gap between tabs.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub xs: f32,
    /// Between siblings: a field's horizontal inset, a row's vertical inset, a label's gap.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub sm: f32,
    /// A button's and a row's horizontal inset.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub md: f32,
    /// A dragged chip's distance below the pointer.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub lg: f32,
    /// A modal's padding and a menu row's shortcut gutter.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub xl: f32,
}

/// The corner radii, by the kind of surface.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    serde::Serialize,
    serde::Deserialize,
    palantir_derive::Lerp,
    palantir_derive::ThemeSlots,
)]
#[serde(deny_unknown_fields)]
pub struct RadiusSteps {
    /// A glyph-sized shape: a dock's drop preview.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub mark: f32,
    /// A field, a button, a menu row, a tooltip, a checkbox.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub control: f32,
    /// A tab chip and the ghost a dragged tab leaves.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub card: f32,
    /// A menu, a popup and a modal; over [`Self::control`], so a row's chip nests in the corner.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub float: f32,
}

/// The line widths, by the kind of line.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    serde::Serialize,
    serde::Deserialize,
    palantir_derive::Lerp,
    palantir_derive::ThemeSlots,
)]
#[serde(deny_unknown_fields)]
pub struct StrokeSteps {
    /// A rule or a border, a field's included.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub hairline: f32,
    /// A field's caret, a drop preview, a small glyph's stroke.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub fine: f32,
    /// The focus ring, a tab's cap and caret, a check mark.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub line: f32,
}

/// A shadow's shape without its color: [`Palette::float_shadow`](crate::Palette::float_shadow)
/// casts it in the palette's shadow color.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShadowGeometry {
    /// Shift in logical pixels.
    #[serde(deserialize_with = "crate::primitives::file::offset2")]
    pub offset: Vec2,
    /// Gaussian σ in logical pixels, half CSS's `blur-radius`.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub blur: f32,
}

impl Metrics {
    /// A 4 px grid with a 2 px step under it, and the Fluent 2 type ramp (Caption 12, Body 14,
    /// Subtitle 16, <https://fluent2.microsoft.design/typography>).
    pub const DEFAULT: Self = Self {
        text: TextSteps {
            caption: 12.0,
            body: 14.0,
            title: 16.0,
        },
        space: SpaceSteps {
            xxs: 2.0,
            xs: 4.0,
            sm: 8.0,
            md: 12.0,
            lg: 16.0,
            xl: 24.0,
        },
        radius: RadiusSteps {
            mark: 2.0,
            control: 4.0,
            card: 6.0,
            float: 10.0,
        },
        stroke: StrokeSteps {
            hairline: 1.0,
            fine: 1.5,
            line: 2.0,
        },
        // The key layer of Fluent's `shadow16`, which its `MenuPopover` casts: 8 px down and 16 px
        // of CSS blur, which is σ 8
        // (https://github.com/microsoft/fluentui/blob/master/packages/tokens/src/utils/shadows.ts).
        float_shadow: ShadowGeometry {
            offset: Vec2::new(0.0, 8.0),
            blur: 8.0,
        },
        // Frosted glass under a fill at 184/255 (about 0.72, on the 8-bit grid a saved color keeps),
        // over a σ 20 blur wide enough that text under a float reads as color, as Fluent puts
        // acrylic under its flyouts
        // (https://learn.microsoft.com/windows/apps/develop/ui/in-app-acrylic).
        float_material: Some(FloatMaterial {
            material: Material::frosted(20.0),
            fill_alpha: 184.0 / 255.0,
        }),
        // Fluent's button transitions its fill, border and ink over `durationFaster`, 100 ms:
        // https://github.com/microsoft/fluentui/blob/master/packages/react-components/react-button/library/src/components/Button/useButtonStyles.styles.ts
        transition: AnimationSpec::FAST,
    };
}

impl Default for Metrics {
    fn default() -> Self {
        Self::DEFAULT
    }
}
