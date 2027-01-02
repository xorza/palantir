//! [`Assets`]: what an app loads, shared by every window of its host.

use std::borrow::Cow;
use std::num::NonZeroU32;

use crate::effect::effect_source::EffectSource;
use crate::effect::error::EffectError;
use crate::gpu_paint::GpuPaint;
use crate::gpu_paint::gpu_painter::GpuPainter;
use crate::icons::icon_set::IconSet;
use crate::icons::icon_table::IconTable;
use crate::image_registry::error::ImageSizeError;
use crate::image_registry::image_handle::ImageHandle;
use crate::primitives::effect::effect_kind::EffectKind;
use crate::primitives::effect::effect_name::EffectName;
use crate::primitives::effect::effect_params::EffectParams;
use crate::primitives::paint::image::Image;
use crate::text::error::FontLoadError;
use crate::text::font_family::FontFamily;
use crate::theme::error::ThemeError;
use crate::theme::loaded_theme::LoadedTheme;
use crate::theme::theme_set::ThemeSet;
use crate::ui::resources::UiResources;

/// Fonts, icons, images, effects and themes, shared by every window of a host. The host hands it to
/// the app as it builds, which keeps it; a harness hands out one of its own.
///
/// A load takes `&mut self`, so a record, which only reads the app, cannot load: it would decode a
/// file in the middle of a frame, and again in each. It is no `Clone` for the same reason, as a
/// clone would be a way round.
#[derive(Debug)]
pub struct Assets(UiResources);

#[expect(
    clippy::needless_pass_by_ref_mut,
    reason = "a load wants the app to itself, though the store it reaches is shared"
)]
impl Assets {
    /// Load an icon set and get back an owning [`IconSet`]. Load once and hold it: each load is a
    /// set of its own, and dropping the last clone unloads the data and rasters at the next submit.
    /// No `Result`: a malformed icon is reported when drawn.
    pub fn load_icons(&mut self, table: IconTable) -> IconSet {
        self.0.icons().register(table)
    }

    /// Load an image and get back an owning [`ImageHandle`]; dropping the last clone frees the GPU
    /// texture. Keep `image` to refill it for [`Self::update_image`]. The whole image uploads in
    /// the frame that comes next; [`Self::stream_image`] spreads a large one over several.
    ///
    /// # Errors
    ///
    /// An image axis exceeds the device's 2D texture limit.
    pub fn load_image(&mut self, image: &Image) -> Result<ImageHandle, ImageSizeError> {
        self.0.load_image(image)
    }

    /// [`Self::load_image`] in bands of rows, at most 8 MiB of texels a frame over every image that
    /// streams, so no frame pays for a large one. The image paints nothing until the last band
    /// lands, which [`ImageHandle::state`] tells: draw a smaller one until then. While an
    /// image streams, each window that frames asks for another frame, which records. One that fits
    /// what the frame has left is [`Ready`](crate::ImageState::Ready) at once.
    ///
    /// Takes the image, which it keeps until the last band lands: a device lost meanwhile starts it
    /// again on the next, where one that is too small for it leaves it
    /// [`TooLarge`](crate::ImageState::TooLarge).
    ///
    /// # Errors
    ///
    /// An image axis exceeds the device's 2D texture limit.
    pub fn stream_image(&mut self, image: Image) -> Result<ImageHandle, ImageSizeError> {
        self.0.stream_image(image)
    }

    /// Overwrite the texture of `handle` with `image`'s texels and repaint every shape drawing it,
    /// keeping the id. Every window runs another frame for an update, so with two windows whose app
    /// updates an image in every frame, both keep running: update one when its texels change.
    ///
    /// # Errors
    ///
    /// A device attached after a loss is smaller than the one the image registered on, and `image`
    /// exceeds its 2D texture limit: the image paints nothing and stays
    /// [`TooLarge`](crate::ImageState::TooLarge).
    ///
    /// # Panics
    ///
    /// Panics unless `image` is the registered size (a 2×3 and 3×2 image have equal byte counts,
    /// so wgpu would accept the write and scramble the rows).
    #[track_caller]
    pub fn update_image(
        &mut self,
        handle: &ImageHandle,
        image: &Image,
    ) -> Result<(), ImageSizeError> {
        handle.update(image)
    }

    /// Keep `paint` for the GPU views of every window, which share what it builds on the device.
    /// That waits for the first paint, and goes with the handle and the last view.
    pub fn load_painter<P: GpuPaint>(&mut self, paint: P) -> GpuPainter<P> {
        GpuPainter::new(paint, self.0.content_epoch().clone())
    }

    /// The largest width or height [`Self::load_image`] accepts (the device's
    /// `max_texture_dimension_2d`); `None` for a CPU recorder. Larger images are rejected.
    pub fn max_image_dimension(&self) -> Option<NonZeroU32> {
        self.0.max_image_dimension()
    }

    /// Register a font and return the [`FontFamily`] of its first face. Permanent (fontdb face ids
    /// are never reused). A collection registers every face, reachable via
    /// [`FontFamily::named`](crate::FontFamily::named). Re-shapes the text on screen, and every
    /// window runs another frame for it, so load a font once.
    ///
    /// ```
    /// # fn load(
    /// #     assets: &mut palantir_core::Assets,
    /// #     iosevka: &'static [u8],
    /// # ) -> Result<(), palantir_core::FontLoadError> {
    /// let mono = assets.load_font(iosevka)?; // the bytes of `include_bytes!("Iosevka.ttf")`
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// Bytes only: a font on disk is read by the caller.
    ///
    /// # Errors
    ///
    /// [`FontLoadError::NoFaces`] when the bytes hold no parsable face,
    /// [`FontLoadError::FamilyNameTooLong`] when every family it names is longer than a
    /// [`FontFamily`] holds.
    pub fn load_font(
        &mut self,
        bytes: impl Into<Cow<'static, [u8]>>,
    ) -> Result<FontFamily, FontLoadError> {
        self.0.text().load_font(bytes)
    }

    /// Whether a face answers to `family`. Without one, shaping falls back to
    /// [`FontFamily::SANS`](crate::FontFamily::SANS) and warns once.
    pub fn has_font(&self, family: FontFamily) -> bool {
        self.0.text().has_font(family)
    }

    /// Every family the shaper's database knows, system fonts included. Cold.
    pub fn font_families(&self) -> Vec<FontFamily> {
        self.0.text().font_families()
    }

    /// Load the effect `source` under `name`, for the app's life, as a font loads; the same name
    /// again replaces it. The WGSL is parsed with palantir's prelude and validated, `fn effect` is
    /// checked against the contract ([`EffectSource`]), and its parameter struct against `U`,
    /// member for member. On a host with a device, its pipelines build when its source says
    /// ([`EffectSource::prebuild`]), and a wanted effect reloaded builds again as one marked to
    /// prebuild. Every window runs another frame for a load, so load an effect on a change: a load
    /// each frame keeps them running. Names that start with `palantir.` are palantir's stock
    /// effects ([`EffectName::RIPPLE`]). Refused: a handle that unloads an effect when it drops, a
    /// second route to one effect beside its name.
    ///
    /// # Errors
    ///
    /// An [`EffectError`] case; the effect loaded under `name` before, if any, stays.
    ///
    /// # Panics
    ///
    /// When `name` was loaded before with another parameter type, kind or count of image slots;
    /// when an alternative `source` names
    /// ([`ReducedEffect::Other`](crate::ReducedEffect::Other)) is not loaded yet, or with other
    /// ones.
    #[track_caller]
    #[expect(
        clippy::needless_pass_by_value,
        reason = "a builder chain hands the source by value, and the registry keeps what checking \
                  it makes, not the source"
    )]
    pub fn load_effect<U: EffectParams, K: EffectKind>(
        &mut self,
        name: EffectName<U, K>,
        source: EffectSource<U, K>,
    ) -> Result<(), EffectError> {
        self.0.effects().load(name, &source)
    }

    /// Whether an effect is loaded under `name`.
    ///
    /// # Panics
    ///
    /// When it was loaded with another parameter type or kind.
    #[track_caller]
    pub fn has_effect<U: EffectParams, K: EffectKind>(&self, name: EffectName<U, K>) -> bool {
        self.0.effects().contains(name)
    }

    /// Check that every face of `theme` shapes and every effect it names is loaded, for a
    /// [`WindowSettings`] to hold it.
    ///
    /// # Errors
    ///
    /// A [`ThemeError`] when a text slot over the theme's ambient text makes a face the shaper
    /// refuses, a press slot names an effect not loaded, or not one over
    /// [`PressParams`](crate::PressParams), or a slot's material is not loaded, is not a
    /// material's, or takes another count of parameter lanes than the material holds, or when a
    /// color or a number of a theme built in code breaks its kind.
    ///
    /// [`WindowSettings`]: crate::WindowSettings
    pub fn load_theme(&mut self, theme: impl Into<ThemeSet>) -> Result<LoadedTheme, ThemeError> {
        let theme = theme.into();
        theme.check(self.0.effects())?;
        Ok(LoadedTheme::new(theme))
    }
}

pub const fn new(resources: UiResources) -> Assets {
    Assets(resources)
}
