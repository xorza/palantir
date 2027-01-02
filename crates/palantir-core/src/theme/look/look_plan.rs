//! [`LookPlan`]: what a themed widget takes from its theme slot for one frame.

use std::hash::Hash;

use crate::animation::animation_key::AnimationKey;
use crate::primitives::input::interaction::press_edge::PressEdge;
use crate::primitives::input::interaction::response::Response;
use crate::theme::look::WidgetLook;
use crate::theme::look::animated_look::AnimatedLook;
use crate::theme::look::slot_defaults::SlotDefaults;
use crate::theme::text_style::TextStyle;

/// Everything a themed widget takes from its theme slot. A plan, which a stock widget's theme makes
/// by its `plan`, then [`Widget::wear`](crate::widget::Widget::wear) are the two calls every themed
/// widget makes. It borrows its look, and `wear` takes the `Ui`, so a widget holds the
/// [part](crate::widget::Recorder::theme_part) its look is in first:
/// ```
/// # use palantir_core::widget::{Leaf, LookPlan, Widget};
/// # use palantir_core::{Engagement, SlotDefaults, StatefulLook, Ui};
/// # fn demo<A>(ui: &mut Ui<A>, looks: &StatefulLook, defaults: SlotDefaults) {
/// let mut widget = Widget::new();
/// let response = widget.response(ui);
/// let picked = looks.pick(&response, Engagement::Pressed);
/// let plan = LookPlan::new(picked, (), &defaults, &response);
/// let look = widget.wear(ui, plan);
/// widget.record(ui, Some(&look.chrome), Leaf, |_| {});
/// # }
/// ```
///
/// A new box default goes in [`SlotDefaults`]; the compiler names every theme that holds one.
#[derive(Clone, Copy, Debug)]
pub struct LookPlan<'a> {
    look: &'a WidgetLook,
    pub(crate) defaults: &'a SlotDefaults,
    /// The state that picked `look`; see [`AnimationKey`].
    pub(crate) key: AnimationKey,
    /// What the primary button did this frame, which the slot's press effect follows.
    pub(crate) press: PressEdge,
}

impl<'a> LookPlan<'a> {
    /// The plan of `look`: what a widget of your own over a [`StatefulLook`](crate::StatefulLook) of
    /// its own wears. `pick` is what chose the look past the response, as a
    /// [`Selection`](crate::widget::Selection), or `()`.
    ///
    /// The plan's key is the pick and every response bit [`StatefulLook::pick`] reads
    /// (`disabled`, `is_pressed()`, `focused` and `is_hovered()`), so a look that turns on anything
    /// else is followed at once instead of fading, and so is one that changes with the theme alone.
    ///
    /// [`StatefulLook::pick`]: crate::StatefulLook::pick
    // Cross-codegen-unit chain like `Widget::wear`; the default inliner leaves it outlined.
    #[inline(always)]
    pub fn new(
        look: &'a WidgetLook,
        pick: impl Hash,
        defaults: &'a SlotDefaults,
        response: &Response,
    ) -> Self {
        Self {
            look,
            defaults,
            key: AnimationKey::from_hash((
                pick,
                response.disabled,
                response.is_pressed(),
                response.focused,
                response.is_hovered(),
            )),
            press: response.press,
        }
    }

    /// What the widget animates toward: the look, its text overrides folded onto the ambient `text`
    /// first, so one that sets a color alone cross-fades against the ambient color.
    #[inline(always)]
    pub(crate) fn target(&self, text: &TextStyle) -> AnimatedLook {
        AnimatedLook {
            chrome: self.look.chrome.clone(),
            text: self.look.text.apply(text),
        }
    }
}

#[cfg(feature = "internals")]
pub(crate) mod internals {
    use crate::theme::look::animated_look::AnimatedLook;
    use crate::theme::look::look_plan::LookPlan;
    use crate::theme::text_style::TextStyle;

    pub fn target(plan: &LookPlan<'_>, text: &TextStyle) -> AnimatedLook {
        plan.target(text)
    }
}

#[cfg(test)]
mod tests {
    use crate::animation::animation_key::AnimationKey;
    use crate::animation::animation_spec::AnimationSpec;
    use crate::primitives::color::RgbaF32;
    use crate::primitives::geometry::spacing::Spacing;
    use crate::primitives::identity::widget_id::WidgetId;
    use crate::primitives::input::interaction::press_edge::PressEdge;
    use crate::primitives::input::interaction::press_state::PressState;
    use crate::primitives::input::interaction::response::Response;
    use crate::primitives::paint::chrome::Chrome;
    use crate::theme::color_scheme::ColorScheme;
    use crate::theme::look::WidgetLook;
    use crate::theme::look::animated_look::AnimatedLook;
    use crate::theme::look::look_plan::LookPlan;
    use crate::theme::look::slot_defaults::SlotDefaults;
    use crate::theme::selection::Selection;
    use crate::theme::text_style::TextStyle;
    use crate::theme::text_style_overrides::TextStyleOverrides;
    use glam::Vec2;

    /// A plan carries the look, the defaults and the press as they come. Its
    /// key moves with the pick and with each response bit a look turns on, no two alike, and not
    /// with the look or a bit no look reads, so a theme change is followed and a state change
    /// fades.
    #[test]
    fn a_plan_keys_on_the_pick_and_the_state_alone() {
        let defaults = SlotDefaults {
            padding: Spacing::new(1.0, 2.0, 3.0, 4.0),
            margin: Spacing::ZERO,
            transition: AnimationSpec::SNAP,
            press: None,
        };
        let ink = RgbaF32::hex(0x336699);
        let look = WidgetLook::new(Chrome::rounded(ink, 5.0))
            .with_text(TextStyleOverrides::NONE.with_color(ink));
        let idle = Response::idle(WidgetId::from_hash("planned"));
        let key = |look: &WidgetLook, pick: Selection, response: &Response| -> AnimationKey {
            LookPlan::new(look, pick, &defaults, response).key
        };

        let press = PressEdge::Pressed {
            point: Vec2::new(6.0, 7.0),
        };
        let pressed = Response { press, ..idle };
        let plan = LookPlan::new(&look, (), &defaults, &pressed);
        assert_eq!(*plan.look, look);
        assert_eq!(*plan.defaults, defaults);
        assert_eq!(plan.press, press);

        let rest = key(&look, Selection::Unselected, &idle);
        assert_eq!(
            key(&WidgetLook::default(), Selection::Unselected, &idle),
            rest
        );
        assert_eq!(key(&look, Selection::Unselected, &pressed), rest);
        let keys = [
            rest,
            key(&look, Selection::Selected, &idle),
            key(
                &look,
                Selection::Unselected,
                &Response {
                    disabled: true,
                    ..idle
                },
            ),
            key(
                &look,
                Selection::Unselected,
                &Response {
                    left: PressState::Held,
                    pointer_over: true,
                    ..idle
                },
            ),
            key(
                &look,
                Selection::Unselected,
                &Response {
                    focused: true,
                    ..idle
                },
            ),
            key(
                &look,
                Selection::Unselected,
                &Response {
                    pointer_over: true,
                    ..idle
                },
            ),
        ];
        for (i, a) in keys.iter().enumerate() {
            for b in &keys[i + 1..] {
                assert_ne!(a, b, "key {i} is its own");
            }
        }
    }

    /// The target a look animates toward is its chrome and the ambient text style, each axis the
    /// look names in place of the ambient one: two named, the leading and the rest ambient.
    #[test]
    fn an_animated_look_folds_its_text_onto_the_ambient_style() {
        let chrome = Chrome::rounded(RgbaF32::hex(0x336699), 4.0);
        let ambient = TextStyle::stock(ColorScheme::Dark);
        let look = WidgetLook::new(chrome.clone());
        let idle = Response::idle(WidgetId::from_hash("planned"));
        let defaults = SlotDefaults {
            padding: Spacing::ZERO,
            margin: Spacing::ZERO,
            transition: AnimationSpec::SNAP,
            press: None,
        };
        let target = |look: &WidgetLook| LookPlan::new(look, (), &defaults, &idle).target(&ambient);
        assert_eq!(
            target(&look),
            AnimatedLook {
                chrome: chrome.clone(),
                text: ambient,
            }
        );
        let color = RgbaF32::hex(0x00ff00);
        let font_size = ambient.font_size + 7.0;
        assert_ne!(color, ambient.color);
        let named = TextStyleOverrides::NONE
            .with_font_size(font_size)
            .with_color(color);
        assert_eq!(
            target(&look.with_text(named)),
            AnimatedLook {
                chrome,
                text: TextStyle {
                    font_size,
                    color,
                    ..ambient
                },
            }
        );
    }
}
