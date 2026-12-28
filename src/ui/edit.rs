//! [`Edit`]: what a widget over a value hands the app.

/// What a widget over a value of type `T` did to it. The widget shows the value the app gives it,
/// but for a gesture, whose value it shows until the gesture ends: an app takes
/// [`Changed`](Self::Changed) to follow each step, and [`Committed`](Self::Committed) as one
/// undoable edit.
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
    /// Hand over `value` as a change and its commit at once: a pick, a key's step.
    pub(crate) fn step(value: T, edits: &mut Vec<Self>) {
        edits.push(Self::Changed(value.clone()));
        edits.push(Self::Committed(value));
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::host::harness::Harness;
    use crate::host::harness::test_internals::Moves;
    use crate::host::harness::test_internals::ShowState;
    use crate::ui::edit::Edit;

    /// The edits one frame gave.
    #[derive(Clone, Debug, PartialEq)]
    pub(crate) struct Given<T>(pub(crate) Vec<Edit<T>>);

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

    /// The value of an app that takes one only once it is final, as an undo-aware one does.
    struct Deferred<'v, T>(&'v mut T);

    impl<T: Clone> Moves<Deferred<'_, T>> for Edit<T> {
        fn apply(&self, kept: &mut Deferred<'_, T>) {
            if let Self::Committed(value) = self {
                kept.0.clone_from(value);
            }
        }
    }

    impl<T: Clone + 'static> Harness<Edit<T>> {
        /// A frame of an app that takes each change of `value`.
        pub(crate) fn frame_live(
            &mut self,
            value: &mut T,
            record: impl ShowState<T, Edit<T>>,
        ) -> Given<T> {
            Given(self.frame_over(value, record))
        }

        /// A frame of an app that takes the commits of `value` alone.
        pub(crate) fn frame_deferred(
            &mut self,
            value: &mut T,
            mut record: impl ShowState<T, Edit<T>>,
        ) -> Given<T> {
            Given(self.frame_over(&mut Deferred(value), |ui, value| record(ui, &*value.0)))
        }
    }
}
