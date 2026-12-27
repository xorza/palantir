//! [`CarriedRun`]: when frames that ask for the next make a loop.

use std::cmp::Ordering;

/// The frames in a row that may each ask for the next, with nothing else driving them, before that
/// counts as a loop. A real ask settles in one; the room past it is for a few such edits on
/// consecutive frames.
pub(crate) const MAX_CARRIED_FRAMES: u8 = 8;

/// Frames in a row that asked for the next with nothing else driving them.
#[derive(Debug, Default)]
pub(super) struct CarriedRun {
    frames: u8,
}

/// Whether a frame's ask brings the next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Carry {
    No,
    Yes,
    /// The run just passed [`MAX_CARRIED_FRAMES`]: a loop, which carries no more frames.
    LoopFound,
}

impl CarriedRun {
    /// Count a frame that `asked` for the next or not. One whose next frame `comes_anyway` starts
    /// the count again, as frames do not come of the ask then.
    pub(super) fn step(&mut self, asked: bool, comes_anyway: bool) -> Carry {
        if !asked || comes_anyway {
            self.frames = 0;
            return if asked { Carry::Yes } else { Carry::No };
        }
        self.frames = self.frames.saturating_add(1);
        match self.frames.cmp(&(MAX_CARRIED_FRAMES + 1)) {
            Ordering::Less => Carry::Yes,
            Ordering::Equal => Carry::LoopFound,
            Ordering::Greater => Carry::No,
        }
    }
}
