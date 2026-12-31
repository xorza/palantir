//! [`Action`], what a row of the app gives, and the [`Ui`] that names it.

use crate::develop::DevelopAction;
use crate::look::look_action::LookAction;
use crate::night::NightAction;
use crate::process::board::ProcessAction;
use crate::settings::SettingsAction;
use crate::view::View;

/// What a person does at the app, taken ahead of the record: a case for each part of it, which has
/// an enum of its own for more than one.
#[derive(Debug)]
pub enum Action {
    Show(View),
    /// Close the window, by its title bar or by a key: over unsaved settings it asks first.
    Close,
    /// Close it, unsaved settings and all.
    CloseAnyway,
    /// The question before a close is gone, answered or not.
    CloseQuestion,
    Look(LookAction),
    Night(NightAction),
    Process(ProcessAction),
    Develop(DevelopAction),
    Settings(SettingsAction),
}

pub(crate) type Ui = palantir::Ui<Action>;
