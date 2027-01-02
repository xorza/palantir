//! [`FieldEdit`]: what a field does with its input, ahead of the record.

use std::mem;

use glam::Vec2;

use crate::domain;
use crate::widgets::text_edit::edit_action::EditAction;
use crate::widgets::text_edit::edit_menu::EditMenu;
use crate::widgets::text_edit::editor::{CaretMove, EditRules, Editor, Toward};
use crate::widgets::text_edit::field_state::TextEditState;
use crate::widgets::text_edit::history::EditKind;
use crate::widgets::text_edit::text_event::TextEvent;
use crate::widgets::text_edit::text_layout::{LayoutInput, TextLayout};
use palantir_core::widget::domain::is_font_length;
use palantir_core::widget::{HandlerCtx, WidgetInput};
use palantir_core::{
    Align, Caret, Click, EditEnd, GlyphFont, Key, KeyClass, KeyPress, KeyScope, Modifiers,
    PointerButton, PointerEvent, Size, Spacing, TextPos, TextProbe, WidgetId, Window,
};

/// Edits the draft of the field `id` as its input says, over what the field was shown with.
#[derive(Clone, Copy, Debug)]
pub(super) struct FieldEdit {
    pub(super) id: WidgetId,
    /// The node the text pans in, which its padding is of: the field, or [`Self::icon_text_box`].
    pub(super) text_box: WidgetId,
    /// `None` for a face too small to draw, which places no caret and takes no edit.
    pub(super) face: Option<Face>,
    pub(super) rules: EditRules,
    pub(super) select_all_on_focus: bool,
    /// The keys this field takes: the value its scope declares, so the two cannot drift.
    pub(super) keys: KeyScope,
    pub(super) presence: Presence,
}

/// When a field is on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Presence {
    /// Always: a session begins as it takes the focus, and Enter leaves it open.
    Always,
    /// Only while its text is edited, in the place of a label or a number. Its widget begins the
    /// session, and Enter ends it; the focus stays, as the two are one widget.
    WhileEditing,
}

/// What places the field's glyphs in its box.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Face {
    pub(crate) font: GlyphFont,
    pub(crate) padding: Spacing,
    pub(crate) caret_width: f32,
    pub(crate) text_align: Option<Align>,
}

impl Face {
    /// This face, or `None` where it is too small to draw: it shapes nothing, and the caret and the
    /// selection derive from it.
    ///
    /// # Panics
    ///
    /// Unless the font's size and line height are [lengths](palantir_core::widget::domain::is_length).
    #[track_caller]
    pub(crate) const fn drawn(self) -> Option<Self> {
        let size = domain::length(self.font.font_size);
        let line_height = domain::length(self.font.line_height);
        if is_font_length(size) && is_font_length(line_height) {
            Some(self)
        } else {
            None
        }
    }
}

impl FieldEdit {
    /// The box the text of the field `id` pans in where an icon stands beside it, which the icon
    /// keeps clear of: a child of the field with the field's padding and its clip.
    pub(super) fn icon_text_box(id: WidgetId) -> WidgetId {
        id.with("text-box")
    }

    /// The node that holds the text of the field `id`, a child the layout engine places.
    pub(super) fn block_id(id: WidgetId) -> WidgetId {
        id.with("text-block")
    }

    /// The field's text as the last layout wraps it.
    pub(super) fn laid_out(&self, face: Face, window: &Window) -> TextLayout {
        TextLayout::resolve(LayoutInput {
            size: window.layout_rect(self.text_box).map(|rect| rect.size),
            padding: face.padding,
            caret_width: face.caret_width,
            font: face.font,
            multiline: self.rules.multiline,
            text_align: face.text_align,
        })
    }

    /// The place in the draft under `local`, a point of the field's own space.
    fn hit(&self, face: Face, state: &TextEditState, window: &Window, local: Vec2) -> TextPos {
        let layout = self.laid_out(face, window);
        let corner = |id| window.layout_rect(id).map(|rect| rect.min);
        // A field that stands by, open but not shown yet, has no block: its text is taken to start
        // at the padding.
        let block = if let Some(block) = corner(Self::block_id(self.id))
            && let Some(field) = corner(self.id)
        {
            block - field
        } else {
            let [left, top, _, _] = layout.padding.to_array();
            Vec2::new(left, top)
        };
        // The probe shapes the text unscrolled, from the block's corner.
        let at = local - block + state.view.scroll.offset();
        let point = Vec2::new(at.x, if layout.multiline { at.y } else { 0.0 });
        let composition = &state.composition;
        match composition.painted_over(&state.draft) {
            Some(shown) => composition.buffer_pos(window.probe_text(layout.run(shown)).hit(point)),
            None => window.probe_text(layout.run(&state.draft)).hit(point),
        }
    }

    fn press(
        &self,
        face: Face,
        state: &mut TextEditState,
        click: Click,
        ctx: &mut HandlerCtx<'_, TextEvent>,
    ) {
        let hit = self.hit(face, state, ctx.window, click.local);
        // A press that brings the focus places the caret first, so its release selects all; a drag
        // or a double click keeps what it selected, as Chrome's address bar and Godot's
        // `LineEdit::select_all_on_focus` do.
        let brings_focus = mem::take(&mut state.fresh);
        let composing = state.composition.is_active();
        state.act(self.rules, ctx.window.now(), ctx.events, |editor| {
            if brings_focus && self.select_all_on_focus {
                editor.arm_select_all_on_release();
            }
            if composing {
                // The field shows the composition's wash and no selection, which the commit would
                // replace unseen: a press only places the caret.
                editor.end_drag();
                editor.move_caret(hit, CaretMove::Collapse);
            } else {
                editor.press(hit, click.count, CaretMove::from(click.mods));
            }
        });
    }

    fn drag_to(
        &self,
        face: Face,
        state: &mut TextEditState,
        local: Vec2,
        ctx: &mut HandlerCtx<'_, TextEvent>,
    ) {
        if state.edit.drag_anchor.is_none() || state.composition.is_active() {
            return;
        }
        let hit = self.hit(face, state, ctx.window, local);
        state.act(self.rules, ctx.window.now(), ctx.events, |editor| {
            editor.drag_to(hit);
        });
    }

    fn release(&self, state: &mut TextEditState, ctx: &mut HandlerCtx<'_, TextEvent>) {
        state.act(self.rules, ctx.window.now(), ctx.events, |editor| {
            editor.release();
        });
    }

    /// Run `act`, one a key or an input method makes: it acts on the caret a press just placed, which
    /// selecting all on the release would discard, and a drag that went on would select what it typed.
    fn act_by_key(
        &self,
        state: &mut TextEditState,
        window: &Window,
        events: &mut Vec<TextEvent>,
        act: impl FnOnce(&mut Editor<'_>),
    ) {
        state.fresh = false;
        state.act(self.rules, window.now(), events, |editor| {
            editor.disarm_select_all_on_release();
            let before = editor.selection_state();
            act(editor);
            if editor.edited() || editor.selection_state() != before {
                editor.end_drag();
            }
        });
    }

    /// Run `action`, of a chord or of a row of the field's menu.
    pub(super) fn run(
        &self,
        action: EditAction,
        state: &mut TextEditState,
        ctx: &mut HandlerCtx<'_, TextEvent>,
    ) {
        self.act_by_key(state, ctx.window, ctx.events, |editor| {
            action.exec(editor, ctx.commands, self.id);
        });
    }

    fn key(
        &self,
        face: Face,
        press: KeyPress,
        state: &mut TextEditState,
        ctx: &mut HandlerCtx<'_, TextEvent>,
    ) {
        let window = ctx.window;
        if types(press) {
            self.act_by_key(state, window, ctx.events, |editor| {
                editor.insert_str(press.text.as_str());
            });
            return;
        }
        if press.key == Key::Enter && !self.rules.multiline && !press.mods.has_command() {
            // The Enter that opened the field may still be held.
            if !press.repeat {
                self.submit(state, ctx.events);
            }
            return;
        }
        if let Some(action) = EditAction::from_keypress(press) {
            self.run(action, state, ctx);
            return;
        }
        let layout = self.laid_out(face, window);
        let mut cancels = false;
        self.act_by_key(state, window, ctx.events, |editor| {
            match apply_key(editor, press) {
                KeyOutcome::Blur => cancels = true,
                KeyOutcome::Probe(probe) => probe.apply(editor, window, &layout),
                KeyOutcome::Sideways(motion) => {
                    let rtl = window
                        .probe_text(layout.run(editor.text()))
                        .is_rtl(editor.caret());
                    motion.apply(editor, rtl);
                    editor.clear_goal();
                }
                // A horizontal move ends a run of vertical ones, even one the text's edge stops.
                KeyOutcome::None => editor.clear_goal(),
            }
        });
        if cancels {
            self.end(EditEnd::Canceled, state, ctx);
        }
    }

    fn submit(&self, state: &mut TextEditState, events: &mut Vec<TextEvent>) {
        match self.presence {
            Presence::Always => {
                state.commit(events);
                events.push(TextEvent::Ended(EditEnd::Submitted));
            }
            Presence::WhileEditing => state.end(EditEnd::Submitted, events),
        }
    }

    /// End the session while the field holds the focus.
    fn end(&self, end: EditEnd, state: &mut TextEditState, ctx: &mut HandlerCtx<'_, TextEvent>) {
        state.end(end, ctx.events);
        if self.presence == Presence::Always {
            ctx.commands.clear_focus();
        }
    }

    /// What a field too small to draw does too: the session begins and ends.
    fn follow_session(
        &self,
        state: &mut TextEditState,
        input: WidgetInput<'_>,
        ctx: &mut HandlerCtx<'_, TextEvent>,
    ) {
        match input {
            WidgetInput::Focus(true)
                if !state.in_session() && self.presence == Presence::Always =>
            {
                state.begin(self.select_all_on_focus);
                state.fresh = true;
            }
            WidgetInput::Focus(false)
                if state.in_session() && !EditMenu::holds_session(ctx.window, self.id) =>
            {
                state.end(EditEnd::Blurred, ctx.events);
            }
            // As browsers and Qt focus a field on the press that opens its menu.
            WidgetInput::Click(PointerButton::Right, _) => ctx.commands.focus(self.id),
            WidgetInput::Commit if state.in_session() => state.commit(ctx.events),
            WidgetInput::End(end) if state.in_session() => self.end(end, state, ctx),
            _ => {}
        }
    }

    pub(super) fn update(
        &mut self,
        state: &mut TextEditState,
        input: WidgetInput<'_>,
        ctx: &mut HandlerCtx<'_, TextEvent>,
    ) {
        let window = ctx.window;
        self.follow_session(state, input, ctx);
        let Some(face) = self.face else {
            return;
        };
        if let WidgetInput::Scroll(turned) = input {
            let layout = self.laid_out(face, window);
            let view = window
                .layout_rect(self.text_box)
                .map_or(Size::ZERO, |rect| rect.deflated_by(layout.padding).size);
            state.view.wheel += turned.wheel.pan(layout.font.line_height, view);
        }
        if !state.in_session() {
            return;
        }
        match input {
            WidgetInput::Press(PointerButton::Left, click) => {
                self.press(face, state, click, ctx);
            }
            WidgetInput::Drag(PointerButton::Left, drag) => {
                self.drag_to(face, state, drag.local, ctx);
                if drag.is_ended() {
                    self.release(state, ctx);
                }
            }
            WidgetInput::Release(PointerButton::Left)
            | WidgetInput::Click(PointerButton::Left, _) => {
                self.release(state, ctx);
            }
            WidgetInput::Pointer(PointerEvent::Moved(at)) => {
                // Of the move, as the pointer may have left the window since.
                let field = window.response_for(self.id);
                if let Some(rect) = field.layout_rect {
                    let corner = field.transform.apply_point(rect.min);
                    let local = field.transform.inverse_vector(at - corner);
                    self.drag_to(face, state, local, ctx);
                }
            }
            WidgetInput::Key(&press) if self.keys.takes(press) => {
                self.key(face, press, state, ctx);
            }
            WidgetInput::Typed(text) => {
                self.act_by_key(state, window, ctx.events, |editor| editor.insert_str(text));
            }
            WidgetInput::Pasted(text) => {
                self.act_by_key(state, window, ctx.events, |editor| editor.paste(text));
            }
            WidgetInput::Compose => self.act_by_key(state, window, ctx.events, |editor| {
                // It types nothing until it commits, but deletes the selection first, as browsers do.
                if editor.has_selection() {
                    editor.replace_selection("", EditKind::Delete);
                }
            }),
            _ => {}
        }
    }
}

/// Whether `press` types its text. The keys with a meaning of their own in a field answer first.
/// Command chords type nothing even if the platform reports text, as macOS does for Cmd+A.
pub(super) fn types(press: KeyPress) -> bool {
    !press.text.is_empty()
        && matches!(press.class(), KeyClass::Text | KeyClass::Space)
        && !matches!(
            press.key,
            Key::Enter
                | Key::Escape
                | Key::Backspace
                | Key::Delete
                | Key::Home
                | Key::End
                | Key::ArrowLeft
                | Key::ArrowRight
                | Key::ArrowUp
                | Key::ArrowDown
        )
}

pub(super) fn apply_key(editor: &mut Editor<'_>, keypress: KeyPress) -> KeyOutcome {
    let motion = CaretMove::from(keypress.mods);
    let probe = |target| KeyOutcome::Probe(ProbeMotion { target, motion });
    let sideways = |arrow, by| KeyOutcome::Sideways(SidewaysMotion { arrow, by, motion });
    let (command, alt) = (
        keypress.mods.contains(Modifiers::CTRL),
        keypress.mods.contains(Modifiers::ALT),
    );
    // Not both, which are AltGr off macOS.
    let word = command != alt;
    let document = command && !alt;
    match keypress.key {
        Key::Backspace if word => editor.delete_word_backward(),
        Key::Backspace => editor.delete_backward(),
        Key::Delete if word => editor.delete_word_forward(),
        Key::Delete => editor.delete_forward(),
        Key::ArrowLeft if word => return sideways(Toward::Previous, CaretUnit::Word),
        Key::ArrowRight if word => return sideways(Toward::Next, CaretUnit::Word),
        Key::Home | Key::ArrowUp if document => editor.move_caret(TextPos::downstream(0), motion),
        Key::End | Key::ArrowDown if document => {
            editor.move_caret(TextPos::downstream(editor.text().len()), motion);
        }
        Key::ArrowLeft => return sideways(Toward::Previous, CaretUnit::Grapheme),
        Key::ArrowRight => return sideways(Toward::Next, CaretUnit::Grapheme),
        Key::ArrowUp if editor.multiline() => return probe(ProbeTarget::Above),
        Key::ArrowDown if editor.multiline() => return probe(ProbeTarget::Below),
        Key::Enter if editor.multiline() => editor.replace_selection("\n", EditKind::Other),
        // Multi-line Home / End mean the visual line.
        Key::Home if editor.multiline() => return probe(ProbeTarget::RowStart),
        Key::End if editor.multiline() => return probe(ProbeTarget::RowEnd),
        Key::Home => editor.move_caret(TextPos::downstream(0), motion),
        Key::End => editor.move_caret(TextPos::downstream(editor.text().len()), motion),
        // Escape peels one layer: selection first, then focus.
        Key::Escape => {
            let had_selection = editor.collapse_selection();
            if !had_selection {
                return KeyOutcome::Blur;
            }
        }
        _ => {}
    }
    KeyOutcome::None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyOutcome {
    None,
    Blur,
    /// A caret move only the shaped layout can answer, run where the window is at hand.
    Probe(ProbeMotion),
    /// A caret move along the line, whose direction only the shaped layout knows.
    Sideways(SidewaysMotion),
}

/// A Left or Right arrow's caret move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SidewaysMotion {
    /// Where the arrow points in a line that runs from left to right.
    pub(super) arrow: Toward,
    pub(super) by: CaretUnit,
    pub(super) motion: CaretMove,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CaretUnit {
    Grapheme,
    Word,
}

impl SidewaysMotion {
    /// Move the caret, the other way in a line that runs from right to left, as `rtl` says.
    pub(super) fn apply(self, editor: &mut Editor<'_>, rtl: bool) {
        let toward = if rtl {
            self.arrow.reversed()
        } else {
            self.arrow
        };
        match self.by {
            CaretUnit::Grapheme => editor.move_grapheme(toward, self.motion),
            CaretUnit::Word => editor.move_word(toward, self.motion),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ProbeMotion {
    pub(super) target: ProbeTarget,
    pub(super) motion: CaretMove,
}

/// Where on the shaped layout a multi-line caret move lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ProbeTarget {
    /// The visual line above, at the goal column; the first line goes to the start.
    Above,
    /// The visual line below, at the goal column.
    Below,
    /// Home in a multi-line editor: the visual line's leading edge.
    RowStart,
    /// End in a multi-line editor: the visual line's trailing edge.
    RowEnd,
}

impl ProbeMotion {
    /// Move the caret to where [`ProbeTarget::pos`] says. A vertical move aims at the goal
    /// column of the run it continues, or starts one at the caret's x.
    fn apply(self, editor: &mut Editor<'_>, window: &Window, layout: &TextLayout) {
        let goal = editor.goal_x();
        let from = editor.caret();
        let (to, x) = {
            let probe = window.probe_text(layout.run(editor.text()));
            let caret = probe.caret(from);
            let x = goal.unwrap_or(caret.x);
            (self.target.pos(&probe, from, caret, x), x)
        };
        editor.move_caret(to, self.motion);
        if matches!(self.target, ProbeTarget::Above | ProbeTarget::Below) {
            editor.keep_goal(x);
        } else {
            editor.clear_goal();
        }
    }
}

impl ProbeTarget {
    /// Where the move from `from`, drawn at `caret`, lands: a vertical one at column `x`.
    fn pos(self, probe: &TextProbe<'_>, from: TextPos, caret: Caret, x: f32) -> TextPos {
        match self {
            Self::Above if caret.y_top <= 0.5 => TextPos::downstream(0),
            Self::Above => probe.hit(Vec2::new(x, caret.y_top - 1.0)),
            Self::Below => probe.hit(Vec2::new(x, caret.y_top + caret.line_height + 1.0)),
            Self::RowStart => probe.row_range(from).start,
            Self::RowEnd => probe.row_range(from).end,
        }
    }
}
