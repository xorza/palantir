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
pub(crate) mod image_store;
pub(crate) mod texture_limit;

use crate::image_registry::error::ImageSizeError;
use crate::image_registry::image_store::ImageStore;
use crate::primitives::identity::texture_id::TextureId;
use crate::primitives::paint::image::Image;
use std::cell::Cell;
use std::rc::Rc;

/// Cheap to clone: every clone reaches the one store. `Default` is a deviceless recorder's.
#[derive(Clone, Debug, Default)]
pub(crate) struct ImageRegistry {
    inner: Rc<RegistryInner>,
}

#[derive(Debug, Default)]
struct RegistryInner {
    /// Fixed at construction: the host builds the store before any recorder exists, and gives it
    /// each device it attaches.
    store: Option<Rc<dyn ImageStore>>,
    /// Moved by every update and every free; see [`ImageRegistry::epoch`].
    epoch: Cell<u32>,
}

impl ImageRegistry {
    pub(crate) fn new<S: ImageStore + 'static>(store: Rc<S>) -> Self {
        Self {
            inner: Rc::new(RegistryInner {
                store: Some(store),
                epoch: Cell::default(),
            }),
        }
    }

    /// The count of registered images rewritten or freed, wrapping. Every window's record baseline
    /// carries it: a retained tree may draw an image as it was.
    pub(crate) fn epoch(&self) -> u32 {
        self.inner.epoch.get()
    }

    fn move_epoch(&self) {
        self.inner.epoch.set(self.epoch().wrapping_add(1));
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

    /// Open a window's frame, of display frame `frame`, which carries every image that streams one
    /// share on.
    pub(crate) fn advance_streams(&self, frame: u64) {
        if let Some(store) = &self.inner.store {
            store.advance_streams(frame);
        }
    }

    /// Whether an image streams, so the window whose frame ends asks for another.
    pub(crate) fn is_streaming(&self) -> bool {
        self.inner
            .store
            .as_ref()
            .is_some_and(|store| store.is_streaming())
    }

    /// A deviceless recorder holds every image it registered, as it draws none.
    fn holds(&self, id: TextureId) -> bool {
        self.inner
            .store
            .as_ref()
            .is_none_or(|store| store.holds(id))
    }

    fn free(&self, id: TextureId) {
        self.move_epoch();
        if let Some(store) = &self.inner.store {
            store.free(id);
        }
    }
}

#[cfg(test)]
mod tests;
