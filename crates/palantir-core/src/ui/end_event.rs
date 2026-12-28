//! [`EndEvent`]: an event that says an edit ended.

use crate::ui::edit_end::EditEnd;

/// An event of a widget whose edit can end with nothing changed, which gives its
/// [`Response`](crate::Response) the row [`on_end`](crate::Response::on_end). An app never names it.
pub trait EndEvent: 'static {
    /// How the edit ended, `None` for an event that ends none.
    fn ended(&self) -> Option<EditEnd>;
}
