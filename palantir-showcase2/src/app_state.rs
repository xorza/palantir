//! What the whole tour shares, threaded into every page beside the `Ui`.

use palantir::{RgbaF32, WindowToken};

use crate::job::Job;
use crate::look::appearance::Appearance;
use crate::page::Page;

pub const MAIN_WINDOW: WindowToken = WindowToken(0);
/// The windows page's second window, over the same state.
pub(crate) const SECOND_WINDOW: WindowToken = WindowToken(1);

/// The app's state: the host threads `&mut AppState` into the record call beside `&mut Ui`, so
/// any page, and the second window, reads and writes it without a global.
#[derive(Debug)]
pub(crate) struct AppState {
    /// The values the windows page and its second window share.
    pub(crate) counter: i32,
    pub(crate) note: String,
    pub(crate) color: RgbaF32,
    pub(crate) appearance: Appearance,
    /// The background work's job, while one runs or since it finished.
    pub(crate) job: Option<Job>,
    /// Whether the main window asks before it closes, and whether it is asking.
    pub(crate) unsaved: bool,
    pub(crate) asks_to_close: bool,
    /// Whether a sample names the features its parts are made with.
    pub(crate) shows_parts: bool,
    /// The page asked for, until the shell opens it.
    goto: Option<Page>,
}

impl AppState {
    pub(crate) fn new() -> Self {
        Self {
            counter: 0,
            note: String::from("shared between both windows"),
            color: RgbaF32::hex(0x3b82f6),
            appearance: Appearance::new(),
            job: None,
            unsaved: false,
            asks_to_close: false,
            shows_parts: false,
            goto: None,
        }
    }

    /// Ask for `page`; the shell opens it between two pages' records, never under one.
    pub(crate) const fn goto(&mut self, page: Page) {
        self.goto = Some(page);
    }

    /// Whether a page asked for waits to be opened.
    pub(crate) const fn wants_page(&self) -> bool {
        self.goto.is_some()
    }

    pub(crate) const fn take_goto(&mut self) -> Option<Page> {
        self.goto.take()
    }
}
