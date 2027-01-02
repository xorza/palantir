//! The editable text leaf and the machinery one edit costs: the draft, its session and its undo
//! ([`field_state`], [`editor`], [`edit_state`], [`history`]), keys and gestures ([`field_edit`],
//! [`edit_action`], [`edit_menu`]) and what they make ([`text_event`]), the input method's
//! composition ([`composition`]), placement and caret mapping ([`text_layout`], [`text_geometry`],
//! [`paint_input`]), retained scroll ([`view_state`]), and grapheme/word walks ([`unicode`]).

pub(crate) mod text_edit_theme;

mod composition;
mod edit_action;
mod edit_menu;
pub(crate) mod edit_state;
mod editor;
pub(crate) mod field_edit;
pub(crate) mod field_state;
mod history;
mod paint_input;
mod panned_text;
pub(crate) mod text_event;
mod text_geometry;
pub(crate) mod text_layout;
pub(crate) mod unicode;
mod view_state;

use glam::{BVec2, Vec2};

use crate::domain;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::glyph::Glyph;
use crate::widgets::text_edit::composition::Shown;
use crate::widgets::text_edit::edit_action::EditAction;
use crate::widgets::text_edit::edit_menu::EditMenu;
use crate::widgets::text_edit::editor::{EditRules, Editor};
use crate::widgets::text_edit::field_edit::{Face, FieldEdit, Presence};
use crate::widgets::text_edit::field_state::{Session, TextEditState};
use crate::widgets::text_edit::paint_input::{CaretPaint, FieldIcon, PaintInput};
use crate::widgets::text_edit::panned_text::PannedText;
use crate::widgets::text_edit::text_edit_theme::TextEditTheme;
use crate::widgets::text_edit::text_event::TextEvent;
use crate::widgets::text_edit::text_geometry::{GeometryInput, TextGeometry};
use crate::widgets::text_edit::view_state::{SeenEdit, ViewUpdateInput};
use crate::widgets::valid;
use palantir_core::widget::{ConfigureDefaults, On, Recorder, Widget};
use palantir_core::{
    Align, ClipMode, Configure, FontFamily, FontSlant, FontWeight, KeyFilter, KeyScope, Layers,
    PointerWake, Recording, Rect, Response, RgbaF32, Sense, TextInput, TextStyleOverrides,
    UiCommands, WidgetId, Window,
};

/// Editable text leaf: typing (see [`KeyText`](palantir_core::KeyText)), caret motion, drag-select,
/// multi-line, cut/copy/paste, undo/redo and escape-to-blur. It edits a draft of its own, kept under
/// its id, which must be stable across frames, and hands it over as [`TextEvent`]s:
/// [`on_change`](Response::on_change) as it is typed, [`on_commit`](Response::on_commit) once an edit
/// is done, [`on_end`](Response::on_end) as it ends.
///
/// The draft follows the app's value while nothing is typed, in a focused field too. An edit holds it
/// until the value is what was typed, or until the session ends: a field that commits what the app does
/// not take shows the app's value again, and one that keeps the focus past its commit, as on Enter,
/// once that value moves. Escape brings the draft back to the value.
///
/// While focused it asks for IME text ([`Recorder::request_ime_area`]); the draft changes only on the
/// input method's commit, which types as keys do, so control characters (newlines included) are
/// dropped. A line break in a value shows as a space in a single-line field, which hands nothing back
/// unless edited.
///
/// The wheel pans only along the axis the text overflows (x single-line, y for
/// [`Self::multiline`]) and reaches the container behind on the other.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct TextEdit<'a> {
    value: TextInput<'a>,
    field: Field<'a>,
}

/// Everything a [`TextEdit`] is but its text.
#[derive(Debug)]
struct Field<'a> {
    widget: Widget,
    style: Option<&'a TextEditTheme>,
    overrides: TextStyleOverrides,
    placeholder: TextInput<'a>,
    icon: Option<Glyph<'a>>,
    /// Set via [`Self::multiline`].
    multiline: bool,
    /// Caller alignment of the text in the inner rect; `None` picks by mode.
    text_align: Option<Align>,
    /// Max Unicode scalar values; `None` is unbounded.
    max_chars: Option<usize>,
    select_all_on_focus: bool,
    escape_falls_through: bool,
    presence: Presence,
}

impl<'a> TextEdit<'a> {
    /// A single-line editor of `value`.
    #[track_caller]
    pub fn new(value: impl Into<TextInput<'a>>) -> Self {
        // A scrolling viewport over one child: text placement is an alignment and needs the
        // arranged rect, and a panned axis reports no min-content, so a `Fill` field in a
        // narrower container scrolls instead of refusing to fit. A line pans along itself alone,
        // so its height is a floor no scroll beside it squeezes, as an HTML `<input>` keeps its
        // line; `show` has a multi-line field pan both ways. `show` narrows `SCROLL` to the
        // overflow axis before the node records.
        let widget = Widget::new()
            .pans(BVec2::new(true, false))
            .sense(Sense::CLICK | Sense::DRAG | Sense::SCROLL)
            .focusable(true);
        Self {
            value: value.into(),
            field: Field {
                widget,
                style: None,
                overrides: TextStyleOverrides::NONE,
                placeholder: TextInput::Borrowed(""),
                icon: None,
                multiline: false,
                text_align: None,
                max_chars: None,
                select_all_on_focus: false,
                escape_falls_through: false,
                presence: Presence::Always,
            },
        }
    }

    /// Per-instance override of [`WidgetsTheme::text_edit`];
    /// all-or-nothing. To tweak one axis, share a bundle with
    /// `..ui.theme_part::<WidgetsTheme>().text_edit.clone()`.
    /// Buffer font/leading/color live on the per-state `text` overrides
    /// ([`palantir_core::TextStyleOverrides`]).
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a TextEditTheme>>) -> Self {
        self.field.style = valid::style(s);
        self
    }

    /// Fill color for the buffer, overriding the resolved look's.
    ///
    /// # Panics
    ///
    /// Panics unless `color` is a [color](palantir_core::widget::domain::is_color).
    #[track_caller]
    pub const fn color(mut self, color: RgbaF32) -> Self {
        self.field.overrides.color = Some(domain::color(color));
        self
    }

    /// Font size in logical px, overriding the resolved look's. Named apart from
    /// [`Configure::size`], the widget's layout extent.
    ///
    /// # Panics
    ///
    /// Panics unless `px` is a [length](palantir_core::widget::domain::is_length).
    #[track_caller]
    pub const fn font_size(mut self, px: f32) -> Self {
        self.field.overrides.font_size = Some(domain::length(px));
        self
    }

    /// Line height as a multiple of the font size, overriding the resolved look's
    /// `line_height_factor`. Sets the caret's height with it.
    ///
    /// # Panics
    ///
    /// Panics unless `factor` is [positive](palantir_core::widget::domain::is_positive).
    #[track_caller]
    pub const fn line_height_factor(mut self, factor: f32) -> Self {
        self.field.overrides.line_height_factor = Some(domain::positive(factor));
        self
    }

    /// Family to shape against, overriding the resolved look's.
    pub const fn family(mut self, family: FontFamily) -> Self {
        self.field.overrides.family = Some(family);
        self
    }

    /// Weight to shape against, overriding the resolved look's.
    pub const fn weight(mut self, weight: FontWeight) -> Self {
        self.field.overrides.weight = Some(weight);
        self
    }

    /// Upright or italic, overriding the resolved look's.
    pub const fn slant(mut self, slant: FontSlant) -> Self {
        self.field.overrides.slant = Some(slant);
        self
    }

    /// Every text axis at once, for a wrapper handing on overrides its own setters checked.
    pub(crate) const fn overrides(mut self, overrides: TextStyleOverrides) -> Self {
        self.field.overrides = overrides;
        self
    }

    /// [`Self::weight`] with [`FontWeight::BOLD`].
    pub const fn bold(mut self) -> Self {
        self.field.overrides.weight = Some(FontWeight::BOLD);
        self
    }

    /// Italic via [`Self::slant`]; `.bold().italic()` is bold italic.
    pub const fn italic(mut self) -> Self {
        self.field.overrides.slant = Some(FontSlant::Italic);
        self
    }

    /// Select the whole buffer when the field gains focus, so the first keystroke replaces it.
    /// Focus from a click selects on the release, unless the press dragged a selection or
    /// double-clicked a word. Default off.
    pub const fn select_all_on_focus(mut self, select_all_on_focus: bool) -> Self {
        self.field.select_all_on_focus = select_all_on_focus;
        self
    }

    /// Drop `ESCAPE` from the field's scope so Escape resolves to the enclosing overlay, for a
    /// field that filters its container (a palette's search box). Off by default: in a rename or
    /// value editor Escape cancels and must not reach past the field.
    pub const fn escape_falls_through(mut self, escape_falls_through: bool) -> Self {
        self.field.escape_falls_through = escape_falls_through;
        self
    }

    /// Cap the buffer at `n` characters. Insertions are truncated, at the start of a grapheme
    /// cluster that does not fit whole; longer existing content is left alone. `n == 0` rejects
    /// every insertion.
    pub const fn max_chars(mut self, n: usize) -> Self {
        self.field.max_chars = Some(n);
        self
    }

    /// Position of the text inside the inner rect. Defaults: `Align::LEFT` single-line,
    /// `Align::TOP_LEFT` multi-line. Distinct from [`Configure::align`], which positions the
    /// widget in its parent's slot.
    pub fn text_align(mut self, a: impl Into<Align>) -> Self {
        self.field.text_align = Some(a.into());
        self
    }

    /// Switch to multi-line: Enter inserts `\n`, paste keeps newlines and text soft-wraps.
    pub const fn multiline(mut self, multiline: bool) -> Self {
        self.field.multiline = multiline;
        self
    }

    /// Text drawn in place of an empty buffer, focused or not; an empty `Hug` field sizes to it.
    pub fn placeholder(mut self, text: impl Into<TextInput<'a>>) -> Self {
        self.field.placeholder = text.into();
        self
    }

    /// An icon before the text, [`TextEditTheme::gap`] apart from it: one of the registry, or one
    /// the app [draws](Glyph::Painted). It stays as the text pans, and a press on it is one on the
    /// field.
    pub fn icon(mut self, icon: impl Into<Glyph<'a>>) -> Self {
        self.field.icon = Some(icon.into());
        self
    }

    /// Show only while its text is edited, in the place of a widget of the same id, which begins and
    /// ends that ([`TextEdit::open`]).
    pub(crate) const fn while_editing(mut self) -> Self {
        self.field.presence = Presence::WhileEditing;
        self
    }

    /// Take over the placement of `from` in its parent and the bounds of its size, not its contents
    /// or behavior, for a widget handing its slot to its editor mid-gesture. Size, padding and
    /// transform stay the editor's; a `None` margin keeps its themed default.
    pub(crate) fn adopt_placement(mut self, from: &Widget) -> Self {
        let from = from.authored();
        let field = self
            .field
            .widget
            .configure()
            .align(from.align())
            .visibility(from.visibility())
            .disabled(from.disabled())
            .tab_stop(from.tab_stop())
            .tab_idx(from.tab_idx())
            .min_width(from.min_width().unwrap_or(0.0))
            .min_height(from.min_height().unwrap_or(0.0))
            .max_width(from.max_width().unwrap_or(f32::INFINITY))
            .max_height(from.max_height().unwrap_or(f32::INFINITY));
        if let Some(margin) = from.margin() {
            field.margin(margin);
        }
        self
    }

    /// Record the editor.
    pub fn show(self, ui: &mut Recorder) -> Response<TextEvent> {
        let Self { value, mut field } = self;
        field.widget.configure().default_clip(ClipMode::Rect);
        let response = field.widget.response(ui);
        // The row is held for the whole record because its stages are separated by `&mut Recorder`
        // calls.
        ui.with_state::<TextEditState, _>(response.id, |ui, state| {
            if response.disabled {
                state.abandon();
            }
            let cur = match &value {
                TextInput::Borrowed(text) => text,
                TextInput::Owned(text) => text.as_str(),
                TextInput::Interned(text) => ui.text(*text),
            };
            state.read_cur(cur, field.multiline);
            field.record(ui, state, response)
        })
    }
}

/// The editor of a widget that shows one only while its text is edited, under that widget's id.
impl TextEdit<'static> {
    /// The text the field `id` shows, whatever the app's value is; `None` before it opens.
    pub(crate) fn draft(window: &Window, id: WidgetId) -> Option<&str> {
        window
            .state::<TextEditState>(id)
            .map(|state| state.draft.as_str())
    }

    fn session(window: &Window, id: WidgetId) -> Session {
        window
            .state::<TextEditState>(id)
            .map_or(Session::Closed, |state| state.session)
    }

    /// Whether the text of the field `id` is edited, or is from the next record on. Mints no row.
    pub(crate) fn is_editing(window: &Window, id: WidgetId) -> bool {
        Self::session(window, id) != Session::Closed
    }

    /// Whether the session of the field `id` was asked for and has not begun.
    pub(crate) fn is_asked(window: &Window, id: WidgetId) -> bool {
        Self::session(window, id) == Session::Asked
    }

    /// Ask for a session of the field `id`, which begins where its next record has the focus.
    pub(crate) fn ask(commands: &mut UiCommands, id: WidgetId) {
        commands.change_state::<TextEditState>(id, |state| {
            if state.session == Session::Closed {
                state.session = Session::Asked;
            }
        });
    }

    /// Take back what was [asked](Self::ask) of the field `id`.
    pub(crate) fn withdraw(commands: &mut UiCommands, id: WidgetId) {
        commands.change_state::<TextEditState>(id, |state| {
            if state.session == Session::Asked {
                state.session = Session::Closed;
            }
        });
    }

    /// Whether the field `id` shows in the place of its widget in this record: it is in a session, or
    /// one was asked for and the focus came. Mints no row.
    pub(crate) fn takes_place(window: &Window, id: WidgetId) -> bool {
        match Self::session(window, id) {
            Session::Closed => false,
            Session::Asked => window.focused() == Some(id),
            Session::Open => true,
        }
    }

    /// Begin the session of the field `id` over `value`, all selected, ahead of its first record: what
    /// is typed until then reaches it through [`Self::stand_by`].
    pub(crate) fn open(commands: &mut UiCommands, id: WidgetId, value: String) {
        commands.change_state::<TextEditState>(id, move |state| {
            if !state.in_session() {
                state.open(&value);
            }
        });
    }

    /// Have the field of `editor`, not shown, take the input of its widget once it is
    /// [open](Self::open).
    pub(crate) fn stand_by(ui: &mut Recorder, editor: Response<TextEvent>, face: Face) {
        let id = editor.id;
        let edit = FieldEdit {
            id,
            text_box: id,
            face: Some(face),
            rules: EditRules {
                multiline: false,
                max_chars: None,
            },
            select_all_on_focus: true,
            keys: KeyScope::new(KeyFilter::TEXT_FIELD).with_chords(&EditAction::CHORDS),
            presence: Presence::WhileEditing,
        };
        editor.handle(ui, On::Input(id), edit, FieldEdit::update);
    }

    /// Drop the session of the field `id`, asked for or open, with nothing committed, as its widget
    /// shows itself. Whether there was one. Mints no row.
    pub(crate) fn abandon(ui: &mut Recorder, id: WidgetId) -> bool {
        let edited = Self::is_editing(ui, id);
        if edited {
            EditMenu::close_now(ui, id);
            ui.with_state::<TextEditState, _>(id, |_, state| state.abandon());
        }
        edited
    }
}

impl Field<'_> {
    fn record(
        mut self,
        ui: &mut Recorder,
        state: &mut TextEditState,
        mut response: Response,
    ) -> Response<TextEvent> {
        let id = response.id;
        let now = ui.now();
        let rules = EditRules {
            multiline: self.multiline,
            max_chars: self.max_chars,
        };
        if self.multiline {
            self.widget.configure().pans(BVec2::TRUE);
        } else {
            // A field that was multi-line may hold a break in its draft.
            Editor::new(&mut state.draft, &mut state.edit, rules, now).enforce_single_line();
        }
        // The focus that came with no edge of this field's, as an app gives it to one it is about to
        // show.
        if !state.in_session() && !response.disabled && ui.focused() == Some(id) {
            state.begin(self.select_all_on_focus);
        }
        // So does a menu the app opens over a field nobody focused.
        let begun_by_menu = !state.in_session() && !response.disabled && EditMenu::is_open(ui, id);
        if begun_by_menu {
            state.begin(false);
        }
        state.fresh = false;
        response.focused = state.in_session();
        let mut filter = KeyFilter::TEXT_FIELD;
        filter.set(KeyFilter::ESCAPE, !self.escape_falls_through);
        let keys = KeyScope::new(filter).with_chords(&EditAction::CHORDS);
        self.widget.configure().input_scope(keys);
        // `wear` substitutes theme padding/margin where unconfigured.
        let theme = ui.theme_part::<WidgetsTheme>();
        let slot = self.style.unwrap_or(&theme.text_edit);
        let caret_color = slot.caret;
        let caret_width = slot.caret_width;
        let selection_color = slot.selection;
        let placeholder_color = slot.placeholder;
        let plan = slot.plan(&response);
        let mut look = self.widget.wear(ui, plan);
        // After the look animates, so a per-axis override outranks the theme in every state.
        look.text = self.overrides.apply(&look.text);
        let padding = self.widget.authored().padding().unwrap();
        let (text_box, padding) = match self.icon {
            Some(_) => (FieldEdit::icon_text_box(id), padding),
            // `Tree::open_node` folds chrome stroke width into the stored padding and the encoder's
            // clip mask deflates by it, so glyph and caret coordinates must use that value or the
            // top glyph row is scissored away.
            None => (id, look.chrome.content_inset(padding)),
        };
        let face = Face {
            font: look.text.font(),
            padding,
            caret_width,
            text_align: self.text_align,
        }
        .drawn();
        let edit = FieldEdit {
            id,
            text_box,
            face,
            rules,
            select_all_on_focus: self.select_all_on_focus,
            keys,
            presence: self.presence,
        };
        let editor = response
            .making()
            .handle(ui, On::Input(id), edit, FieldEdit::update);
        let Some(face) = face else {
            // It records no menu, so none may stay open.
            EditMenu::close_now(ui, id);
            if begun_by_menu {
                state.abandon();
                response.focused = false;
            }
            self.widget.limit_scroll(Sense::NONE);
            self.widget
                .record(ui, Some(&look.chrome), Layers::new(), |_| {});
            return response.making();
        };
        if state.edit.drag_anchor.is_some() {
            // A press selects from its first move on, short of the threshold a drag starts at.
            editor.handle(ui, On::Pointer(PointerWake::MOVE), edit, FieldEdit::update);
        }
        // In the box of the last layout; `ViewFit` below says what another one changes.
        let layout = edit.laid_out(face, ui);
        EditMenu::show(ui, editor, state, edit);

        let cursor = state.composition.roll(ui.ime_preedit(id), self.multiline);
        let composing = cursor.is_some();
        let in_session = state.in_session();
        let selection = state.edit.selection_range();

        let placeholder: &str = match &self.placeholder {
            TextInput::Borrowed(text) => text,
            TextInput::Owned(text) => text,
            TextInput::Interned(text) => {
                state.placeholder.clear();
                state.placeholder.push_str(ui.text(*text));
                &state.placeholder
            }
        };
        let Shown { text, caret, wash } = match cursor {
            Some(cursor) => {
                let at = state.edit.caret.byte;
                state.composition.splice(&state.draft, at, cursor)
            }
            None => Shown {
                text: &state.draft,
                caret: state.edit.caret,
                wash: in_session.then_some(selection).flatten(),
            },
        };
        let geometry = TextGeometry::resolve(
            ui,
            GeometryInput {
                layout,
                text,
                placeholder,
                caret,
                selection: wash,
            },
            &mut state.selection_rects,
        );
        let panned = PannedText {
            text_box,
            padding,
            content: geometry.scroll_content(),
            wraps: self.multiline,
        };
        ui.tracked(panned, PannedText::fit);
        let viewport = panned.view(ui);
        let view = state.view.update(ViewUpdateInput {
            geometry,
            viewport,
            caret,
            edit: SeenEdit {
                caret: state.edit.caret,
                selection: state.edit.selection,
                revision: state.edit.revision,
                in_session,
            },
            now,
        });
        if in_session {
            // The caret in the block's own space, at the scroll its follow just settled.
            let caret = geometry.caret_pos;
            let local = Rect::new(caret.x, caret.y_top, caret_width, caret.line_height);
            let caret = state
                .view
                .scroll
                .transform(Vec2::ZERO, ui.display())
                .apply_rect(local);
            ui.request_ime_area(FieldEdit::block_id(id), caret);
        }
        self.widget.limit_scroll(view.wheel_axes);
        PaintInput {
            chrome: look.chrome,
            icon: self.icon.map(|glyph| FieldIcon {
                glyph,
                id: id.with("icon"),
                text_box,
                gap: slot.gap,
            }),
            block_id: FieldEdit::block_id(id),
            text,
            preedit_underline: composing.then_some(caret_width),
            placeholder,
            geometry,
            selection_rects: &state.selection_rects,
            selection_color,
            text_style: look.text,
            placeholder_color,
            scroll: state.view.scroll,
            caret: in_session.then_some(CaretPaint {
                pos: geometry.caret_pos,
                width: caret_width,
                color: caret_color,
                animation: view.caret_animation,
            }),
        }
        .record(ui, self.widget);
        response.making()
    }
}

impl Configure for TextEdit<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.field.widget.configure()
    }
}

#[cfg(feature = "internals")]
mod internals {
    use crate::widgets::text_edit::TextEdit;
    use crate::widgets::text_edit::field_state::TextEditState;
    use palantir_core::{Configure, WidgetId, Window};

    impl<'a> TextEdit<'a> {
        /// A field `id` over `text`, which takes each edit ahead of the record, as an app's update
        /// does from [`on_change`](palantir_core::Response::on_change).
        #[track_caller]
        pub fn live(window: &Window, id: WidgetId, text: &'a mut String) -> Self {
            if let Some(state) = window.state::<TextEditState>(id)
                && state.draft != state.cur
            {
                text.clone_from(&state.draft);
            }
            TextEdit::new(text.as_str()).id(id)
        }
    }
}

#[cfg(test)]
mod tests;
