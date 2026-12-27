//! The live windows a running host drives, and how an event finds one.

use crate::host::winit::frame_pace::FramePace;
use crate::host::winit::frame_present::FramePresent;
use crate::host::winit::native_window::{FrameEffect, NativeWindow};
use crate::ui::frame_cause::FrameCause;
use crate::window::window_token::WindowToken;
use std::slice;
use std::time::Instant;
use winit::window::WindowId;

/// What a window set's pacing reads and moves of each window: its pace, a follow of another
/// window's frame, and the redraw a frame due now asks the platform for. A trait so the pacing runs
/// on a test's windows and clock, with no winit window or event loop. Refused: the paces moved into
/// a column of the set, which every window method that asks for a frame would have had to hand back.
pub(super) trait Paced {
    fn pace(&self) -> FramePace;
    fn pace_mut(&mut self) -> &mut FramePace;
    /// Ask for a frame that shows what changed in the app outside this window's own frames, for
    /// the `cause` of the frame it changed in.
    fn follow(&mut self, cause: FrameCause);
    /// Another window's frame changed something, which this one's asks may have been for.
    fn note_change_elsewhere(&mut self);
    fn request_redraw(&self);
}

impl<A> Paced for NativeWindow<A> {
    fn pace(&self) -> FramePace {
        self.pace
    }

    fn pace_mut(&mut self) -> &mut FramePace {
        &mut self.pace
    }

    fn follow(&mut self, cause: FrameCause) {
        self.frames.request_follow(cause);
        self.pace.ask_for_app();
    }

    fn note_change_elsewhere(&mut self) {
        self.end_idle_run();
    }

    fn request_redraw(&self) {
        self.window.request_redraw();
    }
}

/// The host's live windows, in registration order, addressed by winit [`WindowId`] on the event
/// path and by [`WindowToken`] on the app path (linear scans; counts are tiny). Resolution hands
/// back a [`WindowSlot`] where the caller needs `&mut` on the rest of the host too.
#[derive(Debug)]
pub(super) struct WindowSet<W> {
    windows: Vec<W>,
}

impl<W> Default for WindowSet<W> {
    fn default() -> Self {
        Self {
            windows: Vec::new(),
        }
    }
}

/// Where a window sits in its [`WindowSet`]; valid only until the set changes, as
/// [`WindowSet::take`] uses `swap_remove`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WindowSlot(usize);

impl<A> WindowSet<NativeWindow<A>> {
    pub(super) fn slot_of_id(&self, id: WindowId) -> Option<WindowSlot> {
        self.slot_where(|win| win.window.id() == id)
    }

    pub(super) fn slot_of_token(&self, token: WindowToken) -> Option<WindowSlot> {
        self.slot_where(|win| win.frames.window().token() == token)
    }

    fn slot_where(&self, matches: impl Fn(&NativeWindow<A>) -> bool) -> Option<WindowSlot> {
        self.windows.iter().position(matches).map(WindowSlot)
    }

    pub(super) fn by_token(&mut self, token: WindowToken) -> Option<&mut NativeWindow<A>> {
        let slot = self.slot_of_token(token)?;
        Some(self.at(slot))
    }

    /// Registers `window`; its winit [`WindowId`] must not already be in the set (a reused live
    /// id would misroute events). A release assert: window creation is cold.
    pub(super) fn push(&mut self, window: NativeWindow<A>) {
        assert!(
            self.slot_of_id(window.window.id()).is_none(),
            "a window is already registered under this id",
        );
        self.windows.push(window);
    }

    pub(super) fn take(&mut self, token: WindowToken) -> Option<NativeWindow<A>> {
        let slot = self.slot_of_token(token)?;
        Some(self.windows.swap_remove(slot.0))
    }
}

impl<W: Paced> WindowSet<W> {
    pub(super) fn at(&mut self, slot: WindowSlot) -> &mut W {
        &mut self.windows[slot.0]
    }

    /// Run `frame` on the window at `slot`, which sets that window's next frame and answers what it
    /// is to the others, the cause they follow it for among them. A frame that only
    /// follows leads none unless it updated an image, and one that only carries on has the others
    /// carry on, so two windows cannot keep each other running.
    ///
    /// Every window follows each frame another window runs, as iced rebuilds every window's view
    /// after each update: the host cannot see what a frame changed in the app. Refused: a repaint
    /// the app asks of each window it changes (egui's `request_repaint_of`), or a revision it
    /// bumps (Druid's `Data` diff), which a missed call leaves stale with no sign. Cost: a record
    /// and a layout of each other window a frame, where damage paints what changed.
    pub(super) fn run(&mut self, slot: WindowSlot, frame: impl FnOnce(&mut W) -> FrameEffect) {
        let FrameEffect { leads, changed } = frame(&mut self.windows[slot.0]);
        for (idx, win) in self.windows.iter_mut().enumerate() {
            if idx == slot.0 {
                continue;
            }
            if changed {
                win.note_change_elsewhere();
            }
            if let Some(cause) = leads {
                win.follow(cause);
            }
        }
    }

    /// Where each window sits, for a walk that needs the rest of the host too and changes no
    /// window's place.
    pub(super) fn slots(&self) -> impl Iterator<Item = WindowSlot> + use<W> {
        (0..self.windows.len()).map(WindowSlot)
    }

    pub(super) fn follow_all(&mut self) {
        for win in &mut self.windows {
            win.follow(FrameCause::Driven);
        }
    }

    /// Every window's next frame at `at` and none before, as a device recovery waits out its
    /// backoff.
    pub(super) fn hold_until(&mut self, at: Instant) {
        for win in &mut self.windows {
            let pace = win.pace_mut();
            pace.ask_now();
            pace.hold_until(at);
        }
    }

    /// Whether the window at `slot` wants a frame at `now`, its hold over.
    pub(super) fn is_due(&self, slot: WindowSlot, now: Instant) -> bool {
        self.windows[slot.0].pace().due(now) == FramePresent::Immediate
    }

    /// Ask a redraw of every window due at `now`, and return the nearest deadline ahead. A
    /// window's next frame waits out its hold first. It asks again for a redraw that has not come,
    /// so one the platform dropped is not waited for without end.
    pub(super) fn wake(&mut self, now: Instant) -> Option<Instant> {
        earliest_wake(
            self.windows.iter_mut().map(|win| {
                let due = win.pace().due(now);
                (win, due)
            }),
            ask_redraw,
        )
    }

    /// Ask a redraw of every window due at `now` that waits for none. For a call between two redraws
    /// asked together: winit joins two asks only until it starts to hand them out, so a window asked
    /// again there would run two frames.
    pub(super) fn wake_unasked(&mut self, now: Instant) {
        for win in &mut self.windows {
            let pace = win.pace();
            if !pace.redraw_asked && pace.due(now) == FramePresent::Immediate {
                ask_redraw(win);
            }
        }
    }

    pub(super) fn pop(&mut self) -> Option<W> {
        self.windows.pop()
    }

    pub(super) const fn len(&self) -> usize {
        self.windows.len()
    }

    pub(super) const fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    pub(super) fn iter(&self) -> slice::Iter<'_, W> {
        self.windows.iter()
    }

    pub(super) fn iter_mut(&mut self) -> slice::IterMut<'_, W> {
        self.windows.iter_mut()
    }
}

fn ask_redraw(win: &mut impl Paced) {
    win.pace_mut().redraw_asked = true;
    win.request_redraw();
}

/// The nearest future deadline among `presents`; windows wanting a frame now go to `redraw`.
fn earliest_wake<W>(
    presents: impl IntoIterator<Item = (W, FramePresent)>,
    mut redraw: impl FnMut(W),
) -> Option<Instant> {
    let mut earliest: Option<Instant> = None;
    for (window, present) in presents {
        match present {
            FramePresent::Immediate => redraw(window),
            FramePresent::At(at) => earliest = Some(earliest.map_or(at, |best| best.min(at))),
            FramePresent::Idle => {}
        }
    }
    earliest
}

impl<'a, W: Paced> IntoIterator for &'a WindowSet<W> {
    type Item = &'a W;
    type IntoIter = slice::Iter<'a, W>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a, W: Paced> IntoIterator for &'a mut WindowSet<W> {
    type Item = &'a mut W;
    type IntoIter = slice::IterMut<'a, W>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

#[cfg(test)]
mod tests;
