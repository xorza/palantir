use std::iter;
use std::time::Duration;

use glam::{UVec2, Vec2};

use crate::clipboard::Clipboard;
use crate::common::platform::{PLATFORM, Platform};
use crate::host::harness::Harness;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::key_press::KeyPress;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::layout::sizing::Sizing;
use crate::scene::layer::Layer;
use crate::scene::tree::node_id::NodeId;
use crate::shape::record::ShapeRecord;
use crate::text::text_pos::TextPos;
use crate::ui::commands::UiCommands;
use crate::ui::commands::test_internals::ClipboardAsk;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::panel::Panel;
use crate::widgets::text_edit::TextEdit;
use crate::widgets::text_edit::edit_action::EditAction;
use crate::widgets::text_edit::edit_state::EditState;
use crate::widgets::text_edit::editor::{CaretMove, EditRules, Editor};
use crate::widgets::text_edit::field_edit::{
    KeyOutcome, ProbeMotion, ProbeTarget, apply_key as apply_editor_key, types,
};
use crate::widgets::text_edit::field_state::TextEditState;
use crate::widgets::text_edit::unicode::{
    line_range_at, next_grapheme_boundary, next_word_boundary, prev_grapheme_boundary,
    prev_word_boundary, word_range_at,
};

fn apply_key(text: &mut String, state: &mut EditState, press: KeyPress) -> bool {
    FieldKeys::new(Clipboard::memory()).apply(text, state, press)
}

/// A single-line field's key handling outside a frame.
#[derive(Debug)]
struct FieldKeys {
    clipboard: Clipboard,
    now: Duration,
}

impl FieldKeys {
    fn new(clipboard: Clipboard) -> Self {
        Self {
            clipboard,
            now: Duration::ZERO,
        }
    }

    /// Whether `press` blurred the field.
    fn apply(&self, text: &mut String, state: &mut EditState, press: KeyPress) -> bool {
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
            Some(action) => {
                let id = WidgetId::from_hash("field");
                let mut commands = UiCommands::default();
                action.exec(&mut editor, &mut commands, id);
                match commands.take_clipboard_ask() {
                    None => {}
                    Some(ClipboardAsk::Copy(text)) => self.clipboard.set_text(&text),
                    Some(ClipboardAsk::PasteInto(into)) => {
                        assert_eq!(into, id);
                        if let Ok(Some(text)) = self.clipboard.text() {
                            editor.paste(&text);
                        }
                    }
                }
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

/// Every shape a widget paints, descendants included: a [`Text`](crate::Text) paints on its own
/// leaf, a [`TextEdit`] on its block child ([`block_of`]).
fn painted_shapes(ui: &Ui, node: NodeId) -> impl Iterator<Item = &ShapeRecord> + '_ {
    let tree = ui.tree(Layer::Main);
    iter::once(node)
        .chain(tree.children(node).map(|child| child.id))
        .flat_map(move |n| tree.shapes_of(n))
}

/// The block child a field records its shapes on. See
/// [`PaintInput::record`](crate::widgets::text_edit::paint_input::PaintInput::record).
fn block_of(ui: &Ui, field: NodeId) -> NodeId {
    ui.tree(Layer::Main)
        .children(field)
        .next()
        .expect("the field records one block child")
        .id
}

fn press(key: Key) -> KeyPress {
    KeyPress::with(key, Modifiers::NONE)
}

const SMALL: UVec2 = UVec2::new(200, 80);
const WIDE: UVec2 = UVec2::new(400, 80);
const NARROW: UVec2 = UVec2::new(300, 80);

fn shift(key: Key) -> KeyPress {
    KeyPress::with(key, Modifiers::SHIFT)
}

/// Command-modifier + key; `Modifiers::CTRL` is the platform command bit (Cmd on macOS).
fn ctrl_press(key: Key) -> KeyPress {
    KeyPress::with(key, Modifiers::CTRL)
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
                let mut field = TextEdit::live(ui, WidgetId::from_hash(self.id), buf)
                    .multiline(self.multiline)
                    .size((Sizing::fixed(self.size.x), Sizing::fixed(self.size.y)));
                if let Some(p) = self.padding {
                    field = field.padding(p);
                }
                field.show(ui);
                if self.button {
                    // Not focusable: these tests press a widget a click doesn't focus.
                    Button::new()
                        .id(WidgetId::from_hash("plain"))
                        .size((Sizing::fixed(100.0), Sizing::fixed(40.0)))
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
    assert_eq!(field.configure().widget.authored().clip(), None);
}

mod align;
mod align_per_line;
mod apply_key;
mod blink;
mod click;
mod context_menu;
mod grapheme;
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
