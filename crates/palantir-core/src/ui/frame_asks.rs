//! [`FrameAsks`]: what one record asks of the frames after it.

use std::time::Duration;

use crate::ui::frame_cause::FrameCause;

/// What one record asks of the frames after it. A value of the record, read once as its frame
/// closes: a warmup's is dropped whole, with no one else's ask.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameAsks {
    /// The next frame, for the strongest cause asked.
    pub next: Option<FrameCause>,
    /// The soonest record asked for at a time.
    pub after: Option<RecordWake>,
    /// One more pass of this frame, or, asked in its last pass, the next frame.
    pub relayout: bool,
}

/// A record asked for at a time.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordWake {
    pub at: Duration,
    pub cause: FrameCause,
}

impl FrameAsks {
    /// Ask for the next frame. Of two places that ask, the last is told.
    pub const fn ask_next(&mut self, cause: FrameCause) {
        if !matches!(self.next, Some(FrameCause::Driven)) {
            self.next = Some(cause);
        }
    }

    /// Ask for a record at `wake`, unless one is asked for sooner.
    pub(super) fn ask_after(&mut self, wake: RecordWake) {
        if self.after.is_none_or(|held| wake.at < held.at) {
            self.after = Some(wake);
        }
    }
}
