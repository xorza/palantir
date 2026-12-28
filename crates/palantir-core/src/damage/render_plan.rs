//! Internal renderer work selected after scene damage classification.

use crate::damage::Damage;
use crate::primitives::color::RgbaF32;

/// A render plan; an absent plan skips the frame.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderPlan {
    pub clear: RgbaF32,
    /// Whole surface or a damage region. `Partial` loads the backbuffer and paints inside the rects
    /// after a clear-colored pre-fill per scissor; coverage rides along for the present-path
    /// promote decision (`host::window_frames::presenter::present_facts::promote_share`).
    pub damage: Damage,
}

impl RenderPlan {
    /// Escalate when partial damage cannot be honored, such as on a fresh backbuffer.
    #[must_use]
    pub const fn to_full(self) -> Self {
        Self {
            clear: self.clear,
            damage: Damage::Full,
        }
    }
}
