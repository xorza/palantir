//! [`ValueEvent`]: an event that says what became of a value.

use crate::primitives::identity::widget_id::WidgetId;
use crate::ui::window::Window;

/// An event of a widget over a value, which gives its [`Response`](crate::Response) the rows
/// [`on_change`](crate::Response::on_change) and [`on_commit`](crate::Response::on_commit). An app
/// never names it: a widget of your own hands over an `Edit`, and implements this
/// only for an event that is more than that:
///
/// ```
/// # use palantir_core::{Response, Ui, Window};
/// # use palantir_core::widget::ValueEvent;
/// # use palantir_core::WidgetId;
/// #[derive(Clone, Copy)]
/// enum Stars { Rated(u8), Cleared }
///
/// impl ValueEvent for Stars {
///     type Value = u8;
///
///     fn changed(&self, _: WidgetId, _: &Window) -> Option<u8> {
///         match self {
///             Self::Rated(stars) => Some(*stars),
///             Self::Cleared => Some(0),
///         }
///     }
///
///     fn committed(&self, id: WidgetId, window: &Window) -> Option<u8> {
///         self.changed(id, window)
///     }
/// }
///
/// enum Action { Rate(u8) }
/// fn rate(ui: &mut Ui<Action>, shown: Response<Stars>) {
///     shown.on_change(ui, Action::Rate);
/// }
/// ```
///
/// Each method is asked once a row waits for its answer, so an event need not hold a value that is
/// long to copy: a `TextEvent` reads its field's draft from `window`.
pub trait ValueEvent: 'static {
    /// What the widget is over.
    type Value;

    /// The value the event moved widget `id` to, `None` for an event that moved none.
    fn changed(&self, id: WidgetId, window: &Window) -> Option<Self::Value>;

    /// The value the event left widget `id` with as one undoable edit, `None` for one that ends
    /// none.
    fn committed(&self, id: WidgetId, window: &Window) -> Option<Self::Value>;
}
