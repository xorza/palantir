//! Window lifecycle commands a recorder defers to the host.

use std::fmt;
use std::mem;
use std::vec::Drain;

use crate::window::error::OpenWindowError;
use crate::window::window_config::WindowConfig;
use crate::window::window_token::WindowToken;

/// One window opened or closed by [`Commands::open_window`](crate::Commands::open_window) or
/// [`UiCommands::close_window`](crate::UiCommands::close_window), as a `Harness` and an
/// `OffscreenHost`, with one window each, list it.
#[derive(Clone, Debug, PartialEq)]
pub enum WindowCommand {
    /// Open the window `token`.
    Open {
        /// The window.
        token: WindowToken,
        /// What it opens as.
        config: WindowConfig,
    },
    /// Close the window.
    Close(WindowToken),
}

pub const fn token(command: &WindowCommand) -> WindowToken {
    match command {
        WindowCommand::Open { token, .. } | WindowCommand::Close(token) => *token,
    }
}

/// The action that what a command brings back becomes.
pub type Answer<T, A> = Box<dyn FnOnce(T) -> A>;

/// A window to open, and the action its outcome becomes.
pub struct OpenAsk<A> {
    /// The window that asked.
    pub from: WindowToken,
    pub token: WindowToken,
    pub config: Box<WindowConfig>,
    pub map: Answer<Result<(), OpenWindowError>, A>,
}

impl<A> fmt::Debug for OpenAsk<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenAsk")
            .field("from", &self.from)
            .field("token", &self.token)
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

/// One step a host takes with its windows.
pub enum WindowOp<A> {
    Open(OpenAsk<A>),
    /// An open that a later close took back: it only answers.
    Withdrawn(OpenAsk<A>),
    Close(WindowToken),
}

impl<A> fmt::Debug for WindowOp<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(ask) => f.debug_tuple("Open").field(ask).finish(),
            Self::Withdrawn(ask) => f.debug_tuple("Withdrawn").field(ask).finish(),
            Self::Close(token) => f.debug_tuple("Close").field(token).finish(),
        }
    }
}

/// Deferred window lifecycle commands transferred from recorders to the host, in the order the
/// host applies them against its live windows. A close withdraws the opens of its token before it,
/// as the windows they would build are not wanted, and an open after a close recreates a live
/// window.
pub struct WindowCommands<A> {
    ops: Vec<WindowOp<A>>,
}

impl<A> Default for WindowCommands<A> {
    fn default() -> Self {
        Self { ops: Vec::new() }
    }
}

impl<A> fmt::Debug for WindowCommands<A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(&self.ops).finish()
    }
}

impl<A> WindowCommands<A> {
    pub(crate) fn open(&mut self, ask: OpenAsk<A>) {
        self.ops.push(WindowOp::Open(ask));
    }

    pub(crate) fn close(&mut self, token: WindowToken) {
        let ops = mem::take(&mut self.ops).into_iter().map(|op| match op {
            WindowOp::Open(ask) if ask.token == token => WindowOp::Withdrawn(ask),
            op => op,
        });
        self.ops = ops.collect();
        if !self.closes(token) {
            self.ops.push(WindowOp::Close(token));
        }
    }

    /// Whether a close of `token` is among the commands.
    pub(crate) fn closes(&self, token: WindowToken) -> bool {
        self.ops
            .iter()
            .any(|op| matches!(op, WindowOp::Close(t) if *t == token))
    }

    /// Whether no window is left of those `open` once these apply.
    pub fn leave_none(&self, open: impl IntoIterator<Item = WindowToken>) -> bool {
        let opens = self.ops.iter().any(|op| matches!(op, WindowOp::Open(_)));
        !opens && open.into_iter().all(|token| self.closes(token))
    }

    /// Whether an open that the window `from` asked for waits for its answer.
    pub fn awaits_answer(&self, from: WindowToken) -> bool {
        self.ops.iter().any(|op| match op {
            WindowOp::Open(ask) | WindowOp::Withdrawn(ask) => ask.from == from,
            WindowOp::Close(_) => false,
        })
    }

    /// Move `source`'s commands behind these, as if each were called again here; `source` keeps
    /// its capacity.
    pub(crate) fn append(&mut self, source: &mut Self) {
        for op in source.drain() {
            match op {
                WindowOp::Close(token) => self.close(token),
                op => self.ops.push(op),
            }
        }
    }

    /// The commands in the order to apply them, leaving the buffer empty with its capacity.
    pub fn drain(&mut self) -> Drain<'_, WindowOp<A>> {
        self.ops.drain(..)
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::window::window_commands::{OpenAsk, WindowCommands, WindowOp};
    use crate::window::window_config::WindowConfig;
    use crate::window::window_token::WindowToken;

    /// A [`WindowOp`] by the window and the title it names, to compare.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum ListedOp {
        Open(u64, String),
        Withdrawn(u64, String),
        Close(u64),
    }

    impl<A> OpenAsk<A> {
        /// An ask of window 0 for `token`, whose outcome becomes an action of `map`.
        pub fn titled(token: u64, title: &str, map: fn() -> A) -> Self
        where
            A: 'static,
        {
            Self {
                from: WindowToken(0),
                token: WindowToken(token),
                config: Box::new(WindowConfig::new(title)),
                map: Box::new(move |_| map()),
            }
        }
    }

    impl<A> WindowCommands<A> {
        pub fn listed(&self) -> Vec<ListedOp> {
            let listed = self.ops.iter().map(|op| match op {
                WindowOp::Open(ask) => ListedOp::Open(ask.token.0, ask.config.title.clone()),
                WindowOp::Withdrawn(ask) => {
                    ListedOp::Withdrawn(ask.token.0, ask.config.title.clone())
                }
                WindowOp::Close(token) => ListedOp::Close(token.0),
            });
            listed.collect()
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::window::window_commands::WindowCommands;

    impl<A> WindowCommands<A> {
        pub(crate) const fn capacity(&self) -> usize {
            self.ops.capacity()
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::window::window_commands::internals::ListedOp;
    use crate::window::window_commands::{OpenAsk, WindowCommands};
    use crate::window::window_token::WindowToken;

    #[derive(Clone, Copy, Debug)]
    enum Call {
        Open(u64, &'static str),
        Close(u64),
    }

    fn record(commands: &mut WindowCommands<()>, calls: &[Call]) {
        for call in calls {
            match *call {
                Call::Open(token, title) => commands.open(OpenAsk::titled(token, title, || ())),
                Call::Close(token) => commands.close(WindowToken(token)),
            }
        }
    }

    /// With windows 7 and 8 open: both must close, and an open keeps the app, of a window that closes
    /// too, unless a close withdraws it.
    #[test]
    fn no_window_is_left_once_each_closes_and_none_opens() {
        use Call::{Close, Open};
        for (calls, none) in [
            (&[][..], false),
            (&[Close(7)], false),
            (&[Close(7), Close(8)], true),
            (&[Close(7), Close(8), Open(9, "new")], false),
            (&[Close(7), Close(8), Open(7, "again")], false),
            (&[Close(7), Open(9, "new"), Close(8), Close(9)], true),
        ] {
            let mut commands = WindowCommands::default();
            record(&mut commands, calls);
            let open = [WindowToken(7), WindowToken(8)];
            assert_eq!(commands.leave_none(open), none, "{calls:?}");
        }
    }

    /// Each open stays, to be answered: a close withdraws those of its token before it, and one
    /// close is enough however often it is asked. A split of each sequence over two recorders
    /// joined by `append` comes to the same commands.
    #[test]
    fn a_close_withdraws_the_opens_before_it() {
        use Call::{Close, Open};
        let opened = |token, title: &str| ListedOp::Open(token, title.to_owned());
        let withdrawn = |token, title: &str| ListedOp::Withdrawn(token, title.to_owned());
        for (label, calls, want) in [
            ("open", &[Open(7, "a")][..], &[opened(7, "a")][..]),
            (
                "each open is answered",
                &[Open(7, "a"), Open(7, "b")],
                &[opened(7, "a"), opened(7, "b")],
            ),
            (
                "one close per token",
                &[Close(7), Close(7)],
                &[ListedOp::Close(7)],
            ),
            (
                "a close withdraws the opens",
                &[Open(7, "a"), Open(7, "b"), Close(7)],
                &[withdrawn(7, "a"), withdrawn(7, "b"), ListedOp::Close(7)],
            ),
            (
                "an open after a close recreates",
                &[Close(7), Open(7, "a")],
                &[ListedOp::Close(7), opened(7, "a")],
            ),
            (
                "a close after the recreate keeps one close",
                &[Close(7), Open(7, "a"), Close(7)],
                &[ListedOp::Close(7), withdrawn(7, "a")],
            ),
            (
                "an open stays withdrawn",
                &[Open(7, "a"), Close(7), Open(7, "b")],
                &[withdrawn(7, "a"), ListedOp::Close(7), opened(7, "b")],
            ),
            (
                "tokens keep their own order",
                &[Open(7, "a"), Close(8), Open(9, "c"), Close(7)],
                &[
                    withdrawn(7, "a"),
                    ListedOp::Close(8),
                    opened(9, "c"),
                    ListedOp::Close(7),
                ],
            ),
        ] {
            let mut once = WindowCommands::default();
            record(&mut once, calls);
            assert_eq!(once.listed(), want, "{label}");
            let asked = want.iter().any(|op| !matches!(op, ListedOp::Close(_)));
            assert_eq!(once.awaits_answer(WindowToken(0)), asked, "{label}");
            assert!(!once.awaits_answer(WindowToken(7)), "{label}: 7 asks none");

            for split in 0..=calls.len() {
                let mut host = WindowCommands::default();
                let mut recorder = WindowCommands::default();
                record(&mut host, &calls[..split]);
                record(&mut recorder, &calls[split..]);
                let capacity = recorder.capacity();
                host.append(&mut recorder);
                assert_eq!(host.listed(), want, "{label}: split at {split}");
                assert_eq!(recorder.listed(), [], "{label}: split at {split}, moved");
                assert_eq!(
                    recorder.capacity(),
                    capacity,
                    "{label}: the recorder keeps its buffer"
                );
            }
        }
    }
}
