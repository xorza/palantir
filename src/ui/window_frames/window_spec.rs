//! [`WindowSpec`]: what a window's frames open as.

use crate::gpu::render_owner_id::RenderOwnerId;
use crate::ui::window_frames::present::present_strategy::PresentStrategy;
use crate::window::window_token::WindowToken;

/// What a window opens as: its token, the render owner its frames draw as, and how it presents.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WindowSpec {
    pub(crate) token: WindowToken,
    pub(crate) owner: RenderOwnerId,
    pub(crate) strategy: PresentStrategy,
}
