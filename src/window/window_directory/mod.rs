//! The set of window identities currently live.

use std::cell::RefCell;

use crate::window::window_token::WindowToken;

/// App-global set of live window identities shared by the host lifecycle and every recorder. A
/// `Ui` can't see the host's winit window list, so this projects it to the one fact a recorder
/// needs ([`Window::is_window_open`](crate::Window::is_window_open)).
///
/// **A `WindowFrames` registers**: `new` adds its token and `Drop` removes it, so the set is "the
/// windows whose frames exist" by construction. A [`Harness`](crate::Harness), which runs one
/// window, adds and removes the others its app opens and closes, so an app reads there what it
/// reads on the desktop.
#[derive(Debug, Default)]
pub(crate) struct WindowDirectory {
    tokens: RefCell<Vec<WindowToken>>,
}

impl WindowDirectory {
    pub(crate) fn contains(&self, token: WindowToken) -> bool {
        self.tokens.borrow().contains(&token)
    }

    /// Register the token of a window that opens.
    ///
    /// # Panics
    ///
    /// Panics on a token already live: `Window::is_window_open` would stay true after the first
    /// closed, and commands would route to whichever window was scanned first.
    pub(crate) fn add(&self, token: WindowToken) {
        let mut tokens = self.tokens.borrow_mut();
        assert!(
            !tokens.contains(&token),
            "window directory already contains {token:?}"
        );
        tokens.push(token);
    }

    /// Retire the token of a window that closes.
    pub(crate) fn remove(&self, token: WindowToken) {
        let mut tokens = self.tokens.borrow_mut();
        let idx = tokens
            .iter()
            .position(|candidate| *candidate == token)
            .expect("a window that closes is in the window directory");
        tokens.swap_remove(idx);
    }
}

#[cfg(test)]
mod tests;
