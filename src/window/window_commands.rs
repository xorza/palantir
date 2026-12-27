//! Window lifecycle commands a recorder defers to the host.

use crate::window::window_config::WindowConfig;
use crate::window::window_token::WindowToken;
use std::vec::Drain;

/// One window opened, closed or asked to close by [`Recorder::open_window`](crate::widget::Recorder::open_window),
/// [`Recorder::close_window`](crate::widget::Recorder::close_window) or
/// [`Recorder::request_close`](crate::widget::Recorder::request_close). [`WinitHost`](crate::WinitHost) applies it
/// after the frame; a [`Harness`](crate::Harness) and an [`OffscreenHost`](crate::OffscreenHost),
/// with one window, record it.
#[derive(Clone, Debug, PartialEq)]
pub enum WindowCommand {
    /// Open the window `token`; a host ignores it, with a warning, where `token` is open.
    Open {
        /// The window.
        token: WindowToken,
        /// What it opens as.
        config: WindowConfig,
    },
    /// Close the window.
    Close(WindowToken),
    /// Ask the window to close, as its close button does; its app may keep it open.
    RequestClose(WindowToken),
}

impl WindowCommand {
    pub(crate) const fn token(&self) -> WindowToken {
        match self {
            Self::Open { token, .. } | Self::Close(token) | Self::RequestClose(token) => *token,
        }
    }
}

/// Deferred window lifecycle commands transferred from recorders to the host, in the order the
/// host applies them against its live windows.
///
/// Each token holds at most a close and then an open, so the last call per token wins: a close
/// drops a pending open, and an open after a close recreates a live window. A token asked to close
/// holds one request, and none beside a close, which stands. Record passes replay, so a repeated
/// call changes nothing.
#[derive(Debug, Default)]
pub(crate) struct WindowCommands {
    ops: Vec<WindowCommand>,
}

impl WindowCommands {
    /// Open `token` with `config`; a pending open of `token` takes the new config in place.
    pub(crate) fn open(&mut self, token: WindowToken, config: WindowConfig) {
        let pending = self.ops.iter_mut().find_map(|op| match op {
            WindowCommand::Open { token: t, config } if *t == token => Some(config),
            WindowCommand::Open { .. }
            | WindowCommand::Close(_)
            | WindowCommand::RequestClose(_) => None,
        });
        match pending {
            Some(pending) => *pending = config,
            None => self.ops.push(WindowCommand::Open { token, config }),
        }
    }

    /// Close `token`, dropping a pending open of it, as the window it would build is not wanted,
    /// and a request to close it.
    pub(crate) fn close(&mut self, token: WindowToken) {
        self.ops
            .retain(|op| op.token() != token || matches!(op, WindowCommand::Close(_)));
        if !self.closes(token) {
            self.ops.push(WindowCommand::Close(token));
        }
    }

    /// Ask `token` to close, unless a close or a request of it is pending.
    pub(crate) fn request_close(&mut self, token: WindowToken) {
        let settled = self.ops.iter().any(|op| match op {
            WindowCommand::Close(t) | WindowCommand::RequestClose(t) => *t == token,
            WindowCommand::Open { .. } => false,
        });
        if !settled {
            self.ops.push(WindowCommand::RequestClose(token));
        }
    }

    /// Drop a pending request for `token` to close.
    pub(crate) fn drop_request(&mut self, token: WindowToken) {
        self.ops
            .retain(|op| !matches!(op, WindowCommand::RequestClose(t) if *t == token));
    }

    /// Whether a close of `token` is among the commands.
    pub(crate) fn closes(&self, token: WindowToken) -> bool {
        self.ops
            .iter()
            .any(|op| matches!(op, WindowCommand::Close(t) if *t == token))
    }

    /// Whether no window is left of those `open` once these apply. One asked to close may stay.
    #[cfg(feature = "winit")]
    pub(crate) fn leave_none(&self, open: impl IntoIterator<Item = WindowToken>) -> bool {
        let opens = self
            .ops
            .iter()
            .any(|op| matches!(op, WindowCommand::Open { .. }));
        !opens && open.into_iter().all(|token| self.closes(token))
    }

    /// Move `source`'s commands behind these, as if each were called again here; `source` keeps
    /// its capacity.
    pub(crate) fn append(&mut self, source: &mut Self) {
        for op in source.drain() {
            match op {
                WindowCommand::Open { token, config } => self.open(token, config),
                WindowCommand::Close(token) => self.close(token),
                WindowCommand::RequestClose(token) => self.request_close(token),
            }
        }
    }

    /// The commands in the order to apply them, leaving the buffer empty with its capacity.
    pub(crate) fn drain(&mut self) -> Drain<'_, WindowCommand> {
        self.ops.drain(..)
    }

    /// The commands in the order to apply them.
    pub(crate) fn as_slice(&self) -> &[WindowCommand] {
        &self.ops
    }

    /// Drop every command, keeping the capacity.
    pub(crate) fn clear(&mut self) {
        self.ops.clear();
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::window::window_commands::WindowCommands;

    impl WindowCommands {
        pub(crate) const fn capacity(&self) -> usize {
            self.ops.capacity()
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::geometry::size::Size;
    use crate::window::window_commands::{WindowCommand, WindowCommands};
    use crate::window::window_config::WindowConfig;
    use crate::window::window_token::WindowToken;

    #[derive(Clone, Copy, Debug)]
    enum Call {
        Open(u64, &'static str),
        Close(u64),
        Request(u64),
    }

    fn record(commands: &mut WindowCommands, calls: &[Call]) {
        for call in calls {
            match *call {
                Call::Open(token, title) => {
                    commands.open(WindowToken(token), WindowConfig::new(title));
                }
                Call::Close(token) => commands.close(WindowToken(token)),
                Call::Request(token) => commands.request_close(WindowToken(token)),
            }
        }
    }

    /// With windows 7 and 8 open: both must close, and an open keeps the app, of a window that closes
    /// too, unless a close drops it. A window asked to close may stay.
    #[cfg(feature = "winit")]
    #[test]
    fn no_window_is_left_once_each_closes_and_none_opens() {
        use Call::{Close, Open, Request};
        for (calls, none) in [
            (&[][..], false),
            (&[Close(7)], false),
            (&[Close(7), Close(8)], true),
            (&[Close(7), Request(8)], false),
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

    /// The last of two opens of a window wins whole: with one title and two sizes, its size.
    #[test]
    fn the_last_open_brings_its_whole_config() {
        let config = |w| WindowConfig::new("a").with_inner_size(Size::new(w, 300.0));
        let token = WindowToken(7);
        let mut commands = WindowCommands::default();
        commands.open(token, config(400.0));
        commands.open(token, config(500.0));
        let open = |w| WindowCommand::Open {
            token,
            config: config(w),
        };
        assert_eq!(commands.as_slice(), [open(500.0)]);
        assert_ne!(commands.as_slice(), [open(400.0)]);
    }

    /// The last call per token wins, and a token holds at most a close and then an open, or one
    /// request to close, which gives way to a close. Each sequence also replays twice, as record
    /// passes do, to the same commands, as does a split of it over two recorders joined by
    /// `append`.
    #[test]
    fn the_last_call_per_token_wins_in_order() {
        use Call::{Close, Open, Request};
        let t = WindowToken;
        let opened = |token, title| WindowCommand::Open {
            token: t(token),
            config: WindowConfig::new(title),
        };
        for (label, calls, want) in [
            ("open", &[Open(7, "a")][..], &[opened(7, "a")][..]),
            (
                "the last config wins",
                &[Open(7, "a"), Open(7, "b")],
                &[opened(7, "b")],
            ),
            (
                "one close per token",
                &[Close(7), Close(7)],
                &[WindowCommand::Close(t(7))],
            ),
            (
                "a close drops the open",
                &[Open(7, "a"), Close(7)],
                &[WindowCommand::Close(t(7))],
            ),
            (
                "an open after a close recreates",
                &[Close(7), Open(7, "a")],
                &[WindowCommand::Close(t(7)), opened(7, "a")],
            ),
            (
                "a close after the recreate keeps one close",
                &[Close(7), Open(7, "a"), Close(7)],
                &[WindowCommand::Close(t(7))],
            ),
            (
                "one request per token",
                &[Request(7), Request(7)],
                &[WindowCommand::RequestClose(t(7))],
            ),
            (
                "a close takes the request's place",
                &[Request(7), Close(7)],
                &[WindowCommand::Close(t(7))],
            ),
            (
                "a request leaves the close",
                &[Close(7), Request(7)],
                &[WindowCommand::Close(t(7))],
            ),
            (
                "a request and an open keep their order",
                &[Request(7), Open(8, "b")],
                &[WindowCommand::RequestClose(t(7)), opened(8, "b")],
            ),
            (
                "tokens keep their own order",
                &[Open(7, "a"), Close(8), Open(9, "c"), Close(7)],
                &[
                    WindowCommand::Close(t(8)),
                    opened(9, "c"),
                    WindowCommand::Close(t(7)),
                ],
            ),
        ] {
            let mut once = WindowCommands::default();
            record(&mut once, calls);
            assert_eq!(once.as_slice(), want, "{label}");

            let mut replayed = WindowCommands::default();
            record(&mut replayed, calls);
            record(&mut replayed, calls);
            assert_eq!(replayed.as_slice(), want, "{label}: replayed");

            for split in 0..=calls.len() {
                let mut host = WindowCommands::default();
                let mut recorder = WindowCommands::default();
                record(&mut host, &calls[..split]);
                record(&mut recorder, &calls[split..]);
                let capacity = recorder.capacity();
                host.append(&mut recorder);
                assert_eq!(host.as_slice(), want, "{label}: split at {split}");
                assert!(
                    recorder.as_slice().is_empty(),
                    "{label}: split at {split}, moved"
                );
                assert_eq!(
                    recorder.capacity(),
                    capacity,
                    "{label}: the recorder keeps its buffer"
                );
            }
        }
    }
}
