//! Registered image lifetimes shared by the host, its recorders and the backend.
//!
//! [`ImageHandle`](image_handle::ImageHandle) is the RAII owner of one registered image; the
//! registry is what every handle reaches. Texels go straight to the [`ImageStore`] the host builds
//! the registry over, the one its backend draws from (the trait carries the immediacy contract),
//! so the registry keeps no CPU copy and waits for no frame; an image that streams is the store's
//! until its last band is written. A registry with no store is a
//! deviceless recorder: it keeps ids, sizes and generations and discards the texels.
//!
//! `UiResources` mints the id and applies the
//! [`TextureLimit`](crate::image_registry::texture_limit::TextureLimit) ceiling before a handle is
//! built, so building one cannot fail.

pub(crate) mod error;
pub(crate) mod image_handle;
pub(crate) mod image_state;
pub(crate) mod image_store;
pub(crate) mod texture_limit;

use crate::common::content_epoch::ContentEpoch;
use crate::image_registry::error::ImageSizeError;
use crate::image_registry::image_state::ImageState;
use crate::image_registry::image_store::ImageStore;
use crate::primitives::identity::texture_id::TextureId;
use crate::primitives::paint::image::Image;
use glam::UVec2;
use std::cell::Cell;
use std::rc::Rc;

/// Cheap to clone: every clone reaches the one store. `Default` is a deviceless recorder's.
#[derive(Clone, Debug, Default)]
pub struct ImageRegistry {
    inner: Rc<RegistryInner>,
}

#[derive(Debug, Default)]
struct RegistryInner {
    /// Fixed at construction: the host builds the store before any recorder exists, and gives it
    /// each device it attaches.
    store: Option<Rc<dyn ImageStore>>,
    /// Moved by every update and every free.
    epoch: ContentEpoch,
}

impl ImageRegistry {
    pub fn new<S: ImageStore + 'static>(store: Rc<S>) -> Self {
        Self {
            inner: Rc::new(RegistryInner {
                store: Some(store),
                epoch: ContentEpoch::default(),
            }),
        }
    }

    pub(crate) fn content_epoch(&self) -> &ContentEpoch {
        &self.inner.epoch
    }

    /// Whether `other` is the registry of the same host.
    #[inline]
    fn is_of(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }

    fn write(&self, id: TextureId, image: &Image) -> Result<(), ImageSizeError> {
        self.inner
            .store
            .as_ref()
            .map_or(Ok(()), |store| store.write(id, image))
    }

    fn stream(&self, id: TextureId, image: Image, generation: Rc<Cell<u32>>) {
        if let Some(store) = &self.inner.store {
            store.stream(id, image, generation);
        }
    }

    /// [`ImageStore::open_frame`].
    pub(crate) fn open_frame(&self) {
        if let Some(store) = &self.inner.store {
            store.open_frame();
        }
    }

    /// Whether an image streams, so the window whose frame ends asks for another.
    pub fn is_streaming(&self) -> bool {
        self.inner
            .store
            .as_ref()
            .is_some_and(|store| store.is_streaming())
    }

    /// A deviceless recorder has every image ready, as it draws none.
    fn state(&self, id: TextureId, size: UVec2) -> ImageState {
        self.inner
            .store
            .as_ref()
            .map_or(ImageState::Ready, |store| store.state(id, size))
    }

    fn free(&self, id: TextureId) {
        self.inner.epoch.advance();
        if let Some(store) = &self.inner.store {
            store.free(id);
        }
    }
}

#[cfg(test)]
mod tests;
