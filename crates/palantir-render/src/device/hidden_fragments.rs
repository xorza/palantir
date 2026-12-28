//! What a device does with a fragment that a later opaque one covers, which decides how a large
//! opaque fill draws.

use crate::device::apple_gpu;

/// Whether a device shades a fragment that an opaque one, drawn later in the pass with no depth
/// buffer, hides. No API reports it, so it is read off the device's family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HiddenFragments {
    /// In draw order, each: the immediate-mode GPUs, and any tiler nobody measured.
    Shaded,
    /// Dropped before they shade: Apple's GPUs, whose hidden surface removal sorts a tile's
    /// fragments first ([WWDC20 10632](https://developer.apple.com/videos/play/wwdc2020/10632/)).
    Dropped,
}

impl HiddenFragments {
    pub(crate) fn of(info: &wgpu::AdapterInfo) -> Self {
        if apple_gpu::is_apple_gpu(info) {
            Self::Dropped
        } else {
            Self::Shaded
        }
    }
}
