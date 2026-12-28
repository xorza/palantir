//! The editable text leaf and the machinery one edit costs: the draft, its session and its undo
//! ([`field_state`], [`editor`], [`edit_state`], [`history`]), keys and gestures ([`field_edit`],
//! [`edit_action`], [`edit_menu`]) and what they make ([`text_event`]), the input method's
//! composition ([`composition`]), placement and caret mapping ([`text_layout`], [`text_geometry`],
//! [`paint_input`]), retained scroll ([`view_state`]), and grapheme/word walks ([`unicode`]).

#[cfg(feature = "internals")]
pub(crate) mod bench;
mod composition;
mod edit_action;
mod edit_menu;
mod edit_state;
mod editor;
pub(crate) mod field_edit;
mod field_state;
mod history;
mod paint_input;
pub(crate) mod text_event;
mod text_geometry;
pub(crate) mod text_layout;
pub(crate) mod unicode;
mod view_state;

use glam::Vec2;

use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::pointer_wake::PointerWake;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::align::Align;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::scroll_axes::ScrollAxes;
use crate::primitives::math::domain;
use crate::primitives::text::text_input::TextInput;
use crate::text::font_family::FontFamily;
use crate::text::font_slant::FontSlant;
use crate::text::font_weight::FontWeight;
use crate::theme::text_edit::TextEditTheme;
use crate::theme::text_style_overrides::TextStyleOverrides;
use crate::ui::commands::UiCommands;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::ui::routing::route::On;
use crate::ui::window::Window;
use crate::widget_core::configure::Configure;
use crate::widget_core::configure::ConfigureDefaults;
use crate::widget_core::widget::Widget;
use crate::widgets::menu::Menu;
use crate::widgets::text_edit::composition::Shown;
use crate::widgets::text_edit::edit_menu::EditMenu;
use crate::widgets::text_edit::editor::{EditRules, Editor};
use crate::widgets::text_edit::field_edit::{Face, FieldEdit, Presence};
use crate::widgets::text_edit::field_state::TextEditState;
use crate::widgets::text_edit::paint_input::{CaretPaint, PaintInput};
use crate::widgets::text_edit::text_event::TextEvent;
use crate::widgets::text_edit::text_geometry::{GeometryInput, TextGeometry};
use crate::widgets::text_edit::view_state::{SeenEdit, ViewUpdateInput};

/// Editable text leaf: typing (see [`KeyText`](crate::KeyText)), caret motion, drag-select,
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
        let widget = Widget::scroll(ScrollAxes::HORIZONTAL.layered())
            .sense(Sense::CLICK | Sense::DRAG | Sense::SCROLL)
            .focusable(true);
        Self {
            value: value.into(),
            field: Field {
                widget,
                style: None,
                overrides: TextStyleOverrides::NONE,
                placeholder: TextInput::Borrowed(""),
                multiline: false,
                text_align: None,
                max_chars: None,
                select_all_on_focus: false,
                escape_falls_through: false,
                presence: Presence::Always,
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

    /// Show only while its text is edited, in the place of a widget of the same id, which begins and
    /// ends that ([`TextEdit::open`]).
    pub(crate) const fn while_editing(mut self) -> Self {
        self.field.presence = Presence::WhileEditing;
        self
    }

    /// Take over the placement of `from` in its parent, not its contents or behavior, for a widget
    /// handing its slot to its editor mid-gesture. Size, padding and transform stay the editor's; a
    /// `None` margin keeps its themed default.
    pub(crate) fn adopt_placement(mut self, from: &Widget) -> Self {
        self.field.widget.node.adopt_placement(from.node);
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

    /// Whether the field `id` is in an edit session: it holds the focus, or its own menu is open.
    pub(crate) fn in_session(window: &Window, id: WidgetId) -> bool {
        window
            .state::<TextEditState>(id)
            .is_some_and(|state| state.held)
    }

    /// Begin the session of the field `id` over `value`, all selected, ahead of its first record: what
    /// is typed until then reaches it through [`Self::stand_by`].
    pub(crate) fn open(commands: &mut UiCommands, id: WidgetId, value: String) {
        commands.change_state::<TextEditState>(id, move |state| {
            if !state.held {
                state.open(&value);
            }
        });
    }

    /// Have the field `id`, not shown, take the input of its widget once it is [open](Self::open).
    pub(crate) fn stand_by(ui: &mut Recorder, id: WidgetId, face: Face) {
        let edit = FieldEdit {
            id,
            face: Some(face),
            rules: EditRules {
                multiline: false,
                max_chars: None,
            },
            select_all_on_focus: true,
            filter: KeyFilter::TEXT_FIELD | KeyFilter::ESCAPE,
            presence: Presence::WhileEditing,
        };
        ui.handle(On::Input(id), id, edit, FieldEdit::update);
    }

    /// Drop the session of the field `id` with nothing committed, as its widget stops showing it.
    /// Mints no row.
    pub(crate) fn abandon(ui: &mut Recorder, id: WidgetId) {
        EditMenu::close_now(ui, id);
        if Self::in_session(ui, id) {
            ui.with_state::<TextEditState, _>(id, |_, state| state.abandon());
        }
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
            self.widget.set_scroll_axes(ScrollAxes::BOTH);
        } else {
            // A field that was multi-line may hold a break in its draft.
            Editor::new(&mut state.draft, &mut state.edit, rules, now).enforce_single_line();
        }
        // The focus that came with no edge of this field's, as an app gives it to one it is about to
        // show.
        if !state.held && !response.disabled && ui.focused() == Some(id) {
            state.begin(self.select_all_on_focus);
        }
        // So does a menu the app opens over a field nobody focused.
        let begun_by_menu = !state.held && !response.disabled && Menu::is_open(ui, id);
        if begun_by_menu {
            state.begin(false);
        }
        state.fresh = false;
        response.focused = state.held;
        // `ACCELERATOR` stays out (see `KeyFilter::TEXT_FIELD`) so Ctrl+S still saves mid-edit.
        let mut filter = KeyFilter::TEXT_FIELD;
        filter.set(KeyFilter::ESCAPE, !self.escape_falls_through);
        self.widget.configure().input_scope(filter);
        // `wear` substitutes theme padding/margin where unconfigured.
        let theme = ui.theme();
        let slot = self.style.unwrap_or(&theme.text_edit);
        let caret_color = slot.caret;
        let caret_width = slot.caret_width;
        let selection_color = slot.selection;
        let placeholder_color = slot.placeholder;
        let plan = slot.plan(&response, theme.text);
        let mut look = self.widget.wear(ui, plan);
        // After the look animates, so a per-axis override outranks the theme in every state.
        look.text = self.overrides.apply(&look.text);
        look.text.font().validate();
        // `Tree::open_node` folds chrome stroke width into the stored padding and the encoder's
        // clip mask deflates by it, so glyph and caret coordinates must use that value or the
        // top glyph row is scissored away.
        let padding = look
            .chrome
            .fold_padding(self.widget.authored().padding().unwrap());
        // A face too small to draw shapes nothing, and caret and selection derive from the face.
        let face = look.text.metrics_valid().then(|| Face {
            font: look.text.font(),
            padding,
            caret_width,
            text_align: self.text_align,
        });
        let edit = FieldEdit {
            id,
            face,
            rules,
            select_all_on_focus: self.select_all_on_focus,
            filter,
            presence: self.presence,
        };
        ui.handle(On::Input(id), id, edit, FieldEdit::update);
        let Some(face) = face else {
            // It records no menu, so none may stay open.
            EditMenu::close_now(ui, id);
            if begun_by_menu {
                state.abandon();
                response.focused = false;
            }
            let sense = self.widget.authored().sense();
            self.widget
                .configure()
                .sense(sense.difference(Sense::SCROLL));
            self.widget.record(ui, Some(&look.chrome), |_| {});
            return response.making();
        };
        if state.edit.drag_anchor.is_some() {
            // A press selects from its first move on, short of the threshold a drag starts at.
            ui.handle(On::Pointer(PointerWake::MOVE), id, edit, FieldEdit::update);
        }
        // The text wraps, aligns and scrolls in the box of the last layout.
        ui.tracked_size(id);
        let layout = edit.layout(face, state, ui);
        EditMenu::show(ui, &response, state, edit);

        let takes_keys = ui.holds_keys(id);
        let preedit = if takes_keys { ui.ime_preedit() } else { None };
        let cursor = state.composition.roll(preedit, self.multiline);
        let composing = cursor.is_some();
        let in_session = state.held;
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
        let view = state.view.update(ViewUpdateInput {
            geometry,
            caret,
            edit: SeenEdit {
                caret: state.edit.caret,
                selection: state.edit.selection,
                revision: state.edit.revision,
                in_session,
            },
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
        response.making()
    }
}

impl Configure for TextEdit<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.field.widget.configure()
    }
}

#[cfg(test)]
pub(crate) mod test_internals {
    use crate::host::harness::test_internals::Moves;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::input::interaction::response::Response;
    use crate::ui::Ui;
    use crate::ui::edit_end::EditEnd;
    use crate::ui::window::Window;
    use crate::widget_core::configure::Configure;
    use crate::widgets::text_edit::TextEdit;
    use crate::widgets::text_edit::field_state::TextEditState;
    use crate::widgets::text_edit::text_event::TextEvent;

    /// What a field gave a test's app, which takes each change.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(crate) enum Typed {
        Changed(String),
        Committed(String),
        Ended(EditEnd),
    }

    impl Moves<String> for Typed {
        fn apply(&self, text: &mut String) {
            if let Self::Changed(changed) = self {
                text.clone_from(changed);
            }
        }
    }

    impl Response<TextEvent> {
        /// Give each event of the field as a [`Typed`].
        pub(crate) fn typed(self, ui: &mut Ui<Typed>) -> Self {
            self.on_change(ui, Typed::Changed)
                .on_commit(ui, Typed::Committed)
                .on_end(ui, Typed::Ended)
        }
    }

    impl<'a> TextEdit<'a> {
        /// A field `id` over `text`, which takes each edit ahead of the record, as an app's update
        /// does from [`on_change`](Response::on_change).
        #[track_caller]
        pub(crate) fn live(window: &Window, id: WidgetId, text: &'a mut String) -> Self {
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
