//! The framework every widget in [`crate::widgets`] is built on: the [`Widget`](widget::Widget) node, [`Configure`](configure::Configure) setters, responses, and the overlay scope.

pub(crate) mod activation;
pub(crate) mod click_outside;
pub(crate) mod configurator;
pub(crate) mod configure;
pub(crate) mod inner_response;
pub(crate) mod menu_landing;
pub(crate) mod overlay_response;
pub(crate) mod overlay_scope;
pub(crate) mod press_list;
pub(crate) mod value_response;
pub(crate) mod widget;
