//! [`FirstLight`]: the app, its window and what stands in it.

use std::time::Duration;
use std::vec;

use palantir::{
    App, Assets, Block, Chrome, ColorScheme, Commands, Configure, Fit, Frame, Gradient,
    ImageHandle, ImagePaint, Justify, Material, Paint, Panel, Preference, Shape, Shortcut,
    SizeSpec, Window, WindowSettings, WindowToken,
};

use crate::action::{Action, Ui};
use crate::bar;
use crate::develop::Develop;
use crate::look::{self, NIGHT};
use crate::night::{self, Gathered, Night};
use crate::pictures::{Picture, Pictures, Subject};
use crate::process::Board;
use crate::settings::{self, Settings, Sheet};
use crate::timeline::{self, Strip};
use crate::tonight;
use crate::view::View;

pub(crate) const WINDOW: WindowToken = WindowToken(0);

/// The app: each part's state. A record reads it, and [`Action`]s change it.
#[derive(Debug)]
pub struct FirstLight {
    assets: Assets,
    /// What the window's record says of it: the app's own dark look, and the size a person sets.
    window: WindowSettings,
    view: View,
    settings: Settings,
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
        window.preferences.scheme = Preference::Fixed(ColorScheme::Dark);
        *window.theme_mut(ColorScheme::Dark) = assets
            .load_theme(look::theme())
            .expect("a theme built from parts names no press effect");
        Self {
            assets,
            window,
            view,
            settings: Settings::default(),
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
            Action::Settings(settings) => self.set(settings, None),
            Action::ResetSettings => self.set(Settings::default(), Some(self.settings)),
            Action::UndoReset => {
                if let Some(before) = self.sheet.and_then(|sheet| sheet.undo) {
                    self.set(before, None);
                }
            }
            Action::Night(action) => self.night.update(action, now),
            Action::Process(action) => self.board.update(action, commands),
            Action::Develop(action) => self.develop.update(action),
        }
    }

    /// Take `settings`, and on an open sheet offer `undo` for them.
    const fn set(&mut self, settings: Settings, undo: Option<Settings>) {
        self.settings = settings;
        self.window.user_scale = settings.scale;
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
            .size(SizeSpec::FILL)
            .chrome(Chrome::new(Gradient::vertical(shade)))
            .show(ui);
        if is_develop {
            self.develop.handle(ui);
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
        settings::scale_keys(ui, self.settings);
        Panel::zstack().size(SizeSpec::FILL).show(ui, |ui| {
            self.backdrop(ui);
            Panel::vstack()
                .size(SizeSpec::FILL)
                .padding(20.0)
                .gap(16.0)
                .show(ui, |ui| {
                    bar::show(ui, self.view, self.sheet.is_some());
                    Panel::zstack()
                        .id_salt("body")
                        .size(SizeSpec::FILL)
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

    /// The view, and what stands at its right end: the settings while they are open, else its own.
    fn body(&self, ui: &mut Ui) {
        if self.view == View::Process {
            self.board.show(ui, &self.pictures, self.gathered());
        }
        Panel::hstack()
            .id_salt(self.view)
            .size(SizeSpec::FILL)
            .justify(Justify::SpaceBetween)
            .show(ui, |ui| {
                let at = self.night.at();
                Panel::vstack().show(ui, |ui| {
                    if self.view == View::Tonight {
                        tonight::title(ui, at, &self.settings);
                    }
                });
                match (self.sheet, self.view) {
                    (Some(sheet), _) => settings::show(ui, self.settings, sheet),
                    (None, View::Tonight) => tonight::cards(ui, at, &self.settings),
                    (None, View::Develop) => self.develop.show(ui, &self.pictures),
                    (None, View::Process) => {}
                }
            });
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
        for action in actions {
            self.act(action, now, commands);
        }
        self.follow(window);
    }

    fn record(&self, frame: Frame<'_, Action>) {
        self.show(frame.begin(self.window.clone()));
    }
}

#[cfg(test)]
mod tests;

/// What the tests of the views read of the app.
#[cfg(test)]
pub(crate) mod test_internals {
    use std::time::Duration;

    use palantir::{AgentWindow, Harness};

    use crate::action::Action;
    use crate::develop::Develop;
    use crate::first_light::FirstLight;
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
