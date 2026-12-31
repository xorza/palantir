//! [`View`]: what the window shows under its bar.

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum View {
    Tonight,
    Process,
    Develop,
    Settings,
}

impl View {
    pub const ALL: [Self; 4] = [Self::Tonight, Self::Process, Self::Develop, Self::Settings];
    /// The views of the work, in its order, which the bar has as tabs.
    pub(crate) const TABS: [Self; 3] = [Self::Tonight, Self::Process, Self::Develop];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Tonight => "Tonight",
            Self::Process => "Process",
            Self::Develop => "Develop",
            Self::Settings => "Settings",
        }
    }
}
