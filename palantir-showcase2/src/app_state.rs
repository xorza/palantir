//! What the whole tour shares, threaded into every page beside the `Ui`.

use std::time::Duration;

use palantir::{
    Assets, Commands, FocusPolicy, FontFamily, Preference, Reduction, RgbaF32, UiPreferences,
    WindowSettings, WindowToken,
};

use crate::action::Action;
use crate::catalog;
use crate::checks::Checks;
use crate::demo_states::DemoStates;
use crate::demos::arrange::text;
use crate::demos::light::shaders;
use crate::demos::paint::icons::DemoIcons;
use crate::demos::paint::images::Pictures;
use crate::frame_counts::FrameCounts;
use crate::home::{self, Home};
use crate::job::Job;
use crate::look::appearance::Appearance;
use crate::page::Page;
use crate::route::Route;
use crate::samples::Samples;
use crate::shell::appearance_panel::SchemeIcons;

pub const MAIN_WINDOW: WindowToken = WindowToken(0);
/// The windows page's second window, over the same state.
pub(crate) const SECOND_WINDOW: WindowToken = WindowToken(1);

/// The app's state: its record passes `&AppState` beside `&mut Ui`, so any page, and the second
/// window, reads it without a global, and [`Action`]s change it.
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
    pub(crate) home: Home,
    pub(crate) samples: Samples,
    pub(crate) checks: Checks,
    pub(crate) demos: DemoStates,
    /// The update's time, and the frames behind it.
    pub(crate) now: Duration,
    pub(crate) frames: FrameCounts,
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
    pub(crate) route: Route,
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

    pub(crate) fn new(page: Page, mut assets: Assets) -> Self {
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
            home: Home::default(),
            samples: Samples::default(),
            checks: Checks::default(),
            demos: DemoStates::default(),
            now: Duration::ZERO,
            frames: FrameCounts::default(),
            job: None,
            unsaved: false,
            asks_to_close: false,
            shows_parts: false,
            route: Route::new(page),
        }
    }

    /// Do as `action` says.
    pub(crate) fn update(&mut self, action: Action, commands: &mut Commands<Action>) {
        match action {
            Action::Goto(page) => self.goto(page),
            Action::Count => self.home.count(),
            Action::Shell(action) => action.apply(self, commands),
            Action::Windows(action) => action.apply(self, commands),
            Action::Settings(action) => self.samples.settings.update(action),
            Action::Develop(action) => self.samples.develop.update(action, commands),
            Action::Telemetry(action) => self.samples.telemetry.update(action, self.now),
            Action::Patchbay(action) => self.samples.patchbay.update(action, commands),
            Action::Checks(action) => self.checks.update(action),
            Action::Stage(action) => action.apply(self, commands),
        }
    }

    /// Run `change` over a feature page's own state beside the rest.
    pub(crate) fn with_demo<S: Default + 'static, R>(
        &mut self,
        change: impl FnOnce(&mut Self, &mut S) -> R,
    ) -> R {
        let mut state = self.demos.lend::<S>();
        let result = change(self, &mut state);
        self.demos.take_back(state);
        result
    }

    /// Ready the state for a record: a picture a new device does not hold is written again, the
    /// job's steps are taken in, the page readies its own, and the themes follow the look.
    pub(crate) fn prepare(&mut self) {
        self.pictures.refill(&mut self.assets);
        if let Some(job) = &mut self.job {
            job.take();
        }
        (catalog::entry(self.route.page()).prepare)(self);
        self.appearance.apply(&mut self.assets, &mut self.settings);
    }

    /// Open `page`.
    pub(crate) const fn goto(&mut self, page: Page) {
        self.route.goto(page);
        // The focus page picks one of its own.
        self.settings.focus_policy = FocusPolicy::ClearOnMiss;
    }
}
