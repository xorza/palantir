//! Input trickling: within a frame, every level a reader consults stays constant, so each
//! event is read against the state it arrived in.

use std::collections::VecDeque;
use std::time::Duration;

use glam::Vec2;

use crate::common::span::Span;
use crate::primitives::input::input_event::{self, InputEvent};
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::keyboard::key_text::KeyText;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::{PointerButton, PointerKind};

/// The most events the queue holds. With moves and scroll deltas merged, at most one of each sits
/// between two discrete events a person made, and one more move a press, so the queue fills only
/// while frames stall: 1024 is about five seconds of typing at 100 keys a second, a move between
/// each. A full queue flushes (`InputQueue::is_full`).
pub const MAX_HELD: usize = 1024;

/// Events held back for a later frame, and what the current frame already changed.
///
/// Widgets read keys, pointer edges and scroll deltas once a frame, against the focus owner, the
/// modifiers, the pointer's position and each button's capture as they stand after every admitted
/// event. An event that would change one of those levels under an earlier event of the frame waits,
/// and so does everything behind it. A modifier change waits rather than each pointer event
/// carrying its own set, because a frame's summed scroll delta has no single set.
///
/// A move behind a scroll or a pinch is the exception: it applies in the same frame, which reads the
/// delta at the later place. Refused: a wait there too, as a wheel turned while the mouse moves
/// would then pay a frame for each move. A pointer that leaves behind one does wait, as with no
/// place left a zoom would pivot about the center.
///
/// So a frame holds one change of a button at most: its press, its drag's start or its end. A full
/// queue alone breaks this, as its flush lands every held event in one frame
/// ([`Self::is_full`]); a new press then hides the end before it from
/// [`Response`](crate::Response).
#[derive(Debug, Default)]
pub(crate) struct InputQueue {
    pending: VecDeque<HeldEvent>,
    /// Buttons whose capture began, latched a drag or ended this frame.
    buttons: [bool; PointerButton::ALL.len()],
    /// Buttons whose latched drag moved this frame: its end waits, so the travel is read first.
    traveled: [bool; PointerButton::ALL.len()],
    /// This frame's command key ([`KeyRole::Commands`]); repeats ride along.
    command_key: Option<Key>,
    /// A click or a drag's end landed this frame: the app may move focus as it answers, so keys
    /// wait.
    acted: bool,
    /// The frame holds a key press, read by the widget focused at record: a focus move waits.
    key_pressed: bool,
    /// The frame holds a pointer edge or a scroll or pinch delta, read under the modifiers held
    /// at record: a modifier change waits.
    pointer_edge: bool,
    /// The presses, applied or held, that no move has taken past their drag threshold yet.
    open: [Option<PressOrigin>; PointerButton::ALL.len()],
    /// Text of every held IME event, end to end; each holds its span. Text before the oldest held
    /// span is reclaimed once it is half the buffer, so the buffer holds at most about twice the
    /// held text.
    pub(super) text: String,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct HeldEvent {
    pub(super) event: InputEvent<'static>,
    pub(super) text: Span,
    pub(super) at: Duration,
    /// The move took a press past its drag threshold, so no later move replaces it.
    crossed: bool,
}

/// Where a press came in, and what made it.
#[derive(Clone, Copy, Debug)]
struct PressOrigin {
    pos: Vec2,
    kind: PointerKind,
}

/// What a press is to the scope that takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyRole {
    /// It types, so a run of such presses shares a frame.
    Types,
    /// It acts, so later presses wait a frame for what it did.
    Commands,
}

pub(super) fn is_bare_modifier(key: Key, text: KeyText) -> bool {
    key == Key::Other && text.is_empty()
}

/// Whether a press of `key` may move focus as the frame starts: Tab, and an arrow, Home or End in an
/// arrow group. Refused: asking whether this one moves it, as the groups known here are the last
/// pass's; such a key behind a typed one waits a frame either way.
const fn moves_focus(key: Key) -> bool {
    matches!(
        key,
        Key::Tab
            | Key::ArrowUp
            | Key::ArrowDown
            | Key::ArrowLeft
            | Key::ArrowRight
            | Key::Home
            | Key::End
    )
}

impl InputQueue {
    pub(super) const fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Whether the queue holds [`MAX_HELD`] events, so the next one flushes it: every held event
    /// applies at once, as Win32 refuses a post past its queue's limit
    /// (<https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-postmessagew>) but with
    /// no event lost. Only the flushing frame reads an event against a later one's change.
    pub(super) fn is_full(&self) -> bool {
        self.room() == 0
    }

    /// How many more events it holds before the next one flushes it.
    pub(super) fn room(&self) -> usize {
        debug_assert!(
            self.pending.len() <= MAX_HELD,
            "the queue flushes at its cap"
        );
        MAX_HELD - self.pending.len()
    }

    /// Whether typed text that comes now waits for a frame.
    pub(super) fn holds_keys(&self) -> bool {
        !self.is_empty() || !self.admits(&InputEvent::ImeCommit(""))
    }

    /// Whether `event` may apply this frame: it changes no level an earlier event of the frame was
    /// read against. Records nothing; the caller checks the queue is empty first, and notes what
    /// the event changed once it applies.
    pub(super) fn admits(&self, event: &InputEvent<'_>) -> bool {
        match *event {
            // A left press moves focus, so keys already read this frame would reach the new owner.
            InputEvent::PointerPressed { button, .. } => {
                !self.buttons[button as usize]
                    && (button != PointerButton::Left || !self.key_pressed)
            }
            InputEvent::PointerReleased(button) | InputEvent::PointerCanceled(button) => {
                !self.buttons[button as usize] && !self.traveled[button as usize]
            }
            InputEvent::KeyDown { key, repeat, .. } => {
                !self.acted
                    && match self.command_key {
                        Some(held) => repeat && key == held,
                        // It moves focus before any widget reads the keys typed ahead of it.
                        None => !self.key_pressed || !moves_focus(key),
                    }
            }
            // Committed text is typed text, and a composition goes to the widget focused as it
            // starts, which a command key or a click may move.
            InputEvent::ImeCommit(_) | InputEvent::ImePreedit(_) => {
                !self.acted && self.command_key.is_none()
            }
            InputEvent::ModifiersChanged(_) => !self.pointer_edge,
            // A lost surface clears the modifiers and ends every capture.
            InputEvent::SurfaceFocusLost => !self.pointer_edge && !self.traveled.contains(&true),
            // A tap's press and release may share a frame, as they do in egui's: the key reads
            // pressed and released, and not held. Holding a release back a frame would cost every
            // fast typist a frame per key.
            InputEvent::KeyUp { .. } | InputEvent::Scroll(_) | InputEvent::Pinch(_) => true,
            // A press or a release is read at the position it came in at.
            InputEvent::PointerMoved(_) => !self.buttons.contains(&true),
            InputEvent::PointerLeft => !self.buttons.contains(&true) && !self.pointer_edge,
        }
    }

    /// `button`'s capture began, latched a drag or ended this frame. Presses that hit nothing are
    /// not noted, so a click on inert surface asks for no frame.
    pub(super) const fn note_capture(&mut self, button: PointerButton) {
        self.buttons[button as usize] = true;
        self.pointer_edge = true;
    }

    /// A press ended as an app acts on: a click, or a drag's end.
    pub(super) const fn note_action(&mut self) {
        self.acted = true;
    }

    /// Follow each press from its arrival, applied or held, with `live` where the pointer is
    /// now, and say whether `event` is a move that takes one past its drag threshold. Call it once
    /// for each event, before it applies or is held. Refused: the origins of the applied presses
    /// alone, which miss a press that is itself held.
    pub(super) fn note_arrival(&mut self, event: &InputEvent<'_>, live: Option<Vec2>) -> bool {
        match *event {
            InputEvent::PointerPressed { button, kind } => {
                self.open[button as usize] = self
                    .pointer_pos_after(live)
                    .map(|pos| PressOrigin { pos, kind });
                false
            }
            InputEvent::PointerReleased(button) | InputEvent::PointerCanceled(button) => {
                self.open[button as usize] = None;
                false
            }
            InputEvent::SurfaceFocusLost => {
                self.open = [None; PointerButton::ALL.len()];
                false
            }
            InputEvent::PointerMoved(to) => {
                let mut crossed = false;
                for open in &mut self.open {
                    if open.is_some_and(|press| press.kind.is_drag(to - press.pos)) {
                        *open = None;
                        crossed = true;
                    }
                }
                crossed
            }
            _ => false,
        }
    }

    /// A move carried `button`'s drag, latched in an earlier frame.
    pub(super) const fn note_travel(&mut self, button: PointerButton) {
        self.traveled[button as usize] = true;
    }

    /// A reader received a scroll or pinch delta, or a button's edge that landed on no widget.
    pub(super) const fn note_delta(&mut self) {
        self.pointer_edge = true;
    }

    /// A reader received `press`, which is `role` to it. Behind a command key later presses wait a
    /// frame, except its repeats.
    pub(super) fn note_key(&mut self, press: KeyPress, role: KeyRole) {
        if is_bare_modifier(press.key, press.text) {
            return;
        }
        self.key_pressed = true;
        if role == KeyRole::Commands {
            self.command_key.get_or_insert(press.key);
        }
    }

    pub(super) const fn note_text(&mut self) {
        self.key_pressed = true;
    }

    /// Hold `event` behind the held ones, `crossed` as [`Self::note_arrival`] answered for it. A
    /// move right behind a held move replaces it, unless that one took a press past its drag
    /// threshold: a drag that comes back to its start inside one frame is still a drag. A scroll
    /// delta right behind one of its kind adds to it, as Qt's
    /// `AA_CompressHighFrequencyEvents` merges them
    /// (<https://doc.qt.io/qt-6/qt.html#ApplicationAttribute-enum>): adjacent held events apply in
    /// one frame at one pointer position, so every level and the frame's summed deltas read the
    /// same. An [`on_pointer`](crate::Ui::on_pointer) row gets one move or scroll
    /// where several arrived; only events held behind a discrete one merge.
    pub(super) fn defer(&mut self, event: InputEvent<'_>, now: Duration, crossed: bool) {
        debug_assert!(!self.is_full(), "a full queue flushes before it holds more");
        if let Some(last) = self.pending.back_mut() {
            let merged = match (last.event, &event) {
                (InputEvent::PointerMoved(_), &InputEvent::PointerMoved(pos)) if !last.crossed => {
                    Some(InputEvent::PointerMoved(pos))
                }
                (InputEvent::Scroll(held), &InputEvent::Scroll(delta)) => {
                    Some(InputEvent::Scroll(held + delta))
                }
                _ => None,
            };
            if let Some(merged) = merged {
                last.event = merged;
                last.at = now;
                last.crossed = crossed;
                return;
            }
        }
        self.reclaim_read_text();
        let start = self.text.len();
        if let Some(text) = input_event::text(&event) {
            self.text.push_str(text);
        }
        self.pending.push_back(HeldEvent {
            event: input_event::with_text(event, ""),
            text: Span::try_from(start..self.text.len()).unwrap(),
            at: now,
            crossed,
        });
    }

    /// Drop the text before the oldest held span once it is half the buffer, rebasing every span.
    /// Not at a pop, as the popped event's text is read right after it.
    fn reclaim_read_text(&mut self) {
        let read = self
            .pending
            .front()
            .map_or(self.text.len(), |held| held.text.start as usize);
        if read == 0 || read * 2 < self.text.len() {
            return;
        }
        self.text.drain(..read);
        let read = u32::try_from(read).expect("a span's start fits its u32");
        for held in &mut self.pending {
            held.text.start -= read;
        }
    }

    /// Every held position times `ratio`, as the logical px they are in became others.
    pub(super) fn restate(&mut self, ratio: f32) {
        for held in &mut self.pending {
            if let InputEvent::PointerMoved(pos) = &mut held.event {
                *pos *= ratio;
            }
        }
        for press in self.open.iter_mut().flatten() {
            press.pos *= ratio;
        }
    }

    /// Forget what this frame's events changed, as the next begins.
    pub(super) const fn next_frame(&mut self) {
        self.buttons = [false; PointerButton::ALL.len()];
        self.traveled = [false; PointerButton::ALL.len()];
        self.command_key = None;
        self.acted = false;
        self.key_pressed = false;
        self.pointer_edge = false;
    }

    pub(super) fn front(&self) -> Option<HeldEvent> {
        self.pending.front().copied()
    }

    pub(super) fn pop_front(&mut self) {
        self.pending.pop_front();
    }

    /// Where the pointer is once every held event has landed, `live` being where it is now; `None`
    /// off the window.
    pub(super) fn pointer_pos_after(&self, live: Option<Vec2>) -> Option<Vec2> {
        self.pending
            .iter()
            .rev()
            .find_map(|held| match held.event {
                InputEvent::PointerMoved(pos) => Some(Some(pos)),
                InputEvent::PointerLeft => Some(None),
                _ => None,
            })
            .unwrap_or(live)
    }

    pub(crate) fn last_held_modifiers(&self) -> Option<Modifiers> {
        self.pending.iter().rev().find_map(|held| match held.event {
            InputEvent::ModifiersChanged(mods) => Some(mods),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests;
