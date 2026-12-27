//! [`Listens`]: who waits for an edge no widget under the pointer holds.

use std::fmt;
use std::time::Duration;

use crate::input::Input;
use crate::primitives::input::focus_policy::FocusPolicy;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::pointer::PointerEvent;

/// The rows and the behaviors of the frame on the screen, as the input asks them which edges anyone
/// waits for: one no one does is dropped as it comes and starts no frame. A trait, as the rows are
/// `ui`'s, above this module.
pub(crate) trait Listens {
    /// Whether anything takes `press`, by the focus and the scopes `input` holds now. A row a press
    /// matches counts wherever the press is granted, which the dispatch decides.
    fn hears_press(&self, press: KeyPress, input: &Input) -> bool;

    /// Whether a row waits for `press` by its key, as a chord's does and a reader of every key does
    /// not.
    fn names_press(&self, press: KeyPress) -> bool;

    fn hears_release(&self, key: Key) -> bool;

    fn hears_pointer(&self, event: PointerEvent) -> bool;
}

/// What an event meets as it comes in.
#[derive(Clone, Copy)]
pub(crate) struct Arrival<'a> {
    pub(crate) listeners: &'a dyn Listens,
    pub(crate) rules: PressRules,
    /// The time on the host's clock.
    pub(crate) now: Duration,
}

/// What a press goes by, which its window holds. It travels with the event. Refused: a copy in
/// [`Input`], which falls behind what it was copied from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PressRules {
    /// How soon a second press on the same target chains a run.
    pub(crate) double_click: Duration,
    pub(crate) focus_policy: FocusPolicy,
}

impl fmt::Debug for Arrival<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Arrival")
            .field("rules", &self.rules)
            .field("now", &self.now)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::input::Input;
    use crate::input::listens::Listens;
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::input::keyboard::key_press::KeyPress;
    use crate::primitives::input::pointer::PointerEvent;

    /// A frame with no row at all.
    #[derive(Debug)]
    pub(crate) struct NoOne;

    impl Listens for NoOne {
        fn hears_press(&self, _: KeyPress, _: &Input) -> bool {
            false
        }

        fn names_press(&self, _: KeyPress) -> bool {
            false
        }

        fn hears_release(&self, _: Key) -> bool {
            false
        }

        fn hears_pointer(&self, _: PointerEvent) -> bool {
            false
        }
    }
}
