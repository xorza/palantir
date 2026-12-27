//! Everything a frame's recorder asks of its window host.

use crate::window::cursor_icon::CursorIcon;
use crate::window::ime_area::ImeRequest;
use crate::window::window_commands::WindowCommands;
use crate::window::window_output::WindowOutput;
use crate::window::window_token::WindowToken;

/// Deferred recorder output consumed by the window host after a frame. `commands` are one-shot
/// edges a host that cannot service must say so rather than swallow; `levels` are retained
/// settings, so a host with nothing to apply them leaves the app's view intact.
#[derive(Debug, Default)]
pub(crate) struct WindowRequests {
    pub(crate) commands: WindowCommands,
    /// Whether app code vetoed the current close request.
    pub(crate) close_vetoed: bool,
    /// The cursor and presentation pacing this window is set to: levels, retained for opposite
    /// reasons. `cursor` is re-asserted each record pass and kept only so a `PaintOnly` frame does
    /// not flicker it to default. `vsync` is seeded from the opened swapchain, so
    /// [`Ui::vsync`](crate::Ui::vsync) answers truthfully from frame one. The host acts only on a
    /// real flip, since reconfiguring a swapchain is expensive.
    pub(crate) levels: WindowOutput,
    /// The IME level, `None` for off: kept as asked, so whoever reads it places it by the newest
    /// layout ([`Ui::placed_ime_area`](crate::Ui::placed_ime_area)).
    pub(crate) ime: Option<ImeRequest>,
}

/// What [`WindowRequests::drain`] leaves the host to apply.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DrainedRequests {
    pub(crate) levels: WindowOutput,
    /// The window was asked to close and stays: app code vetoed the request, and closed the window
    /// by no command of its own.
    pub(crate) kept_open: bool,
}

impl WindowRequests {
    /// Open a record pass: the levels a pass asserts afresh, the cursor and the IME request, start
    /// unset, so a pass that does not ask leaves the default.
    pub(crate) fn begin_pass(&mut self) {
        self.levels.cursor = CursorIcon::default();
        self.ime = None;
    }

    /// Move this frame's commands onto `out` and return the levels the host applies afterwards, and
    /// whether the window outlives a close request. Settles the pending close first: a
    /// `close_requested` that app code did not veto becomes `token`'s close command, for every host
    /// alike. A request for `token` made while one is answered is that one, or an app that asks in
    /// every record and vetoes would be asked without end.
    ///
    /// The levels are copied, not taken: the recorder keeps them and reads `vsync` back through
    /// [`Ui::vsync`](crate::Ui::vsync). Uses [`WindowCommands::append`] so the recorder keeps its
    /// buffer's capacity.
    ///
    /// **The veto's one-frame life is enforced here** for every host (the offscreen one drains
    /// through this too), so no caller clears it and `WindowFrames::set_window_facts` can assert.
    pub(crate) fn drain(
        &mut self,
        token: WindowToken,
        close_requested: bool,
        out: &mut WindowCommands,
    ) -> DrainedRequests {
        if close_requested && !self.close_vetoed {
            self.commands.close(token);
        }
        if close_requested {
            self.commands.drop_request(token);
        }
        let kept_open = close_requested && !self.commands.closes(token);
        out.append(&mut self.commands);
        self.close_vetoed = false;
        DrainedRequests {
            levels: self.levels,
            kept_open,
        }
    }
}

#[cfg(test)]
mod tests;
