//! The scrubbable number field: drag to change, click to type.

use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::drag_state::DragState;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::key_class::{KeyClass, KeyFilter};
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::sense::Sense;
use crate::primitives::input::watch::KeyboardWake;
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
use crate::ui::edit_end::EditEnd;
use crate::ui::recorder::Recorder;
use crate::ui::recorder::Recording;
use crate::ui::window::Window;
use crate::widget_core::configurator::Configurator;
use crate::widget_core::configure::Configure;
use crate::widget_core::value_response::ValueResponse;
use crate::widget_core::widget::Widget;
use crate::widgets::axis_keys::{self, AxisKeys};
use crate::widgets::bound_num::{self, BoundNum, MAX_DECIMALS, Num, StoreRule, TravelRule};
use crate::widgets::text_edit::TextEdit;
use crate::widgets::text_edit::text_layout;
use glam::Vec2;
use std::mem;
use std::ops::RangeInclusive;

/// One exclusive interaction per [`DragValue`] id: a live [`Scrub`], or an open editor, which
/// records until its session ends, as [`EditableLabel`](crate::EditableLabel)'s does.
#[derive(Debug, Default)]
enum DragValueState {
    #[default]
    Idle,
    Scrubbing(Scrub),
    /// [`DragValue::start_editing`] asked for the editor, which the next show seeds from the
    /// bound value once it settled what the chip was in.
    Opening(Option<Unsettled>),
    Editing(Draft),
    /// [`DragValue::stop_editing`] canceled the edit, so the next show brings `restore` back.
    Canceling {
        restore: Num,
    },
}

/// What an editor asked for from outside interrupted; the drag value's next show, which has the
/// bound value, settles it.
#[derive(Clone, Copy, Debug)]
enum Unsettled {
    /// An edit canceled just before, whose opening value comes back.
    Canceled(Num),
    /// A live scrub, which ends where it stands.
    Scrub(Scrub),
}

/// An open editor's text and the value it is an edit of. Once typed in, every frame parses it into
/// the binding, as egui's `update_while_editing` and Qt's `keyboardTracking` default to
/// (<https://docs.rs/egui/latest/egui/widgets/struct.DragValue.html>). The draft stays the
/// widget's own: [`TextEdit::buffered`] hands its draft back only on the commit.
#[derive(Debug)]
struct Draft {
    buffer: String,
    /// What Escape restores and a commit is a change from: the opening value, or the last commit
    /// the app [asked for](TextEdit::request_commit). It follows the bound value until the first
    /// edit after it, so an untouched editor shows what the app writes and writes nothing itself.
    base: Num,
    typed: bool,
}

impl Draft {
    fn of(value: &BoundNum<'_>) -> Self {
        Self {
            buffer: value.edit_string(),
            base: value.stored(),
            typed: false,
        }
    }
}

/// A live scrub. Travel is retained, not the produced value: the stop edge carries no distance, and
/// a deferred caller may have re-seeded the stored value.
#[derive(Clone, Copy, Debug)]
struct Scrub {
    /// The stored bits the scrub began from.
    origin: Num,
    speed: f64,
    travel: f32,
    /// What the drag's own travel lacks after a change of scale: the drag keeps what it carries
    /// under the pointer, and the value stands where it was.
    carried: f32,
    /// The scale `travel` was read at.
    scale: Option<f32>,
}

impl Scrub {
    /// Read the drag's own travel `dragged`, in the px of the arranged `scale`.
    fn follow(&mut self, dragged: f32, scale: Option<f32>) {
        if self.scale != scale {
            self.carried = self.travel - dragged;
            self.scale = scale;
        }
        self.travel = dragged + self.carried;
    }

    /// Store where the scrub stands, back at its start the value it began from, untouched: a store
    /// would round away its digits past the decimals. Returns whether the stored value changed.
    fn store(self, value: &mut BoundNum<'_>, rule: StoreRule) -> bool {
        if self.travel == 0.0 {
            value.store(self.origin)
        } else {
            let offset = f64::from(self.travel) * self.speed;
            value.commit_drag(self.origin, offset, rule)
        }
    }

    /// End the scrub where it stands: a commit where that is not the value it began from.
    fn end(self, value: &mut BoundNum<'_>, rule: StoreRule) -> Settled {
        Settled {
            changed: self.store(value, rule),
            committed: value.stored() != self.origin,
        }
    }
}

/// What settling a scrub or a canceled edit did to the bound value.
#[derive(Clone, Copy, Debug, Default)]
struct Settled {
    changed: bool,
    committed: bool,
}

/// A numeric field you scrub by dragging horizontally: each pixel of left-button travel changes
/// the value by `speed`, optionally clamped. Binds any [`BoundNum`]: an integer moves by whole
/// steps, a float snaps to `decimals`. Theme slot `drag_value`.
///
/// Unless [`Self::editable`] is off, a plain click swaps in an inline `TextEdit`
/// ([`DragValueTheme::editor`]) for exact entry; Enter or click-away commits, Escape restores the
/// opening value, and text that is no number holds it. The editor keeps the chip's width and
/// scrolls longer values. One opened under a held scrub ends the scrub with its commit.
///
/// The value is written live; [`ValueResponse`] reports `changed` per differing write and
/// `committed` once per gesture that changed the value (release, Enter, blur). An undo-aware caller
/// can re-seed every frame and apply on `committed`; the widget re-writes the final value on that
/// frame. A gesture ending while disabled is dropped.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct DragValue<'a> {
    widget: Widget,
    value: BoundNum<'a>,
    speed: f64,
    min: f64,
    max: f64,
    step: Option<f64>,
    decimals: usize,
    suffix: TextInput<'a>,
    editable: bool,
    range_fill: bool,
    text_align: Align,
    style: Option<&'a DragValueTheme>,
}

impl<'a> DragValue<'a> {
    /// A scrub chip bound to `value`, any [`BoundNum`]. Unbounded until [`Self::range`].
    #[track_caller]
    pub fn new(value: impl Into<BoundNum<'a>>) -> Self {
        Self {
            widget: Widget::leaf().focusable(true).input_scope(
                KeyFilter::TEXT
                    .union(KeyFilter::ENTER)
                    .union(AxisKeys::SCOPE),
            ),
            value: value.into(),
            speed: 1.0,
            min: f64::NEG_INFINITY,
            max: f64::INFINITY,
            step: None,
            decimals: 2,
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
        self.speed = domain::f64::positive(speed);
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
        self.min = *bounds.start();
        self.max = *bounds.end();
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
        self.step = Some(domain::f64::positive(step));
        self
    }

    /// Digits after the decimal point, for display and the precision a float drag snaps to;
    /// keyboard entry stays exact unless a [step](Self::step) is set. Ignored by the integer
    /// target. Default `2`. `n` is coerced to at most 15, the digits an `f64` holds.
    pub const fn decimals(mut self, n: usize) -> Self {
        self.decimals = if n < MAX_DECIMALS { n } else { MAX_DECIMALS };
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
    pub fn show(mut self, ui: &mut Recorder) -> ValueResponse {
        let required = self.required_sense();
        self.configure().add_sense(required);
        let mut response = self.widget.response(ui);
        let id = response.id;

        // An open editor owns the frame until it ends, focused or not, so it sees its own blur;
        // it takes the chip's last pre-transform rect (`rect` is post-zoom) to hold its width. A
        // drag value that turns disabled or not editable mid-edit closes the editor without a
        // commit, its focus given back.
        let focused = ui.focused() == Some(id);
        let keyed = ui.holds_keys(id);
        let editing = DragValue::is_editing(ui, id);
        let edits = self.editable && !response.disabled;
        let opens = edits && (editing || (keyed && typed(ui)));
        if editing && !edits {
            ui.with_state::<DragValueState, _>(id, |_, state| {
                if matches!(state, DragValueState::Editing(_)) {
                    *state = DragValueState::Idle;
                }
            });
            TextEdit::blur(ui, id);
            TextEdit::forget_session(ui, id);
        }
        if focused && response.disabled {
            ui.clear_focus();
        }
        if opens {
            let settled = self.settle(ui, &response, true);
            return self.show_editing(ui, id, response.layout_rect, settled);
        }
        let enter = keyed && ui.class_struck_as(id, KeyClass::Enter);
        let entered = edits && (response.clicked() || enter);
        let Settled {
            mut changed,
            mut committed,
        } = self.settle(ui, &response, entered);

        if keyed && !response.disabled {
            let travel = AxisKeys::SPIN_BUTTON.read(&mut self.widget, ui);
            let step = self.value.arrow_step(self.step, 0.0, self.decimals);
            let keys = TravelRule {
                step,
                page: f64::from(axis_keys::COARSE) * step,
                min: self.min,
                max: self.max,
            };
            // A held press owns the value: its next frame would take the step back.
            if !response.left.held() && self.value.commit_travel(travel, keys, self.rule()) {
                changed = true;
                committed = true;
            }
        }

        if entered {
            ui.set_focus(id);
            response.focused = true;
            ui.with_state::<DragValueState, _>(id, |_, s| {
                *s = DragValueState::Editing(Draft::of(&self.value));
            });
        }

        let text = match &self.suffix {
            TextInput::Borrowed(suffix) => self.value.label(ui, self.decimals, suffix),
            TextInput::Owned(suffix) => self.value.label(ui, self.decimals, suffix),
            TextInput::Interned(suffix) => {
                let (suffix, value, decimals) = (*suffix, &self.value, self.decimals);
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
        ValueResponse {
            response,
            changed,
            committed,
        }
    }

    /// Edit mode: the inline `TextEdit` over the same `id`. Enter or the blur that ends the session
    /// closes it, a commit where the value left its [`Draft::base`]; Escape restores that, and so
    /// does text that is no number.
    fn show_editing(
        mut self,
        ui: &mut Recorder,
        id: WidgetId,
        prev_rect: Option<Rect>,
        settled: Settled,
    ) -> ValueResponse {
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
        let mut changed = settled.changed;
        let mut draft = match ui.with_state::<DragValueState, _>(id, |_, s| mem::take(s)) {
            DragValueState::Editing(draft) => draft,
            _ => Draft::of(&self.value),
        };
        if !draft.typed && self.value.stored() != draft.base {
            draft = Draft::of(&self.value);
            // The new number shows all selected, as the one it opened on did.
            TextEdit::forget_session(ui, id);
        }
        let edit = TextEdit::new(&mut draft.buffer)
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
        let edited = edit.adopt_placement(&self.widget).show(ui);
        let canceled = edited.ended == Some(EditEnd::Canceled);
        draft.typed |= edited.changed;
        if canceled {
            changed |= self.value.store(draft.base);
        } else if draft.typed && settled.committed && !edited.committed {
            // This frame's commit is the scrub's, which the caller reads out of the value.
            ui.request_repaint();
        } else if draft.typed {
            changed |= match self.value.parse(&draft.buffer) {
                Some(typed) => self.value.commit_typed(typed, self.rule()),
                None => self.value.store(draft.base),
            };
        }
        let committed =
            settled.committed || (edited.committed && self.value.stored() != draft.base);
        let closed = TextEdit::is_over(ui, &edited);
        if edited.committed && !closed {
            // The app asked for this commit, and the edit goes on from it.
            draft.base = self.value.stored();
            draft.typed = false;
        }
        ui.with_state::<DragValueState, _>(id, |_, s| {
            *s = if closed {
                DragValueState::Idle
            } else {
                DragValueState::Editing(draft)
            }
        });
        if closed {
            TextEdit::forget_session(ui, id);
            // This frame paints the draft, and the caller may not take the value it left.
            ui.request_repaint();
        }
        if canceled {
            ui.set_focus(id);
        }
        ValueResponse {
            response: ui.response_for(id),
            changed,
            committed,
        }
    }
}

impl DragValue<'_> {
    /// Bring this frame to the chip's state: a canceled edit's value comes back, and a scrub
    /// starts, moves and ends, on its release or where the editor `opens`. An open editor's state
    /// is its own.
    ///
    /// Left-button scrub only: other buttons' drags (context menu, canvas pan) must neither write
    /// nor commit.
    fn settle(&mut self, ui: &mut Recorder, response: &Response, opens: bool) -> Settled {
        let id = response.id;
        let drag = response.left.drag;
        let mut settled = Settled::default();
        if !drag.started() && ui.state::<DragValueState>(id).is_none() {
            return settled;
        }
        let rule = self.rule();
        let live = !response.disabled;
        let scale = ui.arranged_scale();
        ui.with_state::<DragValueState, _>(id, |_, state| {
            let scrub = match mem::take(state) {
                DragValueState::Editing(draft) => {
                    *state = DragValueState::Editing(draft);
                    return;
                }
                DragValueState::Canceling { restore }
                | DragValueState::Opening(Some(Unsettled::Canceled(restore))) => {
                    if live && self.editable {
                        settled.changed = self.value.store(restore);
                    }
                    None
                }
                DragValueState::Scrubbing(scrub)
                | DragValueState::Opening(Some(Unsettled::Scrub(scrub))) => Some(scrub),
                DragValueState::Idle | DragValueState::Opening(None) => None,
            };
            let begun = drag.started().then(|| Scrub {
                origin: self.value.stored(),
                speed: self.speed,
                travel: 0.0,
                carried: 0.0,
                scale,
            });
            // With no drag left it ended while the chip was disabled, which drops it.
            let Some(mut scrub) = begun.or(scrub).filter(|_| !live || drag != DragState::None)
            else {
                return;
            };
            if live && let Some(delta) = drag.delta() {
                scrub.follow(delta.x, scale);
                settled.changed |= scrub.store(&mut self.value, rule);
            }
            if !opens && !drag.ended() {
                *state = DragValueState::Scrubbing(scrub);
            } else if live {
                let end = scrub.end(&mut self.value, rule);
                settled.changed |= end.changed;
                settled.committed = end.committed;
            }
        });
        settled
    }

    const fn rule(&self) -> StoreRule {
        StoreRule::new(self.min, self.max, self.decimals).step(self.step)
    }

    /// The share of the range from `min` the value covers, in `[0, 1]`, when
    /// [`Self::range_fill`] is on and both ends are finite. A range whose ends meet covers none.
    fn range_fraction(&self) -> Option<f32> {
        if !self.range_fill || !self.min.is_finite() || !self.max.is_finite() {
            return None;
        }
        Some(bound_num::share_of(
            self.value.read().widen(),
            self.min,
            self.max,
        ))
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
impl DragValue<'static> {
    /// Open the editor of the drag value `id` and give it the focus, as a click does, for an
    /// entry a key or a menu asks for; its next show seeds the editor from the bound value, all
    /// selected. A drag value that is not [editable](DragValue::editable) or is disabled stays a
    /// chip.
    pub fn start_editing(ui: &mut Recorder, id: WidgetId) {
        ui.with_state::<DragValueState, _>(id, |_, state| {
            *state = match mem::take(state) {
                DragValueState::Canceling { restore } => {
                    DragValueState::Opening(Some(Unsettled::Canceled(restore)))
                }
                DragValueState::Scrubbing(scrub) => {
                    DragValueState::Opening(Some(Unsettled::Scrub(scrub)))
                }
                DragValueState::Idle => DragValueState::Opening(None),
                open @ (DragValueState::Opening(_) | DragValueState::Editing(_)) => open,
            };
        });
        ui.set_focus(id);
    }

    /// End the edit of the drag value `id` as `end` says: [`EditEnd::Submitted`] commits the
    /// draft, as a blur does, and [`EditEnd::Canceled`] restores the value the edit opened on, as
    /// Escape does. The drag value's next show resolves it, as an
    /// [`EditableLabel`](crate::EditableLabel)'s does. No-op for one that does not edit.
    pub fn stop_editing(ui: &mut Recorder, id: WidgetId, end: EditEnd) {
        if !Self::is_editing(ui, id) {
            return;
        }
        ui.with_state::<DragValueState, _>(id, |_, state| {
            *state = match (end, mem::take(state)) {
                (EditEnd::Canceled, DragValueState::Editing(draft)) => DragValueState::Canceling {
                    restore: draft.base,
                },
                (EditEnd::Canceled, DragValueState::Opening(Some(owed))) => match owed {
                    Unsettled::Canceled(restore) => DragValueState::Canceling { restore },
                    Unsettled::Scrub(scrub) => DragValueState::Scrubbing(scrub),
                },
                (EditEnd::Canceled, _) => DragValueState::Idle,
                (EditEnd::Submitted, kept) => kept,
            };
        });
        TextEdit::blur(ui, id);
        if end == EditEnd::Canceled {
            TextEdit::forget_session(ui, id);
        }
    }

    /// Whether the drag value `id` shows its editor, or opens it on its next show. Allocates no
    /// row.
    pub fn is_editing(window: &Window, id: WidgetId) -> bool {
        matches!(
            window.state::<DragValueState>(id),
            Some(DragValueState::Opening(_) | DragValueState::Editing(_))
        )
    }
}

impl Configure for DragValue<'_> {
    #[inline]
    fn configure(&mut self) -> Configurator<'_> {
        self.widget.configure()
    }
}

/// Whether the focused chip was typed into this frame: a character, or a Backspace or Delete, which
/// takes the whole number, as the editor opens all selected. A space is its own class, as a spin
/// button doesn't type it.
fn typed(ui: &mut Recorder) -> bool {
    ui.keyboard_events(KeyboardWake::NONE).iter().any(|press| {
        let erases = matches!(press.key, Key::Backspace | Key::Delete);
        press.class() == KeyClass::Text && (erases || !press.text.is_empty())
    })
}

/// An interned suffix's characters copied out of the arena for formatting; retained, so a steady suffix allocates once.
#[derive(Debug, Default)]
struct SuffixScratch(String);

#[cfg(test)]
mod tests;
