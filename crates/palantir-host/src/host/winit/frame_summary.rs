//! [`FrameSummary`]: what a window's last frame reported, readable from any thread.

use palantir_core::parts::FrameCause;

/// A window's last frame, or [`Self::AT_OPEN`] until it runs one, as `HostHandle::last_frame`
/// reads it, for a [`Remote`](crate::Remote)'s settle. Crate-private, as its counts are the remote protocol's; an
/// app asks [`HostHandle::is_open`](crate::HostHandle::is_open) and
/// [`HostHandle::is_hidden`](crate::HostHandle::is_hidden).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FrameSummary {
    pub(crate) record_frame_idx: u64,
    /// The number of the last counted event the window ran before this frame, 0 for none. The log
    /// numbers each as it is sent, and a window runs them in that order, so a frame ran after an
    /// event once this reaches the event's number.
    pub(crate) last_sent: u64,
    /// What asked for the next frame, `None` where nothing did.
    pub(crate) asked: Option<FrameCause>,
}

impl FrameSummary {
    /// A window that opened and ran no frame: it owes its first, so nothing settles on it yet.
    pub(crate) const AT_OPEN: Self = Self {
        record_frame_idx: 0,
        last_sent: 0,
        asked: Some(FrameCause::Driven),
    };
}
