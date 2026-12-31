//! [`Action`], what a person does, and the [`Ui`] that names it.

use crate::develop::DevelopAction;
use crate::night::NightAction;
use crate::process::board::ProcessAction;
use crate::settings::Settings;
use crate::view::View;

/// What a person does at the app, taken ahead of the record: a case for each part of it, which has
/// an enum of its own for more than one.
#[derive(Clone, Copy, Debug)]
pub enum Action {
    Show(View),
    /// Close the window, by its title bar or by a key.
    Close,
    /// Open the settings, or close them.
    ToggleSheet,
    Settings(Settings),
    ResetSettings,
    UndoReset,
    Night(NightAction),
    Process(ProcessAction),
    Develop(DevelopAction),
}

pub(crate) type Ui = palantir::Ui<Action>;
