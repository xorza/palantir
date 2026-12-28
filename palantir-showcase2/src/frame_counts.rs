//! [`FrameCounts`]: how much a window has worked.

use palantir::Window;

/// How many frames the window recorded, and how many it painted.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FrameCounts {
    pub(crate) recorded: u64,
    pub(crate) painted: u64,
}

impl FrameCounts {
    /// What an update has behind it: its frame is a painted one by now, and records after it.
    pub(crate) const fn before_record(window: &Window) -> Self {
        Self {
            recorded: window.record_frame_idx(),
            painted: window.render_frame_idx() - 1,
        }
    }

    pub(crate) const fn of(window: &Window) -> Self {
        Self {
            recorded: window.record_frame_idx(),
            painted: window.render_frame_idx(),
        }
    }

    pub(crate) const fn since(self, then: Self) -> Self {
        Self {
            recorded: self.recorded - then.recorded,
            painted: self.painted - then.painted,
        }
    }
}
