//! [`KnobAction`], what a page's knobs give.

use std::fmt::{self, Debug, Formatter};

use crate::page_states::PageStates;

/// A change of a page's own state, made ahead of the record. A closure where an app of its own
/// names its actions in an enum, as the rest of [`Action`](crate::action::Action) does: a knob sets
/// a field and means nothing more, so a case for each would only say the field again. It reaches no
/// state the tour shares and no window, so what does more than set a value is a case.
pub struct KnobAction(Box<Change>);

type Change = dyn FnOnce(&mut PageStates);

impl Debug for KnobAction {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("KnobAction")
    }
}

impl KnobAction {
    pub(crate) fn new<S: Default + 'static>(change: impl FnOnce(&mut S) + 'static) -> Self {
        Self(Box::new(|pages| change(pages.state())))
    }

    pub(crate) fn apply(self, pages: &mut PageStates) {
        (self.0)(pages);
    }
}
