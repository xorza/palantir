//! [`WindowSpec`]: what a window's frames open as.

use crate::host::window_frames::frame_spec::FrameSpec;
use crate::host::window_frames::presenter::present_strategy::PresentStrategy;
use palantir_core::parts::HostFacts;
use palantir_core::{Waker, WindowToken};
use palantir_render::parts::RenderOwnerId;

/// What a window opens as: its token, the render owner its frames draw as, how it presents,
/// the display it opens on, what its host tells it, and how a thread asks that host for a frame.
#[derive(Clone, Debug)]
pub(crate) struct WindowSpec {
    pub(crate) token: WindowToken,
    pub(crate) owner: RenderOwnerId,
    pub(crate) strategy: PresentStrategy,
    /// The first frame's target and scale, so the `Ui` answers its size before any frame ran;
    /// `None` where the host learns them with that frame.
    pub(crate) opens_at: Option<FrameSpec>,
    pub(crate) facts: HostFacts,
    pub(crate) waker: Waker,
}
