//! The facts of the device a host draws with, which every recorder reads.

use crate::image_registry::texture_limit::TextureLimit;
use std::cell::Cell;

/// The device's texture ceiling and attach epoch, one value every `UiResources` clone reads, so a
/// device attached after a loss updates them all.
#[derive(Debug, Default)]
pub(crate) struct SharedDevice {
    texture_limit: Cell<TextureLimit>,
    epoch: Cell<u32>,
}

impl SharedDevice {
    /// The ceiling for any texture palantir allocates or accepts on the attached device.
    pub(super) const fn texture_limit(&self) -> TextureLimit {
        self.texture_limit.get()
    }

    /// How many devices the host attached: 0 before the first, one more after each loss.
    pub(crate) const fn epoch(&self) -> u32 {
        self.epoch.get()
    }

    /// Note a device of `texture_limit` attached, a new epoch.
    pub(super) fn attach(&self, texture_limit: TextureLimit) {
        self.texture_limit.set(texture_limit);
        self.epoch.set(self.epoch.get() + 1);
    }
}
