//! From an edge to an action: what a record leaves for the edges to come, and what hands each on.
//!
//! A [`Route`](route::Route) is what it waits for, an [`Awaited`](route::Awaited), and who takes it, a
//! [`Taker`](route::Taker): a row of the app, whose closure the [`RowStore`](row_store::RowStore)
//! keeps, or a widget's handler, which the [`HandlerStore`](handler_store::HandlerStore) keeps,
//! both within the record's [`Routes`](routes::Routes). The [`Dispatcher`](dispatcher::Dispatcher)
//! gives each edge to the routes that wait for it, and what a handler makes of it to the routes of
//! that event. What each takes is a [`Came`](came::Came).
//!
//! It knows the [`Window`](crate::ui::window::Window) and no record: the recorder writes routes and
//! nothing here names it.

pub(crate) mod came;
pub(crate) mod dispatcher;
pub(crate) mod erased_event;
pub(crate) mod handler;
pub(crate) mod handler_store;
pub(crate) mod on;
pub(crate) mod route;
pub(crate) mod routes;
pub(crate) mod row_store;
pub(crate) mod to_action;
pub(crate) mod widget_input;
