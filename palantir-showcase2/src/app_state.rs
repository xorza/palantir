//! What the whole tour shares, threaded into every page beside the `Ui`.

use palantir::{
    Assets, FontFamily, Preference, Reduction, RgbaF32, UiPreferences, WindowSettings, WindowToken,
};

use crate::demos::arrange::text;
use crate::demos::light::shaders;
use crate::demos::paint::icons::DemoIcons;
use crate::demos::paint::images::Pictures;
use crate::home;
use crate::job::Job;
use crate::look::appearance::Appearance;
use crate::page::Page;
use crate::page_states::PageStates;
use crate::shell::appearance_panel::SchemeIcons;

pub const MAIN_WINDOW: WindowToken = WindowToken(0);
/// The windows page's second window, over the same state.
pub(crate) const SECOND_WINDOW: WindowToken = WindowToken(1);

/// The app's state: the host threads `&mut AppState` into the record call beside `&mut Ui`, so
/// any page, and the second window, reads and writes it without a global.
#[derive(Debug)]
pub(crate) struct AppState {
    pub(crate) assets: Assets,
    /// What each window's record says of it.
    pub(crate) settings: WindowSettings,
    /// The values the windows page and its second window share.
    pub(crate) counter: i32,
    pub(crate) note: String,
    pub(crate) color: RgbaF32,
    pub(crate) appearance: Appearance,
    pub(crate) pages: PageStates,
    /// The background work's job, while one runs or since it finished.
    pub(crate) job: Option<Job>,
    /// Whether the main window asks before it closes, and whether it is asking.
    pub(crate) unsaved: bool,
    pub(crate) asks_to_close: bool,
    /// Whether a sample names the features its parts are made with.
    pub(crate) shows_parts: bool,
    pub(crate) scheme_icons: SchemeIcons,
    pub(crate) demo_icons: DemoIcons,
    pub(crate) pictures: Pictures,
    pub(crate) hebrew: FontFamily,
    /// The page asked for, until the shell opens it.
    goto: Option<Page>,
}

impl AppState {
    /// The picks the tour opens with: full motion, transparency and power, so each page shows its
    /// effects whole; the scheme and frame rate follow the system.
    pub(crate) const PREFERENCES: UiPreferences = UiPreferences {
        scheme: Preference::System,
        motion: Preference::Fixed(Reduction::Unreduced),
        transparency: Preference::Fixed(Reduction::Unreduced),
        power: Preference::Fixed(Reduction::Unreduced),
        frame_rate: Preference::System,
    };

    pub(crate) fn new(mut assets: Assets) -> Self {
        home::load(&mut assets);
        shaders::load(&mut assets);
        Self {
            scheme_icons: SchemeIcons::load(&mut assets),
            demo_icons: DemoIcons::load(&mut assets),
            pictures: Pictures::load(&mut assets),
            hebrew: text::load_hebrew(&mut assets),
            assets,
            settings: WindowSettings {
                preferences: Self::PREFERENCES,
                ..WindowSettings::default()
            },
            counter: 0,
            note: String::from("shared between both windows"),
            color: RgbaF32::hex(0x3b82f6),
            appearance: Appearance::new(),
            pages: PageStates::default(),
            job: None,
            unsaved: false,
            asks_to_close: false,
            shows_parts: false,
            goto: None,
        }
    }

    /// Run `body` over a page's own state beside the rest, as a page that still changes both as it
    /// records needs.
    pub(crate) fn with_page<S: Default + 'static, R>(
        &mut self,
        body: impl FnOnce(&mut Self, &mut S) -> R,
    ) -> R {
        let mut state = self.pages.lend::<S>();
        let result = body(self, &mut state);
        self.pages.take_back(state);
        result
    }

    /// Ready the state for a record: the themes stand for the look's edits, and a picture a new
    /// device does not hold is written again.
    pub(crate) fn refresh(&mut self) {
        self.appearance.apply(&mut self.assets, &mut self.settings);
        self.pictures.refill(&mut self.assets);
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
