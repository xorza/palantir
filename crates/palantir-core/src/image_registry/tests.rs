use crate::image_registry::ImageRegistry;
use crate::image_registry::error::ImageSizeError;
use crate::image_registry::image_handle::ImageHandle;
use crate::image_registry::image_state::ImageState;
use crate::image_registry::image_store::ImageStore;
use crate::primitives::identity::texture_id::TextureId;
use crate::primitives::paint::image::Image;
use glam::UVec2;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    Write(TextureId),
    Stream(TextureId),
    Free(TextureId),
}

/// A store that keeps the order of the calls it took.
#[derive(Debug, Default)]
struct CallLog {
    calls: RefCell<Vec<Call>>,
}

impl ImageStore for CallLog {
    fn write(&self, id: TextureId, _: &Image) -> Result<(), ImageSizeError> {
        self.calls.borrow_mut().push(Call::Write(id));
        Ok(())
    }

    fn stream(&self, id: TextureId, _: Image, _: Rc<Cell<u32>>) {
        self.calls.borrow_mut().push(Call::Stream(id));
    }

    fn open_frame(&self, _: u64) {}

    fn is_streaming(&self) -> bool {
        false
    }

    fn state(&self, _: TextureId, _: UVec2) -> ImageState {
        ImageState::Ready
    }

    fn free(&self, id: TextureId) {
        self.calls.borrow_mut().push(Call::Free(id));
    }
}

/// Every handle of a registry and its clones writes, updates and frees through the one store,
/// in the order the handles ask. The epoch counts what a retained tree may draw as it was: the one
/// update and the three frees, no load.
#[test]
fn a_registry_and_its_clones_reach_one_store() {
    let store = Rc::new(CallLog::default());
    let registry = ImageRegistry::new(Rc::clone(&store));

    let image = Image::blank(UVec2::ONE);
    let first = ImageHandle::new(TextureId(7), &image, registry.clone());
    let second = ImageHandle::new(TextureId(8), &image, registry.clone());
    let streamed = ImageHandle::stream(TextureId(9), image.clone(), registry.clone());
    assert_eq!(registry.content_epoch().get(), 0, "loads");
    drop(first);
    assert_eq!(registry.content_epoch().get(), 1, "a free");
    second.update(&image).unwrap();
    assert_eq!(registry.content_epoch().get(), 2, "an update");
    drop(second);
    drop(streamed);
    assert_eq!(registry.content_epoch().get(), 4);

    assert_eq!(
        *store.calls.borrow(),
        [
            Call::Write(TextureId(7)),
            Call::Write(TextureId(8)),
            Call::Stream(TextureId(9)),
            Call::Free(TextureId(7)),
            Call::Write(TextureId(8)),
            Call::Free(TextureId(8)),
            Call::Free(TextureId(9)),
        ],
    );
}
