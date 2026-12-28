//! Raw pointer vocabulary: [`PointerButton`], [`PointerKind`] and the [`PointerEvent`] an
//! [`on_pointer`](crate::Ui::on_pointer) row takes.

use glam::Vec2;

use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::zoom_factor::ZoomFactor;

/// Which pointer button an event came from; the discriminants are dense indices, for the host's
/// per-button tables. A [`Response`](crate::Response) answers for each in a
/// [`PressState`](crate::PressState).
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
    #[doc(hidden)]
    pub const COUNT: usize = 3;

    #[doc(hidden)]
    pub const ALL: [Self; Self::COUNT] = [Self::Left, Self::Right, Self::Middle];

    #[inline]
    #[doc(hidden)]
    pub const fn idx(self) -> usize {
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

/// What the pointer did, wherever it lands, as an [`on_pointer`](crate::Ui::on_pointer) row with
/// the matching [`PointerWake`](crate::PointerWake) flag takes it. No "click": that is a widget's
/// ([`Response::on_click`](crate::Response::on_click)). An overlay's barrier keeps it from the rows
/// of the layers below.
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
    /// Wheel or touchpad scroll; gated on
    /// [`PointerWake::SCROLL`](crate::primitives::input::pointer_wake::PointerWake::SCROLL).
    Scroll {
        /// Cursor position, logical px.
        pos: Vec2,
        /// The turn.
        delta: WheelDelta,
    },
    /// Pinch-zoom; gated on
    /// [`PointerWake::PINCH`](crate::primitives::input::pointer_wake::PointerWake::PINCH).
    Pinch {
        /// Pinch centroid, logical px.
        pos: Vec2,
        /// Multiplicative zoom delta; [`ZoomFactor::ONE`] is no change.
        factor: ZoomFactor,
    },
    /// Pointer left the surface; no position.
    Left,
}
