//! [`ToAction`]: what a row or a map makes an action with.

use crate::ui::window::Window;

/// What makes an action `A` of a `T`, as a click, a new value or a page's own action: a name for each
/// closure or fn from the one to the other, a case of the action's enum among them. Nothing
/// implements it by hand.
pub trait ToAction<T, A>: Fn(T) -> A + 'static {}

impl<T, A, F> ToAction<T, A> for F where F: Fn(T) -> A + 'static {}

/// [`ToAction`] of an event a widget made, with the window as it stands; `None` for an event the
/// row does not wait for.
pub(crate) trait EventToAction<E, A>: Fn(&E, &Window) -> Option<A> + 'static {}

impl<E, A, F> EventToAction<E, A> for F where F: Fn(&E, &Window) -> Option<A> + 'static {}
