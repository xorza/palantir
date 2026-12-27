//! [`Input`], the live input state machine: what survives across input events and the latest
//! arranged frame they meet. The types it reads and hands out are in `primitives::input`. Refused:
//! one merged module, a cycle through `scene`, which imports `Sense`, and `cascade`, which this
//! imports.

pub(crate) mod arranged;
#[cfg(feature = "internals")]
pub(crate) mod bench;
pub(crate) mod capture;
mod event_outcome;
mod focus;
mod ime;
pub(crate) mod input_queue;
pub(crate) mod key_reader;
mod keyboard;
mod pointer;
mod scopes;
pub(crate) mod target_scroll_delta;
mod watches;

use crate::cascade::{TabDir, TabDomain};
use crate::input::arranged::Arranged;
use crate::input::capture::{PressMotion, ReleaseKind};
use crate::input::event_outcome::EventOutcome;
use crate::input::focus::{Focus, FocusCause, FocusEntry};
use crate::input::ime::Ime;
use crate::input::input_queue::{HeldEvent, InputQueue, KeyRole};
use crate::input::key_reader::KeyReader;
use crate::input::keyboard::{HeldKey, Keyboard};
use crate::input::pointer::Pointer;
use crate::input::scopes::Scopes;
use crate::input::watches::Watches;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::focus_policy::FocusPolicy;
use crate::primitives::input::ime_preedit::ImePreedit;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::input_policy::{InputPolicy, InputSignal};
use crate::primitives::input::interaction::input_delta::InputDelta;
use crate::primitives::input::interaction::pointer_action::PointerAction;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::interaction::scroll_delta::ScrollDelta;
use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::key_class::KeyClass;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::{PointerButton, PointerEvent, PointerKind};
use crate::primitives::input::shortcut::Shortcut;
use crate::primitives::input::tab_end::TabEnd;
use crate::primitives::input::watch::{KeyboardWake, PointerWake};
use crate::primitives::input::zoom_factor::ZoomFactor;
use crate::primitives::layout::axis::Axis;
use crate::scene::plane::Plane;
use glam::Vec2;
use std::mem;
use std::time::Duration;

fn pointer_in_widget_space(pointer: Vec2, layout_origin: Vec2, transform: TranslateScale) -> Vec2 {
    let surface_origin = transform.apply_point(layout_origin);
    transform.inverse_vector(pointer - surface_origin)
}

/// What a record pass reads of the pointer's place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct HoverState {
    hovered: Option<WidgetId>,
    drop_target: Option<WidgetId>,
}

/// What input leaves behind between events: the pointer and what it routes to, each button's
/// capture, focus, modifiers and IME composition, plus this frame's edges for the record passes.
/// [`Ui`](crate::Ui) is its public face.
///
/// It owns the latest arranged frame, so no read takes it as a parameter. Refused: the cascade and
/// layout on `Ui`, which threaded them through 27 signatures here.
#[derive(Debug)]
pub(crate) struct Input {
    /// Written by the engines; the encoder and damage read it too.
    pub(crate) arranged: Arranged,
    pointer: Pointer,
    keyboard: Keyboard,
    ime: Ime,
    focus: Focus,
    /// No widget can hold non-default interaction state this frame (`focused` excluded), so
    /// [`Recorder::response_for`](crate::widget::Recorder::response_for) can skip the interaction half. Taken per
    /// record pass; `false` before the first fill.
    frame_quiescent: bool,
    /// What [`Self::hovered`] and [`Self::drop_target`] were as the last record pass opened.
    hover_read: HoverState,
    /// Where the pointer was as the last record pass opened.
    pointer_read: Option<Vec2>,
    scopes: Scopes,
    policies: Policies,
    /// Whether any event this pass wrote state an earlier-recorded widget could have
    /// read (see [`EventOutcome::settles`]); taken by [`Self::take_action_flag`].
    frame_had_action: bool,
    signal_since_last_frame: InputSignal,
    /// Wake-gate watches, cleared as a frame's first pass opens. The masks persist across silent
    /// frames so a dormant popup is paged in by the next click.
    watches: Watches,
    queue: InputQueue,
}

/// What the app sets of how input acts, kept until it sets another.
#[derive(Clone, Copy, Debug, Default)]
struct Policies {
    focus: FocusPolicy,
    input: InputPolicy,
}

#[derive(Clone, Copy, Debug)]
struct Traversal {
    domain: TabDomain,
    to: TraversalMove,
}

/// Where a traversal moves focus in its domain.
#[derive(Clone, Copy, Debug)]
enum TraversalMove {
    Step(TabDir),
    End(TabEnd),
}

impl Input {
    pub(crate) fn new() -> Self {
        Self {
            arranged: Arranged::default(),
            pointer: Pointer::default(),
            keyboard: Keyboard::default(),
            ime: Ime::default(),
            focus: Focus::default(),
            frame_quiescent: false,
            hover_read: HoverState::default(),
            pointer_read: None,
            scopes: Scopes::default(),
            policies: Policies::default(),
            frame_had_action: false,
            signal_since_last_frame: InputSignal::default(),
            watches: Watches::default(),
            queue: InputQueue::default(),
        }
    }

    pub(crate) fn clear_watches(&mut self) {
        self.watches.clear();
    }

    /// Start a record pass: resolve the scope path, take focus keys, snapshot quiescence.
    pub(crate) fn pre_record(&mut self) {
        self.scopes
            .resolve(self.focus.focused(), &self.arranged.cascade);
        self.traverse_focus();
        self.snapshot_frame_quiescent();
        self.hover_read = self.hover_state();
        self.pointer_read = self.pointer.pos;
        self.focus.begin_pass();
    }

    /// Move focus for each unclaimed Tab and Shift+Tab ([`KeyClass::Focus`]), removing those
    /// presses from the key stream, and for arrows, Home and End inside an arrow group
    /// ([`Configure::arrow_focus`](crate::Configure::arrow_focus)) no scope takes. Scopes resolve
    /// again after each move.
    fn traverse_focus(&mut self) {
        let mut i = 0;
        while i < self.keyboard.presses.len() {
            let press = self.keyboard.presses[i];
            let Some(Traversal { domain, to }) = self.traversal(press) else {
                i += 1;
                continue;
            };
            let cascade = &self.arranged.cascade;
            let next = match to {
                TraversalMove::Step(dir) => {
                    cascade.next_tab_stop(domain, self.focus.focused(), dir)
                }
                TraversalMove::End(end) => cascade.tab_stop_at(domain, end),
            };
            if let Some(next) = next {
                self.focus.move_to(Some(next), FocusCause::Keyboard);
            }
            self.keyboard.presses.remove(i);
            self.scopes
                .resolve(self.focus.focused(), &self.arranged.cascade);
        }
    }

    fn traversal(&self, press: KeyPress) -> Option<Traversal> {
        let cascade = &self.arranged.cascade;
        match press.class() {
            KeyClass::Focus if !self.scopes.path_takes(KeyClass::Focus) => {
                let dir = if press.mods.contains(Modifiers::SHIFT) {
                    TabDir::Prev
                } else {
                    TabDir::Next
                };
                Some(Traversal {
                    domain: cascade
                        .tab_domain(self.focus.focused(), self.scopes.blocking_root(cascade)),
                    to: TraversalMove::Step(dir),
                })
            }
            KeyClass::Caret if press.mods == Modifiers::NONE => {
                let focused = self.focus.focused()?;
                // A group under an open menu stands still: the menu has the arrows.
                if self.silenced(cascade.endpoint(focused)?.plane) {
                    return None;
                }
                let group = cascade.arrow_group_of(focused)?;
                let to = match (group.axis, press.key) {
                    (Axis::Y, Key::ArrowDown) | (Axis::X, Key::ArrowRight) => {
                        TraversalMove::Step(TabDir::Next)
                    }
                    (Axis::Y, Key::ArrowUp) | (Axis::X, Key::ArrowLeft) => {
                        TraversalMove::Step(TabDir::Prev)
                    }
                    (_, Key::Home) => TraversalMove::End(TabEnd::First),
                    (_, Key::End) => TraversalMove::End(TabEnd::Last),
                    _ => return None,
                };
                let claimed = self
                    .scopes
                    .path_takes_within(KeyClass::Caret, group.id, cascade);
                (!claimed).then_some(Traversal {
                    domain: TabDomain::Within(group.id),
                    to,
                })
            }
            _ => None,
        }
    }

    /// Move focus to the Tab stop at `end` under `ancestor` at the end of this frame. See
    /// [`Recorder::set_focus_within`](crate::widget::Recorder::set_focus_within).
    pub(crate) const fn set_focus_within(&mut self, ancestor: WidgetId, end: TabEnd) {
        self.focus.enter_within(FocusEntry {
            within: ancestor,
            end,
            cause: FocusCause::Program,
        });
    }

    /// [`Self::set_focus_within`] for a key a widget read as a move of focus.
    pub(crate) const fn enter_focus_by_key(&mut self, ancestor: WidgetId, end: TabEnd) {
        self.focus.enter_within(FocusEntry {
            within: ancestor,
            end,
            cause: FocusCause::Keyboard,
        });
    }

    /// [`Self::set_focus`] for a key a widget read as a move of focus.
    pub(crate) const fn move_focus_by_key(&mut self, id: WidgetId) {
        self.focus.move_to(Some(id), FocusCause::Keyboard);
    }

    /// See [`Focus::acted_by_key`].
    pub(crate) const fn acted_by_key(&mut self) {
        self.focus.acted_by_key();
    }

    /// Currently focused widget id, or `None`. See [`Window::focused`](crate::Window::focused).
    #[inline]
    pub(crate) const fn focus(&self) -> Option<WidgetId> {
        self.focus.focused()
    }

    /// The composition, while the widget it arrived for still holds focus; a move this frame hides
    /// it, and [`Self::settle`] retires it.
    pub(crate) fn ime_preedit(&self) -> Option<ImePreedit<'_>> {
        self.ime.shown_to(self.focus.focused())
    }

    #[inline]
    pub(crate) const fn focus_visible(&self) -> bool {
        self.focus.visible()
    }

    /// Currently held modifier keys, and a watch of them. See
    /// [`Recorder::modifiers`](crate::widget::Recorder::modifiers).
    #[inline]
    pub(crate) const fn modifiers(&mut self) -> Modifiers {
        self.watch_keyboard(KeyboardWake::MODIFIER);
        self.keyboard.modifiers
    }

    /// [`Self::modifiers`] with no watch. See [`Recorder::peek_modifiers`](crate::widget::Recorder::peek_modifiers).
    #[inline]
    pub(crate) const fn peek_modifiers(&self) -> Modifiers {
        self.keyboard.modifiers
    }

    /// Pointer position in logical pixels (surface space), or `None` off-surface, and a watch of
    /// it. See [`Recorder::pointer_pos`](crate::widget::Recorder::pointer_pos).
    #[inline]
    pub(crate) const fn pointer_pos(&mut self) -> Option<Vec2> {
        self.watch_pointer(PointerWake::MOVE);
        self.pointer.pos
    }

    /// [`Self::pointer_pos`] with no watch. See
    /// [`Recorder::peek_pointer_pos`](crate::widget::Recorder::peek_pointer_pos).
    #[inline]
    pub(crate) const fn peek_pointer_pos(&self) -> Option<Vec2> {
        self.pointer.pos
    }

    /// The widget the pointer hovers, under every button's capture ([`Pointer::hovered`]).
    #[inline]
    pub(crate) fn hovered(&self) -> Option<WidgetId> {
        self.pointer.hovered(&self.arranged.cascade)
    }

    /// What [`Recorder::drop_target`](crate::widget::Recorder::drop_target) reads.
    #[inline]
    pub(crate) const fn drop_target(&self) -> Option<WidgetId> {
        self.pointer.drop_target()
    }

    fn hover_state(&self) -> HoverState {
        HoverState {
            hovered: self.hovered(),
            drop_target: self.drop_target(),
        }
    }

    #[inline]
    pub(crate) const fn set_focus_policy(&mut self, policy: FocusPolicy) {
        self.policies.focus = policy;
    }

    #[inline]
    pub(crate) const fn input_policy(&self) -> InputPolicy {
        self.policies.input
    }

    #[inline]
    pub(crate) const fn set_input_policy(&mut self, policy: InputPolicy) {
        self.policies.input = policy;
    }

    #[inline]
    pub(crate) const fn signal_since_last_frame(&self) -> InputSignal {
        self.signal_since_last_frame
    }

    /// Move keyboard focus to `id` now. See [`Recorder::set_focus`](crate::widget::Recorder::set_focus).
    #[inline]
    pub(crate) const fn set_focus(&mut self, id: WidgetId) {
        self.move_focus(Some(id));
    }

    /// Leave nothing focused. See [`Recorder::clear_focus`](crate::widget::Recorder::clear_focus).
    #[inline]
    pub(crate) const fn clear_focus(&mut self) {
        self.move_focus(None);
    }

    /// Move focus. Does not re-route this pass; see [`Scopes`].
    const fn move_focus(&mut self, id: Option<WidgetId>) {
        self.focus.move_to(id, FocusCause::Program);
    }

    pub(crate) fn withdraw_input_scope(&mut self, owner: WidgetId) {
        self.scopes.close(owner);
    }

    pub(crate) fn reclaim_input_scope(&mut self, owner: WidgetId) {
        self.scopes.reclaim(owner);
    }

    /// The state a warmup pass records against: no input, but this state's focus and policies. It
    /// takes the arranged frame, which the pass fills, and [`Self::adopt_warmup`] brings it back.
    pub(crate) fn warmup_scratch(&mut self) -> Self {
        Self {
            arranged: mem::take(&mut self.arranged),
            focus: self.focus.warmup_scratch(),
            policies: self.policies,
            ..Self::new()
        }
    }

    /// Take back the arranged frame a warmup pass filled, and keep the policies it set and the
    /// focus moves and scope withdrawals it recorded.
    pub(crate) fn adopt_warmup(&mut self, warmup: Self) {
        self.arranged = warmup.arranged;
        self.policies = warmup.policies;
        self.focus.adopt_warmup(&warmup.focus);
        self.scopes.adopt_closing(&warmup.scopes);
    }

    pub(crate) const fn watch_pointer(&mut self, flags: PointerWake) {
        self.watches.pointer_mask.insert(flags);
    }

    /// Declare interest in off-focus keyboard categories, as
    /// [`Recorder::keyboard_events`](crate::widget::Recorder::keyboard_events) does.
    #[inline]
    pub(crate) const fn watch_keyboard(&mut self, flags: KeyboardWake) {
        self.watches.keyboard_mask.insert(flags);
    }

    pub(crate) fn watch_shortcut(&mut self, shortcut: Shortcut) {
        self.watches.watch_shortcut(shortcut);
    }

    /// The raw keyboard stream as seen from `reader`'s plane; plane-gated only, to keep arrival
    /// order.
    pub(crate) fn keyboard_events_at(&self, reader: Plane) -> &[KeyPress] {
        if self.silenced(reader) {
            return &[];
        }
        &self.keyboard.presses
    }

    /// Whether an overlay's scope cuts `reader`'s plane off (strictly below, so its own body keeps
    /// reading).
    fn silenced(&self, reader: Plane) -> bool {
        self.scopes.silences(reader)
    }

    /// The pointer watch stream as seen from `reader`'s plane, gated like `keyboard_events`.
    /// Watches bypass hit-testing, so a `Main`-layer `SCROLL` watcher would otherwise keep
    /// receiving events under a modal.
    pub(crate) fn pointer_events_at(&self, reader: Plane) -> &[PointerEvent] {
        if self.silenced(reader) {
            return &[];
        }
        &self.pointer.events
    }

    /// Whether `shortcut` was pressed and granted to the scope `reader`'s parent sits in.
    pub(crate) fn shortcut_pressed_at(&mut self, reader: KeyReader, shortcut: Shortcut) -> bool {
        self.watches.watch_shortcut(shortcut);
        self.granted_presses(reader)
            .any(|press| shortcut.matches(press))
    }

    /// How many presses match `shortcut`, OS repeats among them, granted as
    /// [`Self::shortcut_pressed_at`] says.
    pub(crate) fn shortcut_presses_at(&mut self, reader: KeyReader, shortcut: Shortcut) -> u32 {
        self.watches.watch_shortcut(shortcut);
        self.granted_presses(reader)
            .map(|press| u32::from(shortcut.matches(press)))
            .sum()
    }

    /// Whether `shortcut` was pressed and granted to `owner` itself ([`Scopes::grants`]).
    pub(crate) fn shortcut_granted_to(&mut self, owner: WidgetId, shortcut: Shortcut) -> bool {
        self.watches.watch_shortcut(shortcut);
        self.keyboard
            .presses
            .iter()
            .any(|press| shortcut.matches(*press) && self.scopes.grants(press.class(), owner))
    }

    /// Whether `key` was pressed, whatever the modifiers, and granted to the scope `reader`'s
    /// parent sits in.
    pub(crate) fn key_pressed_at(&mut self, reader: KeyReader, key: Key) -> bool {
        self.watches.watch_key(key);
        self.granted_presses(reader)
            .any(|press| press.key.same_key(key))
    }

    /// Whether a key of `class` went down this frame, whatever its key and modifiers, and is
    /// granted to the scope `reader`'s parent sits in. An OS repeat is no strike: a held key
    /// activates once, though the scope still takes its repeats. Watches nothing, as its reader is
    /// focused.
    pub(crate) fn class_struck_at(&mut self, reader: KeyReader, class: KeyClass) -> bool {
        self.granted_presses(reader)
            .any(|press| !press.repeat && press.class() == class)
    }

    /// This frame's presses granted to the scope `reader`'s parent sits in, in arrival order.
    fn granted_presses(&mut self, reader: KeyReader) -> impl Iterator<Item = KeyPress> {
        let presses: &[KeyPress] = if self.scopes.silences(reader.plane) {
            &[]
        } else {
            &self.keyboard.presses
        };
        let scope = if presses.is_empty() {
            None
        } else {
            self.scopes.reader(reader.parent, &self.arranged.cascade)
        };
        let scopes = &self.scopes;
        presses
            .iter()
            .copied()
            .filter(move |press| scopes.reaches(press.class(), scope))
    }

    /// Whether `key` is down now, whatever the modifiers. A fact of the keyboard, as the
    /// modifiers are, so not routed.
    pub(crate) fn key_held(&mut self, key: Key) -> bool {
        self.watches.watch_key(key);
        self.keyboard.is_held(key)
    }

    /// Whether a key is down, or a button pressed on a widget.
    pub(crate) fn is_held(&self) -> bool {
        self.keyboard.holds_any() || self.pointer.any_press()
    }

    /// Whether `key` came up this frame, or was held when the surface lost the keyboard.
    pub(crate) fn key_released(&mut self, key: Key) -> bool {
        self.watches.watch_key(key);
        self.keyboard.was_released(key)
    }

    /// Every edge the pointer produced this frame, widget by widget, from the same capture state
    /// as [`Recorder::response_for`](crate::widget::Recorder::response_for). A widget the arranged
    /// frame holds disabled has none: the press still latched on it, so nothing behind it takes the
    /// input.
    #[inline]
    pub(crate) fn pointer_actions(&self) -> impl Iterator<Item = PointerAction> + '_ {
        let cascade = &self.arranged.cascade;
        let disabled = move |id| {
            cascade
                .endpoint(id)
                .is_some_and(|at| cascade.entry(at).disabled)
        };
        PointerButton::ALL.into_iter().flat_map(move |button| {
            self.pointer
                .capture(button)
                .edges(button)
                .filter(move |action| !disabled(action.id))
        })
    }

    /// Push a pointer event; returns whether it should wake the next frame. An off-surface press
    /// wakes even with no `pos`, but the event is pushed only when there is a position.
    fn push_pointer_event(
        &mut self,
        sense: PointerWake,
        pos: Option<Vec2>,
        make: impl FnOnce(Vec2) -> PointerEvent,
    ) -> bool {
        if !self.watches.pointer_mask.contains(sense) {
            return false;
        }
        if let Some(pos) = pos {
            self.pointer.events.push(make(pos));
        }
        true
    }

    /// Push `Leave`, which belongs to no single watch class and carries no position.
    fn push_unclassed(&mut self, event: PointerEvent) -> bool {
        if self.watches.pointer_mask.is_empty() {
            return false;
        }
        self.pointer.events.push(event);
        true
    }

    /// Accumulate one scroll delta on the current targets and wake watchers.
    fn on_scroll(&mut self, wheel: WheelDelta) -> EventOutcome {
        let mut delivered = false;
        for share in self
            .pointer
            .targets
            .scroll
            .route(wheel)
            .into_iter()
            .flatten()
        {
            let delta = self.pointer.delta_mut(share.target);
            delta.wheel += share.delta;
            delivered = true;
        }
        let watched = self.push_positioned(PointerWake::SCROLL, |pos| PointerEvent::Scroll {
            pos,
            delta: wheel,
        });
        if delivered || watched {
            self.queue.note_delta();
        }
        EventOutcome::repaint(delivered || watched)
    }

    /// Push for position-routed events (scroll, pinch); they wake only with a pointer on the
    /// surface.
    fn push_positioned(
        &mut self,
        wake: PointerWake,
        make: impl FnOnce(Vec2) -> PointerEvent,
    ) -> bool {
        self.pointer.pos.is_some() && self.push_pointer_event(wake, self.pointer.pos, make)
    }

    /// Feed a palantir-native input event, hit-tested against this frame's latest cascade.
    /// `double_click` is how soon a second press on the same target chains a run; the host shares
    /// it among its windows. Refused: a field on `Input`, which cannot read the settings. `now` is
    /// the arrival time on the host's clock.
    pub(crate) fn on_input(
        &mut self,
        event: InputEvent<'_>,
        double_click: Duration,
        now: Duration,
    ) -> InputDelta {
        if !event.is_valid() {
            return InputDelta::default();
        }
        let crossed = self.queue.note_arrival(&event, self.pointer.pos);
        if self.queue.is_empty() {
            if self.ready(&event) {
                return self.apply(event, double_click, now);
            }
            self.wait_out_lost_release(&event);
        }
        if self.queue.is_full() {
            while let Some(held) = self.queue.front() {
                self.queue.pop_front();
                self.cut_lost_release(&held.event);
                self.apply_held(held, double_click);
            }
            self.cut_lost_release(&event);
            self.apply(event, double_click, now);
        } else {
            self.queue.defer(event, now, crossed);
        }
        InputDelta {
            repaint_requested: true,
        }
    }

    /// Where `event` shows a lost release, cut that gesture off. A flush does so as it applies
    /// `event` ([`InputQueue::is_full`]), so the cut and the press share a frame.
    fn cut_lost_release(&mut self, event: &InputEvent<'_>) {
        if let Some(button) = self.lost_release(event) {
            let outcome = self.cut_gesture(button);
            self.raise(outcome);
        }
    }

    /// The button whose release `event` shows was lost: a press of a button still held.
    const fn lost_release(&self, event: &InputEvent<'_>) -> Option<PointerButton> {
        match *event {
            InputEvent::PointerPressed { button, .. }
                if self.pointer.capture(button).is_pressed() =>
            {
                Some(button)
            }
            _ => None,
        }
    }

    /// End `button`'s held press, if any, as a cut-off gesture, not as a release that hit-tests a
    /// click nobody made; its end is an edge of the frame it lands in.
    fn cut_gesture(&mut self, button: PointerButton) -> EventOutcome {
        let Some(kind) = self.pointer.capture_mut(button).abandon_press() else {
            return EventOutcome::default();
        };
        self.note_release(button, kind);
        EventOutcome {
            repaint: true,
            settles: kind.is_action(),
        }
    }

    /// `button`'s press ended this frame as `kind`.
    const fn note_release(&mut self, button: PointerButton, kind: ReleaseKind) {
        self.queue.note_capture(button);
        if kind.is_action() {
            self.queue.note_action();
        }
    }

    /// [`Self::cut_lost_release`] for an `event` [`Self::ready`] refused, as soon as a cancel may
    /// land, so the frame before the one `event` waits for sees the gesture's end.
    fn wait_out_lost_release(&mut self, event: &InputEvent<'_>) {
        if self
            .lost_release(event)
            .is_some_and(|button| self.queue.admits(&InputEvent::PointerCanceled(button)))
        {
            self.cut_lost_release(event);
        }
    }

    fn apply_held(&mut self, held: HeldEvent, double_click: Duration) {
        // Out for the call: `apply` holds no event, so it writes no text.
        let text = mem::take(&mut self.queue.text);
        let event = held.event.with_text(&text[held.text.range()]);
        self.apply(event, double_click, held.at);
        self.queue.text = text;
    }

    /// Whether `event` applies this frame (see [`InputQueue`]): the queue admits it, and it is no
    /// press after a lost release, which waits a frame so its gesture's end is seen.
    fn ready(&self, event: &InputEvent<'_>) -> bool {
        self.queue.admits(event) && self.lost_release(event).is_none()
    }

    /// Admit the events the queue held for the frame starting now, a frame's worth, in order.
    /// Returns whether input owes the next frame.
    pub(crate) fn admit_held(&mut self, double_click: Duration) -> bool {
        self.queue.next_frame();
        // An eviction's release edge (see `settle`) belongs to the frame starting now, so that
        // button's next change waits a frame, as after any release.
        for button in PointerButton::ALL {
            if let Some(kind) = self.pointer.capture(button).ended() {
                self.note_release(button, kind);
            }
        }
        while let Some(held) = self.queue.front() {
            if !self.ready(&held.event) {
                self.wait_out_lost_release(&held.event);
                break;
            }
            self.queue.pop_front();
            self.apply_held(held, double_click);
        }
        self.signal_since_last_frame >= self.policies.input.record_threshold()
            || !self.queue.is_empty()
    }

    /// Apply `event`, which the queue admitted, and say whether it asks for a frame.
    fn apply(
        &mut self,
        event: InputEvent<'_>,
        double_click: Duration,
        now: Duration,
    ) -> InputDelta {
        // Past the screen above the event is at least `Inert`, enough to force a record under
        // `InputPolicy::Always`.
        self.signal_since_last_frame.raise(InputSignal::Inert);
        let outcome = match event {
            InputEvent::PointerMoved(p) => self.on_pointer_moved(p),
            InputEvent::PointerLeft => self.on_pointer_left(),
            InputEvent::PointerPressed { button, kind } => {
                self.on_pointer_pressed(button, kind, double_click, now)
            }
            InputEvent::PointerReleased(button) => self.on_pointer_released(button),
            InputEvent::PointerCanceled(button) => self.cut_gesture(button),
            InputEvent::Scroll(wheel) => self.on_scroll(wheel),
            InputEvent::Pinch(factor) => self.on_pinch(factor),
            InputEvent::KeyDown {
                key,
                repeat,
                physical,
                text,
            } => self.on_key_down(KeyPress {
                key,
                mods: self.keyboard.modifiers,
                repeat,
                physical,
                text,
            }),
            InputEvent::ImeCommit(text) => self.on_ime_commit(text),
            InputEvent::ImePreedit(preedit) => {
                self.ime.compose(preedit, self.focus.focused());
                EventOutcome::repaint(self.ime.owner.is_some())
            }
            InputEvent::KeyUp { key } => {
                EventOutcome::repaint(self.keyboard.release(key, &self.watches))
            }
            InputEvent::SurfaceFocusLost => self.on_surface_focus_lost(),
            InputEvent::ModifiersChanged(m) => {
                self.keyboard.modifiers = m;
                EventOutcome::repaint(self.watches.keyboard_mask.contains(KeyboardWake::MODIFIER))
            }
        };
        self.raise(outcome);
        InputDelta {
            repaint_requested: outcome.repaint,
        }
    }

    fn raise(&mut self, outcome: EventOutcome) {
        if outcome.repaint {
            self.signal_since_last_frame.raise(InputSignal::Repaint);
        }
        self.frame_had_action |= outcome.settles;
    }

    fn on_pointer_moved(&mut self, p: Vec2) -> EventOutcome {
        let prev = self.pointer.targets;
        let motions = self.pointer.move_to(p);
        for button in PointerButton::ALL {
            match motions[button.idx()] {
                PressMotion::Still => {}
                PressMotion::Latched => self.queue.note_capture(button),
                PressMotion::Traveled => self.queue.note_travel(button),
            }
        }
        self.refresh_pointer_targets();
        let move_watched = self.push_pointer_event(PointerWake::MOVE, Some(p), PointerEvent::Moved);
        EventOutcome {
            repaint: self.pointer.targets != prev || self.pointer.any_press() || move_watched,
            settles: motions.contains(&PressMotion::Latched),
        }
    }

    fn on_pointer_left(&mut self) -> EventOutcome {
        let observable = self.pointer.targets.any() || self.pointer.any_press();
        self.pointer.pos = None;
        self.refresh_pointer_targets();
        let pointer_watched = self.push_unclassed(PointerEvent::Left);
        EventOutcome::repaint(observable || pointer_watched)
    }

    fn on_pointer_pressed(
        &mut self,
        button: PointerButton,
        kind: PointerKind,
        double_click: Duration,
        now: Duration,
    ) -> EventOutcome {
        let pointer_pos = self.pointer.pos;
        let targets = pointer_pos.map(|p| self.arranged.cascade.hit_test_press(p));
        let hit = targets.and_then(|t| t.click);
        let buttons_watched = self.push_pointer_event(PointerWake::BUTTONS, pointer_pos, |pos| {
            PointerEvent::Pressed { pos, button }
        });
        for (idx, cap) in self.pointer.captures.iter_mut().enumerate() {
            if idx != button.idx() {
                cap.break_run();
            }
        }
        let cap = self.pointer.capture_mut(button);
        debug_assert!(
            !cap.is_pressed(),
            "a press of a held button ends the lost capture before it applies",
        );
        match hit.zip(pointer_pos) {
            Some((target, pos)) => {
                cap.begin_press(target, pos, kind, now, double_click);
                self.queue.note_capture(button);
            }
            None => cap.break_run(),
        }
        if buttons_watched {
            self.queue.note_delta();
        }
        // Focus updates on the left button only, via a separate hit test (focusability is
        // independent of clickability).
        let focus_shown = if button == PointerButton::Left {
            let next = match (targets.and_then(|t| t.focus), self.policies.focus) {
                (Some(id), _) => Some(id),
                (None, FocusPolicy::ClearOnMiss) => None,
                (None, FocusPolicy::PreserveOnMiss) => self.focus.focused(),
            };
            self.focus
                .press(next, hit.map(|target| target.id), &self.arranged.cascade)
        } else {
            self.focus.hide_ring()
        };
        // A press on inert surface is a no-op, so `OnDelta` stays on the paint-anim path.
        EventOutcome {
            repaint: hit.is_some() || focus_shown || buttons_watched,
            settles: buttons_watched,
        }
    }

    fn on_pointer_released(&mut self, button: PointerButton) -> EventOutcome {
        let pointer_pos = self.pointer.pos;
        let cascade = &self.arranged.cascade;
        let kind = self
            .pointer
            .capture_mut(button)
            .release_on(|| Some(cascade.hit_test_press(pointer_pos?).click?.id));
        if let Some(kind) = kind {
            self.note_release(button, kind);
        }
        let buttons_watched = self.push_pointer_event(PointerWake::BUTTONS, pointer_pos, |pos| {
            PointerEvent::Released { pos, button }
        });
        if buttons_watched {
            self.queue.note_delta();
        }
        EventOutcome {
            repaint: kind.is_some() || buttons_watched,
            settles: kind.is_some_and(ReleaseKind::is_action) || buttons_watched,
        }
    }

    fn on_pinch(&mut self, factor: ZoomFactor) -> EventOutcome {
        let target = self.pointer.targets.pinch;
        if let Some(target) = target {
            let delta = self.pointer.delta_mut(target);
            delta.zoom = delta.zoom.combine(factor);
        }
        let watched = self.push_positioned(PointerWake::PINCH, |pos| PointerEvent::Pinch {
            pos,
            factor,
        });
        if target.is_some() || watched {
            self.queue.note_delta();
        }
        EventOutcome::repaint(target.is_some() || watched)
    }

    fn on_key_down(&mut self, press: KeyPress) -> EventOutcome {
        let KeyPress {
            key,
            repeat,
            physical,
            text,
            ..
        } = press;
        // Held whether or not anyone reads the press: a later frame may ask.
        self.keyboard.hold(HeldKey { key, physical }, repeat);
        // Wake when a focused widget would consume the key, a chord watcher asked for it, or a
        // `KeyboardWake::KEY` watcher records raw keys. A bare modifier wakes only a watcher that
        // asked, as widgets get modifier state via `ModifiersChanged`.
        let bare_modifier = input_queue::is_bare_modifier(key, text);
        let class = press.class();
        let traverses = class == KeyClass::Focus && self.arranged.cascade.has_tab_stop();
        let observable = (self.focus.focused().is_some() && !bare_modifier)
            || traverses
            || self.watches.matches_press(press)
            || self.watches.keyboard_mask.contains(KeyboardWake::KEY);
        if observable {
            self.keyboard.presses.push(press);
            let acts = !press.types_text()
                || class == KeyClass::Space && {
                    self.scopes
                        .resolve(self.focus.focused(), &self.arranged.cascade);
                    self.scopes.space_acts()
                };
            let role = if acts {
                KeyRole::Commands
            } else {
                KeyRole::Types
            };
            self.queue.note_key(press, role);
        }
        EventOutcome::settle(observable)
    }

    /// Committed text, typed in place among the presses; the composition it replaces ends.
    fn on_ime_commit(&mut self, text: &str) -> EventOutcome {
        self.ime.end();
        let observable = self.focus.focused().is_some();
        if observable {
            self.keyboard.type_text(text);
            self.queue.note_text();
        }
        EventOutcome::settle(observable)
    }

    fn on_surface_focus_lost(&mut self) -> EventOutcome {
        // The platform stops reporting modifiers while another surface is focused, so a
        // stale value is not observable.
        let mut outcome = EventOutcome::repaint(
            self.keyboard.modifiers != Modifiers::NONE || !self.ime.text.is_empty(),
        );
        outcome.repaint |= self.keyboard.lose_surface(&self.watches);
        for button in PointerButton::ALL {
            let cut = self.cut_gesture(button);
            outcome.repaint |= cut.repaint;
            outcome.settles |= cut.settles;
        }
        // The input method's composition belongs to the surface that had the keyboard.
        self.ime.retire();
        outcome
    }

    /// Read and reset [`Self::frame_had_action`]; the frame loop uses it to decide on a discarded
    /// pre-pass.
    pub(crate) fn take_action_flag(&mut self) -> bool {
        mem::take(&mut self.frame_had_action)
    }

    /// Clear this frame's edges and signals without touching cascade-dependent state, so a
    /// second pass sees no click fire twice.
    pub(crate) fn clear_edges(&mut self) {
        self.pointer.end_frame();
        self.keyboard.end_frame();
        self.signal_since_last_frame = InputSignal::None;
        self.frame_had_action = false;
    }

    /// Re-resolve what the pointer hits. Also routes the held pointer after cold-start warmup,
    /// whose events hit an empty cascade.
    pub(crate) fn refresh_pointer_targets(&mut self) {
        self.pointer.retarget(&self.arranged.cascade);
    }

    /// The scale the arranged layout and every position kept here are in; `None` before the first
    /// layout.
    pub(crate) fn arranged_scale(&self) -> Option<f32> {
        Some(self.arranged.cascade.key?.scale_factor())
    }

    /// The arranged layout went from `from` to `to` physical px a logical one: say every position
    /// kept in logical px again in the new ones, as the pointer stands still on the surface.
    /// Refused: a move fed before the frame, which reads a new point against the old layout and
    /// turns a still press into a drag.
    pub(crate) fn restate_scale(&mut self, from: f32, to: f32) {
        let ratio = from / to;
        self.pointer.restate(ratio);
        self.queue.restate(ratio);
    }

    /// Once-per-frame close-out after the final record pass: recompute hover, drop transient flags,
    /// cut a press on a widget that left the tree or shows no more, as focus drops it. Returns
    /// whether the pointer now stands otherwise than that pass read it: over another widget or, in a
    /// drag, another drop target, as its own layout moved what lies under it; or, for a watcher of
    /// its moves or a held press, at another place, as a new scale says it.
    #[must_use]
    pub(crate) fn settle(&mut self) -> bool {
        self.clear_edges();
        self.scopes.end_frame();
        // `modifiers` persists: a held shift must stay `true` across frames.
        //
        // The cut ends a capture through the same call a release does; dropping the press alone
        // would skip `Drag::Cut`, losing the commit of `Slider` and `DragValue`.
        for cap in &mut self.pointer.captures {
            let vanished = cap
                .pressed_on()
                .is_some_and(|target| !self.arranged.cascade.shows(target));
            if vanished && let Some(kind) = cap.abandon_press() {
                // The release edge belongs to the next frame; raise the signal so it records
                // instead of dropping the edge.
                self.signal_since_last_frame.raise(InputSignal::Repaint);
                self.frame_had_action |= kind.is_action();
            }
        }
        if self.focus.reconcile(&self.arranged.cascade) {
            // The next frame records against the new focus (ring, scope path), so it must not
            // repaint the retained tree.
            self.signal_since_last_frame.raise(InputSignal::Repaint);
        }
        // A composition hidden by a focus move would come back when focus does.
        if self.ime.owner != self.focus.focused() {
            self.ime.retire();
        }
        self.refresh_pointer_targets();
        let place_read =
            self.watches.pointer_mask.contains(PointerWake::MOVE) || self.pointer.any_press();
        self.hover_state() != self.hover_read || place_read && self.pointer.pos != self.pointer_read
    }

    /// True when focus sits on `ancestor` or in its subtree, per the arranged frame.
    #[inline]
    pub(crate) fn is_focus_within(&self, ancestor: WidgetId) -> bool {
        self.focus
            .focused()
            .is_some_and(|focused| self.arranged.cascade.is_within(focused, ancestor))
    }

    /// See [`Focus::returns_into`].
    #[inline]
    pub(crate) fn focus_returns_into(&self, ancestor: WidgetId) -> bool {
        self.focus.returns_into(ancestor, &self.arranged.cascade)
    }

    /// See [`Focus::holds_keys`].
    #[inline]
    pub(crate) fn holds_keys(&self, id: WidgetId) -> bool {
        self.focus.holds_keys(id, &self.arranged.cascade)
    }

    /// True when the pointer's hover target is `ancestor` or in its subtree, per the arranged
    /// frame.
    #[inline]
    pub(crate) fn is_hover_within(&self, ancestor: WidgetId) -> bool {
        self.hovered()
            .is_some_and(|hovered| self.arranged.cascade.is_within(hovered, ancestor))
    }

    /// True when the drop target is `ancestor` or in its subtree, per the arranged frame.
    #[inline]
    pub(crate) fn is_drop_within(&self, ancestor: WidgetId) -> bool {
        self.drop_target()
            .is_some_and(|target| self.arranged.cascade.is_within(target, ancestor))
    }

    fn scroll_delta_for(&self, id: WidgetId) -> ScrollDelta {
        self.pointer.delta(id).copied().unwrap_or_default()
    }

    /// Snapshot into [`Self::frame_quiescent`] whether any widget can hold non-default interaction
    /// state. `focused` is excluded because [`crate::widget::Recorder::set_focus`] can set it mid-record. The
    /// pointer test covers the routed targets, so the fast path opens only while the pointer is
    /// off the surface.
    fn snapshot_frame_quiescent(&mut self) {
        debug_assert!(
            self.pointer.pos.is_some() || !self.pointer.targets.any(),
            "a routed target outlived the pointer, so `pointer_pos.is_none()` \
             no longer answers for it",
        );
        self.frame_quiescent = self.pointer.pos.is_none()
            && self.pointer.target_deltas.is_empty()
            && self
                .pointer
                .captures
                .iter()
                .all(|c| !c.is_pressed() && c.ended().is_none());
    }

    /// `id`'s response, where the arranged frame holds it, which the reading pass resolved at
    /// `resolved_at` ([`Cascade::endpoint_at`](crate::cascade::Cascade::endpoint_at)).
    pub(crate) fn response(&self, id: WidgetId, resolved_at: usize) -> Response {
        let at = self.arranged.cascade.endpoint_at(id, resolved_at);
        // Geometry half, needed every frame. `entries` is AoS so the fields share a cache line.
        let entry = at.map(|at| *self.arranged.cascade.entry(at));
        let rect = entry.map(|e| e.rect);
        let layout_rect = at.map(|at| self.arranged.layout.arranged_rect(at));
        let transform = entry.map_or(TranslateScale::IDENTITY, |e| e.transform);
        // Cascade flattens parent-disabled into each entry: effective ancestor-or-self disabled,
        // one frame stale.
        let disabled = entry.is_some_and(|e| e.disabled);

        // Built once so a new field cannot be filled on one path and defaulted on the other.
        // `focused` is read live since `set_focus` can run after `frame_quiescent`.
        let mut state = Response {
            rect,
            layout_rect,
            transform,
            disabled,
            focused: self.focus.focused() == Some(id),
            ..Response::idle(id)
        };

        // On a quiescent frame every remaining field is default; skip the capture scan and
        // scroll/zoom lookups.
        if self.frame_quiescent {
            return state;
        }

        state.pointer_over = self.pointer.hovers(id, &self.arranged.cascade);

        for button in PointerButton::ALL {
            *state.button_mut(button) = self.pointer.capture(button).button_state(id, transform);
        }

        state.scroll = self.scroll_delta_for(id);
        state.pointer_local = self
            .pointer
            .pos
            .zip(layout_rect)
            .map(|(pointer, layout)| pointer_in_widget_space(pointer, layout.min, transform));

        state
    }
}

/// Read by a harness to know what it already fed.
impl Input {
    /// Whether input waits for a later frame (one change of a kind per frame).
    pub(crate) const fn has_held_input(&self) -> bool {
        !self.queue.is_empty()
    }

    /// The modifier set once every held event has landed; the live `modifiers` lags what a
    /// feeder already sent.
    pub(crate) fn modifiers_after_held_input(&self) -> Modifiers {
        self.queue
            .last_held_modifiers()
            .unwrap_or(self.keyboard.modifiers)
    }

    /// The pointer's position once every held event has landed, where a press sent now goes down.
    pub(crate) fn pointer_pos_after_held_input(&self) -> Option<Vec2> {
        self.queue.pointer_pos_after(self.pointer.pos)
    }

    /// How many more events may wait before the queue flushes ([`InputQueue::is_full`]).
    pub(crate) fn held_input_room(&self) -> usize {
        self.queue.room()
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::input::Input;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::input::scroll_targets::ScrollTargets;

    /// Routing state the widget suites assert on.
    impl Input {
        pub(crate) const fn scroll_targets(&self) -> ScrollTargets {
            self.pointer.targets.scroll
        }

        pub(crate) const fn pinch_target(&self) -> Option<WidgetId> {
            self.pointer.targets.pinch
        }
    }
}

#[cfg(test)]
mod tests;
