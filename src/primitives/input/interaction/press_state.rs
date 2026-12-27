//! [`PressState`]: how one pointer button stands on a widget.

use glam::Vec2;

/// How one pointer button stands on a widget now, for a look that shows it. What a press comes to is
/// a row's: [`on_press`](crate::Response::on_press), [`on_click`](crate::Response::on_click),
/// [`on_drag`](crate::Response::on_drag).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PressState {
    /// The widget holds no press of the button.
    #[default]
    None,
    /// A press that began on the widget is down, wherever the pointer is.
    Held,
    /// A held press past the threshold where a drag begins, on a widget that senses one.
    Dragged {
        /// How far the pointer has gone since the press, in the widget's own space.
        travel: Vec2,
    },
}

impl PressState {
    /// The widget holds a press of the button, dragged or not.
    #[inline]
    pub const fn is_held(self) -> bool {
        !matches!(self, Self::None)
    }

    /// How far a drag has gone; `None` while none is on.
    #[inline]
    pub const fn travel(self) -> Option<Vec2> {
        match self {
            Self::Dragged { travel } => Some(travel),
            Self::None | Self::Held => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::primitives::input::interaction::press_state::PressState;
    use glam::Vec2;

    #[test]
    fn each_state_answers_its_reads() {
        let travel = Vec2::new(3.0, 4.0);
        for (state, held, gone) in [
            (PressState::None, false, None),
            (PressState::Held, true, None),
            (PressState::Dragged { travel }, true, Some(travel)),
        ] {
            assert_eq!((state.is_held(), state.travel()), (held, gone), "{state:?}");
        }
        assert_eq!(PressState::default(), PressState::None);
    }
}
