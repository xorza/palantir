//! [`PassStamp`]: one record pass, told from every other.

/// A record pass of a render frame: the frame in the high bits, the pass in the low two. An
/// animation row and a noted scroll are stamped with it, so the row a frame's first pass ticked and
/// its shown one snapped goes with that frame. Refused: removing the row at a snap, a second route
/// to what the sweep does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct PassStamp(u64);

impl PassStamp {
    const PASS_BITS: u32 = 2;

    pub(crate) const fn new(render_frame_idx: u64, pass_idx: u8) -> Self {
        debug_assert!(pass_idx < 1 << Self::PASS_BITS);
        Self((render_frame_idx << Self::PASS_BITS) | pass_idx as u64)
    }

    pub(crate) const fn render_frame_idx(self) -> u64 {
        self.0 >> Self::PASS_BITS
    }
}
