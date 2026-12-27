//! The edges a pointer produces: what became true this frame, as opposed to levels.

/// What happened, as an *edge*: something that became true this frame.
///
/// The edges [`PointerButtonPhase`](crate::PointerButtonPhase) and [`DragState`](crate::DragState) show on
/// one widget, for whoever asks about them all.
///
/// **Edges only.** A drag's travel is a level, read off that widget's `Response`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerEdge {
    /// The button went down on this widget; `count` is the place in the multi-press run.
    Pressed {
        /// Place in the multi-press run — 1 for a single press.
        count: u8,
    },
    /// Released on it with no drag latched; a double-click is `Clicked { count: 2 }`.
    Clicked {
        /// Place in the multi-press run — 2 for a double-click.
        count: u8,
    },
    /// Travel passed the drag threshold, latching a drag on this widget.
    DragStarted,
    /// A latched drag was released: the commit edge for drag gestures.
    DragStopped,
    /// A latched drag was cut off with no release, as [`DragState::Cut`](crate::DragState::Cut) is.
    DragCut,
}
