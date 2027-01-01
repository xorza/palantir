//! The checks a widget runs where its caller hands it a box or a style: recorded in a closure,
//! either would panic at a line of this crate.

use palantir_core::widget::ThemeSlots;

/// `style`, which panics at the caller unless each of its values holds its kind.
#[track_caller]
pub(crate) fn style<'a, T: ThemeSlots>(style: impl Into<Option<&'a T>>) -> Option<&'a T> {
    let style = style.into();
    if let Some(Err(error)) = style.map(ThemeSlots::check_values) {
        panic!("{error}");
    }
    style
}
