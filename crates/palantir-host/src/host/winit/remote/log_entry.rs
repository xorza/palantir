//! [`LogEntry`]: a window's place in the [`FrameLog`].

use std::sync::Arc;

use crate::host::winit::frame_log::FrameLog;
use crate::host::winit::frame_summary::FrameSummary;
use palantir_core::WindowToken;

/// An open window's entry in the host's [`FrameLog`], which the handles read on other threads: the
/// one way in for what a window writes there, and gone with it.
#[derive(Debug)]
pub(crate) struct LogEntry {
    log: Arc<FrameLog>,
    token: WindowToken,
}

impl LogEntry {
    /// The entry of `token`'s window, which opens now.
    ///
    /// # Panics
    ///
    /// As [`FrameLog::open`].
    pub(crate) fn open(log: Arc<FrameLog>, token: WindowToken) -> Self {
        log.open(token);
        Self { log, token }
    }

    pub(super) fn record(&self, summary: FrameSummary) {
        self.log.record(self.token, summary);
    }

    pub(super) fn set_hidden(&self, hidden: bool) {
        self.log.set_hidden(self.token, hidden);
    }
}

impl Drop for LogEntry {
    fn drop(&mut self) {
        self.log.remove(self.token);
    }
}
