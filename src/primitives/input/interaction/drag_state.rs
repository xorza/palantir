//! One button's drag lifecycle on a widget — whether it started, how far
//! it has traveled, and where it began.

use glam::Vec2;

/// One button's drag lifecycle, carried on
/// [`PointerButtonState::drag`](crate::PointerButtonState::drag); the owning button is the slot's
/// position in [`Response`](crate::Response). The phases are exclusive per button, hence an enum
/// rather than an `Option` plus edge flags: `None` → `Started` (the threshold-crossing frame) →
/// `Active` (every following held frame) → `Stopped` (the release frame) or `Cut` (its end with no
/// release) → `None`.
///
/// `delta` is the cumulative pointer travel since press, in pre-transform widget-local logical
/// coordinates and rect-independent: the pointer may leave the widget mid-drag. `Stopped` and `Cut`
/// carry no delta (the capture is gone), so commit-on-release gestures stash the running value
/// during `Started`/`Active` and commit it on `Stopped`. On `Cut` nobody let go: a gesture whose
/// value shows as it runs, as a slider's, commits it there too, and one whose effect waits for the
/// release, as a stroke's or a carried tab's, drops it, as at a web page's
/// [`pointercancel`](https://www.w3.org/TR/pointerevents3/#the-pointercancel-event).
///
/// Only a widget that senses [`Sense::DRAG`](crate::Sense::DRAG) drags; on another, a press that
/// slips is a click where it is released on the widget.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum DragState {
    /// No drag on this button: nothing pressed, or a press that hasn't passed the latch threshold
    /// or whose widget senses no drag.
    #[default]
    None,
    /// One-frame edge: the drag latched this frame; snapshot anchors here.
    Started {
        /// Cumulative travel since press, widget-local and pre-transform.
        delta: Vec2,
    },
    /// Latched on an earlier frame, still held.
    Active {
        /// Cumulative travel since press, widget-local and pre-transform; not the per-frame
        /// increment.
        delta: Vec2,
    },
    /// One-frame edge: the latched drag ended this frame (release).
    Stopped,
    /// One-frame edge: the latched drag ended this frame with no release: the surface lost focus,
    /// the widget left the tree, the system took the press back, or the release was lost.
    Cut,
}

impl DragState {
    /// Cumulative travel of a live drag (`Started` / `Active`).
    #[inline]
    pub const fn delta(self) -> Option<Vec2> {
        match self {
            Self::Started { delta } | Self::Active { delta } => Some(delta),
            Self::None | Self::Stopped | Self::Cut => None,
        }
    }

    /// A drag is live (`Started` / `Active`).
    #[inline]
    pub const fn is_live(self) -> bool {
        matches!(self, Self::Started { .. } | Self::Active { .. })
    }

    /// One-frame edge: the latch frame.
    #[inline]
    pub const fn started(self) -> bool {
        matches!(self, Self::Started { .. })
    }

    /// One-frame edge: the release frame of a latched drag.
    #[inline]
    pub const fn stopped(self) -> bool {
        matches!(self, Self::Stopped)
    }

    /// One-frame edge: the latched drag ended, by its release or cut off: the commit edge of a
    /// widget whose value moved as it was dragged.
    #[inline]
    pub const fn ended(self) -> bool {
        matches!(self, Self::Stopped | Self::Cut)
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::input::interaction::drag_state::DragState;
    use glam::Vec2;

    /// Each phase answers to its own reads: a live one has a delta, and an end is a release or a
    /// cut.
    #[test]
    fn each_phase_answers_its_reads() {
        let delta = Vec2::new(3.0, 4.0);
        // The phase, then `is_live`, `started`, `stopped` and `ended`.
        for (drag, reads) in [
            (DragState::None, [false; 4]),
            (DragState::Started { delta }, [true, true, false, false]),
            (DragState::Active { delta }, [true, false, false, false]),
            (DragState::Stopped, [false, false, true, true]),
            (DragState::Cut, [false, false, false, true]),
        ] {
            let got = [drag.is_live(), drag.started(), drag.stopped(), drag.ended()];
            assert_eq!(got, reads, "{drag:?}");
            assert_eq!(drag.delta(), reads[0].then_some(delta), "{drag:?}");
        }
    }
}
