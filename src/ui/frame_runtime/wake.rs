//! The `FrameRuntime` repaint-wake queue's entry type and its cause bitset.

use std::time::Duration;

/// Bitset over wake causes, OR-merged when requests coalesce onto one deadline slot so
/// `FrameRuntime::take_frame_plan` sees every reason.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) struct WakeReasons(u8);

impl WakeReasons {
    /// A wake via `Ui::request_repaint_after`; needs a full record.
    pub(crate) const REAL: Self = Self(1 << 0);
    /// Paint-animation quantum boundary, from `Cascade::min_paint_animation_wake`; alone it
    /// needs only damage and paint.
    pub(crate) const ANIMATION: Self = Self(1 << 1);

    #[inline]
    pub(super) const fn merge(self, r: Self) -> Self {
        Self(self.0 | r.0)
    }

    #[inline]
    pub(super) const fn has_real(self) -> bool {
        self.0 & Self::REAL.0 != 0
    }

    /// `true` when `ANIMATION` is the only reason; gates `FramePlan::PaintOnly`.
    #[inline]
    pub(super) fn is_animation_only(self) -> bool {
        self == Self::ANIMATION
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Wake {
    /// The soonest deadline asked of those merged here, less than one coalesce period before
    /// [`Self::deadline`].
    pub(super) first: Duration,
    pub(crate) deadline: Duration,
    pub(crate) reasons: WakeReasons,
}
