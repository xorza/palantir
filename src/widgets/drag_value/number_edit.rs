//! What a [`DragValue`](crate::DragValue) does with its input, ahead of the record: [`NumberDrag`],
//! the chip's, and [`TypesNumber`], its open editor's.

use std::mem;

use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::key_class::KeyClass;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::pointer::PointerButton;
use crate::ui::edit::Edit;
use crate::ui::edit_end::EditEnd;
use crate::ui::handler::HandlerCtx;
use crate::ui::recorder::Recorder;
use crate::ui::widget_input::WidgetInput;
use crate::widgets::axis_keys::{self, AxisKeys, Travel};
use crate::widgets::bound_num::{Num, Numeric, StoreRule, TravelRule};
use crate::widgets::text_edit::TextEdit;
use crate::widgets::text_edit::text_event::TextEvent;

/// One exclusive interaction per [`DragValue`](crate::DragValue) id: a live [`Scrub`], or an open
/// editor, which shows until its session ends, as [`EditableLabel`](crate::EditableLabel)'s does.
#[derive(Clone, Copy, Debug, Default)]
pub(super) enum DragValueState {
    #[default]
    Idle,
    Scrubbing(Scrub),
    /// The gesture is `None` until the first edit of the text, and again after a commit the edit goes
    /// on from: the editor then shows what the app writes and writes nothing itself.
    Editing(Option<Gesture>),
}

impl DragValueState {
    /// Open the editor. A live scrub ends in it, one gesture with what is typed.
    pub(super) fn open(&mut self) {
        *self = match mem::take(self) {
            Self::Idle => Self::Editing(None),
            Self::Scrubbing(scrub) => Self::Editing(Some(scrub.gesture)),
            open @ Self::Editing(_) => open,
        };
    }

    /// What the gesture under way reached, which shows in place of the app's value.
    pub(super) const fn reached(&self) -> Option<Num> {
        match self {
            Self::Scrubbing(Scrub { gesture, .. }) | Self::Editing(Some(gesture)) => {
                Some(gesture.now)
            }
            Self::Idle | Self::Editing(None) => None,
        }
    }

    pub(super) const fn is_editing(&self) -> bool {
        matches!(self, Self::Editing(_))
    }
}

/// A run of values with one commit at its end. The widget shows them until then, as an app that
/// takes the commits alone holds its own value.
#[derive(Clone, Copy, Debug)]
pub(super) struct Gesture {
    /// The stored bits it began from, which a cancel restores and a commit is a change from.
    start: Num,
    /// What it last gave.
    now: Num,
}

impl Gesture {
    const fn from(value: Num) -> Self {
        Self {
            start: value,
            now: value,
        }
    }

    fn reach<T: Numeric>(&mut self, mut value: T, edits: &mut Vec<Edit<T>>) {
        let now = value.bind().stored();
        if now != self.now {
            self.now = now;
            edits.push(Edit::Changed(value));
        }
    }

    fn commit<T: Numeric>(self, mut value: T, edits: &mut Vec<Edit<T>>) {
        if self.now != self.start {
            value.bind().store(self.now);
            edits.push(Edit::Committed(value));
        }
    }

    /// Give the value it began from back.
    fn cancel<T: Numeric>(mut self, mut value: T, edits: &mut Vec<Edit<T>>) {
        value.bind().store(self.start);
        self.reach(value, edits);
    }
}

/// A live scrub. Travel is retained, not the produced value: a move adds to where it began.
#[derive(Clone, Copy, Debug)]
pub(super) struct Scrub {
    gesture: Gesture,
    travel: f32,
    /// What the drag's own travel lacks after a change of scale: the drag keeps what it carries
    /// under the pointer, and the value stands where it was.
    carried: f32,
    /// The scale `travel` was read at.
    scale: Option<f32>,
}

impl Scrub {
    /// Read the drag's own travel `dragged`, in the px of the arranged `scale`. The input tells a held
    /// drag of a new scale with the pointer where it was.
    fn follow(&mut self, dragged: f32, scale: Option<f32>) {
        if self.scale != scale {
            self.carried = self.travel - dragged;
            self.scale = scale;
        }
        self.travel = dragged + self.carried;
    }

    /// `value` where the scrub stands, back at its start the one it began from, untouched: a store
    /// would round away its digits past the decimals.
    fn value<T: Numeric>(&self, mut value: T, rule: NumberRule) -> T {
        let mut bound = value.bind();
        if self.travel == 0.0 {
            bound.store(self.gesture.start);
        } else {
            let offset = f64::from(self.travel) * rule.speed;
            bound.commit_drag(self.gesture.start, offset, rule.store());
        }
        value
    }
}

/// How the number moves and what it may be.
#[derive(Clone, Copy, Debug)]
pub(super) struct NumberRule {
    pub(super) speed: f64,
    pub(super) min: f64,
    pub(super) max: f64,
    pub(super) step: Option<f64>,
    pub(super) decimals: usize,
}

impl NumberRule {
    const fn store(self) -> StoreRule {
        StoreRule::new(self.min, self.max, self.decimals).step(self.step)
    }
}

/// Scrubs, steps and opens the chip `id`, which shows `value`.
#[derive(Debug)]
pub(super) struct NumberDrag<T> {
    pub(super) id: WidgetId,
    pub(super) value: T,
    pub(super) rule: NumberRule,
    pub(super) editable: bool,
}

impl<T: Numeric> NumberDrag<T> {
    fn key(
        &mut self,
        press: KeyPress,
        state: &mut DragValueState,
        ctx: &mut HandlerCtx<'_, Edit<T>>,
    ) {
        let erases = matches!(press.key, Key::Backspace | Key::Delete);
        match press.class() {
            _ if state.is_editing() => {}
            KeyClass::Enter if self.editable && !press.repeat => state.open(),
            // A space is its own class, as a spin button doesn't type it.
            KeyClass::Text if self.editable && (erases || !press.text.is_empty()) => {
                state.open();
                if let DragValueState::Editing(Some(gesture)) = state {
                    self.value.bind().store(gesture.now);
                }
                TextEdit::open(
                    ctx.commands,
                    self.id,
                    self.value.bind().edit_text().to_string(),
                );
                ctx.commands.type_into(self.id, press.text.as_str());
            }
            // A scrub owns the value: its next step would take the key's back.
            _ if matches!(state, DragValueState::Scrubbing(_)) => {}
            _ => {
                let mut bound = self.value.bind();
                let step = bound.arrow_step(self.rule.step, 0.0, self.rule.decimals);
                let keys = TravelRule {
                    step,
                    page: f64::from(axis_keys::COARSE) * step,
                    min: self.rule.min,
                    max: self.rule.max,
                };
                let travel = Travel::of(press, AxisKeys::SPIN_BUTTON);
                if bound.commit_travel(travel, keys, self.rule.store()) {
                    Edit::step(self.value, ctx.events);
                }
            }
        }
    }

    /// Take the input of the chip.
    pub(super) fn take_input(mut self, ui: &mut Recorder) {
        ui.handle_input(self.id, self.id, move |state, input, ctx| {
            self.update(state, input, ctx);
        });
    }

    fn update(
        &mut self,
        state: &mut DragValueState,
        input: WidgetInput<'_>,
        ctx: &mut HandlerCtx<'_, Edit<T>>,
    ) {
        let window = ctx.window;
        match input {
            // Left-button scrub only: other buttons' drags (context menu, canvas pan) must neither
            // move nor commit.
            WidgetInput::Drag(PointerButton::Left, drag) => {
                let scale = window.arranged_scale();
                if matches!(state, DragValueState::Idle) && !window.is_disabled(self.id) {
                    *state = DragValueState::Scrubbing(Scrub {
                        gesture: Gesture::from(self.value.bind().stored()),
                        travel: 0.0,
                        carried: 0.0,
                        scale,
                    });
                }
                let DragValueState::Scrubbing(scrub) = state else {
                    return;
                };
                // One that ends on a chip disabled since is dropped.
                if !window.is_disabled(self.id) {
                    scrub.follow(drag.travel.x, scale);
                    self.value = scrub.value(self.value, self.rule);
                    scrub.gesture.reach(self.value, ctx.events);
                    if drag.ended() {
                        scrub.gesture.commit(self.value, ctx.events);
                    }
                }
                if drag.ended() {
                    *state = DragValueState::Idle;
                }
            }
            WidgetInput::Click(PointerButton::Left, _) if self.editable => state.open(),
            WidgetInput::Key(&press) => self.key(press, state, ctx),
            // The editor was asked for since the last record, and did not show.
            WidgetInput::End(end) if !TextEdit::in_session(window, self.id) => {
                if let DragValueState::Editing(gesture) = mem::take(state)
                    && let Some(gesture) = gesture
                {
                    match end {
                        EditEnd::Canceled => gesture.cancel(self.value, ctx.events),
                        EditEnd::Submitted | EditEnd::Blurred => {
                            gesture.commit(self.value, ctx.events);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// Reads the number out of the editor's text, as the editor of the drag value `id` that shows
/// `value` changes it: every edit is a value, as egui's `update_while_editing` and Qt's
/// `keyboardTracking` default to
/// (<https://docs.rs/egui/latest/egui/widgets/struct.DragValue.html>), and a text that is no number
/// is the value the edit began from.
#[derive(Debug)]
pub(super) struct TypesNumber<T> {
    pub(super) id: WidgetId,
    pub(super) value: T,
    pub(super) rule: NumberRule,
}

impl<T: Numeric> TypesNumber<T> {
    pub(super) fn handle(
        &mut self,
        state: &mut DragValueState,
        event: TextEvent,
        ctx: &mut HandlerCtx<'_, Edit<T>>,
    ) {
        let DragValueState::Editing(gesture) = state else {
            return;
        };
        match event {
            TextEvent::Changed => {
                let mut bound = self.value.bind();
                let gesture = gesture.get_or_insert(Gesture::from(bound.stored()));
                bound.store(gesture.now);
                let text = TextEdit::draft(ctx.window, self.id).unwrap_or_default();
                match bound.parse(text) {
                    Some(typed) => bound.commit_typed(typed, self.rule.store()),
                    None => bound.store(gesture.start),
                };
                gesture.reach(self.value, ctx.events);
            }
            TextEvent::Committed => {
                if let Some(gesture) = gesture.take() {
                    self.value.bind().store(gesture.now);
                    gesture.commit(self.value, ctx.events);
                }
            }
            TextEvent::Ended(end) => {
                match (end, gesture.take()) {
                    (_, None) => {}
                    (EditEnd::Canceled, Some(gesture)) => gesture.cancel(self.value, ctx.events),
                    (EditEnd::Submitted | EditEnd::Blurred, Some(gesture)) => {
                        gesture.commit(self.value, ctx.events);
                    }
                }
                *state = DragValueState::Idle;
            }
        }
    }
}
