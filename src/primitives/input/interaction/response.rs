//! [`Response`]: a widget's interaction state this frame, with its id.

use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::drag_state::DragState;
use crate::primitives::input::interaction::pointer_button_phase::PointerButtonPhase;
use crate::primitives::input::interaction::pointer_button_state::PointerButtonState;
use crate::primitives::input::interaction::scroll_delta::ScrollDelta;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::math::domain::vec2;
use glam::Vec2;
use std::convert::Infallible;
use std::fmt;
use std::marker::PhantomData;

/// A widget's interaction state this frame: where it arranged, and what the pointer and keyboard
/// did to it. Owned, borrowing nothing, so `&mut Recorder` calls interleave with its reads and an
/// overlay can anchor to it ([`Tooltip::on`](crate::Tooltip::on),
/// [`Menu::context`](crate::Menu::context)). [`Recorder::response_for`](crate::widget::Recorder::response_for) probes
/// one by id. Plain data: the docs below state what the crate produces, which a value built by
/// hand need not keep.
///
/// `disabled` is the cascaded flag (self or any ancestor), one frame stale, with the widget's own
/// `NodeFlags::is_disabled` folded on top by `Widget::response`. `focused` is current, not stale.
///
/// Owned, not a lazy probe over `&Recorder`: probing every widget as it shows costs 9 µs a record pass
/// of the frame bench's tree, and the borrow made an owned twin of each response
/// (`src/widgets/AGENTS.md`, "A `Response` is owned"). One struct with inherent reads, not an id
/// beside a state it derefs to, which the Rust API Guidelines keep for smart pointers (C-DEREF).
///
/// # Reaching one out of a richer result
///
/// Wrappers ([`InnerResponse`](crate::InnerResponse), [`ValueResponse`](crate::ValueResponse),
/// [`TextEditResponse`](crate::TextEditResponse), ...) hold a `response` field and **none derefs
/// to it**: `r.response.clicked()`, not `r.clicked()`, as deref would blur whether the body or
/// value result or the pointer state is read. Pinned by a test.
pub struct Response<E = Infallible> {
    /// Widget id of the originating widget.
    pub id: WidgetId,
    /// Last frame's *visible* rect in surface space, after ancestor transforms and clipping; `None` on the first frame. See [`Self::layout_rect`] for untrimmed geometry.
    pub rect: Option<Rect>,
    /// Pre-transform, unclipped layout rect in world coords: a widget's true position regardless of parent scroll or clip. Last frame's; content drawn from a widget's size reads [`Recorder::tracked_size`](crate::widget::Recorder::tracked_size).
    pub layout_rect: Option<Rect>,
    /// Cumulative ancestor transform mapping `layout_rect` into unclipped surface space; identity under none.
    pub transform: TranslateScale,
    /// Cursor position in widget-local logical coordinates relative to [`Self::layout_rect`]'s origin; `None` when off-surface or unarranged.
    pub pointer_local: Option<Vec2>,
    /// Pointer is over this widget's visible rect and nothing above took it (previous frame's
    /// cascade). False while another widget holds a press of any button, as a drag's hover stays
    /// with the widget it began on; [`Recorder::drop_target`](crate::widget::Recorder::drop_target) says what lies under
    /// the pointer then.
    ///
    /// **The observation; [`Self::hovered`] is the reaction.** A disabled widget still covers what
    /// is behind it, which a tooltip explaining why it is disabled needs, so this survives the
    /// disabled fold and `hovered` does not.
    pub pointer_over: bool,
    /// Disabled: this widget or any ancestor.
    ///
    /// **In a state the crate produces, `true` empties the interaction half:** `left`, `right`,
    /// `middle` and `scroll` are default, so `clicked()`, `held()`, `is_pressed()` and drags read
    /// `false` and a `!response.disabled &&` guard is dead code. `pointer_over`, `rect` and
    /// `pointer_local` survive as geometry.
    pub disabled: bool,
    /// This widget holds keyboard focus; current, not one frame stale.
    pub focused: bool,
    /// Primary-button state (`clicked`, `held`, press runs, drags).
    pub left: PointerButtonState,
    /// Secondary-button state; `right.clicked` is the context-menu trigger.
    pub right: PointerButtonState,
    /// Middle / wheel-button state, same surface as [`Self::left`].
    pub middle: PointerButtonState,
    /// Wheel / touchpad / pinch deltas routed to this widget.
    pub scroll: ScrollDelta,
    /// This frame's click came from a key or a shortcut, so no press points anywhere
    /// ([`Self::press_fraction`]). One frame, as [`Self::clicked`].
    pub by_key: bool,
    /// The type of the events the widget makes, which says which rows it takes; holds nothing.
    pub event: PhantomData<fn() -> E>,
}

impl<E> Clone for Response<E> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<E> Copy for Response<E> {}

impl<E> fmt::Debug for Response<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            id,
            rect,
            layout_rect,
            transform,
            pointer_local,
            pointer_over,
            disabled,
            focused,
            left,
            right,
            middle,
            scroll,
            by_key,
            event: _,
        } = self;
        f.debug_struct("Response")
            .field("id", id)
            .field("rect", rect)
            .field("layout_rect", layout_rect)
            .field("transform", transform)
            .field("pointer_local", pointer_local)
            .field("pointer_over", pointer_over)
            .field("disabled", disabled)
            .field("focused", focused)
            .field("left", left)
            .field("right", right)
            .field("middle", middle)
            .field("scroll", scroll)
            .field("by_key", by_key)
            .finish()
    }
}

impl<E> PartialEq for Response<E> {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            id,
            rect,
            layout_rect,
            transform,
            pointer_local,
            pointer_over,
            disabled,
            focused,
            left,
            right,
            middle,
            scroll,
            by_key,
            event: _,
        } = other;
        self.id == *id
            && self.rect == *rect
            && self.layout_rect == *layout_rect
            && self.transform == *transform
            && self.pointer_local == *pointer_local
            && self.pointer_over == *pointer_over
            && self.disabled == *disabled
            && self.focused == *focused
            && self.left == *left
            && self.right == *right
            && self.middle == *middle
            && self.scroll == *scroll
            && self.by_key == *by_key
    }
}

impl Response {
    /// The response of a widget `id` that nothing touched and that has not arranged: what a
    /// probe answers before the widget's first frame, and the base a test builds one on. No
    /// `Default`, as a response names its widget.
    pub const fn idle(id: WidgetId) -> Self {
        Self {
            id,
            rect: None,
            layout_rect: None,
            transform: TranslateScale::IDENTITY,
            pointer_local: None,
            pointer_over: false,
            disabled: false,
            focused: false,
            left: PointerButtonState::IDLE,
            right: PointerButtonState::IDLE,
            middle: PointerButtonState::IDLE,
            scroll: ScrollDelta::NONE,
            by_key: false,
            event: PhantomData,
        }
    }

    /// This response as one of a widget that makes `E`s.
    pub(crate) const fn making<E>(self) -> Response<E> {
        Response {
            id: self.id,
            rect: self.rect,
            layout_rect: self.layout_rect,
            transform: self.transform,
            pointer_local: self.pointer_local,
            pointer_over: self.pointer_over,
            disabled: self.disabled,
            focused: self.focused,
            left: self.left,
            right: self.right,
            middle: self.middle,
            scroll: self.scroll,
            by_key: self.by_key,
            event: PhantomData,
        }
    }
}

impl<E> Response<E> {
    /// Folds one source of "disabled" in, dropping the interaction half once any says so.
    ///
    /// Three sources arrive at different times (cascade flag, this frame's ancestor scratch, the
    /// widget's own flag, visible only to `Widget::response`); each goes through here, so a widget
    /// disabled this frame never reports `disabled` beside `hovered` or `left.clicked()`.
    /// Idempotent: a later `false` re-enables nothing.
    ///
    /// **This is the whole of what disabling does:** the cascade keeps a disabled widget in the
    /// hit index, so input still routes to it, and emptying what it reads makes that nothing
    /// happen.
    #[inline]
    pub(crate) const fn merge_disabled(&mut self, disabled: bool) {
        self.disabled |= disabled;
        if self.disabled {
            self.clear_interaction();
        }
    }

    /// Reports one left click the pointer never made: an activation key or a menu shortcut, so a
    /// reader of `clicked()` need not know which device acted. Only over a left button with no
    /// gesture of its own this frame: a held press keeps its gesture and makes its own click on
    /// release, a click already counts, and a drag that stopped keeps its edge.
    #[inline]
    pub(crate) fn activate(&mut self) {
        if let (
            PointerButtonPhase::Idle | PointerButtonPhase::Up { click: None },
            DragState::None,
        ) = (self.left.phase, self.left.drag)
        {
            self.left =
                PointerButtonState::new(PointerButtonPhase::Up { click: Some(1) }, DragState::None);
            self.by_key = true;
        }
    }

    /// Everything the pointer and wheel contributed this frame, back to default. Geometry stays:
    /// `rect`, `transform`, `pointer_over` and `pointer_local`.
    #[inline]
    const fn clear_interaction(&mut self) {
        self.left = PointerButtonState::IDLE;
        self.right = PointerButtonState::IDLE;
        self.middle = PointerButtonState::IDLE;
        self.scroll = ScrollDelta::NONE;
        self.by_key = false;
    }

    /// Pointer is over this widget and it can react: `pointer_over` minus disabled widgets. Derived, so the two can't disagree.
    #[inline]
    pub const fn hovered(&self) -> bool {
        self.pointer_over && !self.disabled
    }

    /// One-frame edge: a primary-button press+release landed on the widget without latching a
    /// drag. The activation predicate for buttons, menu rows and tabs; a disabled widget's slices
    /// are empty, so no `disabled` guard is needed.
    #[inline]
    pub const fn clicked(&self) -> bool {
        self.left.clicked()
    }

    /// One-frame edge: this primary click completed a double; [`Self::clicked`] fires too. See
    /// [`PointerButtonState::click_count`] for triple and beyond.
    #[inline]
    pub const fn double_clicked(&self) -> bool {
        self.left.double_clicked()
    }

    /// One-frame edge: a press+release landed on the widget on **any** button without latching a
    /// drag. The dismissal question for overlay backdrops, where `clicked` would leave a menu
    /// opened by a secondary button un-closable by it.
    #[inline]
    pub const fn any_clicked(&self) -> bool {
        let mut i = 0;
        while i < PointerButton::COUNT {
            if self.button(PointerButton::ALL[i]).clicked() {
                return true;
            }
            i += 1;
        }
        false
    }

    /// The per-button slice for a **runtime** `button`; for a known button read its field.
    #[inline]
    pub const fn button(&self, button: PointerButton) -> &PointerButtonState {
        match button {
            PointerButton::Left => &self.left,
            PointerButton::Right => &self.right,
            PointerButton::Middle => &self.middle,
        }
    }

    /// [`Self::button`], mutably; the one way the router writes a slot, so the enum's declaration
    /// order is no silent contract.
    #[inline]
    pub(crate) const fn button_mut(&mut self, button: PointerButton) -> &mut PointerButtonState {
        match button {
            PointerButton::Left => &mut self.left,
            PointerButton::Right => &mut self.right,
            PointerButton::Middle => &mut self.middle,
        }
    }

    /// Primary-button press with the pointer still over the widget ("shows pressed visuals"): `left.held && hovered`.
    /// A level, where [`PointerButtonState::pressed`] is the press's edge.
    #[inline]
    pub const fn is_pressed(&self) -> bool {
        self.left.held() && self.hovered()
    }

    /// Where the primary button's gesture sits across the widget, a `0..1` share per axis, on the
    /// press, every drag frame and the release; `None` otherwise, for a click [a key](Self::by_key)
    /// made, while disabled, before arrangement, and in a rect with no extent on an axis, as a
    /// collapsed widget's.
    ///
    /// `band` is the width of a centered knob that comes off each end (zero when the pointer is
    /// the position), see [`domain::band_fraction`](crate::widget::domain::band_fraction).
    /// Clamped; an axis reads 0 where `band` leaves no travel or is not finite.
    #[inline]
    pub fn press_fraction(&self, band: f32) -> Option<Vec2> {
        let in_gesture = self.is_pressed() || self.left.drag.is_live() || self.left.released();
        if self.disabled || self.by_key || !in_gesture {
            return None;
        }
        let local = self.pointer_local?;
        let rect = self.layout_rect.filter(|rect| !rect.is_paint_empty())?;
        Some(vec2::fraction_or(
            vec2::band_fraction(local, rect.size.into(), Vec2::splat(band)),
            Vec2::ZERO,
        ))
    }
}
