//! What a [`DragValue`](crate::DragValue) does with its input, ahead of the record: [`NumberDrag`],
//! the chip's, and [`TypesNumber`], its open editor's.

use crate::widgets::bound_num::{Num, Numeric, StoreRule, TravelRule};
use crate::widgets::edit::Edit;
use crate::widgets::text_edit::TextEdit;
use crate::widgets::text_edit::text_event::TextEvent;
use palantir_core::widget::{AxisKeys, HandlerCtx, WidgetInput};
use palantir_core::{DragPhase, EditEnd, Key, KeyClass, KeyPress, PointerButton, WidgetId};

/// How many arrow steps a page is.
const PAGE_STEPS: f64 = 10.0;

/// What moves the number of a [`DragValue`](crate::DragValue), one thing at a time. Whether its
/// editor is open is the [`TextEdit`]'s to say.
#[derive(Clone, Copy, Debug, Default)]
pub(super) enum DragValueState {
    #[default]
    Idle,
    Scrubbing(Scrub),
    /// What is typed moved it. An open editor is [`Self::Idle`] until the first edit of the text, and
    /// again after a commit the edit goes on from: it then shows what the app writes and writes
    /// nothing itself.
    Typing(Gesture),
}

impl DragValueState {
    /// Have a live scrub end in the editor that took its value over, one gesture with what is typed.
    /// Not where an edit is asked for, as the chip may open none.
    pub(super) const fn type_on(&mut self) {
        if let Self::Scrubbing(scrub) = self {
            *self = Self::Typing(scrub.gesture);
        }
    }

    /// What the gesture under way reached, which shows in place of the app's value.
    pub(super) const fn reached(&self) -> Option<Num> {
        match self {
            Self::Scrubbing(Scrub { gesture, .. }) | Self::Typing(gesture) => Some(gesture.now),
            Self::Idle => None,
        }
    }

    /// The gesture what is typed made, which ends here.
    pub(super) const fn take_typed(&mut self) -> Option<Gesture> {
        let Self::Typing(gesture) = *self else {
            return None;
        };
        *self = Self::Idle;
        Some(gesture)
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

    /// End it with the edit that made it: a cancel gives the value it began from back.
    fn end<T: Numeric>(mut self, end: EditEnd, mut value: T, edits: &mut Vec<Edit<T>>) {
        match end {
            EditEnd::Canceled => {
                value.bind().store(self.start);
                self.reach(value, edits);
            }
            EditEnd::Submitted | EditEnd::Blurred => self.commit(value, edits),
        }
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
            _ if TextEdit::is_editing(ctx.window, self.id) => {}
            KeyClass::Enter if self.editable && !press.repeat => {
                TextEdit::ask(ctx.commands, self.id);
            }
            // A space is its own class, as a spin button doesn't type it.
            KeyClass::Text if self.editable && (erases || !press.text.is_empty()) => {
                state.type_on();
                if let DragValueState::Typing(gesture) = state {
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
                let Some(travel) = AxisKeys::SPIN_BUTTON.travel(press) else {
                    return;
                };
                let mut bound = self.value.bind();
                let step = bound.arrow_step(self.rule.step, 0.0, self.rule.decimals);
                let keys = TravelRule {
                    step,
                    page: PAGE_STEPS * step,
                    min: self.rule.min,
                    max: self.rule.max,
                };
                if bound.commit_travel(travel, keys, self.rule.store()) {
                    Edit::step(self.value, ctx.events);
                }
            }
        }
    }

    pub(super) fn update(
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
                // From its first step alone: one whose scrub an edit took over scrubs no more.
                if drag.phase == DragPhase::Started
                    && !matches!(state, DragValueState::Typing(_))
                    && !window.response_for(self.id).disabled
                {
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
                if !window.response_for(self.id).disabled {
                    scrub.follow(drag.travel.x, scale);
                    self.value = scrub.value(self.value, self.rule);
                    scrub.gesture.reach(self.value, ctx.events);
                    if drag.is_ended() {
                        scrub.gesture.commit(self.value, ctx.events);
                    }
                }
                if drag.is_ended() {
                    *state = DragValueState::Idle;
                }
            }
            WidgetInput::Click(PointerButton::Left, _) if self.editable => {
                TextEdit::ask(ctx.commands, self.id);
            }
            WidgetInput::Key(&press) => self.key(press, state, ctx),
            // The editor was asked for since the last record, and did not show.
            WidgetInput::End(_) if TextEdit::is_asked(window, self.id) => {
                TextEdit::withdraw(ctx.commands, self.id);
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
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "an `EventHandler` takes any event by reference"
    )]
    pub(super) fn update(
        &mut self,
        state: &mut DragValueState,
        event: &TextEvent,
        ctx: &mut HandlerCtx<'_, Edit<T>>,
    ) {
        match *event {
            TextEvent::Changed => {
                state.type_on();
                let mut bound = self.value.bind();
                let mut gesture = state
                    .take_typed()
                    .unwrap_or_else(|| Gesture::from(bound.stored()));
                bound.store(gesture.now);
                let text = TextEdit::draft(ctx.window, self.id).unwrap_or_default();
                match bound.parse(text) {
                    Some(typed) => bound.commit_typed(typed, self.rule.store()),
                    None => bound.store(gesture.start),
                };
                gesture.reach(self.value, ctx.events);
                *state = DragValueState::Typing(gesture);
            }
            TextEvent::Committed => {
                if let Some(gesture) = state.take_typed() {
                    self.value.bind().store(gesture.now);
                    gesture.commit(self.value, ctx.events);
                }
            }
            TextEvent::Ended(end) => {
                if let Some(gesture) = state.take_typed() {
                    gesture.end(end, self.value, ctx.events);
                }
            }
        }
    }
}
