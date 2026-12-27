//! Owned theme values for a themed widget, so the theme borrow ends before its `&mut Recorder` body.

use crate::animation::animation_key::AnimationKey;
use crate::primitives::input::interaction::press_edge::PressEdge;
use crate::theme::look::animated_look::AnimatedLook;
use crate::theme::look::slot_defaults::SlotDefaults;

/// Everything a themed widget takes from its theme slot, owned so the
/// [`Window::theme`](crate::Window::theme) borrow ends before
/// [`Widget::wear`](crate::widget::Widget::wear) animates. Built by [`ThemeSlot::plan`], never by
/// hand.
///
/// [`ThemeSlot::plan`]: crate::widget::ThemeSlot::plan
#[derive(Debug)]
pub struct LookPlan {
    pub(crate) target: AnimatedLook,
    /// The state that picked `target`; see [`AnimationKey`].
    pub(crate) key: AnimationKey,
    pub(crate) defaults: SlotDefaults,
    /// What the primary button did this frame, which the slot's press effect follows.
    pub(crate) press: PressEdge,
}
