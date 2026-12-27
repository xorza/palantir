//! What the whole tour shares, threaded into every page beside the `Ui`.

use palantir::{Assets, Preference, Reduction, RgbaF32, UiPreferences, WindowSettings};
use std::time::Duration;

use crate::appearance::Appearance;
use crate::job::Job;
use crate::page_states::PageStates;
use crate::pages::effects;
use crate::pages::icons::Icons;
use crate::pages::images::Sources;
use crate::pages::motion::TurnSources;
use crate::route::Route;
use crate::scaffold::rail::SchemeIcons;

/// The app's state: the host threads `&mut AppState` into the record call beside `&mut Ui`, so
/// any page, and the inspector window, reads and writes it without a global.
#[derive(Debug)]
pub(crate) struct AppState {
    pub(crate) assets: Assets,
    pub(crate) route: Route,
    /// What each window's record says of it.
    pub(crate) settings: WindowSettings,
    /// The values the windows page and the inspector share.
    pub(crate) counter: i32,
    pub(crate) note: String,
    pub(crate) color: RgbaF32,
    pub(crate) appearance: Appearance,
    pub(crate) pages: PageStates,
    /// The window's time as its actions come, for those that start something.
    pub(crate) now: Duration,
    /// The windows page's background job, while one runs or since it finished.
    pub(crate) job: Option<Job>,
    pub(crate) scheme_icons: SchemeIcons,
    pub(crate) icons: Icons,
    pub(crate) images: Sources,
    pub(crate) turn: TurnSources,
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

    pub(crate) fn new(page: usize, mut assets: Assets) -> Self {
        effects::load(&mut assets);
        Self {
            scheme_icons: SchemeIcons::load(&mut assets),
            icons: Icons::load(&mut assets),
            images: Sources::load(&mut assets),
            turn: TurnSources::load(&mut assets),
            assets,
            route: Route::new(page),
            settings: WindowSettings {
                preferences: Self::PREFERENCES,
                ..WindowSettings::default()
            },
            counter: 0,
            note: String::from("shared between both windows"),
            color: RgbaF32::hex(0x3b82f6),
            appearance: Appearance::new(),
            pages: PageStates::default(),
            now: Duration::ZERO,
            job: None,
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

    /// Ready the state for a record: the themes stand for the look's edits, and an image a new
    /// device does not hold is written again.
    pub(crate) fn refresh(&mut self) {
        self.appearance.apply(&mut self.assets, &mut self.settings);
        self.images.refill(&mut self.assets);
        self.turn.refill(&mut self.assets);
    }
}
