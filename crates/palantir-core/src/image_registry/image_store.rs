//! The seam between a registered image's CPU lifecycle and the textures behind it.

use glam::UVec2;
use std::cell::Cell;
use std::fmt::Debug;
use std::rc::Rc;

use crate::image_registry::error::ImageSizeError;
use crate::image_registry::image_state::ImageState;
use crate::primitives::identity::texture_id::TextureId;
use crate::primitives::paint::image::Image;

/// Where a registered image's texels go. The backend implements it over wgpu and owns every
/// texture; a deviceless recorder has no store and discards texels. Methods take `&self` since
/// handles share one store through an `Rc` (the wgpu side keeps its map in a `RefCell`).
///
/// Immediate on every call but [`Self::stream`]: `write` creates the texture on first call and
/// copies into staging before returning, `free` drops it (wgpu destroys it once the GPU is done).
/// The queue orders each before the next draw, so nothing waits for a frame boundary and no CPU
/// copy is kept.
pub trait ImageStore: Debug {
    /// Make `id`'s texture hold `image`'s texels: created at `image.size` on the first write,
    /// overwritten after (`Assets::update_image` asserts the registered size first).
    ///
    /// # Errors
    ///
    /// `image` exceeds the 2D texture limit of the device attached now, which can be smaller than
    /// the one `id` registered on; the store keeps no texture for `id`.
    fn write(&self, id: TextureId, image: &Image) -> Result<(), ImageSizeError>;

    /// Make `id`'s texture hold `image`'s texels a band of rows a frame, the first in this frame's
    /// share: [`ImageState::Ready`] once the last is written, which counts `generation` on, so a
    /// shape recorded with the image before repaints. The store keeps `image` until then, and
    /// starts again on a device attached meanwhile that takes its size.
    fn stream(&self, id: TextureId, image: Image, generation: Rc<Cell<u32>>);

    /// Open a window's frame, of display frame `frame`, once a display frame however many windows
    /// open one: hand the device the writes no frame has carried there, then write the next bands of
    /// the images that stream.
    fn open_frame(&self, frame: u64);

    /// Whether an image streams that the next frame carries on: none does on a lost device.
    fn is_streaming(&self) -> bool;

    /// Where `id`, registered at `size`, stands on the device attached now; a new device holds none
    /// until the next write.
    fn state(&self, id: TextureId, size: UVec2) -> ImageState;

    fn free(&self, id: TextureId);
}
