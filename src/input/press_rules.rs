//! [`PressRules`]: what a press goes by.

use std::time::Duration;

use crate::primitives::input::focus_policy::FocusPolicy;

/// What a press goes by, which its window holds. It travels with the event. Refused: a copy in
/// [`Input`](crate::input::Input), which falls behind what it was copied from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PressRules {
    /// How soon a second press on the same target chains a run.
    pub(crate) double_click: Duration,
    pub(crate) focus_policy: FocusPolicy,
}
