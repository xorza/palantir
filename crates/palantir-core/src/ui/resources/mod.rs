//! The app-global resources of one host, shared by every window's recorder: shaper, image, icon
//! and effect registries, clipboard and window directory, so recorders in two windows resolve the
//! same font and texture.

use std::cell::Cell;
use std::num::NonZeroU32;
use std::rc::Rc;

use crate::clipboard::Clipboard;
use crate::common::content_epoch::ContentEpoch;
use crate::common::load_epochs::LoadEpochs;
use crate::effect::effect_registry::EffectRegistry;
use crate::icons::icon_registry::IconRegistry;
use crate::image_registry::ImageRegistry;
use crate::image_registry::error::ImageSizeError;
use crate::image_registry::image_handle::ImageHandle;
use crate::image_registry::texture_limit::TextureLimit;
use crate::primitives::identity::texture_id::TextureId;
use crate::primitives::paint::image::Image;
use crate::text::shaper::{ShaperParts, TextShaper};
use crate::window::window_directory::WindowDirectory;

/// One `Rc` over what a host shares, cloned onto each window's `Ui`. Refused: a `HostCpu` that owns
/// them, as `&mut Recorder` has no lifetime and lending them needs `Ui<'res>` at every widget's signature;
/// an `Rc` per resource, for one concept. Handles an app holds or drops, a
/// `TextShaper` two hosts may share, a `Theme` too costly to copy and what a thread or wgpu
/// callback reads keep refcounts of their own.
#[derive(Clone, Debug)]
pub struct UiResources(Rc<SharedResources>);

/// What the windows of a host share.
#[derive(Debug)]
struct SharedResources {
    text: TextShaper,
    images: ImageRegistry,
    icons: IconRegistry,
    effects: EffectRegistry,
    /// The ceiling a registered image is measured against (`Assets::max_image_dimension`), of the
    /// device attached last; none until one attaches.
    texture_limit: Cell<TextureLimit>,
    clipboard: Clipboard,
    windows: WindowDirectory,
    /// The frames opened so far ([`UiResources::open_frame`]).
    frame: Cell<u64>,
}

impl UiResources {
    /// Resources whose images go to `images`, the registry over the host's texture store.
    pub fn new(
        text: TextShaper,
        clipboard: Clipboard,
        images: ImageRegistry,
        effects: EffectRegistry,
    ) -> Self {
        let icons = IconRegistry::new(images.content_epoch().clone());
        Self(Rc::new(SharedResources {
            text,
            images,
            icons,
            effects,
            texture_limit: Cell::default(),
            clipboard,
            windows: WindowDirectory::default(),
            frame: Cell::default(),
        }))
    }

    /// Open a frame of the host for the window that framed last in `framed`, `0` for none, or join
    /// the one that is open. A window frames once at most in a frame of its host, so one that frames
    /// again in the same has passed it, and no host counts its frames itself.
    ///
    /// Apart from the shaper's clock ([`ShaperParts::tick_frame`]), which the hosts over one shaper
    /// move together.
    pub fn open_frame(&self, framed: &mut u64) {
        let frame = &self.0.frame;
        if *framed == frame.get() {
            frame.set(frame.get() + 1);
            self.0.images.open_frame();
        }
        *framed = frame.get();
    }

    pub fn text(&self) -> &TextShaper {
        &self.0.text
    }

    pub fn images(&self) -> &ImageRegistry {
        &self.0.images
    }

    /// The count every window's record baseline carries.
    pub fn content_epoch(&self) -> &ContentEpoch {
        self.0.images.content_epoch()
    }

    pub fn effects(&self) -> &EffectRegistry {
        &self.0.effects
    }

    pub fn icons(&self) -> &IconRegistry {
        &self.0.icons
    }

    /// The ceiling for any texture palantir allocates or accepts on the attached device.
    pub fn texture_limit(&self) -> TextureLimit {
        self.0.texture_limit.get()
    }

    /// The recorders' side of a device attach, at startup and after a loss: note the device's
    /// `texture_limit`, and have every window record again, as [`ImageHandle::state`] reads `Lost`
    /// and the app uploads its images anew.
    pub fn attach_device(&self, texture_limit: TextureLimit) {
        self.0.texture_limit.set(texture_limit);
        self.content_epoch().advance();
    }

    pub fn load_epochs(&self) -> LoadEpochs {
        LoadEpochs {
            font: ShaperParts::of(&self.0.text).font_epoch(),
            effect: self.0.effects.epoch(),
        }
    }

    pub fn clipboard(&self) -> &Clipboard {
        &self.0.clipboard
    }

    pub fn windows(&self) -> &WindowDirectory {
        &self.0.windows
    }

    pub(crate) fn max_image_dimension(&self) -> Option<NonZeroU32> {
        self.texture_limit().max_dimension()
    }

    pub fn load_image(&self, image: &Image) -> Result<ImageHandle, ImageSizeError> {
        self.texture_limit().accepts(image.size)?;
        Ok(ImageHandle::new(
            TextureId::reserve(),
            image,
            self.0.images.clone(),
        ))
    }

    pub(crate) fn stream_image(&self, image: Image) -> Result<ImageHandle, ImageSizeError> {
        self.texture_limit().accepts(image.size)?;
        Ok(ImageHandle::stream(
            TextureId::reserve(),
            image,
            self.0.images.clone(),
        ))
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::clipboard::Clipboard;
    use crate::effect::effect_registry::EffectRegistry;
    use crate::image_registry::ImageRegistry;
    use crate::text::shaper::TextShaper;
    use crate::ui::resources::UiResources;

    impl UiResources {
        /// Recorder capabilities that share nothing with another recorder: a mono-fallback shaper
        /// (deterministic metrics), a memory clipboard, and no texture cap.
        pub fn isolated_mono() -> Self {
            Self::new(
                TextShaper::mono(),
                Clipboard::memory(),
                ImageRegistry::default(),
                EffectRegistry::default(),
            )
        }

        /// [`Self::isolated_mono`] with real shaping over the bundled faces, for anything that
        /// sizes to its text.
        pub fn isolated_text() -> Self {
            Self::new(
                TextShaper::new(),
                Clipboard::memory(),
                ImageRegistry::default(),
                EffectRegistry::default(),
            )
        }
    }
}
