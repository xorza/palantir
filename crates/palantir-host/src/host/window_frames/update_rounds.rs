//! [`UpdateRounds`]: the app's half of what a frame does ahead of its record: its `update` over the
//! actions, and what that asks for.

use std::fmt;
use std::mem;

use crate::host::window_frames::screenshot_lane::ScreenshotLane;
use palantir_core::parts::{
    Answer, Ask, Command, Dispatcher, OpenAsk, ScreenshotId, WindowParts, commands, tracy,
};
use palantir_core::{App, Commands, Screenshot, ScreenshotError, Window};

/// How many times a frame runs [`App::update`], each past the first over what the commands of the one
/// before brought back. What the last leaves takes the next frame. As Masonry runs its passes again
/// to a static limit
/// ([pass system](https://github.com/linebender/xilem/blob/main/masonry_core/src/doc/pass_system.md)).
pub const MAX_ROUNDS: usize = 8;

/// What [`UpdateRounds::run`] left of the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Updated {
    /// The app asked to leave the window as it shows, and nothing else moved it.
    pub(super) skips: bool,
    /// The app answered its own actions past [`MAX_ROUNDS`].
    pub(super) actions_left: bool,
}

/// Runs [`App::update`] over the actions the edges gave, and carries out what it asks for, again
/// while that gives more.
pub(super) struct UpdateRounds<A> {
    /// The screenshots asked for by command, at most as many as a window owes.
    shots: Vec<Shot<A>>,
    /// What the app's `update` asks for, empty between frames.
    commands: Commands<A>,
}

/// A screenshot a command asked for, and the action its answer is.
struct Shot<A> {
    id: ScreenshotId,
    map: Answer<Result<Screenshot, ScreenshotError>, A>,
}

impl<A> Default for UpdateRounds<A> {
    fn default() -> Self {
        Self {
            shots: Vec::new(),
            commands: Commands::default(),
        }
    }
}

impl<A> fmt::Debug for UpdateRounds<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UpdateRounds")
            .field("shots", &self.shots.len())
            .field("commands", &self.commands)
            .finish()
    }
}

impl<A: 'static> UpdateRounds<A> {
    /// Have `dispatcher` hand out the frame's edges, and give `app` the actions they come to.
    pub(super) fn run<T: App<Action = A>>(
        &mut self,
        app: &mut T,
        window: &mut Window,
        dispatcher: &mut Dispatcher<A>,
        lane: &mut ScreenshotLane,
    ) -> Updated {
        tracy::zone!("UpdateRounds::run");
        self.land_screenshot(&mut dispatcher.actions, lane);
        dispatcher.dispatch(window);
        let mut skips = true;
        for _ in 0..MAX_ROUNDS {
            // Out for the call, as the drain borrows it; back for its buffer.
            let mut list = mem::take(&mut dispatcher.actions);
            #[expect(
                clippy::iter_with_drain,
                reason = "the buffer goes back, so a warm frame allocates none"
            )]
            app.update(window, list.drain(..), &mut self.commands);
            dispatcher.actions = list;
            skips &= commands::take_skip(&mut self.commands);
            skips &= !self.carry_out(window, dispatcher, lane);
            if dispatcher.actions.is_empty() {
                break;
            }
        }
        let actions_left = !dispatcher.actions.is_empty();
        Updated {
            skips: skips
                && !actions_left
                && !dispatcher.handled
                && WindowParts::of(window).input.is_still(),
            actions_left,
        }
    }

    /// Carry out what `update` asked for, each command with what it brings about before the next.
    /// Whether there was any.
    fn carry_out(
        &mut self,
        window: &mut Window,
        dispatcher: &mut Dispatcher<A>,
        lane: &mut ScreenshotLane,
    ) -> bool {
        let mut any = false;
        while let Some(command) = commands::next_command(&mut self.commands) {
            any = true;
            match command {
                Command::Ask => {
                    let ask = commands::next_ask(&mut self.commands);
                    self.run_ask(window, dispatcher, lane, ask);
                }
                command => dispatcher.run_command(window, command),
            }
            dispatcher.answer(window);
        }
        any
    }

    fn run_ask(
        &mut self,
        window: &Window,
        dispatcher: &mut Dispatcher<A>,
        lane: &mut ScreenshotLane,
        ask: Ask<A>,
    ) {
        let clipboard = WindowParts::of(window).resources.clipboard();
        let actions = &mut dispatcher.actions;
        match ask {
            Ask::Send(action) => actions.push(action),
            Ask::PasteText(map) => actions.push(map(clipboard.text())),
            Ask::PasteImage(map) => actions.push(map(clipboard.image())),
            Ask::OpenWindow { token, config, map } => dispatcher.outbox.open(OpenAsk {
                from: window.token(),
                token,
                config,
                map,
            }),
            Ask::Screenshot { region, map } => {
                match lane.ask(region, window.display().logical_rect()) {
                    Ok(id) => {
                        // What the host dropped unpainted lands no more.
                        self.shots.retain(|shot| lane.owes(shot.id));
                        self.shots.push(Shot { id, map });
                    }
                    Err(error) => actions.push(map(Err(error))),
                }
            }
        }
    }

    /// Hand over what landed in `lane` for this frame, where a command asked for it.
    fn land_screenshot(&mut self, actions: &mut Vec<A>, lane: &ScreenshotLane) {
        let Some(landed) = lane.landed() else {
            return;
        };
        let id = landed.id();
        for shot in self.shots.extract_if(.., |shot| shot.id == id) {
            actions.push((shot.map)(landed.image().cloned()));
        }
    }
}
