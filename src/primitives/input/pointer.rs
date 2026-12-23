//! Raw pointer vocabulary: [`PointerButton`], [`PointerKind`] and the [`PointerEvent`] stream
//! watchers read.

use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::zoom_factor::ZoomFactor;
use glam::Vec2;

/// Which pointer button an event came from; the discriminants are dense indices, for the host's
/// per-button tables. [`Response::button`](crate::Response::button) maps one to its
/// [`PointerButtonState`](crate::PointerButtonState).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PointerButton {
    /// Primary button: clicks, drags, focus.
    Left = 0,
    /// Secondary button; the context-menu trigger.
    Right = 1,
    /// Wheel button.
    Middle = 2,
}

impl PointerButton {
    pub(crate) const COUNT: usize = 3;

    pub(crate) const ALL: [Self; Self::COUNT] = [Self::Left, Self::Right, Self::Middle];

    #[inline]
    pub(crate) const fn idx(self) -> usize {
        self as usize
    }
}

const _: () = {
    let mut i = 0;
    while i < PointerButton::COUNT {
        assert!(
            PointerButton::ALL[i].idx() == i,
            "PointerButton::ALL must list every discriminant in order",
        );
        i += 1;
    }
    assert!(PointerButton::Middle.idx() + 1 == PointerButton::COUNT);
};

/// What pressed: it sets how far the press travels before it is a drag, and how far apart two
/// presses land and still count as a double click.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PointerKind {
    /// A mouse, a trackpad, or a pen the platform reports as one.
    Mouse,
    /// A finger, or a pen the platform reports as one.
    Touch,
}

/// Unified pointer event stream, populated when the matching
/// [`PointerWake`](crate::PointerWake) flag is set. No "click": that is
/// per-widget logic ([`PointerButtonState::clicked`](crate::PointerButtonState::clicked)). An
/// overlay scrim empties it for the layers below.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointerEvent {
    /// Cursor moved; gated on [`PointerWake::MOVE`](crate::PointerWake::MOVE).
    Moved(Vec2),
    /// Button pressed; gated on [`PointerWake::BUTTONS`](crate::PointerWake::BUTTONS).
    Pressed {
        /// Cursor position, logical px.
        pos: Vec2,
        /// Which button went down.
        button: PointerButton,
    },
    /// Button released; gated like `Pressed`.
    Released {
        /// Cursor position, logical px.
        pos: Vec2,
        /// Which button came up.
        button: PointerButton,
    },
    /// Wheel or touchpad scroll; gated on [`PointerWake::SCROLL`](crate::primitives::input::watch::PointerWake::SCROLL).
    Scroll {
        /// Cursor position, logical px.
        pos: Vec2,
        /// The turn.
        delta: WheelDelta,
    },
    /// Pinch-zoom; gated on [`PointerWake::PINCH`](crate::primitives::input::watch::PointerWake::PINCH).
    Pinch {
        /// Pinch centroid, logical px.
        pos: Vec2,
        /// Multiplicative zoom delta; [`ZoomFactor::ONE`] is no change.
        factor: ZoomFactor,
    },
    /// Pointer left the surface; no position.
    Left,
}
