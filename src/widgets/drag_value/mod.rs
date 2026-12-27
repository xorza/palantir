//! The scrubbable number field: drag to change, click to type.

mod number_edit;

use std::ops::RangeInclusive;

use glam::Vec2;

use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::key_class::KeyFilter;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::align::Align;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::grid_cell::GridCell;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::layout::visibility::Visibility;
use crate::primitives::math::domain;
use crate::primitives::paint::border::Border;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::text::text_input::TextInput;
use crate::scene::node::Node;
use crate::shape::Shape;
use crate::text::wrap::TextWrap;
use crate::theme::drag_value::DragValueTheme;
use crate::theme::look::theme_slot::ThemeSlot;
use crate::ui::commands::UiCommands;
use crate::ui::edit::Edit;
use crate::ui::edit_end::EditEnd;
use crate::ui::recorder::{Recorder, Recording};
use crate::ui::window::Window;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::widget::Widget;
use crate::widgets::axis_keys::AxisKeys;
use crate::widgets::bound_num::{self, MAX_DECIMALS, Numeric};
use crate::widgets::drag_value::number_edit::{
    DragValueState, NumberDrag, NumberRule, TypesNumber,
};
use crate::widgets::text_edit::TextEdit;
use crate::widgets::text_edit::field_edit::Face;
use crate::widgets::text_edit::text_layout;

/// A numeric field over a number the app keeps, which you scrub by dragging horizontally: each pixel of
/// left-button travel changes the value by `speed`, optionally clamped. An integer moves by whole
/// steps, a float snaps to `decimals`. Theme slot `drag_value`.
///
/// Each value a gesture reaches is an [`on_change`](Response::on_change), and its end, a release,
/// Enter or a blur, an [`on_commit`](Response::on_commit) where the value left the one it began from
/// ([`Edit`]). A scrub that ends while disabled commits nothing.
///
/// Unless [`Self::editable`] is off, a plain click swaps in an inline `TextEdit`
/// ([`DragValueTheme::editor`]) for exact entry; Enter or click-away commits, Escape restores the
/// value the edit began from, and text that is no number holds it. The editor keeps the chip's width
/// and scrolls longer values. One opened under a held scrub goes on from it, one gesture with one
/// commit.
///
/// ```
/// # use palantir::{DragValue, Ui};
/// enum Action { Gain(f64) }
///
/// fn gain(ui: &mut Ui<Action>, gain: f64) {
///     DragValue::new(gain).range(0.0..=4.0).speed(0.01).show(ui).on_change(ui, Action::Gain);
/// }
/// ```
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct DragValue<'a, T> {
    widget: Widget,
    value: T,
    rule: NumberRule,
    suffix: TextInput<'a>,
    editable: bool,
    range_fill: bool,
    text_align: Align,
    style: Option<&'a DragValueTheme>,
}

impl<'a, T: Numeric> DragValue<'a, T> {
    /// A scrub chip of `value`, unbounded until [`Self::range`].
    #[track_caller]
    pub fn new(value: T) -> Self {
        Self {
            widget: Widget::leaf().focusable(true).input_scope(
                KeyFilter::TEXT
                    .union(KeyFilter::ENTER)
                    .union(AxisKeys::SCOPE),
            ),
            value,
            rule: NumberRule {
                speed: 1.0,
                min: f64::NEG_INFINITY,
                max: f64::INFINITY,
                step: None,
                decimals: 2,
            },
            suffix: TextInput::Borrowed(""),
            editable: true,
            range_fill: false,
            text_align: Align::CENTER,
            style: None,
        }
    }

    /// The value's position inside the chip, and the inline editor's. Default
    /// [`Align::CENTER`].
    pub fn text_align(mut self, a: impl Into<Align>) -> Self {
        self.text_align = a.into();
        self
    }

    /// Value change per logical pixel of horizontal drag. Default `1.0`.
    ///
    /// # Panics
    ///
    /// Panics unless `speed` is finite and above zero.
    #[track_caller]
    pub const fn speed(mut self, speed: f64) -> Self {
        self.rule.speed = domain::f64::positive(speed);
        self
    }

    /// Clamps the value into `range`; default unbounded. An end may be infinite and a reversed
    /// range is ordered. See [`Slider::new`](crate::Slider::new) for why this is a builder step
    /// here.
    ///
    /// # Panics
    ///
    /// Panics if either end is NaN.
    #[track_caller]
    pub const fn range(mut self, range: RangeInclusive<f64>) -> Self {
        let bounds = domain::f64::bounds(range);
        self.rule.min = *bounds.start();
        self.rule.max = *bounds.end();
        self
    }

    /// Snap the value to multiples of `step` from the range's `min`, or from zero while `min` is
    /// unbounded, or too large for an `f64` to hold a step from it, as
    /// [`Slider::step`](crate::Slider::step) does: a scrub, an arrow and typed entry all land on
    /// the grid, and an arrow moves one `step`, or nothing with no grid value ahead of it.
    /// Continuous by default.
    ///
    /// # Panics
    ///
    /// Panics unless `step` is finite and greater than zero.
    #[track_caller]
    pub const fn step(mut self, step: f64) -> Self {
        self.rule.step = Some(domain::f64::positive(step));
        self
    }

    /// Digits after the decimal point, for display and the precision a float drag snaps to;
    /// keyboard entry stays exact unless a [step](Self::step) is set. Ignored by the integer
    /// target. Default `2`. `n` is coerced to at most 15, the digits an `f64` holds.
    pub const fn decimals(mut self, n: usize) -> Self {
        self.rule.decimals = if n < MAX_DECIMALS { n } else { MAX_DECIMALS };
        self
    }

    /// Text appended after the number, such as a unit.
    pub fn suffix(mut self, text: impl Into<TextInput<'a>>) -> Self {
        self.suffix = text.into();
        self
    }

    /// Enables keyboard entry: a click that latches no drag, Enter on the focused chip, a typed
    /// character, or Backspace or Delete, which start it empty, opens the inline `TextEdit`; Enter
    /// and click-away commit, Escape reverts. Default on, as `EditableLabel::editable`.
    pub const fn editable(mut self, editable: bool) -> Self {
        self.editable = editable;
        self
    }

    /// Shows how far along its [range](Self::range) the value sits, as a fill from the chip's left
    /// edge under its figures and its border, in [`DragValueTheme::range_fill`]: the number slider
    /// Blender draws for a property shown as a slider
    /// ([`UILayout.prop`](https://docs.blender.org/api/current/bpy.types.UILayout.html#bpy.types.UILayout.prop)'s
    /// `slider`). Inert while either end of the range is infinite, and while the editor is open.
    /// Default off.
    pub const fn range_fill(mut self, range_fill: bool) -> Self {
        self.range_fill = range_fill;
        self
    }

    /// What the widget needs: the scrub drag, plus the click that opens the editor once
    /// [`Self::editable`] is on. Folded at [`Self::show`], as a setter writing it would make
    /// `editable` depend on chain order.
    fn required_sense(&self) -> Sense {
        if self.editable {
            Sense::CLICK | Sense::DRAG
        } else {
            Sense::DRAG
        }
    }

    /// Per-instance override of [`Theme::drag_value`](crate::Theme::drag_value), covering the chip
    /// and the editor.
    pub fn style(mut self, s: impl Into<Option<&'a DragValueTheme>>) -> Self {
        self.style = s.into();
        self
    }

    /// A focused chip is a spin button: Up/Down step by the [step](Self::step), else one unit of
    /// the last decimal (one for integers), ten with Shift; Page Up/Down step ten; Home/End jump
    /// to a bounded end of the range. Each is a committed edit.
    #[track_caller]
    pub fn show(mut self, ui: &mut Recorder) -> Response<Edit<T>> {
        let required = self.required_sense();
        self.configure().add_sense(required);
        let response = self.widget.response(ui);
        let id = response.id;
        if DragValue::is_editing(ui, id) {
            // An editor that no session goes with never had one, as where another widget took its
            // opening focus.
            let edits = self.editable && !response.disabled;
            if edits && (ui.focused() == Some(id) || TextEdit::in_session(ui, id)) {
                return self.show_editing(ui, id, response.layout_rect);
            }
            ui.set_state(id, DragValueState::Idle);
            TextEdit::abandon(ui, id);
        }
        self.show_chip(ui, response)
    }

    #[track_caller]
    fn show_chip(mut self, ui: &mut Recorder, response: Response) -> Response<Edit<T>> {
        let id = response.id;
        let drag = NumberDrag {
            id,
            value: self.value,
            rule: self.rule,
            editable: self.editable,
        };
        ui.behave(id, id, drag);
        if !response.disabled {
            self.show_reached(ui, id);
        }
        let decimals = self.rule.decimals;
        let value = self.value.bind();
        let text = match &self.suffix {
            TextInput::Borrowed(suffix) => value.label(ui, decimals, suffix),
            TextInput::Owned(suffix) => value.label(ui, decimals, suffix),
            TextInput::Interned(suffix) => {
                let suffix = *suffix;
                ui.with_state::<SuffixScratch, _>(id, |ui, scratch| {
                    scratch.0.clear();
                    scratch.0.push_str(ui.text(suffix));
                    value.label(ui, decimals, &scratch.0)
                })
            }
        };

        let theme = ui.theme();
        let style = self.style.unwrap_or(&theme.drag_value);
        let plan = style.plan(&response, (), theme.text);
        let caret_width = style.caret_width;
        let fill_color = if response.disabled {
            style.range_fill_disabled
        } else {
            style.range_fill
        };
        let look = self.widget.wear(ui, plan);
        if self.editable {
            let padding = text_layout::label_padding(
                self.widget.authored().padding().unwrap(),
                caret_width,
                self.text_align.halign(),
            );
            self.widget.configure().padding(padding);
            let font = look.text.font();
            if look.text.metrics_valid() {
                // A second key typed into the chip in one frame is the editor's, which the first
                // opened and no record shows yet.
                let face = Face {
                    font,
                    padding,
                    caret_width,
                    text_align: Some(self.text_align),
                };
                TextEdit::stand_by(ui, id, face);
                self.hear_typing(ui, id);
            }
        }

        let text_align = self.text_align;
        let figures = |ui: &mut Recorder| {
            ui.add_shape(
                Shape::text(text, look.text.font())
                    .wrap(TextWrap::Truncate)
                    .align(text_align),
                look.text.color,
            );
        };
        match self.range_fraction() {
            Some(fraction) => {
                let fill = RangeFill {
                    fraction,
                    color: fill_color,
                    chrome: &look.chrome,
                };
                self.record_range_fill(ui, fill, figures);
            }
            None => {
                self.widget.record(ui, Some(&look.chrome), figures);
            }
        }
        response.making()
    }

    /// Take the value of the gesture under way, to show.
    fn show_reached(&mut self, ui: &Recorder, id: WidgetId) {
        if let Some(reached) = ui.state(id).and_then(DragValueState::reached) {
            self.value.bind().store(reached);
        }
    }

    fn hear_typing(&self, ui: &mut Recorder, id: WidgetId) {
        let (value, rule) = (self.value, self.rule);
        let mut typing = TypesNumber { id, value, rule };
        ui.hear(id, id, move |state, event, ctx| {
            typing.hear(state, *event, ctx);
        });
    }

    /// Edit mode: the inline `TextEdit` over the same `id`.
    fn show_editing(
        mut self,
        ui: &mut Recorder,
        id: WidgetId,
        prev_rect: Option<Rect>,
    ) -> Response<Edit<T>> {
        self.hear_typing(ui, id);
        // The editor wears the chip's looks and box, or the field resizes on click; an unstyled
        // `TextEdit` would wear `theme.text_edit`.
        let editor = self
            .style
            .unwrap_or_else(|| &ui.theme().drag_value)
            .editor();
        // Hold the editor at the chip's last width, so the field keeps its box on the click that
        // opens it rather than hugging the draft. `Fixed` (floored at `min_size.w`) makes long
        // values scroll. Before the first chip frame, use the field's own sizing.
        let min_size = self.widget.authored().min_size().unwrap_or(Size::ZERO);
        let sizes = self.widget.authored().size().unwrap_or_default();
        let held_w = prev_rect.map(|r| Sizing::fixed(r.size.w.max(min_size.w)));
        let width = held_w.unwrap_or_else(|| sizes.w());
        self.show_reached(ui, id);
        let text = ui.fmt(format_args!("{}", self.value.bind().edit_text()));
        let edit = TextEdit::new(text)
            .while_editing()
            .id(id)
            .text_align(self.text_align)
            .select_all_on_focus(true)
            .style(&editor)
            .padding(
                self.widget
                    .authored()
                    .padding()
                    .unwrap_or(editor.defaults.padding),
            )
            .size((width, sizes.h()))
            .min_size(min_size)
            .max_size(self.widget.authored().max_size().unwrap_or(Size::INF));
        edit.adopt_placement(&self.widget).show(ui).making()
    }

    /// The share of the range from `min` the value covers, in `[0, 1]`, when
    /// [`Self::range_fill`] is on and both ends are finite. A range whose ends meet covers none.
    fn range_fraction(&mut self) -> Option<f32> {
        let NumberRule { min, max, .. } = self.rule;
        if !self.range_fill || !min.is_finite() || !max.is_finite() {
            return None;
        }
        let value = self.value.bind().read().widen();
        Some(bound_num::share_of(value, min, max))
    }

    /// Record the chip over its range `fill`, as two nodes, the way [`Scroll`](crate::Scroll)
    /// splits: a layered box takes the chip's placement and wears its chrome's fill and shadow; a
    /// row of two weighted leaves lays the fill out over that box, clipped to its corners, as a
    /// [`Slider`](crate::Slider)'s are; and the chip fills the box over them, wearing the border,
    /// which so draws over the fill's edge. Cost: an inset shadow lies under the fill, not over it.
    fn record_range_fill<U: Recording>(
        mut self,
        ui: &mut U,
        fill: RangeFill<'_>,
        figures: impl FnOnce(&mut U),
    ) {
        let id = self.widget.resolve(ui.recorder());
        let chrome = fill.chrome;
        let RangeWrappers { outer, chip } = RangeWrappers::split(&self.widget, id);
        let field = chrome.clone().with_border(Border::NONE);
        let edge =
            Chrome::rounded(RgbaF32::TRANSPARENT, chrome.corners).with_border(chrome.paint.border);
        let track = Chrome::rounded(RgbaF32::TRANSPARENT, chrome.corners);
        let filled_chrome = Chrome::new(fill.color);
        let [filled, rest] = Sizing::split(fill.fraction);
        outer.record(ui, Some(&field), |ui| {
            Widget::hstack()
                .id(id.with("track"))
                .size(SizeSpec::FILL)
                .clip(ClipMode::Rounded)
                .record(ui, Some(&track), |ui| {
                    Widget::leaf()
                        .id(id.with("fill"))
                        .size((filled, Sizing::FILL))
                        .record(ui, Some(&filled_chrome), |_| {});
                    Widget::leaf()
                        .id(id.with("rest"))
                        .size((rest, Sizing::FILL))
                        .record(ui, None, |_| {});
                });
            chip.record(ui, Some(&edge), figures);
        });
    }
}

/// A chip's range fill: how far along its range the value sits, the color that shows it, and the
/// chip's chrome, which the box under the fill and the border over it share.
#[derive(Clone, Copy, Debug)]
struct RangeFill<'c> {
    fraction: f32,
    color: RgbaF32,
    chrome: &'c Chrome,
}

/// The two `Widget`s a drag value with a range fill records: an outer `ZStack` (sizing,
/// placement, visibility, transform, the chip's fill) and the chip filling it (identity, input,
/// padding, border, text).
#[derive(Debug)]
struct RangeWrappers {
    outer: Widget,
    chip: Widget,
}

impl RangeWrappers {
    /// Split the chip `widget` of id `id` into the two. The destructure is exhaustive, so a new
    /// `Node` field must be given a side.
    fn split(widget: &Widget, id: WidgetId) -> Self {
        let Widget { ident, node } = *widget;
        let Node {
            mode,
            size,
            min_size,
            max_size,
            padding,
            margin,
            clip,
            gaps,
            justify,
            align,
            child_align,
            pos,
            grid,
            flags,
            visibility,
            transform,
            tab_idx,
        } = node;
        let mut outer = Widget::zstack().id(id.with("range"));
        outer.node = Node {
            size,
            min_size,
            max_size,
            margin,
            align,
            pos,
            grid,
            visibility,
            transform,
            ..outer.node
        };
        let chip = Widget {
            ident,
            node: Node {
                mode,
                size: Some(SizeSpec::FILL),
                min_size: None,
                max_size: None,
                padding,
                margin: Some(Spacing::ZERO),
                clip,
                gaps,
                justify,
                align: Align::default(),
                child_align,
                pos: Vec2::ZERO,
                grid: GridCell::default(),
                flags,
                visibility: Visibility::Visible,
                transform: TranslateScale::IDENTITY,
                tab_idx,
            },
        };
        Self { outer, chip }
    }
}

/// Driving a drag value's editor from outside, by its id, under GTK4's names.
impl DragValue<'static, f64> {
    /// Open the editor of the drag value `id`, whatever its number is, and give it the focus, as a
    /// click does, for an entry a key or a menu asks for; its next show seeds the editor from the
    /// value, all selected. A drag value that is not [editable](DragValue::editable) or is disabled
    /// stays a chip.
    pub fn start_editing(commands: &mut UiCommands, id: WidgetId) {
        commands.change_state(id, DragValueState::open);
        commands.focus(id);
    }

    /// End the edit of the drag value `id` as `end` says: [`EditEnd::Canceled`] restores the value
    /// the edit began from, as Escape does, any other commits the draft. No-op for one that does not
    /// edit.
    pub fn stop_editing(commands: &mut UiCommands, id: WidgetId, end: EditEnd) {
        commands.end_edit(id, end);
    }

    /// Whether the drag value `id` shows its editor, or opens it on its next show. Allocates no
    /// row.
    pub fn is_editing(window: &Window, id: WidgetId) -> bool {
        window
            .state::<DragValueState>(id)
            .is_some_and(DragValueState::is_editing)
    }
}

impl<T> Configure for DragValue<'_, T> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}

/// An interned suffix's characters copied out of the arena for formatting; retained, so a steady suffix allocates once.
#[derive(Debug, Default)]
struct SuffixScratch(String);

#[cfg(test)]
mod tests;
