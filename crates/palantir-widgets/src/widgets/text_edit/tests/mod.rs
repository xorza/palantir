use std::time::Duration;

use glam::{UVec2, Vec2};

use crate::tests_kit::field;
use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use crate::tests_kit::words::Words;
use crate::widgets::panel::Panel;
use crate::widgets::text_edit::TextEdit;
use crate::widgets::text_edit::edit_action::EditAction;
use crate::widgets::text_edit::edit_state::EditState;
use crate::widgets::text_edit::editor::{CaretMove, EditRules, Editor};
use crate::widgets::text_edit::field_edit::{
    FieldEdit, KeyOutcome, ProbeMotion, ProbeTarget, apply_key as apply_editor_key, types,
};
use crate::widgets::text_edit::field_state::TextEditState;
use crate::widgets::text_edit::unicode::{
    line_range_at, next_grapheme_boundary, next_word_boundary, prev_grapheme_boundary,
    prev_word_boundary, word_range_at,
};
use palantir_core::{
    Configure, Key, KeyPress, KeyText, Modifiers, PLATFORM, Platform, Rect, Sizing, Spacing,
    TextPos, UiCommands, WidgetId,
};
use palantir_host::Harness;
use palantir_render::DrawnPaint;

fn apply_key(text: &mut String, state: &mut EditState, press: KeyPress) -> bool {
    FieldKeys::new().apply(text, state, press)
}

/// A single-line field's key handling outside a frame, with the clipboard of a window of its own.
#[derive(Debug)]
struct FieldKeys {
    h: Harness,
    now: Duration,
}

impl FieldKeys {
    fn new() -> Self {
        Self {
            h: harness_kit::mono(SMALL),
            now: Duration::ZERO,
        }
    }

    /// Whether `press` blurred the field.
    fn apply(&mut self, text: &mut String, state: &mut EditState, press: KeyPress) -> bool {
        let mut editor = Editor::new(
            text,
            state,
            EditRules {
                multiline: false,
                max_chars: None,
            },
            self.now,
        );
        match EditAction::from_keypress(press) {
            // The window hands a paste to a field it shows, and this one is in none.
            Some(EditAction::Paste) => {
                if let Some(text) = self.h.clipboard_text() {
                    editor.paste(&text);
                }
                false
            }
            Some(action) => {
                let id = WidgetId::from_hash("field");
                self.h
                    .command(|commands| action.exec(&mut editor, commands, id));
                false
            }
            None if types(press) => {
                editor.insert_str(press.text.as_str());
                false
            }
            None => match apply_editor_key(&mut editor, press) {
                KeyOutcome::Sideways(motion) => {
                    motion.apply(&mut editor, false);
                    false
                }
                outcome => outcome == KeyOutcome::Blur,
            },
        }
    }
}

/// Put the caret of the field `id` at `byte`.
fn place_caret(h: &mut Harness, id: WidgetId, byte: usize) {
    h.command(|commands| {
        commands.change_state::<TextEditState>(id, move |state| {
            state.edit.caret = TextPos::downstream(byte);
        });
    });
}

/// Select from `anchor` to the caret at `caret` in the field `id`.
fn select(h: &mut Harness, id: WidgetId, anchor: usize, caret: usize) {
    h.command(|commands| {
        commands.change_state::<TextEditState>(id, move |state| {
            state.edit.caret = TextPos::downstream(caret);
            state.edit.selection = Some(anchor);
        });
    });
}

/// The boxes the field `id` paints over its chrome, in the window: one for each line of a selection
/// or a composition, and then the caret.
fn boxes(h: &Harness, id: WidgetId) -> Vec<Rect> {
    let drawn = h.drawn_by(FieldEdit::block_id(id));
    let boxes = drawn
        .iter()
        .filter(|draw| matches!(draw.paint, DrawnPaint::Box { .. }));
    boxes.map(|draw| draw.rect).collect()
}

/// The text or the placeholder the field `id` paints, `None` where it paints neither.
fn shown_text(h: &Harness, id: WidgetId) -> Option<Words> {
    h.drawn(id).iter().find_map(Words::read)
}

/// A first press of `key` under `mods`, which types the character it is.
fn chord(key: Key, mods: Modifiers) -> KeyPress {
    KeyPress {
        key,
        mods,
        repeat: false,
        physical: Key::Other,
        text: match key {
            Key::Char(c) => KeyText::from_char(c),
            _ => KeyText::EMPTY,
        },
        pointer_pos: None,
    }
}

fn press(key: Key) -> KeyPress {
    chord(key, Modifiers::NONE)
}

const SMALL: UVec2 = UVec2::new(200, 80);
const WIDE: UVec2 = UVec2::new(400, 80);
const NARROW: UVec2 = UVec2::new(300, 80);

fn shift(key: Key) -> KeyPress {
    chord(key, Modifiers::SHIFT)
}

/// Command-modifier + key; `Modifiers::CTRL` is the platform command bit (Cmd on macOS).
fn ctrl_press(key: Key) -> KeyPress {
    chord(key, Modifiers::CTRL)
}

fn ctrl_shift_press(key: Key) -> KeyPress {
    let mut press = ctrl_press(key);
    press.mods.insert(Modifiers::SHIFT);
    press
}

/// The field most tests record: one `TextEdit` in a row, with the knobs those tests turn.
#[derive(Clone, Copy, Debug)]
struct Field {
    id: &'static str,
    size: Vec2,
    multiline: bool,
    padding: Option<Spacing>,
    /// A button beside the field, which a press can land on without taking focus.
    button: bool,
}

impl Field {
    /// A 180 × 40 single-line field.
    const EDITOR: Self = Self {
        id: "editor",
        size: Vec2::new(180.0, 40.0),
        multiline: false,
        padding: None,
        button: false,
    };

    /// A 280 × 40 single-line field, for tests that turn its padding.
    const PADDED: Self = Self {
        id: "ed",
        size: Vec2::new(280.0, 40.0),
        ..Self::EDITOR
    };

    /// A 200 × 120 multi-line field: Enter inserts `\n`, paste keeps newlines, the caret moves in 2D.
    const MULTILINE: Self = Self {
        id: "ml-ed",
        size: Vec2::new(200.0, 120.0),
        multiline: true,
        ..Self::EDITOR
    };

    const fn with_padding(self, padding: Option<Spacing>) -> Self {
        Self { padding, ..self }
    }

    const fn with_button(self) -> Self {
        Self {
            button: true,
            ..self
        }
    }

    fn scene(self, buf: &mut String) -> impl FnMut(&mut Ui) + '_ {
        use crate::widgets::button::Button;
        move |ui: &mut Ui| {
            Panel::hstack().auto_id().show(ui, |ui| {
                let mut field = field::live(ui, WidgetId::from_hash(self.id), buf)
                    .multiline(self.multiline)
                    .size((self.size.x, self.size.y));
                if let Some(p) = self.padding {
                    field = field.padding(p);
                }
                field.show(ui);
                if self.button {
                    // Not focusable: these tests press a widget a click doesn't focus.
                    Button::unlabeled()
                        .id(WidgetId::from_hash("plain"))
                        .size((100.0, 40.0))
                        .focusable(false)
                        .show(ui);
                }
            });
        }
    }
}

/// The builder sets no clip the caller did not: `show` lays the rect clip under the caller's.
#[test]
fn a_new_field_has_no_authored_clip() {
    let text = String::new();
    let mut field = TextEdit::new(text);
    assert_eq!(field.configure().authored().clip(), None);
}

mod align;
mod apply_key;
mod blink;
mod click;
mod context_menu;
mod grapheme;
mod icon;
mod ime;
mod measure;
mod multi_click;
mod multiline;
mod response;
mod scroll;
mod selection;
mod theme;
mod undo;
mod word_navigation;
