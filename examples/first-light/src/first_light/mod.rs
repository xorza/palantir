//! [`FirstLight`]: the app, its window and what stands in it.

use std::time::Duration;
use std::vec;

use palantir::{
    App, Assets, Button, Commands, Configure, Frame, ImageHandle, Panel, Shortcut, SizeSpec,
    Window, WindowSettings, WindowToken,
};

use crate::action::{Action, Ui};
use crate::bar;
use crate::develop::{self, Develop};
use crate::dialog::Dialog;
use crate::look::appearance::Appearance;
use crate::look::look_action::{LookAction, Rescale};
use crate::look::{Look, M};
use crate::night::{self, Gathered, Night};
use crate::pictures::{Picture, Pictures, Subject};
use crate::process;
use crate::process::board::Board;
use crate::settings::look_card::LookCard;
use crate::settings::{self, Settings};
use crate::tonight;
use crate::view::View;

pub(crate) const WINDOW: WindowToken = WindowToken(0);

/// The app: each part's state. A record reads it, and [`Action`]s change it.
#[derive(Debug)]
pub struct FirstLight {
    assets: Assets,
    /// What the window's record says of it. Motion, transparency and power follow the system.
    window: WindowSettings,
    appearance: Appearance,
    view: View,
    settings: Settings,
    night: Night,
    board: Board,
    develop: Develop,
    pictures: Pictures,
    /// The question before a close over unsaved settings is up.
    asks_to_close: bool,
}

impl FirstLight {
    pub fn open(view: View, assets: Assets) -> Self {
        Self {
            assets,
            window: WindowSettings::default(),
            appearance: Appearance::new(),
            view,
            settings: Settings::default(),
            night: Night::default(),
            board: Board::default(),
            develop: Develop::default(),
            pictures: Pictures::default(),
            asks_to_close: false,
        }
    }

    fn act(&mut self, action: Action, now: Duration, commands: &mut Commands<Action>) {
        match action {
            Action::Show(view) => self.view = view,
            Action::Close if self.settings.is_unsaved() => self.asks_to_close = true,
            Action::Close | Action::CloseAnyway => commands.close_window(WINDOW),
            Action::CloseQuestion => self.asks_to_close = false,
            Action::Look(action) => match action {
                LookAction::SetScheme(scheme) => self.window.preferences.scheme = scheme,
                LookAction::SetSeed(seed) => self.appearance.set_seed(seed),
                LookAction::Rescale(rescale) => {
                    self.window.user_scale = rescale.of(self.window.user_scale);
                }
            },
            Action::Night(action) => self.night.update(action, now),
            Action::Process(action) => self.board.update(action, commands),
            Action::Develop(action) => self.develop.update(action, commands),
            Action::Settings(action) => self.settings.update(action),
        }
    }

    /// Bring each part up to the ones it follows, in the order they stand: the clock runs whatever
    /// shows, and a view that shows a picture asks for the night's.
    fn follow(&mut self, window: &Window) {
        self.night.advance(window.now());
        let graph = &self.board.graph;
        self.pictures.follow(&mut self.assets, graph);
        if self.view != View::Settings {
            let gathered = self.gathered();
            let recipe = self.develop.recipe();
            self.pictures
                .ask(graph, gathered, recipe, || window.waker());
        }
        self.appearance.apply(&mut self.assets, &mut self.window);
    }

    /// The light of the night so far.
    fn gathered(&self) -> Gathered {
        night::gathered(self.settings.saved(), self.night.at())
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
        Rescale::on_keys(ui);
        Panel::vstack().size(SizeSpec::FILL).show(ui, |ui| {
            bar::show(ui, self.view, &self.night);
            // Keyed by the view, so what one keeps does not carry over to another.
            Panel::vstack()
                .id_salt(self.view)
                .size(SizeSpec::FILL)
                .padding(M.space.xl)
                .gap(M.space.lg)
                .show(ui, |ui| match self.view {
                    View::Tonight => {
                        tonight::show(ui, &self.night, self.settings.saved(), self.picture());
                    }
                    View::Process => {
                        process::show(ui, &self.board, &self.pictures, self.gathered());
                    }
                    View::Develop => {
                        let out = self.board.graph.out().step.id;
                        develop::show(ui, &self.develop, &self.pictures, out);
                    }
                    View::Settings => {
                        let look = LookCard {
                            appearance: &self.appearance,
                            window: &self.window,
                        };
                        settings::show(ui, &self.settings, look);
                    }
                });
        });
        if self.asks_to_close {
            let look = ui.theme_part::<Look>();
            let dialog = Dialog {
                title: "Close with settings unsaved?",
                body: "What you changed since the last save is lost.",
            };
            let shown = dialog.show(ui, |ui| {
                Button::new().label("Cancel").show(ui).closes_overlay(ui);
                Button::new()
                    .label("Close")
                    .style(&look.accent_button)
                    .show(ui)
                    .on_click(ui, |_| Action::CloseAnyway)
                    .closes_overlay(ui);
            });
            shown.response.on_close(ui, |_| Action::CloseQuestion);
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
    use crate::process::board::Board;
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
