//! What a text field wears in each of its four states, plus the caret and selection colors that
//! have no state.

use crate::recipe;
use glam::Vec2;
use palantir_core::widget::LookPlan;
use palantir_core::{
    AnimationSpec, Border, Chrome, Corners, Engagement, Metrics, Palette, Response, RgbaF32, Size,
    SlotDefaults, Spacing, StatefulLook, TextStyle, TextStyleOverrides, WidgetLook,
};

/// Four-state TextEdit theme: a [`StatefulLook`] where `active` is **focused**, with disabled >
/// active > hovered > normal precedence. The default `hovered` equals `normal`.
///
/// State-independent inks and the caret width are flat on the theme; the padding and margin a
/// builder leaves unset are its [`SlotDefaults`].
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
pub struct TextEditTheme {
    /// The four per-state looks (`active` = focused).
    pub looks: StatefulLook,
    /// Ink for the placeholder text an empty field shows.
    pub placeholder: RgbaF32,
    /// Ink for the caret.
    pub caret: RgbaF32,
    /// Width of the caret rect in logical px.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub caret_width: f32,
    /// Selection highlight fill.
    pub selection: RgbaF32,
    /// Between the field's icon and its text.
    #[serde(deserialize_with = "palantir_core::widget::file::length")]
    pub gap: f32,
    /// Spacing and transition spec.
    pub defaults: SlotDefaults,
}

impl TextEditTheme {
    /// Where a field must put its own corner for a run measuring `text` to come out centered on
    /// `at`, so a value doesn't jump when it becomes editable: a field is a box *around* the run.
    ///
    /// Valid for a field that **hugs its content, centers it, and holds one line**, as an in-place
    /// edit does.
    ///
    /// The run's width cancels, and so does the caret's reserve, which the field hugs with the run
    /// and splits around centered glyphs: they start one caret width past the inner rect's
    /// leading edge.
    pub fn corner_centering(&self, text: Size, at: Vec2) -> Vec2 {
        // The inner rect sits inside the ring, as `Tree::open_node` folds it. Off `normal`: the
        // width is one number across states (see [`TextEditTheme::from_parts`]).
        let [left, top, ..] = self
            .looks
            .normal
            .chrome
            .content_inset(self.defaults.padding)
            .to_array();
        at - Vec2::new(text.w, text.h) * 0.5 - Vec2::new(left + self.caret_width, top)
    }

    /// A field whose border changes color on focus but never width.
    pub fn from_parts(p: &Palette, m: &Metrics) -> Self {
        let radius = Corners::all(m.radius.control);
        // Constant border width across states: `Tree::open_node` folds it into padding, so a
        // change would shift the inner rect and jitter the text on focus. It is the hairline a
        // button wears, so a field beside a button shares its height, and the edge lands on whole
        // pixels at 1x.
        let border_width = m.stroke.hairline;
        let normal_chrome = Chrome::rounded(p.element_mid, radius)
            .with_border(Border::new(p.border_soft(), border_width));
        let focused_chrome = Chrome::rounded(p.element_mid, radius)
            .with_border(Border::new(p.border_focused, border_width));
        let disabled_chrome = Chrome::rounded(p.element, radius)
            .with_border(Border::new(p.border_soft(), border_width));
        let selection = recipe::accent_wash(p, &[p.element_mid], SELECTION_MAX);
        // `hovered` defaults to `normal`.
        let normal = WidgetLook::new(normal_chrome);
        Self {
            looks: StatefulLook {
                hovered: normal.clone(),
                normal,
                active: WidgetLook::new(focused_chrome),
                disabled: WidgetLook {
                    chrome: disabled_chrome,
                    text: TextStyleOverrides::NONE.with_color(p.text_disabled),
                },
            },
            placeholder: p.text_muted,
            caret: p.text,
            caret_width: m.stroke.fine,
            selection,
            gap: m.space.sm,
            defaults: SlotDefaults {
                padding: Spacing::xy(m.space.sm, m.space.xs),
                margin: Spacing::ZERO,
                transition: AnimationSpec::SNAP,
                press: None,
            },
        }
    }

    /// This theme with no padding, margin or chrome in any state, for a field that reads as the
    /// text it edits: a rename in place, a search field on a panel. Its `Hug` height is the text's
    /// line, so a row keeps its height when such a field takes a label's place.
    #[must_use]
    pub fn flat(&self) -> Self {
        let mut flat = Self {
            defaults: SlotDefaults {
                padding: Spacing::ZERO,
                margin: Spacing::ZERO,
                ..self.defaults
            },
            ..self.clone()
        };
        for look in flat.looks.each_mut() {
            look.chrome = Chrome::NONE;
        }
        flat
    }

    /// `active` = focused. Disabled beats focused, focused beats hovered.
    #[inline(always)]
    pub(crate) const fn look(&self, response: &Response) -> &WidgetLook {
        self.looks.pick(response, Engagement::Focused)
    }

    /// What [`Widget::wear`](palantir_core::widget::Widget::wear) takes to dress a field that answers as
    /// `response`, over the ambient `text`.
    #[inline(always)]
    pub fn plan(&self, response: &Response, text: TextStyle) -> LookPlan {
        LookPlan::new(self.look(response), (), self.defaults, response, text)
    }
}

/// The most of the accent, in 255ths, a selection wash takes, so it stays a tint.
pub(crate) const SELECTION_MAX: u8 = 61;
