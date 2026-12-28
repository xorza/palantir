//! [`Route`], the page the tour shows and what the rail finds it by, and the moves between pages.

use palantir::FocusPolicy;

use crate::app_state::AppState;
use crate::shell::PAGES;

/// Where the tour stands.
#[derive(Debug)]
pub(crate) struct Route {
    /// The open page, an index into [`PAGES`].
    pub(crate) active: usize,
    /// The rail's search: the pages it finds are the ones the rail lists.
    pub(crate) query: String,
    /// The open page was picked from the keyboard, so the rail scrolls its item into view.
    pub(crate) reveal: bool,
}

/// Which way an Alt+arrow steps through the pages.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Back,
    Forward,
}

impl Route {
    pub(crate) const fn new(active: usize) -> Self {
        Self {
            active,
            query: String::new(),
            reveal: true,
        }
    }

    /// The pages the search finds.
    fn found(&self) -> impl DoubleEndedIterator<Item = usize> {
        PAGES
            .iter()
            .enumerate()
            .filter(|(_, page)| page.matches(&self.query))
            .map(|(idx, _)| idx)
    }

    pub(crate) fn first_found(&self) -> Option<usize> {
        self.found().next()
    }

    /// The found page before or after the open one; `None` past either end.
    pub(crate) fn beside(&self, step: Step) -> Option<usize> {
        match step {
            Step::Back => self.found().rev().find(|&idx| idx < self.active),
            Step::Forward => self.found().find(|&idx| idx > self.active),
        }
    }
}

impl AppState {
    pub(crate) const fn open_page(&mut self, idx: usize) {
        self.route.active = idx;
        // The focus page picks one of its own.
        self.settings.focus_policy = FocusPolicy::ClearOnMiss;
    }

    /// Open the page at `idx` from the keyboard, which may not have its item in view.
    pub(crate) const fn go_to_page(&mut self, idx: usize) {
        self.open_page(idx);
        self.route.reveal = true;
    }
}
