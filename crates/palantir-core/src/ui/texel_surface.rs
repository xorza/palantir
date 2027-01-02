//! [`TexelSurface`]: a texture a widget computes, and when it fills it again.

use std::num::NonZeroU32;

use glam::UVec2;

use crate::image_registry::image_handle::ImageHandle;
use crate::image_registry::image_state::ImageState;
use crate::primitives::paint::image::Image;
use crate::ui::recorder::Recorder;

/// A texture a widget computes texel by texel and keeps in its state, as a color field keeps its
/// plane: exact per texel, which a gradient, blended in linear light, or a mesh of 8-bit vertex
/// colors cannot be. A picture from a file loads through [`Assets`](crate::Assets) instead, once,
/// outside the record.
///
/// `K` is everything the texels depend on, compared exactly.
///
/// ```
/// use palantir_core::glam::UVec2;
/// use palantir_core::widget::{Recorder, TexelSurface};
/// use palantir_core::{Image, ImagePaint, Recording, Shape, SrgbaU8, WidgetId};
///
/// /// Vertical bars, `every` texels apart.
/// fn bars(&every: &u32, image: &mut Image) {
///     image.fill_with(|at| match at.x % every {
///         0 => SrgbaU8::hex(0xffffff),
///         _ => SrgbaU8::hex(0x202020),
///     });
/// }
///
/// fn paint(ui: &mut Recorder, id: WidgetId, every: u32) {
///     let image = ui.with_state::<TexelSurface<u32>, _>(id, |ui, surface| {
///         surface.fill(ui, UVec2::new(64, 16), every, bars).clone()
///     });
///     ui.add_shape(Shape::rect(), ImagePaint::new(image));
/// }
/// ```
#[derive(Debug)]
pub struct TexelSurface<K> {
    filled: Option<Filled<K>>,
}

#[derive(Debug)]
struct Filled<K> {
    handle: ImageHandle,
    /// Kept to fill a new device's texture, and written over when the key moves.
    image: Image,
    key: K,
}

impl<K> Default for TexelSurface<K> {
    fn default() -> Self {
        Self { filled: None }
    }
}

impl<K: PartialEq> TexelSurface<K> {
    /// The texture of `size` texels that `fill` computes from `key`, filled again only when one of
    /// them moved: a move of the key alone keeps the texture and writes it over. `fill` writes
    /// every texel, **sRGB-encoded** ([`RgbaF32::to_srgba8`](crate::RgbaF32::to_srgba8)), over what
    /// the last fill left.
    ///
    /// Each axis is held to `1..=` the device's 2D texture limit, so `fill` reads the size off the
    /// image. Each fill has every window run another frame, so a key that moves in every frame keeps
    /// them running.
    ///
    /// # Panics
    ///
    /// When `fill` puts an image of another size in place of the one it got.
    pub fn fill(
        &mut self,
        ui: &Recorder,
        size: UVec2,
        key: K,
        fill: fn(&K, &mut Image),
    ) -> &ImageHandle {
        let resources = &ui.parts.window.parts.resources;
        let limit = resources
            .max_image_dimension()
            .map_or(u32::MAX, NonZeroU32::get);
        let size = size.clamp(UVec2::ONE, UVec2::splat(limit));
        if let Some(filled) = self
            .filled
            .as_mut()
            .filter(|filled| filled.image.size() == size)
        {
            let moved = filled.key != key;
            if moved {
                fill(&key, &mut filled.image);
                assert_eq!(filled.image.size(), size, "{FILL_KEEPS_SIZE}");
                filled.key = key;
            }
            if moved || filled.handle.state() == ImageState::Lost {
                filled.handle.update(&filled.image).expect(WITHIN_LIMIT);
            }
        } else {
            let mut image = Image::blank(size);
            fill(&key, &mut image);
            assert_eq!(image.size(), size, "{FILL_KEEPS_SIZE}");
            let handle = resources.load_image(&image).expect(WITHIN_LIMIT);
            self.filled = Some(Filled { handle, image, key });
        }
        &self.filled.as_ref().expect("filled just now").handle
    }
}

const FILL_KEEPS_SIZE: &str = "a fill keeps the size of its image";
const WITHIN_LIMIT: &str = "a surface is held to the device's texture limit";

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::primitives::paint::image::Image;
    use crate::ui::texel_surface::TexelSurface;

    impl<K> TexelSurface<K> {
        /// The texels the texture was last filled with.
        pub fn filled_image(&self) -> Option<&Image> {
            self.filled.as_ref().map(|filled| &filled.image)
        }

        /// What the texture was last filled from.
        pub fn filled_key(&self) -> Option<&K> {
            self.filled.as_ref().map(|filled| &filled.key)
        }
    }
}
