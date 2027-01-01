//! What a tab strip wears: chip look packs, the selection cap, and the band.

use crate::recipe;
use palantir_core::widget::{LookPlan, Selection, ThemeSlots};
use palantir_core::{
    Border, Chrome, Corners, Engagement, Metrics, Palette, Response, RgbaF32, SlotDefaults,
    Spacing, StatefulLook, TextStyle, TextStyleOverrides, WidgetLook,
};

/// Which chips show their close button, as
/// [`TabsTheme::close_shown`](crate::TabsTheme::close_shown) picks. Every closable chip keeps the
/// button's space either way, so a chip never changes width as its button comes and goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub enum CloseShown {
    /// On every closable chip.
    Always,
    /// On the selected chip and the chip under the pointer, as VS Code's and Zed's strips show
    /// it: one cross on screen per strip at rest, not one per tab. The default, as `TabsTheme`'s.
    #[default]
    SelectedOrHovered,
}

impl ThemeSlots for CloseShown {}

/// Visuals for `TabStrip`, `TabbedView` and every `DockView` pane. One
/// four-state look pack per selected state, picked by [`StatefulLook::pick`]. The selected chip
/// wears a top cap: [`Self::cap_focused`] while the strip holds focus, else
/// [`Self::cap_unfocused`].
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
pub struct TabsTheme {
    /// Look pack for every other chip; a ghost by default, filled only under the pointer.
    pub unselected: StatefulLook,
    /// Look pack for the selected chip; its fill defaults to the window ground.
    pub selected: StatefulLook,
    /// Selection cap on the focused strip.
    pub cap_focused: RgbaF32,
    /// Selection cap on a strip that does not hold focus.
    pub cap_unfocused: RgbaF32,
    /// Cap breadth in logical px; the selected chip lifts its top inset by the same amount.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub cap_thickness: f32,
    /// The band behind the chips; the palette's `surround` by default.
    pub strip: Chrome,
    /// Inset between the band's edges and the chips.
    #[serde(deserialize_with = "palantir_core::widget::file::padding")]
    pub strip_padding: Spacing,
    /// Gutter between two chips.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub gap: f32,
    /// Hairline under the band, drawn only when [`Self::rule_thickness`] is set.
    pub rule: RgbaF32,
    /// Hairline breadth in logical px; `0.0` records no rule.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub rule_thickness: f32,
    /// Inset between a chip's edges and its label, apart from [`SlotDefaults::padding`].
    #[serde(deserialize_with = "palantir_core::widget::file::padding")]
    pub chip_padding: Spacing,
    /// Trailing inset replacing [`Self::chip_padding`]'s right one when a close button follows.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub trailing_inset: f32,
    /// Chip width floor.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub min_width: f32,
    /// Chip width ceiling, so a long title ellipsizes; infinite for none.
    #[serde(deserialize_with = "palantir_core::widget::file::extent")]
    pub max_width: f32,
    /// Look pack for the chip's close button.
    pub close: StatefulLook,
    /// Close button side in logical px, and the floor of every chip's content height, closable or
    /// not, so the strip keeps one height.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub close_size: f32,
    /// The close cross's extent in logical px, centered in the button, which also spaces the
    /// overflow button's dots; its arms are drawn strokes, not a font's "×".
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub close_glyph_span: f32,
    /// The width of the close cross's stroke in logical px, and half the overflow button's dot
    /// diameter.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub close_glyph_width: f32,
    /// Which chips show their close button.
    #[animate(snap)]
    pub close_shown: CloseShown,
    /// The insertion mark a chip drag shows at the slot it would drop into.
    pub drop_mark: RgbaF32,
    /// Breadth of the insertion mark in logical px.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub drop_mark_width: f32,
    /// Gutter between the parts of a chip's content, and before its close button.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub label_gap: f32,
    /// Spacing and transition spec.
    pub defaults: SlotDefaults,
}

impl TabsTheme {
    /// Chips card-rounded at the top only, inset as a menu row, on the `surround` band a menu bar
    /// rides. The selected chip wears `window_bg`, so it joins the content under the strip. An
    /// unselected chip is a ghost in the muted ink that fills under the pointer, and a close
    /// button shows on the selected chip and the one under the pointer, as VS Code's and Zed's
    /// strips show theirs.
    pub fn from_parts(p: &Palette, m: &Metrics) -> Self {
        let radius = m.radius.card;
        let top = Corners::ZERO.with_top(radius);
        let inactive_text = TextStyleOverrides::NONE.with_color(p.text_muted);
        let disabled_text = TextStyleOverrides::NONE.with_color(p.text_disabled);
        // Rounded at rest too, as the hover fades out in the corners.
        let close_corners = Corners::all(m.radius.control);
        let close_clear = Chrome::NONE.with_corners(close_corners);
        let chip = |fill: RgbaF32, text: TextStyleOverrides| WidgetLook {
            chrome: Chrome::rounded(fill, top),
            text,
        };
        Self {
            unselected: StatefulLook {
                normal: chip(RgbaF32::TRANSPARENT, inactive_text),
                hovered: chip(p.element_mid, TextStyleOverrides::NONE),
                active: chip(p.element_strong, TextStyleOverrides::NONE),
                disabled: chip(RgbaF32::TRANSPARENT, disabled_text),
            },
            selected: StatefulLook {
                normal: chip(p.window_bg, TextStyleOverrides::NONE),
                hovered: chip(p.window_bg, TextStyleOverrides::NONE),
                active: chip(p.window_bg, TextStyleOverrides::NONE),
                disabled: chip(p.window_bg, disabled_text),
            },
            cap_focused: p.accent,
            cap_unfocused: p.element_strong,
            cap_thickness: m.stroke.line,
            strip: Chrome::new(p.surround),
            strip_padding: Spacing::new(m.space.sm, m.space.xs, m.space.sm, 0.0),
            gap: m.space.xs,
            rule: p.border_soft(),
            rule_thickness: 0.0,
            chip_padding: recipe::row_padding(m),
            trailing_inset: m.space.xs,
            min_width: 64.0,
            max_width: 200.0,
            close: StatefulLook {
                normal: WidgetLook {
                    chrome: close_clear.clone(),
                    text: inactive_text,
                },
                hovered: WidgetLook::new(Chrome::rounded(p.element_strong, close_corners)),
                active: WidgetLook::new(
                    Chrome::rounded(p.element_strong, close_corners)
                        .with_border(Border::new(p.border_focused, m.stroke.hairline)),
                ),
                disabled: WidgetLook {
                    chrome: close_clear,
                    text: disabled_text,
                },
            },
            close_size: 16.0,
            close_glyph_span: 8.0,
            close_glyph_width: m.stroke.fine,
            close_shown: CloseShown::SelectedOrHovered,
            drop_mark: p.accent,
            drop_mark_width: m.stroke.line,
            label_gap: m.space.sm,
            defaults: SlotDefaults {
                padding: Spacing::ZERO,
                margin: Spacing::ZERO,
                transition: m.transition,
                press: None,
            },
        }
    }

    /// The unselected or selected pack, then its state (`active` = pressed).
    pub(crate) const fn look(&self, response: &Response, selection: Selection) -> &WidgetLook {
        selection
            .pack(&self.unselected, &self.selected)
            .pick(response, Engagement::Pressed)
    }

    /// What [`Widget::wear`](palantir_core::widget::Widget::wear) takes to dress a tab chip that answers as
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
