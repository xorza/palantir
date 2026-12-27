//! One frame's pointer and keyboard dispatch for a TextEdit.

use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::watch::KeyboardWake;
use crate::text::probe::{Caret, TextProbe};
use crate::text::text_pos::TextPos;
use crate::ui::edit_end::EditEnd;
use crate::ui::recorder::Recorder;
use crate::widgets::text_edit::composition::Composition;
use crate::widgets::text_edit::edit_action::EditAction;
use crate::widgets::text_edit::edit_state::EditState;
use crate::widgets::text_edit::editor::{CaretMove, EditRules, Editor, Toward};
use crate::widgets::text_edit::history::{self, EditKind};
use crate::widgets::text_edit::text_layout::TextLayout;
use glam::Vec2;

/// Edge signals `show()` folds into [`crate::widgets::text_edit::TextEditResponse`].
#[derive(Debug)]
pub(super) struct InputResult {
    /// How the frame ended the edit, if it did; a cancel blurs before view recording.
    pub(super) ended: Option<EditEnd>,
    /// Set by the mutation choke points, so a same-length overwrite counts.
    pub(super) edited: bool,
}

/// What the builder configured about accepting input. Unrelated to [`crate::InputPolicy`],
/// which gates re-recording.
#[derive(Clone, Copy, Debug)]
pub(super) struct AcceptPolicy {
    pub(super) rules: EditRules,
    /// Select everything when focus lands; a focusing press defers it to its release.
    pub(super) select_all_on_focus: bool,
    /// The key classes this field consumes: the value its scope declares, so the two cannot
    /// drift.
    pub(super) filter: KeyFilter,
}

/// Everything one frame's input pass reads or writes. The edit state is a plain `&mut` because
/// `Editor` holds it across the keyboard drain, which hands `&mut Recorder` to each handler.
#[derive(Debug)]
pub(super) struct InputPass<'a> {
    pub(super) response: &'a Response,
    /// The field is in an edit session; see [`TextEdit::in_session`].
    ///
    /// [`TextEdit::in_session`]: crate::widgets::text_edit::TextEdit::in_session
    pub(super) in_session: bool,
    /// It was in one as its last pass ended.
    pub(super) was_in_session: bool,
    /// The field itself holds the focus, so the keys are its own: an open menu, of this field or
    /// of another, is no reason to take them.
    pub(super) takes_keys: bool,
    pub(super) text: &'a mut String,
    pub(super) layout: &'a TextLayout,
    pub(super) policy: AcceptPolicy,
    pub(super) edit: &'a mut EditState,
    /// Scratch for one run of typed presses.
    pub(super) typed: &'a mut String,
    /// Last frame's scroll offset.
    pub(super) scroll: Vec2,
    /// The last pass's, which is what a press this frame was aimed at.
    pub(super) composition: &'a Composition,
}

impl InputPass<'_> {
    /// Process this frame's pointer and keyboard input. Touches input streams and text probes,
    /// never shape/tree storage.
    pub(super) fn run(self, ui: &mut Recorder) -> InputResult {
        let InputPass {
            response,
            in_session,
            was_in_session,
            takes_keys,
            text,
            layout,
            policy,
            edit,
            typed,
            scroll,
            composition,
        } = self;
        let AcceptPolicy {
            rules,
            select_all_on_focus,
            filter,
        } = policy;
        let mut ended = None;

        // Repair persisted byte offsets: the caller may have replaced `*text`.
        edit.normalize(text);
        let mut editor = Editor::new(text, edit, rules, ui.now());
        editor.enforce_single_line();

        // A press that lands focus places the caret first, so its release selects all; a
        // drag or a double click keeps what it selected, as Chrome's address bar and
        // Godot's `LineEdit::select_all_on_focus` do. A press held from before the session, as a
        // scrub's an editor opens under, is none of the field's.
        if select_all_on_focus && in_session && !was_in_session {
            if response.left.press_count() > 0 {
                editor.arm_select_all_on_release();
            } else {
                editor.select_all();
            }
        } else if !in_session {
            editor.disarm_select_all_on_release();
        }

        // Gated on `held`, not `pressed`: a drag keeps its anchor while the pointer is outside
        // the rect or off the surface, and with no `pointer_local` the anchor is kept.
        if response.left.held()
            && let Some(pointer_offset) = response.pointer_local
        {
            // Hit-testing runs against the unscrolled layout, so add back last frame's scroll
            // and block offset.
            let [pad_l, pad_t, _, _] = layout.padding.to_array();
            let block = layout.prev_block_offset;
            let local_x = pointer_offset.x - pad_l - block.x + scroll.x;
            let local_y = pointer_offset.y - pad_t - block.y + scroll.y;
            let point = Vec2::new(local_x, if layout.multiline { local_y } else { 0.0 });
            let hit = match composition.painted_over(editor.text()) {
                Some(shown) => composition.buffer_pos(ui.probe_text(layout.run(shown)).hit(point)),
                None => ui.probe_text(layout.run(editor.text())).hit(point),
            };
            let clicks = response.left.press_count();
            if composition.is_active() {
                // The field shows the composition's wash and no selection, which the commit would
                // replace unseen: a press only places the caret.
                editor.end_drag();
                if clicks > 0 {
                    editor.move_caret(hit, CaretMove::Collapse);
                }
            } else if clicks > 0 {
                editor.press(hit, clicks, CaretMove::from(ui.peek_modifiers()));
            } else {
                editor.drag_to(hit);
            }
        } else if !response.left.held() {
            editor.release();
        }

        if !takes_keys {
            editor.normalize();
            return InputResult {
                ended,
                edited: editor.edited(),
            };
        }

        let before = editor.selection_state();
        // By index so probes can borrow `ui`.
        for i in 0..ui.keyboard_events(KeyboardWake::NONE).len() {
            let press = ui.keyboard_events(KeyboardWake::NONE)[i];
            if !filter.takes(press.class()) {
                continue;
            }
            // A key taken mid-press acts on the caret the press placed; selecting all on the
            // release would discard it.
            editor.disarm_select_all_on_release();
            if types(press) {
                // A new word opens an undo step of its own.
                if history::starts_word(typed, press.text.as_str()) {
                    insert_typed(&mut editor, typed);
                }
                typed.push_str(press.text.as_str());
                continue;
            }
            insert_typed(&mut editor, typed);
            if !editor.multiline() && press.key == Key::Enter && !press.mods.has_command() {
                // The Enter that opened the field may still be held.
                if press.repeat {
                    continue;
                }
                ended = Some(EditEnd::Submitted);
                assert_only_repeats_after(ui.keyboard_events(KeyboardWake::NONE), i);
                break;
            }
            if let Some(action) = EditAction::from_keypress(press) {
                // Only an action takes the clipboard handle, not plain typing.
                action.exec(&mut editor, &ui.clipboard());
                continue;
            }
            match apply_key(&mut editor, press) {
                KeyOutcome::Blur => {
                    ended = Some(EditEnd::Canceled);
                    assert_only_repeats_after(ui.keyboard_events(KeyboardWake::NONE), i);
                    break;
                }
                KeyOutcome::Probe(probe) => probe.apply(&mut editor, ui, layout),
                KeyOutcome::Sideways(motion) => {
                    let rtl = ui
                        .probe_text(layout.run(editor.text()))
                        .is_rtl(editor.caret());
                    motion.apply(&mut editor, rtl);
                    editor.clear_goal();
                }
                // A horizontal move ends a run of vertical ones, even one the text's edge stops.
                KeyOutcome::None => editor.clear_goal(),
            }
        }
        insert_typed(&mut editor, typed);

        // The next frame's drag reads the pointer against what these keys changed, and would
        // select what they typed and undo where they moved the caret.
        if editor.edited() || editor.selection_state() != before {
            editor.end_drag();
        }
        editor.normalize();
        InputResult {
            ended,
            edited: editor.edited(),
        }
    }
}

/// Whether `press` types its text. The keys with a meaning of their own in a field answer first.
/// Command chords type nothing even if the platform reports text, as macOS does for Cmd+A
/// (`KeyPress::types_text`).
pub(super) fn types(press: KeyPress) -> bool {
    press.types_text()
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

/// Insert the run of presses `typed` at once and clear it: a grapheme cluster of several
/// characters, as an emoji is, arrives as one press for each, and a cap must judge it whole.
fn insert_typed(editor: &mut Editor<'_>, typed: &mut String) {
    if !typed.is_empty() {
        editor.insert_str(typed);
        editor.clear_goal();
        typed.clear();
    }
}

/// Assert that only repeats of the key at `terminal` follow it: `InputQueue` holds every press
/// after a command key for the next frame.
fn assert_only_repeats_after(events: &[KeyPress], terminal: usize) {
    let key = events[terminal].key;
    debug_assert!(
        events[terminal + 1..]
            .iter()
            .all(|press| press.repeat && press.key == key),
        "keys after a terminal {key:?} reached the field in its frame: {:?}",
        &events[terminal + 1..],
    );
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
    /// A caret move only the shaped layout can answer, run once the press loop can hand it `ui`.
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
    fn apply(self, editor: &mut Editor<'_>, ui: &mut Recorder, layout: &TextLayout) {
        let goal = editor.goal_x();
        let from = editor.caret();
        let (to, x) = {
            let probe = ui.probe_text(layout.run(editor.text()));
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
