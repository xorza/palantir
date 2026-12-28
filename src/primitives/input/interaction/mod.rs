//! What input comes to for a widget: [`Response`](crate::Response), how it stands, with a
//! [`PressState`](crate::PressState) for each button; what a row hands over, a
//! [`Click`](crate::Click), a [`Drag`](crate::Drag), a [`ScrollInput`](crate::ScrollInput); and
//! `InputDelta`, whether an event asks for a frame.
//!
//! Pure outputs; they never reference the [`Input`](crate::input::Input) that produces them.

pub(crate) mod click;
pub(crate) mod drag;
pub(crate) mod input_delta;
pub(crate) mod press_edge;
pub(crate) mod press_state;
pub(crate) mod response;
pub(crate) mod scroll_delta;
pub(crate) mod scroll_input;
pub(crate) mod wheel_delta;
