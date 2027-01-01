//! [`live`]: a field whose app takes each edit.

use crate::widgets::text_edit::TextEdit;
use crate::widgets::text_edit::field_state::TextEditState;
use palantir_core::{Configure, WidgetId, Window};

/// A field `id` over `text`, which takes each edit ahead of the record, as an app's update does
/// from [`on_change`](palantir_core::Response::on_change).
#[track_caller]
pub(crate) fn live<'a>(window: &Window, id: WidgetId, text: &'a mut String) -> TextEdit<'a> {
    let state = window.state::<TextEditState>(id);
    if let Some(draft) = state.and_then(TextEditState::untaken) {
        draft.clone_into(text);
    }
    TextEdit::new(text.as_str()).id(id)
}
