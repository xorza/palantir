//! What the three two-state toggles share of their looks.

use crate::animation::animation_spec::AnimationSpec;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::corners::Corners;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::math::domain;
use crate::primitives::paint::border::Border;
use crate::primitives::paint::chrome::Chrome;
use crate::theme::look::WidgetLook;
use crate::theme::look::engagement::Engagement;
use crate::theme::look::look_plan::LookPlan;
use crate::theme::look::slot_defaults::SlotDefaults;
use crate::theme::look::stateful_look::StatefulLook;
use crate::theme::metrics::Metrics;
use crate::theme::palette::Palette;
use crate::theme::selection::Selection;
use crate::theme::text_style::TextStyle;
use crate::theme::text_style_overrides::TextStyleOverrides;

/// The part that [`CheckboxTheme`](crate::CheckboxTheme), [`RadioTheme`](crate::RadioTheme) and
/// [`SwitchTheme`](crate::SwitchTheme) share: a 4-state look pack per checked branch, the box and
/// its gap to the label. What one toggle alone reads is a field of its own theme, so a setting
/// that does nothing cannot be written, as Flutter splits
/// [`CheckboxThemeData`](https://api.flutter.dev/flutter/material/CheckboxThemeData-class.html) from
/// [`SwitchThemeData`](https://api.flutter.dev/flutter/material/SwitchThemeData-class.html). A field
/// of theirs and not flattened, as serde refuses `flatten` beside `deny_unknown_fields`
/// ([container attributes](https://serde.rs/container-attrs.html#deny_unknown_fields)). Refused: one
/// type whose docs say which toggle reads what, which loads an inert line in silence.
#[derive(
    Clone,
    Debug,
    PartialEq,
    serde::Serialize,
    serde::Deserialize,
    palantir_derive::Lerp,
    palantir_derive::ThemeWalk,
)]
#[serde(deny_unknown_fields)]
pub struct ToggleTheme {
    /// Look when unchecked.
    pub unchecked: StatefulLook,
    /// Look when checked.
    pub checked: StatefulLook,
    /// Color of the mark over the `checked` chrome: the tick, the dot or the knob.
    pub indicator: RgbaF32,
    /// The box's side; a switch's track is this tall.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub box_size: f32,
    /// Gap between box and label.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub gap: f32,
    /// Spacing and transition spec, see [`SlotDefaults`].
    pub defaults: SlotDefaults,
}

impl ToggleTheme {
    /// [`Self::box_size`] floored at one pixel, so a box too small to see still takes a hit.
    #[doc(hidden)]
    pub const fn box_side(&self) -> f32 {
        domain::length_at_least(self.box_size, 1.0)
    }

    /// The checked or unchecked pack, then its state (`active` = pressed).
    pub(crate) const fn look(&self, response: &Response, selection: Selection) -> &WidgetLook {
        selection
            .pack(&self.unchecked, &self.checked)
            .pick(response, Engagement::Pressed)
    }

    /// What [`Widget::wear`](crate::widget::Widget::wear) takes to dress a toggle that answers as
    /// `response`, selected while it is on, over the ambient `text`.
    #[inline(always)]
    pub fn plan(&self, response: &Response, selection: Selection, text: TextStyle) -> LookPlan {
        LookPlan::new(
            self.look(response, selection),
            selection,
            self.defaults,
            response,
            text,
        )
    }
}

/// A toggle's two same-typed lengths, named so they cannot swap; [`Self::theme`] builds the shared
/// part from them.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ToggleGeometry {
    /// Corner radius of the box chrome; `box_size / 2` makes the pill.
    pub(crate) corner: f32,
    pub(crate) box_size: f32,
}

impl ToggleGeometry {
    /// The shared part of this geometry: its mark in `on_accent` over the accent.
    pub(crate) fn theme(self, p: &Palette, m: &Metrics) -> ToggleTheme {
        let Self { corner, box_size } = self;
        let radius = Corners::all(corner);
        let edge = p.border_strong();
        let hairline = m.stroke.hairline;
        let chrome =
            |fill: RgbaF32, border: Border| Chrome::rounded(fill, radius).with_border(border);
        let disabled_text = TextStyleOverrides::NONE.with_color(p.text_disabled);
        let unchecked = StatefulLook {
            normal: WidgetLook::new(chrome(p.element_mid, Border::new(edge, hairline))),
            hovered: WidgetLook::new(chrome(p.element_strong, Border::new(edge, hairline))),
            active: WidgetLook::new(chrome(
                p.element_strong,
                Border::new(p.border_focused, hairline),
            )),
            disabled: WidgetLook {
                chrome: chrome(p.element, Border::new(p.border_soft(), hairline)),
                text: disabled_text,
            },
        };
        let acc = p.accent;
        let checked = StatefulLook {
            normal: WidgetLook::new(chrome(acc, Border::NONE)),
            hovered: WidgetLook::new(chrome(acc, Border::NONE)),
            active: WidgetLook::new(chrome(acc, Border::new(p.border_focused, hairline))),
            disabled: WidgetLook {
                chrome: chrome(acc.with_alpha8(115), Border::NONE),
                text: disabled_text,
            },
        };
        ToggleTheme {
            unchecked,
            checked,
            indicator: p.on_accent,
            box_size,
            gap: m.space.sm,
            defaults: SlotDefaults {
                padding: Spacing::ZERO,
                margin: Spacing::ZERO,
                transition: AnimationSpec::SNAP,
                press: None,
            },
        }
    }
}
