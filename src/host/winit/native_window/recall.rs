//! [`Recall`]: how a window the app keeps open against a close comes before the person who asked.

use winit::window::{UserAttentionType, Window as WinitWindow};

use crate::host::winit::platform;

/// What brings a window the app kept open before the person who asked it to close, as the app is
/// about to say why, or ask what to do, in it. A quit from the system, or a close from the desktop's
/// window list, reaches a window that is minimized, covered or of a hidden app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Recall {
    /// The person is in it.
    None,
    /// Out of a hidden app and the minimize, to the front.
    Raise,
    /// Marked in the desktop's window list, for the person to raise: Wayland tells no window that it
    /// is minimized, and lets none undo it or come to the front by itself.
    AskAttention,
}

impl Recall {
    /// For a window that is `minimized`, `None` where the platform does not say, and `focused`.
    const fn of(minimized: Option<bool>, focused: bool) -> Self {
        match (minimized, focused) {
            (Some(true), _) | (Some(false), false) => Self::Raise,
            (None, false) => Self::AskAttention,
            (Some(false) | None, true) => Self::None,
        }
    }

    /// Bring `window` back, once the app kept it open.
    pub(super) fn run(window: &WinitWindow) {
        match Self::of(window.is_minimized(), window.has_focus()) {
            Self::None => {}
            Self::Raise => {
                window.set_minimized(false);
                platform::bring_to_front(window);
            }
            Self::AskAttention => {
                window.request_user_attention(Some(UserAttentionType::Critical));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::host::winit::native_window::recall::Recall;

    /// A window the person is in stays as it is; one that is minimized, or that another covers, comes
    /// to the front, and asks for attention where the platform does not say which it is.
    #[test]
    fn a_kept_window_comes_before_the_person() {
        for (minimized, focused, want) in [
            (Some(true), false, Recall::Raise),
            (Some(true), true, Recall::Raise),
            (Some(false), false, Recall::Raise),
            (Some(false), true, Recall::None),
            (None, false, Recall::AskAttention),
            (None, true, Recall::None),
        ] {
            assert_eq!(
                Recall::of(minimized, focused),
                want,
                "minimized {minimized:?}, focused {focused}"
            );
        }
    }
}
