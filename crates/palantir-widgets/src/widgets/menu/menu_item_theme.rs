//! What one menu row wears in each of its four interaction states, picked or not.

use crate::recipe;
use glam::Vec2;
use palantir_core::widget::{LookPlan, Selection};
use palantir_core::{
    Chrome, Corners, Engagement, Metrics, Palette, Response, SlotDefaults, Spacing, StatefulLook,
    TextStyle, TextStyleOverrides, WidgetLook,
};

/// Four-state row looks for `MenuItem` (`active` = pressed): one pack for a row that is
/// not the pick and one for the row that is, as the current choice of a combo list, and the check
/// mark's gutter. `active` defaults to `hovered`: a click closes the menu.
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
pub struct MenuItemTheme {
    /// The four per-state looks of a row that is not the pick (`[menu.item.unselected.normal]`).
    pub unselected: StatefulLook,
    /// The four per-state looks of the row that is the pick (`[menu.item.selected.normal]`).
    pub selected: StatefulLook,
    /// Text axes the shortcut hint sets over its row's text: its face, size and, on a resting
    /// live row, its ink; a hovered, pressed or disabled row's hint takes its label's ink.
    #[serde(default, skip_serializing_if = "TextStyleOverrides::is_empty")]
    pub shortcut: TextStyleOverrides,
    /// Minimum gutter between the label and its shortcut hint (the row is `SpaceBetween`).
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub gap: f32,
    /// Side of the square gutter every row keeps left of its label for the check mark.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub check_size: f32,
    /// Stroke width of the check mark, which paints in the row's text ink.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub check_width: f32,
    /// The check mark's three points as fractions of [`Self::check_size`], so the tick keeps its
    /// proportions at any size.
    #[serde(deserialize_with = "palantir_core::widget::file::offset_points3")]
    pub check_points: [Vec2; 3],
    /// Gap between the check gutter and the label.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub check_gap: f32,
    /// Spacing and transition spec; `margin` is `ZERO` since [`MenuTheme::gap`](crate::MenuTheme::gap)
    /// spaces rows.
    pub defaults: SlotDefaults,
}

impl MenuItemTheme {
    /// Rows transparent at rest, one surface step brighter on hover, under the metrics'
    /// `transition` as a button is. The pick keeps the row's looks; its tick marks it, as Fluent's
    /// list option does
    /// ([styles](https://github.com/microsoft/fluentui/blob/master/packages/react-components/react-combobox/library/src/components/Option/useOptionStyles.styles.ts)).
    /// Refused: the accent ink, which a light menu shows under 4.5:1 while hovered. The check
    /// gutter is the body text's size, the em a `✓` glyph would take.
    pub fn from_parts(p: &Palette, m: &Metrics) -> Self {
        // Hover is one surface step brighter (`element_mid`), as `ButtonTheme::subtle`; `active`
        // keeps it since a click closes the menu. The chip radius stays under the panel's so it
        // nests in the corner.
        let radius = Corners::all(m.radius.control);
        let hovered = WidgetLook::new(Chrome::rounded(p.element_mid, radius));
        // Rounded at rest too, as corners do not tween: the focus ring takes them, and the hover
        // fades out in them.
        let clear = Chrome::NONE.with_corners(radius);
        let unselected = StatefulLook {
            normal: WidgetLook::new(clear.clone()),
            active: hovered.clone(),
            hovered,
            disabled: WidgetLook {
                chrome: clear,
                text: TextStyleOverrides::NONE.with_color(p.text_disabled),
            },
        };
        Self {
            selected: unselected.clone(),
            unselected,
            shortcut: TextStyleOverrides::NONE.with_color(p.text_muted),
            gap: m.space.xl,
            check_size: m.text.body,
            check_width: m.stroke.line,
            check_points: [
                Vec2::new(2.5 / 14.0, 7.5 / 14.0),
                Vec2::new(5.5 / 14.0, 10.5 / 14.0),
                Vec2::new(11.5 / 14.0, 3.5 / 14.0),
            ],
            check_gap: m.space.sm,
            defaults: SlotDefaults {
                padding: recipe::row_padding(m),
                margin: Spacing::ZERO,
                transition: m.transition,
                press: None,
            },
        }
    }

    pub(crate) const fn look(&self, response: &Response, selection: Selection) -> &WidgetLook {
        selection
            .pack(&self.unselected, &self.selected)
            .pick(response, Engagement::Pressed)
    }

    /// What [`Widget::wear`](palantir_core::widget::Widget::wear) takes to dress a menu row that answers as
    /// `response`, over the ambient `text`.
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
