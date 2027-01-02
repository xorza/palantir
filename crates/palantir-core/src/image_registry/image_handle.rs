use std::cell::Cell;
use std::rc::Rc;

use glam::UVec2;

use crate::image_registry::ImageRegistry;
use crate::image_registry::error::ImageSizeError;
use crate::image_registry::image_state::ImageState;
use crate::primitives::identity::texture_id::TextureId;
use crate::primitives::paint::image::Image;

/// RAII owner of a registered image's GPU texture, from
/// [`Assets::load_image`](crate::Assets::load_image) or
/// [`Assets::stream_image`](crate::Assets::stream_image); the texture lives until the last clone
/// drops. Reference it from [`ImagePaint`](crate::ImagePaint) each frame, in a window of the host
/// that loaded it: another's panics. Not `Copy`.
#[must_use = "hold the ImageHandle to keep its GPU texture alive — \
              discarding it (e.g. ignoring load_image's return) frees \
              the texture, so the image never renders"]
#[derive(Clone, Debug)]
pub struct ImageHandle {
    parts: Rc<ImageToken>,
}

/// What every clone of an [`ImageHandle`] holds; the texture is freed as it drops.
#[derive(Debug)]
pub struct ImageToken {
    id: TextureId,
    size: UVec2,
    /// Counts updates, so the shape hash and damage move when a texture is rewritten under the
    /// same id. Shared with the store while the image streams, which counts its landing.
    generation: Rc<Cell<u32>>,
    registry: ImageRegistry,
}

impl ImageToken {
    #[inline]
    pub fn of(handle: &ImageHandle) -> &Self {
        &handle.parts
    }

    /// Stable per-registration id (never `TextureId(0)`), keying the GPU texture store and damage
    /// hash.
    #[inline]
    pub const fn id(&self) -> TextureId {
        self.id
    }

    #[inline]
    pub fn generation(&self) -> u32 {
        self.generation.get()
    }

    /// Whether the host of `registry` loaded it.
    #[inline]
    pub(crate) fn is_of(&self, registry: &ImageRegistry) -> bool {
        self.registry.is_of(registry)
    }
}

impl Drop for ImageToken {
    fn drop(&mut self) {
        self.registry.free(self.id);
    }
}

impl ImageHandle {
    pub(crate) fn new(id: TextureId, image: &Image, registry: ImageRegistry) -> Self {
        registry
            .write(id, image)
            .expect("registration measured the image against this device's limit");
        Self {
            parts: Rc::new(ImageToken {
                id,
                size: image.size,
                generation: Rc::default(),
                registry,
            }),
        }
    }

    /// An image whose texels land over the next frames ([`ImageStore::stream`]).
    ///
    /// [`ImageStore::stream`]: crate::image_registry::image_store::ImageStore::stream
    pub(crate) fn stream(id: TextureId, image: Image, registry: ImageRegistry) -> Self {
        let size = image.size;
        let generation = Rc::default();
        registry.stream(id, image, Rc::clone(&generation));
        Self {
            parts: Rc::new(ImageToken {
                id,
                size,
                generation,
                registry,
            }),
        }
    }

    /// Pixel size.
    #[inline]
    pub fn size(&self) -> UVec2 {
        self.parts.size
    }

    /// Overwrites the texture with `image`'s texels and repaints every shape drawing it, keeping
    /// the id; call before recording the shape, in the frame the change must show. Every window
    /// runs another frame for an update, so with two windows that each update an image in every
    /// frame, both keep running: update an image when its texels change.
    ///
    /// # Errors
    ///
    /// A device attached after a loss is smaller than the one the image registered on, and `image`
    /// exceeds its 2D texture limit: the image paints nothing and stays
    /// [`TooLarge`](ImageState::TooLarge).
    ///
    /// # Panics
    ///
    /// Panics unless `image` is the registered size (a 2×3 and 3×2 image have equal byte counts,
    /// so wgpu would accept the write and scramble the rows).
    #[track_caller]
    pub(crate) fn update(&self, image: &Image) -> Result<(), ImageSizeError> {
        assert_eq!(
            image.size, self.parts.size,
            "an image update must match the registered size",
        );
        self.parts.registry.write(self.parts.id, image)?;
        self.parts
            .generation
            .set(self.parts.generation.get().wrapping_add(1));
        self.parts.registry.content_epoch().advance();
        Ok(())
    }

    /// Where the image stands on the device attached now. Only an image that is
    /// [`Lost`](ImageState::Lost) is the app's to send again, so an app that keeps the texels calls
    /// [`Assets::update_image`](crate::Assets::update_image) for that one alone.
    pub fn state(&self) -> ImageState {
        self.parts.registry.state(self.parts.id, self.parts.size)
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::image_registry::ImageRegistry;
    use crate::image_registry::error::ImageSizeError;
    use crate::image_registry::image_handle::ImageHandle;
    use crate::primitives::identity::texture_id::TextureId;
    use crate::primitives::paint::image::Image;

    pub fn new(id: TextureId, image: &Image, registry: ImageRegistry) -> ImageHandle {
        ImageHandle::new(id, image, registry)
    }

    pub fn stream(id: TextureId, image: Image, registry: ImageRegistry) -> ImageHandle {
        ImageHandle::stream(id, image, registry)
    }

    /// [`Assets::update_image`](crate::Assets::update_image), for a scene that holds no assets.
    pub fn update(handle: &ImageHandle, image: &Image) -> Result<(), ImageSizeError> {
        handle.update(image)
    }
}

#[cfg(test)]
mod tests {
    use crate::image_registry::ImageRegistry;
    use crate::image_registry::image_handle::{ImageHandle, ImageToken};
    use crate::image_registry::image_state::ImageState;
    use crate::primitives::identity::texture_id::TextureId;
    use crate::primitives::paint::image::Image;
    use glam::UVec2;

    #[test]
    fn every_update_bumps_the_generation_without_a_gpu() {
        let image = Image::blank(UVec2::ONE);
        let handle = ImageHandle::new(TextureId(1), &image, ImageRegistry::default());
        let clone = handle.clone();
        assert_eq!(ImageToken::of(&handle).generation(), 0);
        handle.update(&image).unwrap();
        assert_eq!(ImageToken::of(&clone).generation(), 1);
        clone.update(&image).unwrap();
        assert_eq!(ImageToken::of(&handle).generation(), 2);
        assert_eq!(handle.state(), ImageState::Ready);
    }

    #[test]
    #[should_panic(expected = "an image update must match the registered size")]
    fn an_update_of_another_size_panics() {
        let handle = ImageHandle::new(
            TextureId(1),
            &Image::blank(UVec2::splat(2)),
            ImageRegistry::default(),
        );
        handle.update(&Image::blank(UVec2::new(2, 3))).ok();
    }
}
