//! [`WindowSpec`]: what a window's frames open as.

use crate::gpu::render_owner_id::RenderOwnerId;
use crate::ui::window_frames::present::frame_spec::FrameSpec;
use crate::ui::window_frames::present::present_strategy::PresentStrategy;
use crate::window::window_token::WindowToken;

/// What a window opens as: its token, the render owner its frames draw as, how it presents, and
/// the display it opens on.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WindowSpec {
    pub(crate) token: WindowToken,
    pub(crate) owner: RenderOwnerId,
    pub(crate) strategy: PresentStrategy,
    /// The first frame's target and scale, so the `Ui` answers its size before any frame ran;
    /// `None` where the host learns them with that frame.
    pub(crate) opens_at: Option<FrameSpec>,
}
