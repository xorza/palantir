//! The per-window, per-frame hook a host calls, in `ui` beside the frame cycle that calls it, as
//! winit's `ApplicationHandler` sits beside its event loop. Refused: a top-level `app` module for
//! the contract alone, which made a cycle with `ui`.

use crate::ui::Ui;
use crate::window::window_token::WindowToken;

/// Application lifecycle driven by a host for each window that records.
///
/// Refused: retained handlers (`on_click` closures or messages, as in iced, GPUI and Flutter):
/// they allocate per frame and add a second way for each widget. An id and [`Ui::response_for`]
/// give the same order, as egui's `read_response` does.
///
/// Every window records from the one app, so the host records each other shown window after one
/// does: a value one window edits shows in all of them, with no wake to send. A hidden window
/// records when it shows again. A frame recorded only to follow another's asks no window to
/// follow it in turn.
pub trait App {
    /// Build the UI for `window`. Runs once per [`RecordPass`](crate::RecordPass); work that must
    /// not replay reads [`Ui::record_pass`] first.
    fn record(&mut self, window: WindowToken, ui: &mut Ui);

    /// Whether work the app waits on runs off the frame and will [wake](crate::Waker) the window
    /// when it lands: true until a frame has taken the work's result in, not until the work ends,
    /// or a settle may end on a frame that lacks it. A settle waits it out, and an app that asks for
    /// each frame meanwhile has no idle loop ([`LoopPolicy`](crate::LoopPolicy)). Read after a
    /// frame. Default `false`.
    fn is_busy(&self) -> bool {
        false
    }
}

/// A closure is the app of a host with one window: it records every window it is asked for.
impl<F: FnMut(&mut Ui)> App for F {
    fn record(&mut self, _window: WindowToken, ui: &mut Ui) {
        self(ui);
    }
}

#[cfg(test)]
mod tests {
    use crate::host::harness::Harness;
    use crate::ui::Ui;
    use crate::ui::app::App;
    use crate::window::window_token::WindowToken;
    use glam::UVec2;

    /// A closure records once for each window a host asks, whatever its token.
    #[test]
    fn a_closure_records_every_window() {
        let mut h = Harness::mono(UVec2::ONE);
        let mut records = 0;
        let mut app = |_: &mut Ui| records += 1;
        app.record(WindowToken(0), h.ui_mut());
        app.record(WindowToken(7), h.ui_mut());
        assert_eq!(records, 2);
    }
}
