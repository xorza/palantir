//! [`View`]: what the window shows under its bar.

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum View {
    Tonight,
    Process,
    Develop,
}

impl View {
    /// In the order of the work.
    pub const ALL: [Self; 3] = [Self::Tonight, Self::Process, Self::Develop];

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Tonight => "Tonight",
            Self::Process => "Process",
            Self::Develop => "Develop",
        }
    }
}
