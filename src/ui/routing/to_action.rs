//! [`ToAction`]: what a row makes the app's action with.

use crate::ui::window::Window;

/// What makes the app's action `A` of a `T`, as a click or a new value: a name for each closure or
/// fn from the one to the other, a case of the action's enum among them. Nothing implements it by
/// hand.
pub trait ToAction<T, A>: Fn(T) -> A + 'static {}

impl<T, A, F> ToAction<T, A> for F where F: Fn(T) -> A + 'static {}

/// [`ToAction`] of an event a widget made, with the window as it stands; `None` for an event the
/// row does not wait for.
pub(crate) trait EventToAction<E, A>: Fn(&E, &Window) -> Option<A> + 'static {}

impl<E, A, F> EventToAction<E, A> for F where F: Fn(&E, &Window) -> Option<A> + 'static {}
