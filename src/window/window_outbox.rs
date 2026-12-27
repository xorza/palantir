//! [`WindowOutbox`]: what a window's frame leaves for its host to do with windows.

use std::mem;

use crate::window::window_commands::WindowCommands;
use crate::window::window_token::WindowToken;

/// The window commands of a frame, one-shot edges a host that cannot service must say so rather
/// than swallow, and what became of a close request.
#[derive(Debug, Default)]
pub(crate) struct WindowOutbox {
    pub(crate) commands: WindowCommands,
    close: CloseAsk,
}

/// A request to close the window, from the desktop or a host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum CloseAsk {
    #[default]
    None,
    Asked,
    /// The app decides it.
    Vetoed,
}

impl WindowOutbox {
    pub(crate) const fn ask_close(&mut self) {
        self.close = CloseAsk::Asked;
    }

    /// Whether a close was asked since the last [`Self::drain`].
    pub(crate) fn is_close_asked(&self) -> bool {
        self.close != CloseAsk::None
    }

    /// Keep the window against the close asked, unless a command of its own closes it.
    ///
    /// # Panics
    ///
    /// Where no close was asked.
    pub(crate) fn veto_close(&mut self) {
        assert!(self.is_close_asked(), "a veto of no close request");
        self.close = CloseAsk::Vetoed;
    }

    /// Move the commands onto `out` and settle the close request, for every host alike: one the app
    /// did not veto becomes `token`'s close command. Whether the window outlives a request: the app
    /// vetoed it, and closed the window by no command of its own.
    ///
    /// Uses [`WindowCommands::append`], so the buffer keeps its capacity.
    pub(crate) fn drain(&mut self, token: WindowToken, out: &mut WindowCommands) -> bool {
        let close = mem::take(&mut self.close);
        if close == CloseAsk::Asked {
            self.commands.close(token);
        }
        let kept_open = close == CloseAsk::Vetoed && !self.commands.closes(token);
        out.append(&mut self.commands);
        kept_open
    }
}

#[cfg(test)]
mod tests {
    use crate::window::window_commands::{WindowCommand, WindowCommands};
    use crate::window::window_config::WindowConfig;
    use crate::window::window_outbox::{CloseAsk, WindowOutbox};
    use crate::window::window_token::WindowToken;

    /// A close request becomes the window's close command unless the app vetoed it, and a vetoed one
    /// the app answers with a close of its own closes too. Each lasts one drain. The frame's commands
    /// move onto `out` behind what it held.
    #[test]
    fn drain_settles_the_close_and_moves_the_commands() {
        let me = WindowToken(3);
        let child = || WindowConfig::new("child");
        // (the request, closed by the app, closes out, kept open)
        for (close, closed, closes, kept_open) in [
            (CloseAsk::None, false, &[][..], false),
            (CloseAsk::None, true, &[me][..], false),
            (CloseAsk::Vetoed, false, &[][..], true),
            (CloseAsk::Vetoed, true, &[me][..], false),
            (CloseAsk::Asked, false, &[me][..], false),
            (CloseAsk::Asked, true, &[me][..], false),
        ] {
            let mut outbox = WindowOutbox::default();
            assert!(!outbox.is_close_asked());
            if close != CloseAsk::None {
                outbox.ask_close();
                assert!(outbox.is_close_asked());
            }
            if close == CloseAsk::Vetoed {
                outbox.veto_close();
            }
            assert_eq!(outbox.close, close);
            outbox.commands.open(WindowToken(9), child());
            if closed {
                outbox.commands.close(me);
            }
            let mut out = WindowCommands::default();
            out.close(WindowToken(1));

            let got = outbox.drain(me, &mut out);
            let at = format!("{close:?}, closed {closed}");
            assert_eq!(got, kept_open, "{at}");
            assert!(!outbox.is_close_asked(), "{at}: it lasts one drain");
            assert!(
                outbox.commands.as_slice().is_empty(),
                "{at}: commands moved"
            );
            assert!(outbox.commands.capacity() > 0, "{at}: the buffer stays");
            let want: Vec<_> = [
                WindowCommand::Close(WindowToken(1)),
                WindowCommand::Open {
                    token: WindowToken(9),
                    config: child(),
                },
            ]
            .into_iter()
            .chain(closes.iter().map(|&token| WindowCommand::Close(token)))
            .collect();
            assert_eq!(out.as_slice(), want, "{at}: behind what out held");
        }
    }

    #[test]
    #[should_panic(expected = "a veto of no close request")]
    fn a_veto_of_no_request_panics() {
        WindowOutbox::default().veto_close();
    }
}
