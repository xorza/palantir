//! [`EditableLabel`]: text that opens its own editor on a double click, Enter or F2.

use std::borrow::Cow;
use std::convert::Infallible;
use std::rc::Rc;

use crate::primitives::color::RgbaF32;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::key_class::{KeyClass, KeyFilter};
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::sense::Sense;
use crate::primitives::input::shortcut::Shortcut;
use crate::primitives::layout::align::Align;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::math::domain;
use crate::primitives::text::text_input::TextInput;
use crate::text::font_family::FontFamily;
use crate::text::font_slant::FontSlant;
use crate::text::font_weight::FontWeight;
use crate::text::wrap::TextWrap;
use crate::theme::text_edit::TextEditTheme;
use crate::theme::text_style_overrides::TextStyleOverrides;
use crate::ui::behavior::{Behavior, Hears, WidgetInput};
use crate::ui::commands::UiCommands;
use crate::ui::edit_end::EditEnd;
use crate::ui::recorder::Recorder;
use crate::ui::window::Window;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::{Configure, ConfigureDefaults};
use crate::widget_core::widget::Widget;
use crate::widgets::text::Text;
use crate::widgets::text_edit::TextEdit;
use crate::widgets::text_edit::text_event::TextEvent;
use crate::widgets::text_edit::text_layout;
use crate::widgets::text_edit::unicode;

#[derive(Clone, Copy, Debug, Default)]
struct EditableLabelState {
    editing: bool,
}

/// Opens the editor of the label `id`.
#[derive(Debug)]
struct OpensEditor {
    id: WidgetId,
}

impl Behavior for OpensEditor {
    type State = EditableLabelState;
    type Event = Infallible;

    fn update(
        &mut self,
        state: &mut EditableLabelState,
        input: WidgetInput<'_>,
        window: &Window,
        commands: &mut UiCommands,
        _: &mut Vec<Infallible>,
    ) {
        let opens = match input {
            WidgetInput::Click(PointerButton::Left, click) => click.count == 2,
            WidgetInput::Key(&press) => {
                !press.repeat
                    && window.focused() == Some(self.id)
                    && (press.class() == KeyClass::Enter || OPENS.matches(press))
            }
            // The editor was asked for since the last record, and did not show.
            WidgetInput::End(_) => {
                state.editing = false;
                false
            }
            _ => false,
        };
        if opens {
            state.editing = true;
            commands.focus(self.id);
        }
    }
}

/// Beside Enter, as a file manager's rename.
const OPENS: Shortcut = Shortcut::key(Key::F2);

/// Shows the label again as its editor's session ends.
#[derive(Debug)]
struct ClosesEditor;

impl Hears for ClosesEditor {
    type Heard = TextEvent;
    type State = EditableLabelState;
    type Event = Infallible;

    fn hear(
        &mut self,
        state: &mut EditableLabelState,
        event: &TextEvent,
        _: &Window,
        _: &mut UiCommands,
        _: &mut Vec<Infallible>,
    ) {
        if let TextEvent::Ended(_) = event {
            state.editing = false;
        }
    }
}

/// Text that shows as a label and opens a [`TextEdit`] of itself on a double click, or on Enter or F2
/// while it holds focus, as GTK4's `EditableLabel` does: Enter or a blur commits, Escape keeps the
/// text, and either key leaves the focus on the label where it is
/// [focusable](Configure::focusable). [`on_commit`](Response::on_commit) hands over the new text.
/// [`Self::start_editing`], [`Self::stop_editing`] and [`Self::is_editing`] drive it from outside,
/// under GTK4's names.
/// The editor opens with the text selected, so the first key replaces it, and as in any
/// [`TextEdit`] the first Escape drops a selection and the next one the edit.
/// The label wears the editor theme's resting look and reserves the editor's caret room, so the
/// glyphs hold their place across the swap. Text wider than the label is cut with an ellipsis, and
/// a line break shows as a space, as in the editor. Both halves record under one id, which must be
/// stable across frames; the idle label's text is `id.with("label")`.
///
/// The label senses a click and a drag, so a drag that starts on it reports, for a caller that
/// moves what the label names.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct EditableLabel<'a> {
    widget: Widget,
    text: TextInput<'a>,
    style: Option<&'a TextEditTheme>,
    overrides: TextStyleOverrides,
    text_align: Align,
    editable: bool,
    max_chars: Option<usize>,
}

impl<'a> EditableLabel<'a> {
    /// A label showing `text`.
    #[track_caller]
    pub fn new(text: impl Into<TextInput<'a>>) -> Self {
        Self {
            widget: Widget::zstack()
                .sense(Sense::CLICK | Sense::DRAG)
                .focusable(true)
                .input_scope(KeyFilter::ENTER),
            text: text.into(),
            style: None,
            overrides: TextStyleOverrides::NONE,
            text_align: Align::LEFT,
            editable: true,
            max_chars: None,
        }
    }

    /// Per-instance override of [`Theme::text_edit`](crate::Theme::text_edit), for the label and
    /// its editor.
    pub fn style(mut self, s: impl Into<Option<&'a TextEditTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// Fill color of the text, overriding the resolved look's, on the label and in its editor.
    ///
    /// # Panics
    ///
    /// Panics unless `color` is a [color](crate::widget::domain::is_color).
    #[track_caller]
    pub const fn color(mut self, color: RgbaF32) -> Self {
        color.validate();
        self.overrides.color = Some(color);
        self
    }

    /// Font size in logical px, a *length*, overriding the resolved look's; named apart from
    /// [`Configure::size`].
    ///
    /// # Panics
    ///
    /// Panics unless `px` is a [length](crate::widget::domain::is_length).
    #[track_caller]
    pub const fn font_size(mut self, px: f32) -> Self {
        self.overrides.font_size = Some(domain::length(px));
        self
    }

    /// Line height as a multiple of the font size, overriding the resolved look's. `factor`:
    /// *positive*.
    ///
    /// # Panics
    ///
    /// Panics unless `factor` is [positive](crate::widget::domain::is_positive).
    #[track_caller]
    pub const fn line_height_factor(mut self, factor: f32) -> Self {
        self.overrides.line_height_factor = Some(domain::positive(factor));
        self
    }

    /// Family to shape against, overriding the resolved look's.
    pub const fn family(mut self, family: FontFamily) -> Self {
        self.overrides.family = Some(family);
        self
    }

    /// Weight to shape against; [`Self::bold`] is `FontWeight::BOLD`.
    pub const fn weight(mut self, weight: FontWeight) -> Self {
        self.overrides.weight = Some(weight);
        self
    }

    /// Upright or italic; [`Self::italic`] is `FontSlant::Italic`.
    pub const fn slant(mut self, slant: FontSlant) -> Self {
        self.overrides.slant = Some(slant);
        self
    }

    /// Shape the text bold.
    pub const fn bold(mut self) -> Self {
        self.overrides.weight = Some(FontWeight::BOLD);
        self
    }

    /// Shape the text italic; the weight is untouched, so `.bold().italic()` is bold italic.
    pub const fn italic(mut self) -> Self {
        self.overrides.slant = Some(FontSlant::Italic);
        self
    }

    /// Position of the text inside the label, and of its editor's text. Default [`Align::LEFT`].
    /// Distinct from [`Configure::align`], which positions the widget in its parent's slot.
    pub fn text_align(mut self, a: impl Into<Align>) -> Self {
        self.text_align = a.into();
        self
    }

    /// Whether a double click, Enter or F2 opens the editor. Default `true`; `false` shows the
    /// label alone, and closes an editor that is open.
    pub const fn editable(mut self, editable: bool) -> Self {
        self.editable = editable;
        self
    }

    /// Cap the editor at `n` characters, as [`TextEdit::max_chars`] does.
    pub const fn max_chars(mut self, n: usize) -> Self {
        self.max_chars = Some(n);
        self
    }

    /// Record the label, or its editor while one is open. A label that is not
    /// [editable](Self::editable) or is disabled, itself or by an ancestor, closes an open editor
    /// with nothing committed.
    pub fn show(mut self, ui: &mut Recorder) -> Response<TextEvent> {
        let response = self.widget.response(ui);
        let id = response.id;
        let editable = self.editable && !response.disabled;
        if EditableLabel::is_editing(ui, id) {
            // An editor that no session goes with never had one, as where another widget took its
            // opening focus.
            if editable && (ui.focused() == Some(id) || TextEdit::in_session(ui, id)) {
                return self.show_editor(ui, id);
            }
            ui.set_state(id, EditableLabelState::default());
            TextEdit::abandon(ui, id);
        }
        self.show_label(ui, response, editable)
    }

    /// The label: the text in the editor's resting look, with the editor's padding and caret room,
    /// floored at one line's block so an empty one keeps a target and the label takes the editor's
    /// rect whatever it holds. F2 is read as the enclosing node reads it.
    fn show_label(
        self,
        ui: &mut Recorder,
        response: Response,
        editable: bool,
    ) -> Response<TextEvent> {
        let id = response.id;
        if editable {
            ui.behave(id, id, OpensEditor { id });
            ui.behave_on_shortcut(OPENS, id, OpensEditor { id });
        }
        let theme = Rc::clone(ui.theme());
        let slot = self.style.unwrap_or(&theme.text_edit);
        let text = self
            .overrides
            .apply(&slot.looks.normal.text.apply(&theme.text));
        let padding = text_layout::label_padding(
            self.widget
                .authored()
                .padding()
                .unwrap_or(slot.defaults.padding),
            slot.caret_width,
            self.text_align.halign(),
        );
        let size = self.extent();
        let label = Self::single_line(ui, self.text);
        self.widget
            .size(size)
            .padding(padding)
            .default_child_align(self.text_align)
            .record(ui, Some(&slot.looks.normal.chrome), |ui| {
                Text::new(label)
                    .id(id.with("label"))
                    .style(&text)
                    .text_wrap(TextWrap::Ellipsis)
                    .min_size((0.0, text.block_height(1)))
                    .show(ui);
            });
        response.making()
    }

    /// `text` as its editor shows it: on one line, a space for each run of line breaks.
    fn single_line<'t>(ui: &Recorder, text: TextInput<'t>) -> TextInput<'t> {
        let line = match &text {
            TextInput::Borrowed(text) => unicode::sanitize_single_line(text),
            TextInput::Owned(text) => unicode::sanitize_single_line(text),
            TextInput::Interned(text) => unicode::sanitize_single_line(ui.text(*text)),
        };
        match line {
            Cow::Owned(line) => TextInput::Owned(line),
            Cow::Borrowed(_) => text,
        }
    }

    fn show_editor(self, ui: &mut Recorder, id: WidgetId) -> Response<TextEvent> {
        ui.hear(id, id, ClosesEditor);
        let theme = Rc::clone(ui.theme());
        let slot = self.style.unwrap_or(&theme.text_edit);
        let extent = self.extent();
        let mut edit = TextEdit::new(self.text)
            .while_editing()
            .id(id)
            .style(slot)
            .select_all_on_focus(true)
            .text_align(self.text_align)
            .size(extent);
        if let Some(n) = self.max_chars {
            edit = edit.max_chars(n);
        }
        edit = edit.overrides(self.overrides);
        if let Some(min) = self.widget.authored().min_size() {
            edit = edit.min_size(min);
        }
        if let Some(max) = self.widget.authored().max_size() {
            edit = edit.max_size(max);
        }
        if let Some(padding) = self.widget.authored().padding() {
            edit = edit.padding(padding);
        }
        edit.adopt_placement(&self.widget).show(ui)
    }

    fn extent(&self) -> (Sizing, Sizing) {
        let size = self.widget.authored().size().unwrap_or_default();
        (size.w(), size.h())
    }
}

/// Driving a label's editor from outside, by its id, under GTK4's names.
impl EditableLabel<'static> {
    /// Open the editor of the label `id` and give it the focus, as a double click does, for a
    /// rename a menu or a key asks for; the label's next frame records it, its text selected. A
    /// label that is not [editable](Self::editable) or is disabled stays a label.
    pub fn start_editing(commands: &mut UiCommands, id: WidgetId) {
        commands.change_state::<EditableLabelState>(id, |state| state.editing = true);
        commands.focus(id);
    }

    /// End the edit of the label `id` as `end` says: [`EditEnd::Canceled`] keeps the text, as Escape
    /// does, any other commits the draft. No-op for a label that does not edit.
    pub fn stop_editing(commands: &mut UiCommands, id: WidgetId, end: EditEnd) {
        commands.end_edit(id, end);
    }

    /// Whether the label `id` shows its editor. Allocates no row.
    pub fn is_editing(window: &Window, id: WidgetId) -> bool {
        window
            .state::<EditableLabelState>(id)
            .is_some_and(|state| state.editing)
    }
}

impl Configure for EditableLabel<'_> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}

#[cfg(test)]
mod tests;
