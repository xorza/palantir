//! The editable text leaf and the machinery one edit costs: buffer, selection and undo
//! ([`editor`], [`edit_state`], [`history`]), keys and gestures ([`edit_action`],
//! [`input_pass`]), the input method's composition ([`composition`]),
//! placement and caret mapping ([`text_layout`], [`text_geometry`],
//! [`paint_input`]), the session and its commit ([`session`]), retained scroll
//! ([`view_state`]), and grapheme/word walks ([`unicode`]).

use crate::ui::recorder::Recording;
use crate::ui::window::Window;
#[cfg(feature = "internals")]
pub(crate) mod bench;
mod composition;
mod edit_action;
mod edit_state;
mod editor;
mod history;
mod input_pass;
mod paint_input;
mod session;
mod text_geometry;
pub(crate) mod text_layout;
pub(crate) mod unicode;
mod view_state;

use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::align::Align;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::scroll_axes::ScrollAxes;
use crate::primitives::math::domain;
use crate::primitives::text::text_input::TextInput;
use crate::text::font_family::FontFamily;
use crate::text::font_slant::FontSlant;
use crate::text::font_weight::FontWeight;
use crate::text::text_pos::TextPos;
use crate::theme::look::theme_slot::ThemeSlot;
use crate::theme::text_edit::TextEditTheme;
use crate::theme::text_style_overrides::TextStyleOverrides;
use crate::ui::edit_end::EditEnd;
use crate::ui::recorder::Recorder;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::widget::Widget;
use crate::widgets::menu::Menu;
use crate::widgets::text_edit::composition::{Composition, CompositionPass, Shown};
use crate::widgets::text_edit::edit_state::EditState;
use crate::widgets::text_edit::editor::{EditRules, Editor};
use crate::widgets::text_edit::history::EditKind;
use crate::widgets::text_edit::input_pass::{AcceptPolicy, InputPass, InputResult};
use crate::widgets::text_edit::paint_input::{CaretPaint, PaintInput};
use crate::widgets::text_edit::session::{EditSession, SessionInput, SessionOutcome};
use crate::widgets::text_edit::text_geometry::{GeometryInput, TextGeometry};
use crate::widgets::text_edit::text_layout::{LayoutInput, TextLayout};
use crate::widgets::text_edit::view_state::{ViewState, ViewUpdateInput};
use glam::Vec2;
use std::mem;

#[derive(Clone, Default, Debug)]
struct TextEditState {
    edit: EditState,
    session: EditSession,
    view: ViewState,
    /// Selection wash, retained so a held drag allocates once. Kept here, not in [`ViewState`],
    /// so its borrow stays disjoint from `ViewState::update`.
    selection_rects: Vec<Rect>,
    /// An interned placeholder copied out of the arena, so the pass can measure it under `&mut Recorder`.
    placeholder: String,
    composition: Composition,
    /// A [buffered](TextEdit::buffered) field's text.
    draft: String,
    hold: DraftHold,
    /// A buffered field's current value, copied out like `placeholder`.
    cur: String,
    /// One run of typed presses, joined before it is inserted.
    typed: String,
}

/// What keeps a [buffered](TextEdit::buffered) field's draft from its current value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum DraftHold {
    /// Nothing: the draft follows the value.
    #[default]
    Following,
    /// The draft holds an edit of this session.
    Edited,
    /// The edit was handed over: the draft stands until the value moves, by the caller's adoption
    /// of it or by anything else.
    Committed,
}

/// The field whose pass last ended in an edit session, the one [`TextEdit::request_commit`]
/// asks. It may be over since: the field's own [`EditSession`] says.
#[derive(Clone, Copy, Debug)]
struct SessionField(WidgetId);

impl TextEditState {
    /// Read the current value, on one line unless `multiline`, and bring the draft to it where
    /// nothing holds it.
    fn read_cur(&mut self, cur: &str, multiline: bool) {
        // Behind the old value, to compare the two with no buffer of their own.
        let old = self.cur.len();
        if multiline {
            self.cur.push_str(cur);
        } else {
            unicode::push_single_line(&mut self.cur, cur);
        }
        let moved = self.cur[..old] != self.cur[old..];
        self.cur.drain(..old);
        if self.hold == DraftHold::Committed && moved {
            self.hold = DraftHold::Following;
        }
        if self.hold == DraftHold::Following {
            self.follow_cur();
        }
    }

    /// Bring an unedited draft to the current value. A text selected whole, as a field that selects
    /// on focus shows it, is selected anew, so the first key still replaces it.
    fn follow_cur(&mut self) {
        if self.draft == self.cur {
            return;
        }
        let whole =
            !self.draft.is_empty() && self.edit.selection_range() == Some(0..self.draft.len());
        self.draft.clone_from(&self.cur);
        if whole {
            self.edit.selection = Some(0);
            self.edit.caret = TextPos::downstream(self.draft.len());
        }
    }
}

/// Editable text leaf: typing (see [`KeyText`](crate::KeyText)), caret motion, drag-select,
/// multi-line, cut/copy/paste, undo/redo and escape-to-blur. [`Self::new`] borrows
/// `&'a mut String`, the host's storage, and edits it live; [`Self::buffered`] edits a draft of its
/// own and hands the result back on commit.
///
/// While focused it asks for IME text ([`Recorder::request_ime_area`]); the bound `String` changes only
/// on commit. Commits type as keys do, so control characters (newlines included) are dropped.
///
/// The wheel pans only along the axis the text overflows (x single-line, y for
/// [`Self::multiline`]) and reaches the container behind on the other.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct TextEdit<'a> {
    text: Bound<'a>,
    field: EditField<'a>,
}

/// Everything a [`TextEdit`] is but its text.
#[derive(Debug)]
struct EditField<'a> {
    widget: Widget,
    style: Option<&'a TextEditTheme>,
    overrides: TextStyleOverrides,
    placeholder: TextInput<'a>,
    /// Set via [`Self::multiline`].
    multiline: bool,
    /// Caller alignment of the text in the inner rect; `None` picks by mode.
    text_align: Option<Align>,
    /// Max Unicode scalar values; `None` is unbounded.
    max_chars: Option<usize>,
    select_all_on_focus: bool,
    escape_falls_through: bool,
}

/// What a [`TextEdit`] edits.
#[derive(Debug)]
enum Bound<'a> {
    Live(&'a mut String),
    /// A draft the field keeps, filled from this value while the field is idle.
    Buffered(TextInput<'a>),
}

impl<'a> TextEdit<'a> {
    /// A single-line editor over `text`, edited in place.
    #[track_caller]
    pub fn new(text: &'a mut String) -> Self {
        Self::over(Bound::Live(text))
    }

    /// A single-line editor of a draft the field keeps under its id, for a value the caller
    /// stores in another form or changes only on a whole edit. The draft follows `cur` until the
    /// first edit, in a focused field too, and resets to it on Escape; on commit it comes back as
    /// [`TextEditResponse::committed_text`] when it differs from `cur`. A field that keeps the
    /// focus past its commit, as on Enter, shows the draft until `cur` changes, to it or to anything
    /// else, and follows `cur` again from there. A line break in
    /// `cur` shows as a space in a single-line field, which hands nothing back unless edited.
    /// The id must be stable across frames.
    #[track_caller]
    pub fn buffered(cur: impl Into<TextInput<'a>>) -> Self {
        Self::over(Bound::Buffered(cur.into()))
    }

    #[track_caller]
    fn over(text: Bound<'a>) -> Self {
        // A scrolling viewport over one child: text placement is an alignment and needs the
        // arranged rect, and a panned axis reports no min-content, so a `Fill` field in a
        // narrower container scrolls instead of refusing to fit. A line pans along itself alone,
        // so its height is a floor no scroll beside it squeezes, as an HTML `<input>` keeps its
        // line; `pass` has a multi-line field pan both ways. `pass` narrows `SCROLL` to the
        // overflow axis before the node records.
        let widget = Widget::scroll(ScrollAxes::HORIZONTAL.layered())
            .sense(Sense::CLICK | Sense::DRAG | Sense::SCROLL)
            .focusable(true);
        Self {
            text,
            field: EditField {
                widget,
                style: None,
                overrides: TextStyleOverrides::NONE,
                placeholder: TextInput::Borrowed(""),
                multiline: false,
                text_align: None,
                max_chars: None,
                select_all_on_focus: false,
                escape_falls_through: false,
            },
        }
    }

    /// Per-instance override of [`Theme::text_edit`](crate::Theme::text_edit); all-or-nothing. To
    /// tweak one axis, share a bundle with `..ui.theme().text_edit.clone()`. Buffer
    /// font/leading/color live on the per-state `text` overrides ([`crate::TextStyleOverrides`]).
    pub fn style(mut self, s: impl Into<Option<&'a TextEditTheme>>) -> Self {
        self.field.style = s.into();
        self
    }

    /// Fill color for the buffer, overriding the resolved look's.
    ///
    /// # Panics
    ///
    /// Panics unless `color` is a [color](crate::widget::domain::is_color).
    #[track_caller]
    pub const fn color(mut self, color: RgbaF32) -> Self {
        color.validate();
        self.field.overrides.color = Some(color);
        self
    }

    /// Font size in logical px, overriding the resolved look's. Named apart from
    /// [`Configure::size`], the widget's layout extent.
    ///
    /// # Panics
    ///
    /// Panics unless `px` is a [length](crate::widget::domain::is_length).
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
    /// Panics unless `factor` is [positive](crate::widget::domain::is_positive).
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

    /// Record the editor and run one frame of editing over its text.
    pub fn show(self, ui: &mut Recorder) -> TextEditResponse {
        let Self { text, mut field } = self;
        field.widget.configure().default_clip(ClipMode::Rect);
        let id = field.widget.resolve(ui);
        // The row is held for the whole pass because its stages are separated by `&mut Recorder` calls.
        ui.with_state::<TextEditState, _>(id, |ui, state| match text {
            Bound::Live(text) => field.pass(ui, state, id, text),
            Bound::Buffered(cur) => field.buffered_pass(ui, state, id, &cur),
        })
    }
}

impl TextEdit<'static> {
    /// Have the field in an edit session, if there is one, commit what it holds as it next
    /// records, the keys of that frame included, and go on editing with its focus, caret and
    /// selection as they are. Returns whether a field was asked, which may commit nothing: a number
    /// whose draft does not parse keeps its value. Asks for a frame.
    ///
    /// For an app about to read the values its fields edit, as on a save chord, which a field
    /// leaves to the app: a [`DragValue`](crate::DragValue), an
    /// [`EditableLabel`](crate::EditableLabel) and a bare field all answer, each through the
    /// `committed` of its response, as AppKit's
    /// [`commitEditing`](https://developer.apple.com/documentation/appkit/nseditor).
    pub fn request_commit(ui: &mut Recorder) -> bool {
        let Some(id) = Self::open_field(ui).filter(|&id| Self::in_session(ui, id)) else {
            return false;
        };
        ui.with_state::<TextEditState, _>(id, |_, state| state.session.ask_commit());
        ui.request_repaint();
        true
    }

    /// The field that has yet to hand over what was typed in it: one in an edit session, or whose
    /// session this frame's input ended, which commits as it records.
    pub fn open_field(window: &Window) -> Option<WidgetId> {
        let &SessionField(id) = window.singleton::<SessionField>()?;
        let state = window.state::<TextEditState>(id)?;
        let open = state.session.was_held(window.record_frame_idx());
        open.then_some(id)
    }

    /// Whether the field `id` is in an edit session: it holds the focus, or its own edit menu is
    /// open. The field commits as its session ends.
    ///
    /// A widget that shows a field only while it edits closes its editor once it [is
    /// over](Self::is_over), ends a session through [`Self::blur`], and calls
    /// [`Self::forget_session`] wherever it stops recording the field.
    pub(crate) fn in_session(window: &Window, id: WidgetId) -> bool {
        window.focused() == Some(id) || Menu::is_open(window, id)
    }

    /// Whether the edit of a field shown only while it edits is over: `edited` says Enter or Escape
    /// ended it, or it is in no session after its frame, by a blur or because it never had one, as
    /// where another widget took its opening focus first. A commit the app
    /// [asked for](Self::request_commit) ends nothing.
    pub(crate) fn is_over(window: &Window, edited: &TextEditResponse) -> bool {
        edited.ended.is_some() || !Self::in_session(window, edited.response.id)
    }

    /// Whether the session the field `id` held in its last pass is over and its commit is due.
    pub(crate) fn session_ending(window: &Window, id: WidgetId) -> bool {
        window
            .state::<TextEditState>(id)
            .is_some_and(|state| state.session.was_held(window.record_frame_idx()))
            && !Self::in_session(window, id)
    }

    /// Take the focus from the field `id` and its menu, and close the menu, so the field's next
    /// pass ends the session.
    pub(crate) fn blur(ui: &mut Recorder, id: WidgetId) {
        if ui.focused() == Some(id) || ui.is_focus_within(Menu::menu_id(id)) {
            ui.clear_focus();
        }
        Menu::close_now(ui, id);
    }

    /// Drop the session of the field `id`, whose next pass starts one of its own. Mints no row.
    pub(crate) fn forget_session(ui: &mut Recorder, id: WidgetId) {
        Menu::close_now(ui, id);
        if ui.state::<TextEditState>(id).is_some() {
            ui.with_state::<TextEditState, _>(id, |_, state| {
                state.session.forget();
            });
        }
    }
}

impl EditField<'_> {
    /// [`Self::pass`] over the draft of a [buffered](TextEdit::buffered) field.
    fn buffered_pass(
        self,
        ui: &mut Recorder,
        state: &mut TextEditState,
        id: WidgetId,
        cur: &TextInput<'_>,
    ) -> TextEditResponse {
        if !state.session.was_held(ui.record_frame_idx()) {
            state.hold = DraftHold::Following;
        }
        let cur = match cur {
            TextInput::Borrowed(text) => text,
            TextInput::Owned(text) => text.as_str(),
            TextInput::Interned(text) => ui.text(*text),
        };
        state.read_cur(cur, self.multiline);
        // Out of the row, which the pass borrows whole.
        let mut draft = mem::take(&mut state.draft);
        let mut outcome = self.pass(ui, state, id, &mut draft);
        let edited = draft != state.cur;
        outcome.committed_text = (outcome.committed && edited).then(|| draft.clone());
        if outcome.changed {
            state.hold = if edited {
                DraftHold::Edited
            } else {
                DraftHold::Following
            };
        }
        if outcome.committed && state.hold == DraftHold::Edited {
            state.hold = DraftHold::Committed;
        }
        state.draft = draft;
        if outcome.ended == Some(EditEnd::Canceled) {
            state.hold = DraftHold::Following;
            state.follow_cur();
        }
        if outcome.focus_lost && edited {
            // This frame paints the draft, and the value may not take it.
            ui.request_repaint();
        }
        outcome
    }

    fn pass(
        mut self,
        ui: &mut Recorder,
        state: &mut TextEditState,
        id: WidgetId,
        text: &mut String,
    ) -> TextEditResponse {
        if self.multiline {
            self.widget.set_scroll_axes(ScrollAxes::BOTH);
        }
        // Through `Widget::response` so `disabled` is folded in; an earlier copy would report a
        // freshly disabled field as live.
        let mut response = self.widget.response(ui);
        if response.disabled {
            // It must not keep focus, or typing, paste and undo reach the host's buffer.
            TextEdit::blur(ui, id);
        } else if response.right.clicked() {
            // As browsers and Qt focus a field on the press that opens its menu.
            ui.set_focus(id);
        }
        let takes_keys = ui.holds_keys(id);
        let in_session = TextEdit::in_session(ui, id);
        response.focused = in_session;
        // `ACCELERATOR` stays out (see `KeyFilter::TEXT_FIELD`) so Ctrl+S still saves mid-edit. The
        // same value gates the drain in the input pass.
        let mut filter = KeyFilter::TEXT_FIELD;
        filter.set(KeyFilter::ESCAPE, !self.escape_falls_through);
        if in_session {
            self.widget.configure().input_scope(filter);
        }
        // `wear` substitutes theme padding/margin where unconfigured.
        let theme = ui.theme();
        let slot = self.style.unwrap_or(&theme.text_edit);
        let caret_color = slot.caret;
        let caret_width = slot.caret_width;
        let selection_color = slot.selection;
        let placeholder_color = slot.placeholder;
        let plan = slot.plan(&response, (), theme.text);
        let mut look = self.widget.wear(ui, plan);
        // After the look animates, so a per-axis override outranks the theme in every state.
        look.text = self.overrides.apply(&look.text);
        look.text.font().validate();
        // A face too small to draw shapes nothing, and caret and selection derive from the face,
        // so the layout below must not run.
        if !look.text.metrics_valid() {
            // It records no menu, so none may stay open.
            Menu::close_now(ui, id);
            let session = Self::roll_session(ui, state, &mut response, false, None);
            let sense = self.widget.authored().sense();
            self.widget
                .configure()
                .sense(sense.difference(Sense::SCROLL));
            self.widget.record(ui, Some(&look.chrome), |_| {});
            return TextEditResponse::finish(response, false, None, session);
        }
        let font = look.text.font();
        // `Tree::open_node` folds chrome stroke width into the stored padding and the encoder's
        // clip mask deflates by it, so glyph and caret coordinates must use that value or the
        // top glyph row is scissored away.
        let padding = look
            .chrome
            .fold_padding(self.widget.authored().padding().unwrap());
        // The text wraps, aligns and scrolls in the box of the last layout.
        ui.tracked_size(id);
        let prev_block_offset = state.view.block_offset;
        let layout = TextLayout::resolve(LayoutInput {
            response_rect: response.layout_rect,
            padding,
            caret_width,
            font,
            multiline: self.multiline,
            text_align: self.text_align,
            prev_block_offset,
        });
        let rules = EditRules {
            multiline: self.multiline,
            max_chars: self.max_chars,
        };
        // Pre-input caret snapshot, before the input pass's clamp, so an external shrink that
        // displaces the caret still resets the blink.
        let caret_before = state.edit.caret;
        let selection_before = state.edit.selection;
        let InputResult { ended, edited } = InputPass {
            response: &response,
            in_session,
            was_in_session: state.session.was_held(ui.record_frame_idx()),
            takes_keys,
            text,
            layout: &layout,
            policy: AcceptPolicy {
                rules,
                select_all_on_focus: self.select_all_on_focus,
                filter,
            },
            edit: &mut state.edit,
            typed: &mut state.typed,
            scroll: state.view.scroll.offset(),
            composition: &state.composition,
        }
        .run(ui);
        if ended == Some(EditEnd::Canceled) {
            TextEdit::blur(ui, id);
        }

        // One session for the whole menu pass reconciles undo history once. A disabled editor
        // records no menu, which closes any open one, else Cut / Paste / Clear would keep running.
        let menu_edited = !response.disabled && {
            let mut editor = Editor::new(text, &mut state.edit, rules, ui.now());
            editor.show_menu(ui, &response, filter)
        };
        // After the menu, whose close may end the session or hand the focus back.
        let takes_keys = ui.holds_keys(id);
        let preedit = if takes_keys { ui.ime_preedit() } else { None };
        let CompositionPass { started, cursor } = state.composition.roll(preedit, self.multiline);
        let composing = cursor.is_some();
        let cleared = started && {
            let mut editor = Editor::new(text, &mut state.edit, rules, ui.now());
            let had_selection = editor.has_selection();
            if had_selection {
                editor.replace_selection("", EditKind::Delete);
            }
            had_selection
        };
        let changed = edited || menu_edited || cleared;
        let session = Self::roll_session(ui, state, &mut response, changed, ended);
        let in_session = response.focused;
        let caret_moved =
            caret_before != state.edit.caret || selection_before != state.edit.selection;
        let selection = state.edit.selection_range();

        let wheel = if response.disabled {
            Vec2::ZERO
        } else {
            response.scroll.pan(
                layout.font.line_height,
                response
                    .layout_rect
                    .map_or(Size::ZERO, |rect| rect.deflated_by(layout.padding).size),
            )
        };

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
                state.composition.splice(text, at, cursor)
            }
            None => Shown {
                text,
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
        let now = ui.now();
        let view = state.view.update(ViewUpdateInput {
            geometry,
            wheel,
            caret,
            in_session,
            caret_moved,
            changed,
            session_gained: session.gained,
            now,
        });
        if takes_keys {
            // The caret in the field's own space, at the scroll its follow just settled.
            let caret = geometry.caret_pos;
            let local = Rect::new(caret.x, caret.y_top, caret_width, caret.line_height);
            let scrolled = state
                .view
                .scroll
                .transform(Vec2::ZERO, ui.display())
                .apply_rect(local);
            let [left, top, _, _] = layout.padding.to_array();
            let origin = Vec2::new(left, top) + geometry.block_offset;
            let caret = Rect {
                min: scrolled.min + origin,
                size: scrolled.size,
            };
            ui.request_ime_area(id, caret);
        }
        let sense = self.widget.authored().sense();
        self.widget
            .configure()
            .sense(sense.difference(Sense::SCROLL.difference(view.wheel_axes)));
        let text_color = look.text.color;
        PaintInput {
            chrome: look.chrome,
            block_id: id.with("text-block"),
            text,
            preedit_underline: composing.then_some(caret_width),
            placeholder,
            geometry,
            selection_rects: &state.selection_rects,
            selection_color,
            text_color,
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
        TextEditResponse::finish(response, changed, ended, session)
    }

    /// Roll the session onto where the pass left the focus, which `response.focused` then reports.
    fn roll_session(
        ui: &mut Recorder,
        state: &mut TextEditState,
        response: &mut Response,
        changed: bool,
        ended: Option<EditEnd>,
    ) -> SessionOutcome {
        response.focused = TextEdit::in_session(ui, response.id);
        if response.focused {
            ui.set_singleton(SessionField(response.id));
        }
        state.session.roll(SessionInput {
            frame: ui.record_frame_idx(),
            held: response.focused,
            disabled: response.disabled,
            changed,
            ended,
        })
    }
}

impl Configure for TextEdit<'_> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.field.widget.configure()
    }
}

/// What [`TextEdit::show`] returns: the widget's [`Response`] plus the edit signals.
#[derive(Clone, Debug)]
pub struct TextEditResponse {
    /// The widget's pointer/click/hover [`Response`].
    pub response: Response,
    /// The buffer was edited this frame.
    pub changed: bool,
    /// The edit finished this frame and the buffer holds its result: on Enter in a single-line
    /// editor, on the blur ending an edit session, or where the app
    /// [asked](TextEdit::request_commit), the edit going on; never on Escape or a blur because
    /// the editor turned disabled. The field's own edit menu keeps the session. A session commits once,
    /// changed or not, where [`ValueResponse::committed`](crate::ValueResponse::committed) commits
    /// a change alone.
    pub committed: bool,
    /// A [buffered](TextEdit::buffered) field's draft, on the frame it commits a text that
    /// differs from the field's current value; `None` on every other frame, and always for a
    /// field over a bound `String`, whose buffer already holds the result.
    pub committed_text: Option<String>,
    /// How the frame ended the edit, if it did. [`EditEnd::Submitted`] never occurs in multi-line
    /// mode; [`EditEnd::Canceled`] blurs, so [`Self::focus_lost`] fires and [`Self::committed`]
    /// does not.
    pub ended: Option<EditEnd>,
    /// The editor took focus this frame.
    pub focus_gained: bool,
    /// The editor lost focus this frame (clicked away, another widget focused, or Escape); not to
    /// its own edit menu.
    pub focus_lost: bool,
}

impl TextEditResponse {
    const fn finish(
        response: Response,
        changed: bool,
        ended: Option<EditEnd>,
        session: SessionOutcome,
    ) -> Self {
        Self {
            response,
            changed,
            committed: session.committed,
            committed_text: None,
            ended,
            focus_gained: session.gained,
            focus_lost: session.lost,
        }
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::ui::internals::Ui;
    use crate::widgets::text_edit::{TextEdit, TextEditState};

    impl TextEdit<'static> {
        /// The draft the [buffered](TextEdit::buffered) field `id` holds, `None` before it records.
        pub(crate) fn draft(ui: &Ui, id: WidgetId) -> Option<&str> {
            ui.state::<TextEditState>(id)
                .map(|state| state.draft.as_str())
        }
    }
}

#[cfg(test)]
mod tests;
