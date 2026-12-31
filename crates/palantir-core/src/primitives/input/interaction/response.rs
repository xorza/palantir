//! [`Response`]: how a widget stands this frame, with its id and what its body returned.

use std::convert::Infallible;
use std::fmt;
use std::marker::PhantomData;

use glam::Vec2;

use crate::primitives::geometry::rect::Rect;
use crate::primitives::geometry::translate_scale::TranslateScale;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::press_edge::PressEdge;
use crate::primitives::input::interaction::press_state::PressState;
use crate::primitives::input::pointer::PointerButton;

/// How a widget stands this frame, for its look and for what is drawn around it: where it arranged,
/// what the pointer does over it, whether it holds the focus. What a person did to it, a click or a
/// changed value, goes to the app by a [row](Self::on_click), ahead of the record. Owned, borrowing
/// nothing, so `&mut Recorder` calls interleave with its reads and an overlay can anchor to it
/// (`Tooltip::on`, `Menu::context`).
/// [`Recorder::response_for`](crate::widget::Recorder::response_for) probes one by id.
///
/// `disabled` is the cascaded flag (self or any ancestor), one frame stale, with the widget's own
/// `NodeFlags::is_disabled` folded on top by `Widget::response`. `focused` is current, not stale.
///
/// Owned, not a lazy probe over `&Recorder`: probing every widget as it shows costs 9 µs a record pass
/// of the frame bench's tree, and the borrow made an owned twin of each response
/// (`crates/palantir-widgets/src/widgets/AGENTS.md`, "A `Response` is owned"). One struct with
/// inherent reads, not an id beside a state it derefs to, which the Rust API Guidelines keep for
/// smart pointers (C-DEREF).
///
/// # What the body gave
///
/// A widget that takes a body returns what the body did in [`inner`](Self::inner), `()` for one that
/// takes none, and an `Option` where the body may not run, as a closed menu's. Refused: a wrapper
/// that holds the two, as egui's `InnerResponse`, on which each row and overlay asks for the
/// response first; one that derefs to it, which blurs whose field is read.
pub struct Response<E = Infallible, R = ()> {
    /// What the body returned.
    pub inner: R,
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
    /// **The observation; [`Self::is_hovered`] is the reaction.** A disabled widget still covers what
    /// is behind it, which a tooltip explaining why it is disabled needs, so this survives the
    /// disabled fold and `hovered` does not.
    pub pointer_over: bool,
    /// Disabled: this widget or any ancestor.
    ///
    /// `true` empties the presses, so [`Self::is_pressed`] and [`Self::is_hovered`] read `false`.
    /// `pointer_over`, `rect` and `pointer_local` survive as geometry.
    pub disabled: bool,
    /// This widget holds keyboard focus; current, not one frame stale.
    pub focused: bool,
    /// The primary button's press on this widget.
    pub left: PressState,
    /// The secondary button's.
    pub right: PressState,
    /// The middle or wheel button's.
    pub middle: PressState,
    /// What the widget's press effect follows.
    pub(crate) press: PressEdge,
    /// The type of the events the widget makes, which says which rows it takes; holds nothing.
    pub(crate) event: PhantomData<fn() -> E>,
}

impl<E, R: Clone> Clone for Response<E, R> {
    fn clone(&self) -> Self {
        self.recast(self.inner.clone())
    }
}

impl<E, R: Copy> Copy for Response<E, R> {}

impl<E, R: fmt::Debug> fmt::Debug for Response<E, R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            inner,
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
            press,
            event: _,
        } = self;
        f.debug_struct("Response")
            .field("inner", inner)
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
            .field("press", press)
            .finish()
    }
}

impl<E, R: PartialEq> PartialEq for Response<E, R> {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            inner,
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
            press,
            event: _,
        } = other;
        self.inner == *inner
            && self.id == *id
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
            && self.press == *press
    }
}

impl Response {
    /// The response of a widget `id` that nothing touched and that has not arranged: what a
    /// probe answers before the widget's first frame, and the base a test builds one on. No
    /// `Default`, as a response names its widget.
    pub const fn idle(id: WidgetId) -> Self {
        Self {
            inner: (),
            id,
            rect: None,
            layout_rect: None,
            transform: TranslateScale::IDENTITY,
            pointer_local: None,
            pointer_over: false,
            disabled: false,
            focused: false,
            left: PressState::None,
            right: PressState::None,
            middle: PressState::None,
            press: PressEdge::Idle,
            event: PhantomData,
        }
    }
}

impl<E, R> Response<E, R> {
    /// This response, of a widget that makes the events `M`: the rows it takes are those of an `M`,
    /// and its handlers give one. A widget that makes events of two types has one of each. What the
    /// body returned stays behind.
    pub const fn making<M>(&self) -> Response<M> {
        self.recast(())
    }

    /// This response with `inner` for what the body returned, for a widget of your own that takes
    /// one.
    pub fn with_inner<T>(self, inner: T) -> Response<E, T> {
        self.recast(inner)
    }

    const fn recast<M, T>(&self, inner: T) -> Response<M, T> {
        Response {
            inner,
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
            press: self.press,
            event: PhantomData,
        }
    }

    /// Say whether the widget is disabled, itself or by what is around it: a disabled one shows no
    /// press, also of one it held as it was disabled.
    ///
    /// The cascade keeps a disabled widget in the hit index, so it covers what is behind it, and
    /// the dispatch runs no row for a press on it.
    #[inline]
    pub(crate) const fn settle_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
        if disabled {
            self.clear_interaction();
        }
    }

    /// Every press on the widget, back to none. Geometry stays: `rect`, `transform`, `pointer_over`
    /// and `pointer_local`.
    #[inline]
    const fn clear_interaction(&mut self) {
        self.left = PressState::None;
        self.right = PressState::None;
        self.middle = PressState::None;
        self.press = PressEdge::Idle;
    }

    /// Pointer is over this widget and it can react: `pointer_over` minus disabled widgets. Derived, so the two can't disagree.
    #[inline]
    pub const fn is_hovered(&self) -> bool {
        self.pointer_over && !self.disabled
    }

    /// The slot of a runtime `button`; the one way the router writes one, so the enum's declaration
    /// order is no silent contract.
    #[inline]
    pub(crate) const fn button_mut(&mut self, button: PointerButton) -> &mut PressState {
        match button {
            PointerButton::Left => &mut self.left,
            PointerButton::Right => &mut self.right,
            PointerButton::Middle => &mut self.middle,
        }
    }

    /// The widget holds a primary press with the pointer still over it, which its pressed look
    /// shows.
    #[inline]
    pub const fn is_pressed(&self) -> bool {
        self.left.is_held() && self.is_hovered()
    }
}

#[cfg(feature = "suite-internals")]
pub(crate) mod suite_internals {
    use crate::primitives::input::interaction::press_edge::PressEdge;
    use crate::primitives::input::interaction::press_state::PressState;
    use crate::primitives::input::interaction::response::Response;
    use crate::primitives::input::pointer::PointerButton;
    use crate::scene::layer::Layer;
    use crate::scene::tree::node_id::NodeId;
    use crate::ui::internals::Ui;

    impl<E, R> Response<E, R> {
        pub fn node(&self, ui: &Ui) -> NodeId {
            ui.forest().node_for_widget_id(Layer::Main, self.id)
        }

        /// How a **runtime** `button` stands; for a known button read its field.
        pub const fn button(&self, button: PointerButton) -> PressState {
            match button {
                PointerButton::Left => self.left,
                PointerButton::Right => self.right,
                PointerButton::Middle => self.middle,
            }
        }
    }

    pub const fn press<E, R>(response: &Response<E, R>) -> PressEdge {
        response.press
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::geometry::rect::Rect;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::input::interaction::press_edge::PressEdge;
    use crate::primitives::input::interaction::press_state::PressState;
    use crate::primitives::input::interaction::response::Response;
    use glam::Vec2;

    /// A disabled widget reports no press and no hover, which the hit index cannot produce.
    /// Geometry stays.
    #[test]
    fn a_disabled_response_drops_the_interaction_half() {
        let busy = Response {
            rect: Some(Rect::new(1.0, 2.0, 3.0, 4.0)),
            layout_rect: Some(Rect::new(5.0, 6.0, 7.0, 8.0)),
            pointer_local: Some(Vec2::new(9.0, 10.0)),
            pointer_over: true,
            focused: true,
            left: PressState::Held,
            press: PressEdge::Held,
            ..Response::idle(WidgetId::from_hash("probe"))
        };

        let mut kept = busy;
        kept.settle_disabled(false);
        assert!(!kept.disabled);
        assert!(kept.is_hovered());
        assert_eq!((kept.left, kept.press), (PressState::Held, PressEdge::Held));

        let mut off = busy;
        off.settle_disabled(true);
        assert!(off.disabled);
        assert!(!off.is_hovered(), "the hover goes with it");
        assert_eq!(
            (off.left, off.press),
            (PressState::None, PressEdge::Idle),
            "and the press"
        );

        assert_eq!(off.rect, busy.rect);
        assert_eq!(off.layout_rect, busy.layout_rect);
        assert_eq!(off.pointer_local, busy.pointer_local);
        assert!(off.focused);
        assert!(
            off.pointer_over,
            "the observation is geometry too — a tooltip explaining the \
             disable needs it",
        );
    }
}
