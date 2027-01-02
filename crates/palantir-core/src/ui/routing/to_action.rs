//! [`ToAction`]: what a row or a map makes an action with.

/// What makes an action `A` of a `T`, as a click, a new value or a page's own action: a name for each
/// closure or fn from the one to the other, a case of the action's enum among them. Nothing
/// implements it by hand.
pub trait ToAction<T, A>: Fn(T) -> A + 'static {}

impl<T, A, F> ToAction<T, A> for F where F: Fn(T) -> A + 'static {}
