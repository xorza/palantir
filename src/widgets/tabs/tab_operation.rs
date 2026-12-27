//! [`TabOperation`]: what a tab strip hands the app.

use crate::primitives::input::interaction::response::Response;
use crate::primitives::math::domain;
use crate::ui::Ui;
use crate::ui::routes::WidgetEdge;
use crate::ui::row_maps::{RowInput, RowMap};
use crate::widgets::tabs::reindex;
use crate::widgets::tabs::tab_move::TabMove;

/// What a person did to the tabs of a [`TabStrip`](crate::TabStrip) or a
/// [`TabbedView`](crate::TabbedView), each named by its slot in the strip they saw. The app owns
/// the tabs and which one shows, and [carries it out](Self::apply).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabOperation {
    /// Show this tab: a click of its chip, a key's move to it, a pick of it in the overflow menu.
    Activate(usize),
    /// Close this tab, whose close button was clicked. That click activates nothing.
    Close(usize),
    /// A chip was dragged to another slot.
    Move(TabMove),
}

impl TabOperation {
    /// Carry it out on `tabs`, those the strip shows, and on `selected`, the slot of the one that
    /// shows. A close or a move of another tab keeps the one showing; a close of that one shows the
    /// tab that takes its slot, else the one before it. A `selected` past the end counts as the
    /// last, as the strip shows it.
    ///
    /// # Panics
    ///
    /// Where it names a slot `tabs` does not have.
    #[track_caller]
    pub fn apply<T>(self, selected: &mut usize, tabs: &mut Vec<T>) {
        let shown = domain::idx(*selected, tabs.len()).unwrap_or(0);
        *selected = match self {
            Self::Activate(idx) => {
                assert!(idx < tabs.len(), "an operation names a tab of its strip");
                idx
            }
            Self::Close(idx) => {
                let shows = reindex::after_removal(shown, idx, tabs.len());
                tabs.remove(idx);
                shows
            }
            Self::Move(moved) => {
                moved.apply(tabs);
                reindex::after_move(shown, moved.from, moved.to)
            }
        };
    }
}

/// [`Response::on_activate`]'s closure.
struct ByActivation<F>(F);

impl<A, F: Fn(usize) -> A + 'static> RowMap<A> for ByActivation<F> {
    fn map(&self, input: RowInput<'_>) -> Option<A> {
        let RowInput::Event(made) = input else {
            unreachable!("a row runs for the edge it was made for");
        };
        match made.event.downcast_ref()? {
            TabOperation::Activate(idx) => Some((self.0)(*idx)),
            TabOperation::Close(_) | TabOperation::Move(_) => None,
        }
    }
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "the call makes the row, whatever becomes of the response"
)]
impl Response<TabOperation> {
    /// A tab was picked, closed or moved.
    pub fn on_operation<A: 'static>(
        self,
        ui: &mut Ui<A>,
        map: impl Fn(TabOperation) -> A + 'static,
    ) -> Self {
        self.on_event(ui, move |&operation| map(operation))
    }

    /// A tab was picked, by its slot: all a strip of fixed tabs gives.
    pub fn on_activate<A: 'static>(
        self,
        ui: &mut Ui<A>,
        map: impl Fn(usize) -> A + 'static,
    ) -> Self {
        self.row(ui, WidgetEdge::Event, ByActivation(map))
    }
}

#[cfg(test)]
mod tests {
    use crate::widgets::tabs::tab_move::TabMove;
    use crate::widgets::tabs::tab_operation::TabOperation;

    /// The tab showing stays the one showing through a close or a move of another; its own close
    /// shows the tab that takes its slot, else the one before it, and a selection past the end
    /// counts as the last tab.
    #[test]
    fn an_operation_keeps_the_tab_that_shows() {
        let moved = |from, to| TabOperation::Move(TabMove { from, to });
        for (operation, selected, tabs, shows) in [
            (TabOperation::Activate(2), 0, "abcd", 2),
            (TabOperation::Close(0), 2, "bcd", 1),
            (TabOperation::Close(3), 2, "abc", 2),
            (TabOperation::Close(2), 2, "abd", 2),
            (TabOperation::Close(3), 3, "abc", 2),
            (TabOperation::Close(3), 9, "abc", 2),
            (moved(2, 0), 2, "cabd", 0),
            (moved(0, 4), 2, "bcda", 1),
            (moved(0, 4), 9, "bcda", 2),
        ] {
            let mut selection = selected;
            let mut left: Vec<char> = "abcd".chars().collect();
            operation.apply(&mut selection, &mut left);
            let label = format!("{operation:?} with {selected}");
            assert_eq!(left.iter().collect::<String>(), tabs, "{label}");
            assert_eq!(selection, shows, "{label}");
        }
        let (mut selection, mut left) = (0, vec!['a']);
        TabOperation::Close(0).apply(&mut selection, &mut left);
        assert_eq!((selection, left.len()), (0, 0), "the last one");
    }
}
