//! [`FirstLight`]: what the app holds, what each [`Action`] does to it, and how its window is laid out.

use std::time::Duration;
use std::vec;

use palantir::{
    App, Assets, Block, Chrome, ColorScheme, Commands, Configure, Fit, Frame, Gradient,
    ImageHandle, ImagePaint, Justify, Material, Paint, Panel, Preference, Shape, Shortcut, Sizing,
    UserScale, Window, WindowSettings, WindowToken,
};

use crate::bar;
use crate::develop::{Develop, DevelopAction};
use crate::look::{self, NIGHT};
use crate::night::{self, Gathered, Night, NightAction};
use crate::pictures::{Picture, Pictures, Subject};
use crate::process::{Board, ProcessAction};
use crate::settings::{self, Settings, SettingsEdit, Sheet};
use crate::timeline::{self, Strip};
use crate::tonight;

/// What the app and the parts whose rows give its action record into.
pub(crate) type Ui = palantir::Ui<Action>;

pub(crate) const WINDOW: WindowToken = WindowToken(0);

/// What the window shows under its bar.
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

/// What a person does at the app, taken ahead of the record: a case for each part of it, which has
/// an enum of its own for more than one.
#[derive(Clone, Copy, Debug)]
pub enum Action {
    Show(View),
    /// Close the window, by its title bar or by a key.
    Close,
    /// Open the settings, or close them.
    ToggleSheet,
    Settings(SettingsEdit),
    ResetSettings,
    UndoReset,
    Night(NightAction),
    Process(ProcessAction),
    Develop(DevelopAction),
}

/// The app: each part's state. A record reads it, and [`Action`]s change it.
#[derive(Debug)]
pub struct FirstLight {
    assets: Assets,
    /// What the window's record says of it: the app's own dark look, and the size a person sets.
    window: WindowSettings,
    view: View,
    settings: Settings,
    /// The largest text size the window has room for.
    largest: UserScale,
    /// `None` while it is closed.
    sheet: Option<Sheet>,
    night: Night,
    board: Board,
    develop: Develop,
    pictures: Pictures,
}

impl FirstLight {
    pub fn open(view: View, mut assets: Assets) -> Self {
        let mut window = WindowSettings::default();
        window.preferences.color_scheme = Preference::Fixed(ColorScheme::Dark);
        *window.theme_mut(ColorScheme::Dark) = assets
            .load_theme(look::theme())
            .expect("a theme built from parts names no press effect");
        Self {
            assets,
            window,
            view,
            settings: Settings::default(),
            largest: UserScale::ONE,
            sheet: None,
            night: Night::default(),
            board: Board::default(),
            develop: Develop::default(),
            pictures: Pictures::default(),
        }
    }

    fn act(&mut self, action: Action, now: Duration, commands: &mut Commands<Action>) {
        match action {
            Action::Show(view) => self.view = view,
            Action::Close => commands.close_window(WINDOW),
            Action::ToggleSheet => {
                self.sheet = match self.sheet {
                    Some(_) => None,
                    None => Some(Sheet::default()),
                };
            }
            Action::Settings(edit) => {
                self.settings.update(edit, self.largest);
                self.offer_undo(None);
            }
            Action::ResetSettings => {
                self.offer_undo(Some(self.settings));
                self.settings = Settings::default();
            }
            Action::UndoReset => {
                if let Some(before) = self.sheet.and_then(|sheet| sheet.undo) {
                    self.settings = before;
                    self.offer_undo(None);
                }
            }
            Action::Night(action) => self.night.update(action, now),
            Action::Process(action) => self.board.update(action, commands),
            Action::Develop(action) => self.develop.update(action),
        }
    }

    const fn offer_undo(&mut self, undo: Option<Settings>) {
        if let Some(sheet) = &mut self.sheet {
            sheet.undo = undo;
        }
    }

    /// Bring each part up to the ones it follows, in the order they stand: the clock runs whatever
    /// shows, and every view shows the night's picture.
    fn follow(&mut self, window: &Window) {
        self.night.advance(window.now());
        let graph = &self.board.graph;
        self.pictures.follow(&mut self.assets, graph);
        let gathered = self.gathered();
        let recipe = self.develop.recipe();
        self.pictures
            .ask(graph, gathered, recipe, || window.waker());
    }

    /// The light of the night so far.
    fn gathered(&self) -> Gathered {
        night::gathered(&self.settings, self.night.at())
    }

    /// The picture as the graph makes it, once there is one.
    fn picture(&self) -> Option<ImageHandle> {
        match self
            .pictures
            .of(Subject::Node(self.board.graph.out().step.id))
        {
            Picture::Shown(handle) => Some(handle),
            Picture::Awaited | Picture::Nothing => None,
        }
    }

    /// The picture as large as covers the window, darker where the bar and the strip lie, and only a
    /// light behind the graph.
    fn backdrop(&self, ui: &mut Ui) {
        let Some(picture) = self.picture() else {
            return;
        };
        ui.add_shape(Shape::rect(), ImagePaint::new(picture).fit(Fit::Cover));
        let is_develop = self.view == View::Develop;
        if is_develop && let Picture::Shown(after) = self.pictures.of(Subject::Print) {
            self.develop.after(ui, after);
        }
        let shade = [0.6, 0.0, 0.0, 0.4].map(|strength| NIGHT.with_alpha(strength));
        Block::new()
            .size(Sizing::FILL)
            .chrome(Chrome::new(Gradient::vertical(shade)))
            .show(ui);
        if is_develop {
            ui.map(Action::Develop, |ui| self.develop.handle(ui));
        }
        if self.view == View::Process {
            let veil = Paint::from(NIGHT.with_alpha(0.6)).with_material(Material::blur(14.0));
            ui.add_shape(Shape::rect(), veil);
        }
    }

    /// Whether a thread of the app still works at what its window will show, for a tool or a test
    /// that waits for it.
    pub fn is_busy(&self) -> bool {
        self.pictures.is_busy()
    }

    /// Record the app whole, for a test that draws around it.
    pub fn show(&self, ui: &mut Ui) {
        // palantir drops winit's default macOS menu, and with it the native ⌘Q.
        ui.on_shortcut(Shortcut::ctrl('Q'), |_| Action::Close);
        ui.on_close_request(|()| Action::Close);
        settings::scale_keys(ui);
        Panel::zstack().size(Sizing::FILL).show(ui, |ui| {
            self.backdrop(ui);
            Panel::vstack()
                .size(Sizing::FILL)
                .padding(20.0)
                .gap(16.0)
                .show(ui, |ui| {
                    bar::show(ui, self.view, self.sheet.is_some());
                    Panel::zstack()
                        .size(Sizing::FILL)
                        .show(ui, |ui| self.body(ui));
                    let strip = if self.view == View::Tonight || self.sheet.is_some() {
                        Strip::Tall
                    } else {
                        Strip::Low
                    };
                    timeline::show(ui, &self.night, &self.settings, strip);
                });
        });
    }

    /// The view, and over its right end the settings while they are open, else what is its own there.
    fn body(&self, ui: &mut Ui) {
        if self.view == View::Process {
            ui.map(Action::Process, |ui| {
                self.board.show(ui, &self.pictures, self.gathered());
            });
        }
        let at = self.night.at();
        Panel::hstack()
            .id_salt(self.view)
            .size(Sizing::FILL)
            .justify(Justify::End)
            .show(ui, |ui| {
                if self.view == View::Tonight {
                    tonight::title(ui, at, &self.settings);
                }
                match (self.sheet, self.view) {
                    (None, View::Tonight) => tonight::cards(ui, at, &self.settings),
                    (None, View::Develop) => {
                        ui.map(Action::Develop, |ui| self.develop.show(ui, &self.pictures));
                    }
                    (Some(_), _) | (None, View::Process) => {}
                }
            });
        if let Some(sheet) = self.sheet {
            Panel::hstack()
                .size(Sizing::FILL)
                .justify(Justify::End)
                .show(ui, |ui| {
                    settings::show(ui, &self.settings, self.largest, sheet);
                });
        }
    }
}

impl App for FirstLight {
    type Action = Action;

    fn update(
        &mut self,
        window: &Window,
        actions: vec::Drain<'_, Action>,
        commands: &mut Commands<Action>,
    ) {
        let now = window.now();
        self.largest = settings::largest(window.display().system_logical_size());
        for action in actions {
            self.act(action, now, commands);
        }
        self.window.user_scale = self.settings.fitted(self.largest);
        self.follow(window);
    }

    fn record(&self, frame: Frame<'_, Action>) {
        self.show(frame.begin(self.window.clone()));
    }
}

/// What the tests of the views read of the app.
#[cfg(test)]
pub(crate) mod test_internals {
    use std::time::Duration;

    use palantir::{AgentWindow, Harness};

    use crate::app::{Action, FirstLight};
    use crate::develop::Develop;
    use crate::night::Night;
    use crate::pictures::Pictures;
    use crate::process::Board;
    use crate::settings::Settings;

    impl FirstLight {
        /// Settle the window with every picture in it.
        pub(crate) fn rest(&mut self, h: &mut Harness<Action>) {
            h.frame_app(self);
            h.session(self).settle().unwrap();
            while self.is_busy() {
                assert!(h.wait_for_wake(Duration::from_secs(20)));
                h.session(self).settle().unwrap();
            }
        }

        pub(crate) const fn settings(&self) -> &Settings {
            &self.settings
        }

        pub(crate) const fn is_sheet_open(&self) -> bool {
            self.sheet.is_some()
        }

        pub(crate) const fn night(&self) -> &Night {
            &self.night
        }

        pub(crate) const fn night_mut(&mut self) -> &mut Night {
            &mut self.night
        }

        pub(crate) const fn board_mut(&mut self) -> &mut Board {
            &mut self.board
        }

        pub(crate) const fn board(&self) -> &Board {
            &self.board
        }

        pub(crate) const fn pictures(&self) -> &Pictures {
            &self.pictures
        }

        pub(crate) const fn develop(&self) -> &Develop {
            &self.develop
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use palantir::glam::UVec2;
    use palantir::internals::{HiddenFragments, headless_test_gpu, main_pass_counts};
    use palantir::{
        AgentWindow, Harness, HarnessDepth, Shortcut, TextShaper, UserScale, WindowCommand,
    };

    use crate::app::{Action, FirstLight, View, WINDOW};
    use crate::look::NIGHT;
    use crate::night::NightAction;
    use crate::timeline::{self, SEEK_ID};

    fn opened(view: View) -> (Harness<Action>, FirstLight) {
        let mut h = Harness::builder(UVec2::new(1280, 800))
            .shaper(TextShaper::mono())
            .actions()
            .build();
        let mut app = FirstLight::open(view, h.assets());
        app.rest(&mut h);
        (h, app)
    }

    /// Each name in the bar shows its own view, and the settings open and close over any.
    #[test]
    fn the_bar_shows_each_view() {
        let (mut h, mut app) = opened(View::Develop);
        for view in View::ALL {
            h.click(view.label());
            h.session(&mut app).settle().unwrap();
            assert_eq!(app.view, view);
            for open in [true, false] {
                h.click("Settings");
                h.session(&mut app).settle().unwrap();
                assert_eq!(app.is_sheet_open(), open);
            }
        }
    }

    /// Every view shows the clock: at rest it asks for no frame, playing it asks for each and runs by
    /// the time that passed, and pausing ends that.
    #[test]
    fn a_playing_night_runs_in_every_view() {
        for view in View::ALL {
            let (mut h, mut app) = opened(view);
            assert!(!h.frame_app(&mut app).repaint_requested, "{view:?}");
            h.click(timeline::PLAY_ID);
            h.frame_app(&mut app);
            h.frame_app(&mut app);
            let before = app.night.at();
            h.advance(Duration::from_secs(2));
            assert!(h.frame_app(&mut app).repaint_requested, "{view:?}");
            // Half an hour of the night a second.
            assert!((app.night.at() - before - 1.0).abs() < 0.02, "{view:?}");
            h.click(timeline::PLAY_ID);
            app.rest(&mut h);
            assert!(!h.frame_app(&mut app).repaint_requested, "{view:?}");
        }
    }

    /// The title bar and Ctrl+Q close the window.
    #[test]
    fn the_window_closes() {
        for by_key in [false, true] {
            let (mut h, mut app) = opened(View::Tonight);
            if by_key {
                h.key(Shortcut::ctrl('Q'));
            } else {
                h.request_close();
            }
            h.frame_app(&mut app);
            let close = WindowCommand::Close(WINDOW);
            assert!(h.window_commands().contains(&close), "by a key: {by_key}");
        }
    }

    /// The scale moves by the keys of every view, and Ctrl+0 brings it back.
    #[test]
    fn the_scale_steps_and_resets() {
        let (mut h, mut app) = opened(View::Tonight);
        let up = UserScale::ONE.stepped_up();
        for (key, scale) in [
            ('=', up),
            ('+', up.stepped_up()),
            ('-', up),
            ('0', UserScale::ONE),
            ('-', UserScale::ONE.stepped_down()),
        ] {
            h.key(Shortcut::ctrl(key));
            h.session(&mut app).settle().unwrap();
            assert_eq!(app.settings.scale, scale, "Ctrl+{key}");
            assert_eq!(app.window.user_scale, scale, "Ctrl+{key}");
        }
    }

    /// Every view draws over the picture, and over the bare night while there is none.
    #[test]
    fn every_view_draws_over_the_picture() {
        let gpu = headless_test_gpu();
        let mut h = Harness::builder(UVec2::new(1000, 680))
            .depth(HarnessDepth::gpu(gpu.handles()))
            .actions()
            .build();
        for view in View::ALL {
            let mut app = FirstLight::open(view, h.assets());
            let mut corner = |hour| {
                app.night.update(NightAction::Seek(hour), Duration::ZERO);
                app.rest(&mut h);
                let shot = h.session(&mut app).screenshot(None).unwrap();
                shot.image().texels()[0]
            };
            assert_eq!(corner(0.0), NIGHT.to_srgba8(), "{view:?}");
            assert_ne!(corner(4.5), NIGHT.to_srgba8(), "{view:?}");
        }
    }

    /// Each view's census: draws, pipelines, bind groups, scissors, viewport pushes, vertex buffers and
    /// index buffers.
    #[rustfmt::skip]
    const CENSUS: [(View, [u32; 7]); 3] = [
        //                draws  pipes  groups  scissors  viewports  vertex  index
        (View::Tonight,  [   18,    17,     12,        3,         8,     16,     9]),
        (View::Process,  [   32,    32,     29,        5,        24,     31,     8]),
        (View::Develop,  [   30,    24,     21,        8,        11,     24,    13]),
    ];

    /// The census: the calls each view's main pass records, at the bench window's logical size,
    /// repainted whole by a resize of 2 px, as `docs/research/2026-11-10-draw-calls.md` counts them:
    /// a change to batching moves these. At scale 1, which draws what scale 2 does over a quarter of
    /// the pixels, and as a GPU that draws a large fill whole, so every GPU counts alike.
    #[test]
    fn every_view_records_its_census() {
        let mut gpu = headless_test_gpu().handles();
        gpu.hide_fragments_as(HiddenFragments::Shaded);
        let size = UVec2::new(1280, 720);
        let mut h = Harness::builder(size)
            .depth(HarnessDepth::gpu(gpu))
            .actions()
            .build();
        let census = View::ALL.map(|view| {
            h.resize(size);
            let mut app = FirstLight::open(view, h.assets());
            app.rest(&mut h);
            h.resize(size + UVec2::new(2, 0));
            app.rest(&mut h);
            let counts = main_pass_counts(h.window());
            let calls = [
                counts.draws,
                counts.pipelines,
                counts.groups,
                counts.scissors,
                counts.viewports,
                counts.vertex_buffers,
                counts.index_buffers,
            ];
            (view, calls)
        });
        assert_eq!(census, CENSUS);
    }

    /// Text grows as far as every view still fits the window: the last button of the bar takes its click,
    /// and the strip at the foot ends 20 px over the edge. The room is 660 by 450 at 100%, so 1000 by 680
    /// holds 1.51 of it, 1440 by 900 just 2, a px less only 1.99, and 1980 by 1350 the largest there is.
    #[test]
    fn text_grows_as_far_as_the_window_has_room() {
        for (size, percent) in [
            (UVec2::new(1000, 680), 150),
            (UVec2::new(1440, 899), 175),
            (UVec2::new(1440, 900), 200),
            (UVec2::new(1980, 1350), 300),
        ] {
            for view in View::ALL {
                let mut h = Harness::builder(size)
                    .shaper(TextShaper::mono())
                    .actions()
                    .build();
                let mut app = FirstLight::open(view, h.assets());
                h.session(&mut app).settle().unwrap();
                for _ in UserScale::LADDER {
                    h.key(Shortcut::ctrl('='));
                    h.session(&mut app).settle().unwrap();
                }
                assert_eq!(app.window.user_scale.percent(), percent, "{size}");
                for opens in [true, false] {
                    // The glass has 16 px of room around the strip.
                    let foot = h.layout_rect(SEEK_ID).unwrap().max();
                    let want = size.as_vec2() / app.window.user_scale.get() - 36.0;
                    assert!((foot - want).length() < 1.0, "{view:?} {size} {foot}");
                    h.click("Settings");
                    h.session(&mut app).settle().unwrap();
                    assert_eq!(app.is_sheet_open(), opens, "{view:?} {size}");
                }
            }
        }
    }

    /// The size a person set outlives a window that has no room for it, which shows as much of it as it
    /// can in its first frame; a smaller one is set from what shows.
    #[test]
    fn a_text_size_waits_for_its_room() {
        let (small, large) = (UVec2::new(1000, 680), UVec2::new(1980, 1350));
        let mut h = Harness::builder(large)
            .shaper(TextShaper::mono())
            .actions()
            .build();
        let mut app = FirstLight::open(View::Tonight, h.assets());
        app.settings.scale = UserScale::new(3.0).unwrap();
        for (size, percent) in [(large, 300), (small, 150), (large, 300), (small, 150)] {
            h.resize(size);
            h.frame_app(&mut app);
            let shown = h.shown().display().user_scale();
            assert_eq!(shown.percent(), percent, "{size}");
        }
        h.key(Shortcut::ctrl('='));
        h.session(&mut app).settle().unwrap();
        assert_eq!(app.settings.scale.percent(), 300, "no room for a step up");
        h.key(Shortcut::ctrl('-'));
        h.session(&mut app).settle().unwrap();
        assert_eq!(app.settings.scale.percent(), 125);
    }
}
