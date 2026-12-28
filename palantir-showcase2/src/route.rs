//! [`Route`]: which page the tour shows, and what its rail finds and lists.

use crate::catalog;
use crate::entry::{Group, PageKind};
use crate::page::Page;

#[derive(Debug)]
pub(crate) struct Route {
    /// The open page.
    page: Page,
    /// The search: the pages it finds are the ones the rail lists.
    pub(crate) query: String,
    /// The open page waits to be scrolled into view in the rail.
    pub(crate) reveal: bool,
    /// The groups a person has open, by `Group as usize`; a search lists its finds and leaves it.
    open: [bool; Group::COUNT],
}

impl Route {
    pub(crate) const fn new(page: Page) -> Self {
        let mut route = Self {
            page,
            query: String::new(),
            reveal: false,
            open: [false; Group::COUNT],
        };
        route.goto(page);
        route
    }

    pub(crate) const fn page(&self) -> Page {
        self.page
    }

    /// Show `page`, its group open and its row scrolled into view.
    pub(crate) const fn goto(&mut self, page: Page) {
        self.page = page;
        self.reveal = true;
        if let PageKind::Feature(feature) = catalog::entry(page).kind {
            self.open[feature.group as usize] = true;
        }
    }

    /// Whether the rail lists the pages of `group`; a search lists those it finds in every group.
    pub(crate) const fn is_open(&self, group: Group) -> bool {
        !self.query.is_empty() || self.open[group as usize]
    }

    /// Open or close `group`, unless a search holds every one open.
    pub(crate) const fn toggle(&mut self, group: Group) {
        if self.query.is_empty() {
            self.open[group as usize] ^= true;
        }
    }
}
