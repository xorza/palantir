//! [`OverlayClose`]: who closes an overlay.

/// Who closes an overlay: what the [`on_close`](crate::Response::on_close) of a
/// [`Popup`](crate::Popup), a [`Modal`](crate::Modal) or a [`Menu`](crate::Menu) hands the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayClose {
    /// From outside: a press outside it, Escape, or a [`Modal`](crate::Modal) that opened over a
    /// light-dismiss overlay open before it.
    Dismissed,
    /// From its body: a widget that [closes it](crate::Response::closes_overlay), as an activated
    /// [`MenuItem`](crate::MenuItem) does.
    Requested,
}
