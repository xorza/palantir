//! [`Given`]: the edits a frame of a test's app gave, and the app that takes them.

use crate::tests_kit::harness_kit::{HarnessKit as _, Moves};
use crate::tests_kit::taking::Shows;
use crate::widgets::edit::Edit;
use palantir_host::Harness;

/// The edits one frame gave.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Given<T>(pub(crate) Vec<Edit<T>>);

impl<T: Clone + 'static> Given<T> {
    /// A frame of an app that takes each change of `value`.
    pub(crate) fn live(
        h: &mut Harness<Edit<T>>,
        value: &mut T,
        record: impl Shows<T, Edit<T>>,
    ) -> Self {
        Self(h.frame_moving(value, record))
    }

    /// A frame of an app that takes the commits of `value` alone.
    pub(crate) fn deferred(
        h: &mut Harness<Edit<T>>,
        value: &mut T,
        mut record: impl Shows<T, Edit<T>>,
    ) -> Self {
        Self(h.frame_moving(&mut Deferred(value), |ui, value| record(ui, &*value.0)))
    }
}

impl<T> Given<T> {
    pub(crate) fn changed(&self) -> bool {
        self.0.iter().any(|edit| matches!(edit, Edit::Changed(_)))
    }

    pub(crate) fn commits(&self) -> usize {
        let commits = self.0.iter();
        commits
            .filter(|edit| matches!(edit, Edit::Committed(_)))
            .count()
    }

    pub(crate) fn committed(&self) -> bool {
        self.commits() > 0
    }

    /// Assert both signals, one assert each, so a failure names the one that broke.
    #[track_caller]
    pub(crate) fn assert_signals(&self, changed: bool, committed: bool, label: &str) {
        assert_eq!(self.changed(), changed, "{label}: changed");
        assert_eq!(self.commits(), usize::from(committed), "{label}: commits");
    }
}

impl<T: Clone> Moves<T> for Edit<T> {
    fn apply(&self, state: &mut T) {
        let (Self::Changed(value) | Self::Committed(value)) = self;
        state.clone_from(value);
    }
}

/// The value of an app that takes one only once it is final, as an undo-aware one does.
struct Deferred<'v, T>(&'v mut T);

impl<T: Clone> Moves<Deferred<'_, T>> for Edit<T> {
    fn apply(&self, kept: &mut Deferred<'_, T>) {
        if let Self::Committed(value) = self {
            kept.0.clone_from(value);
        }
    }
}
