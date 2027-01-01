//! [`PointerWake`]: which pointer events a row takes wherever they land.

use crate::common::flag_set::flag_set;
use crate::primitives::input::pointer::PointerEvent;

flag_set! {
    /// Which pointer events an [`on_pointer`](crate::Ui::on_pointer) row takes: granular, so one
    /// after clicks wakes the window on no move, and a row hears nothing it did not ask for.
    pub struct PointerWake: u8 {
        /// [`PointerEvent::Pressed`] and [`PointerEvent::Released`].
        const BUTTONS = 1 << 0;
        /// [`PointerEvent::Moved`]; expensive in event count.
        const MOVE = 1 << 1;
        /// [`PointerEvent::Scroll`].
        const SCROLL = 1 << 2;
        /// [`PointerEvent::Pinch`], separate from `SCROLL` like
        /// [`Sense::PINCH`](crate::Sense::PINCH).
        const PINCH = 1 << 3;
        /// [`PointerEvent::Left`], which a row that shows where the pointer is takes beside `MOVE`.
        const LEAVE = 1 << 4;
    }
}

impl PointerWake {
    /// Whether these classes hold `event`.
    pub(crate) const fn takes(self, event: PointerEvent) -> bool {
        match event {
            PointerEvent::Moved(_) => self.contains(Self::MOVE),
            PointerEvent::Pressed { .. } | PointerEvent::Released { .. } => {
                self.contains(Self::BUTTONS)
            }
            PointerEvent::Scroll { .. } => self.contains(Self::SCROLL),
            PointerEvent::Pinch { .. } => self.contains(Self::PINCH),
            PointerEvent::Left => self.contains(Self::LEAVE),
        }
    }
}
