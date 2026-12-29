//! [`FrameSpec`]: what a host states of a frame, and the [`TargetKey`] of the target it paints.

use glam::UVec2;
use palantir_core::SystemScale;
use palantir_render::parts::render_target;
use palantir_render::{RenderTarget, TargetFormat};
use std::num::NonZeroU32;
use std::time::Duration;

/// What a host knows of the frame it is about to run: the target, the platform's scale and
/// refresh rate, the time, and whether the window was hidden until now.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FrameSpec {
    pub(crate) target: TargetKey,
    pub(crate) system_scale: SystemScale,
    pub(crate) refresh_millihertz: Option<NonZeroU32>,
    pub(crate) now: Duration,
    /// The window showed no frame since its last one, hidden by occlusion or a minimize.
    pub(crate) shown_again: bool,
}

/// Identity of the surface or texture a window renders into: the single gate on retained target
/// state. A swapchain that rebuilds at the same key says so through
/// `WindowFrames::invalidate_target_contents`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TargetKey {
    pub(crate) physical: UVec2,
    pub(crate) format: TargetFormat,
    /// Whether pixels can be copied out of the target, as a backdrop's capture is.
    pub(crate) gives_copy: bool,
}

impl TargetKey {
    /// The key of the texture `target` names.
    pub(crate) fn of(target: RenderTarget<'_>) -> Self {
        Self {
            physical: render_target::size(target),
            format: render_target::format(target),
            gives_copy: render_target::gives_copy(target),
        }
    }
}

#[cfg(test)]
mod test_internals {
    use crate::host::window_frames::frame_spec::{FrameSpec, TargetKey};
    use palantir_core::SystemScale;
    use std::time::Duration;

    impl FrameSpec {
        /// A frame laid out for `target`, at scale 1 and time zero, with no refresh rate. Test
        /// values: a host states each field from what it knows.
        pub(crate) const fn at_rest(target: TargetKey) -> Self {
            Self {
                target,
                system_scale: SystemScale::ONE,
                refresh_millihertz: None,
                now: Duration::ZERO,
                shown_again: false,
            }
        }
    }
}
