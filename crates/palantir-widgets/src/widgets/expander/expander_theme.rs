//! What a disclosure header wears, and how far its body is inset.

use palantir_core::widget::LookPlan;
use palantir_core::{
    AnimationSpec, Chrome, Corners, Engagement, Metrics, Palette, Response, Size, SlotDefaults,
    Spacing, StatefulLook, TextStyle, TextStyleOverrides, WidgetLook,
};
use std::f32::consts::FRAC_PI_2;

/// Visuals for `Expander`; the header takes button-style four-state looks.
#[derive(
    Clone,
    Debug,
    PartialEq,
    serde::Serialize,
    serde::Deserialize,
    palantir_derive::Lerp,
    palantir_derive::ThemeSlots,
)]
#[serde(deny_unknown_fields)]
pub struct ExpanderTheme {
    /// The header's four per-state looks (`[expander.looks.normal]`).
    pub looks: StatefulLook,
    /// Triangle bounding box, corners included; keep it square unless the angles leave it unturned.
    #[serde(deserialize_with = "palantir_core::widget::file::size")]
    pub arrow_size: Size,
    /// Triangle corner radius; `0.0` is sharp. Rounding keeps the edges, and a radius past the
    /// triangle's inradius paints its incircle.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub arrow_radius: f32,
    /// Arrow angle in radians while closed (default: points at the label).
    #[serde(deserialize_with = "palantir_core::widget::file::angle")]
    pub arrow_closed_angle: f32,
    /// Arrow angle while open (default: upright). `0.0` and `-PI` give down-closed, up-open.
    #[serde(deserialize_with = "palantir_core::widget::file::angle")]
    pub arrow_open_angle: f32,
    /// Gap between arrow and label.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub gap: f32,
    /// Indent of the body.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub indent: f32,
    /// Padding of the body.
    #[serde(deserialize_with = "palantir_core::widget::file::padding")]
    pub body_padding: Spacing,
    /// The stock `transition` is [`AnimationSpec::SNAP`], so a header's state change snaps.
    pub defaults: SlotDefaults,
}

impl ExpanderTheme {
    /// A header transparent at rest, picking up a surface fill on hover.
    pub fn from_parts(p: &Palette, m: &Metrics) -> Self {
        let radius = Corners::all(m.radius.control);
        // Rounded at rest too, as the focus ring takes the corners.
        let clear = Chrome::NONE.with_corners(radius);
        // Rounding by 1.5 keeps the edges and trims 1.85 px off each axis of this
        // triangle, so the painted arrow reads 9 px.
        let arrow_size = Size::new(11.0, 11.0);
        let gap = m.space.sm;
        Self {
            looks: StatefulLook {
                normal: WidgetLook::new(clear.clone()),
                hovered: WidgetLook::new(Chrome::rounded(p.element_mid, radius)),
                active: WidgetLook::new(Chrome::rounded(p.element_strong, radius)),
                disabled: WidgetLook {
                    chrome: clear,
                    text: TextStyleOverrides::NONE.with_color(p.text_disabled),
                },
            },
            arrow_size,
            arrow_radius: 1.5,
            arrow_closed_angle: -FRAC_PI_2,
            arrow_open_angle: 0.0,
            gap,
            indent: arrow_size.w + gap,
            body_padding: Spacing::new(0.0, m.space.xs, 0.0, m.space.xs),
            defaults: SlotDefaults {
                padding: Spacing::all(m.space.xs),
                margin: Spacing::ZERO,
                transition: AnimationSpec::SNAP,
                press: None,
            },
        }
    }

    pub(crate) const fn look(&self, response: &Response) -> &WidgetLook {
        self.looks.pick(response, Engagement::Pressed)
    }

    /// What [`Widget::wear`](palantir_core::widget::Widget::wear) takes to dress a header that answers as
    /// `response`, over the ambient `text`.
    #[inline(always)]
    pub fn plan(&self, response: &Response, text: TextStyle) -> LookPlan {
        LookPlan::new(self.look(response), (), self.defaults, response, text)
    }
}
