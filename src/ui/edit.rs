//! [`Edit`]: what a widget over a value hands the app.

/// What a widget over a value of type `T` did to it. The widget shows the value the app gives it,
/// but for a gesture, whose value it shows until the gesture ends: an app takes
/// [`Changed`](Self::Changed) to follow each step, and [`Committed`](Self::Committed) as one
/// undoable edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit<T> {
    /// The value is now this: at each step of a gesture that moves it.
    Changed(T),
    /// A gesture ended and left the value other than where it began: a release, a key, a pick, an
    /// edit ended by Enter or by the focus leaving it. As HTML's `change` event, one that moves
    /// nothing commits nothing. The value it carries is the last one changed to.
    Committed(T),
}

impl<T: Clone> Edit<T> {
    /// Hand over `value` as a change and its commit at once: a pick, a key's step.
    pub(crate) fn step(value: T, edits: &mut Vec<Self>) {
        edits.push(Self::Changed(value.clone()));
        edits.push(Self::Committed(value));
    }
}
