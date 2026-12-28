//! [`Moves`]: what an action of a test's app does to its state.

/// An action of a test's app, which moves its state `S` ahead of the record.
pub trait Moves<S> {
    fn apply(&self, state: &mut S);
}
