//! [`FrameSummary`]: what a window's last frame reported, readable from any thread.

use crate::ui::frame_runtime::frame_cause::FrameCause;

/// A window's last frame, or [`Self::AT_OPEN`] until it runs one, as `HostHandle::last_frame`
/// reads it, for a [`Remote`](crate::Remote)'s settle. Crate-private, as its counts are the remote protocol's; an
/// app asks [`HostHandle::is_open`](crate::HostHandle::is_open) and
/// [`HostHandle::is_hidden`](crate::HostHandle::is_hidden).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FrameSummary {
    pub(crate) record_frame_idx: u64,
    /// How many events a [`Remote`](crate::Remote) sent through the handle reached the window
    /// before this frame, its inputs and its queries. A sender that counts what it sent knows a
    /// frame ran after its last event once this reaches the count. The count starts at the
    /// window's open: a window opened again under the same token counts from zero.
    pub(crate) sent_events: u64,
    /// What asked for the next frame, `None` where nothing did.
    pub(crate) asked: Option<FrameCause>,
    /// What [`App::is_busy`](crate::App::is_busy) said after the frame.
    pub(crate) busy: bool,
}

impl FrameSummary {
    /// A window that opened and ran no frame: it owes its first, so nothing settles on it yet.
    pub(crate) const AT_OPEN: Self = Self {
        record_frame_idx: 0,
        sent_events: 0,
        asked: Some(FrameCause::Driven),
        busy: false,
    };
}
