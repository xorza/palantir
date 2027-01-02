//! The app-global resources of one host, shared by every window's recorder: shaper, image, icon
//! and effect registries, clipboard and window directory, so recorders in two windows resolve the
//! same font and texture.

use std::num::NonZeroU32;
use std::rc::Rc;

use crate::clipboard::Clipboard;
use crate::common::content_epoch::ContentEpoch;
use crate::effect::effect_registry::EffectRegistry;
use crate::icons::icon_registry::IconRegistry;
use crate::image_registry::ImageRegistry;
use crate::image_registry::error::ImageSizeError;
use crate::image_registry::image_handle::ImageHandle;
use crate::image_registry::texture_limit::TextureLimit;
use crate::primitives::identity::texture_id::TextureId;
use crate::primitives::paint::image::Image;
use crate::text::shaper::{ShaperParts, TextShaper};
use crate::ui::resources::shared_device::SharedDevice;
use crate::window::window_directory::WindowDirectory;

mod shared_device;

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
    /// The ceiling a registered image is measured against (`Assets::max_image_dimension`) and the
    /// attach epoch; no ceiling until a device attaches.
    device: SharedDevice,
    clipboard: Clipboard,
    windows: WindowDirectory,
}

/// How many font and effect loads the host's shaper and registry took. A host that reads another
/// count than it last read has every window follow the load. Refused: a signal the shaper and the
/// registry raise, a second source beside the epochs a frame's baseline reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadEpochs {
    pub font: u32,
    pub effect: u32,
}

impl UiResources {
    /// Resources whose images go to `images`, the registry over the host's texture store.
    pub fn new(
        text: TextShaper,
        clipboard: Clipboard,
        images: ImageRegistry,
        effects: EffectRegistry,
    ) -> Self {
        Self(Rc::new(SharedResources {
            text,
            images,
            icons: IconRegistry::default(),
            effects,
            device: SharedDevice::default(),
            clipboard,
            windows: WindowDirectory::default(),
        }))
    }

    pub fn text(&self) -> &TextShaper {
        &self.0.text
    }

    pub fn images(&self) -> &ImageRegistry {
        &self.0.images
    }

    /// The count every window's record baseline carries: an image rewritten or freed, a GPU painter
    /// edited.
    pub fn content_epoch(&self) -> &ContentEpoch {
        self.0.images.content_epoch()
    }

    pub fn effects(&self) -> &EffectRegistry {
        &self.0.effects
    }

    pub fn icons(&self) -> &IconRegistry {
        &self.0.icons
    }

    pub fn device(&self) -> &SharedDevice {
        &self.0.device
    }

    /// The recorders' side of a device attach, at startup and after a loss: note the device's
    /// `texture_limit` in a new epoch.
    pub fn attach_device(&self, texture_limit: TextureLimit) {
        self.0.device.attach(texture_limit);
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
        self.0.device.texture_limit().max_dimension()
    }

    pub fn load_image(&self, image: &Image) -> Result<ImageHandle, ImageSizeError> {
        self.0.device.texture_limit().accepts(image.size)?;
        Ok(ImageHandle::new(
            TextureId::reserve(),
            image,
            self.0.images.clone(),
        ))
    }

    pub(crate) fn stream_image(&self, image: Image) -> Result<ImageHandle, ImageSizeError> {
        self.0.device.texture_limit().accepts(image.size)?;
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
