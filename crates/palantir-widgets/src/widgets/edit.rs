//! [`Edit`]: what a widget over a value hands the app.

use palantir_core::widget::ValueEvent;
use palantir_core::{WidgetId, Window};

/// What a widget over a value of type `T` did to it. The widget shows the value the app gives it,
/// but for a gesture, whose value it shows until the gesture ends: an app takes
/// [`Changed`](Self::Changed) to follow each step, and [`Committed`](Self::Committed) as one
/// undoable edit. A gesture has no end but its commit, so
/// [`on_end`](palantir_core::Response::on_end) is a text field's alone:
///
/// ```compile_fail,E0599
/// # use palantir_core::{EditEnd, Ui};
/// # use palantir_widgets::Slider;
/// fn volume(ui: &mut Ui<EditEnd>) {
///     Slider::new(0.5, 0.0..=1.0).show(ui).on_end(ui, |end| end);
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit<T> {
    /// The value is now this: at each step of a gesture that moves it.
    Changed(T),
    /// A gesture ended and left the value other than where it began: a release, a key, a pick, an
    /// edit ended by Enter or by the focus leaving it. As HTML's `change` event, one that moves
    /// nothing commits nothing. The value it carries is the last one changed to.
    Committed(T),
}

impl<T: Clone> Edit<T> {
    /// Hand over `value` as a change and its commit at once: a pick, a key's step. A handler of your
    /// own pushes to its [`HandlerCtx::events`](palantir_core::widget::HandlerCtx::events).
    pub fn step(value: T, edits: &mut Vec<Self>) {
        edits.push(Self::Changed(value.clone()));
        edits.push(Self::Committed(value));
    }
}

impl<T: Clone + 'static> ValueEvent for Edit<T> {
    type Value = T;

    fn changed(&self, _: WidgetId, _: &Window) -> Option<T> {
        match self {
            Self::Changed(value) => Some(value.clone()),
            Self::Committed(_) => None,
        }
    }

    fn committed(&self, _: WidgetId, _: &Window) -> Option<T> {
        match self {
            Self::Committed(value) => Some(value.clone()),
            Self::Changed(_) => None,
        }
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::widgets::edit::Edit;
    use palantir_core::suite_internals::Moves;

    impl<T: Clone> Moves<T> for Edit<T> {
        fn apply(&self, state: &mut T) {
            let (Self::Changed(value) | Self::Committed(value)) = self;
            state.clone_from(value);
        }
    }
}
