//! [`Action`], what a row of the tour gives, and the [`Ui`] that names it.

use crate::checks::ChecksAction;
use crate::demos::respond::windows::WindowsAction;
use crate::page::Page;
use crate::samples::develop::DevelopAction;
use crate::samples::patchbay::board::PatchbayAction;
use crate::samples::settings::SettingsAction;
use crate::samples::telemetry::TelemetryAction;
use crate::shell::shell_action::ShellAction;
use crate::stage::stage_action::StageAction;

/// What a person does at the tour, taken ahead of the record: a case for each part of it, which has
/// an enum of its own for more than one.
#[derive(Debug)]
pub enum Action {
    /// Open a page.
    Goto(Page),
    /// A click of Home's counter.
    Count,
    Shell(ShellAction),
    Windows(WindowsAction),
    Settings(SettingsAction),
    Develop(DevelopAction),
    Telemetry(TelemetryAction),
    Patchbay(PatchbayAction),
    Checks(ChecksAction),
    Stage(StageAction),
}

pub(crate) type Ui = palantir::Ui<Action>;
