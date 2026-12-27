//! What a drag value wears: one set of looks for the scrub chip and the text field it becomes
//! while typed into, the field's caret and selection, and the chip's range fill.

use crate::primitives::color::RgbaF32;
use crate::primitives::input::interaction::response::Response;
use crate::theme::button::ButtonTheme;
use crate::theme::look::WidgetLook;
use crate::theme::look::engagement::Engagement;
use crate::theme::look::look_plan::LookPlan;
use crate::theme::look::slot_defaults::SlotDefaults;
use crate::theme::look::stateful_look::StatefulLook;
use crate::theme::metrics::Metrics;
use crate::theme::palette::Palette;
use crate::theme::text_edit::{SELECTION_MAX, TextEditTheme};
use crate::theme::text_style::TextStyle;

/// Theme for [`crate::DragValue`]: one set of `looks` the scrub chip wears and the inline editor
/// under [`crate::DragValue::editable`] wears too, so editing neither resizes nor restyles the
/// field. The chip's `active` look is pressed; the editor wears `hovered` while it is focused, as
/// the pointer that clicked it is already over it ([`Self::editor`]).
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
pub struct DragValueTheme {
    /// The four per-state looks (`active` = pressed on the chip).
    pub looks: StatefulLook,
    /// Spacing and transition spec.
    pub defaults: SlotDefaults,
    /// Ink for the editor's caret.
    pub caret: RgbaF32,
    /// Width of the editor's caret in logical px.
    #[serde(deserialize_with = "crate::primitives::file::length")]
    pub caret_width: f32,
    /// The editor's selection wash, behind the selected glyphs.
    pub selection: RgbaF32,
    /// The [range fill](crate::DragValue::range_fill) of a chip that takes input, under its
    /// figures.
    pub range_fill: RgbaF32,
    /// The range fill of a disabled chip, itself or by an ancestor, so no accent marks a field
    /// that takes no input, as a disabled slider's fill.
    pub range_fill_disabled: RgbaF32,
}

impl DragValueTheme {
    /// The button recipe's resting pack and defaults over `p` and `m`, with the text-edit recipe's
    /// caret, and a selection that holds the text on the chip's resting and hovered fills, as the
    /// focused editor wears the latter.
    pub fn from_parts(p: &Palette, m: &Metrics) -> Self {
        let chip = ButtonTheme::from_parts(p, m);
        let field = TextEditTheme::from_parts(p, m);
        Self {
            looks: chip.unselected,
            defaults: chip.defaults,
            caret: field.caret,
            caret_width: field.caret_width,
            selection: p.accent_wash(&[p.element_mid, p.element_strong], SELECTION_MAX),
            range_fill: p.accent_wash(&[p.element_mid, p.element_strong], RANGE_FILL_MAX),
            range_fill_disabled: p.text_disabled.with_alpha8(RANGE_FILL_MAX),
        }
    }

    /// The text field the editor shows: these looks, with focus worn as hover, and the caret and
    /// selection. The editor of a number shows no placeholder, so a field of an app's own that
    /// wears this gets one in the caret's ink.
    pub fn editor(&self) -> TextEditTheme {
        TextEditTheme {
            looks: StatefulLook {
                normal: self.looks.normal.clone(),
                hovered: self.looks.hovered.clone(),
                active: self.looks.hovered.clone(),
                disabled: self.looks.disabled.clone(),
            },
            placeholder: self.caret,
            caret: self.caret,
            caret_width: self.caret_width,
            selection: self.selection,
            defaults: self.defaults,
        }
    }

    /// The state's look: `active` = pressed, as a button's.
    pub(crate) const fn look(&self, response: &Response) -> &WidgetLook {
        self.looks.pick(response, Engagement::Pressed)
    }

    /// What [`Widget::wear`](crate::widget::Widget::wear) takes to dress a chip that answers as
    /// `response`, over the ambient `text`.
    #[inline(always)]
    pub fn plan(&self, response: &Response, text: TextStyle) -> LookPlan {
        LookPlan::new(self.look(response), (), self.defaults, response, text)
    }
}

/// The most of its ink, in 255ths, a range fill takes, 89 / 255 ≈ 0.35, so it stays a tint. The
/// accent takes what the figures over it allow on the chip's resting and hovered fills.
const RANGE_FILL_MAX: u8 = 89;
