//! The standalone text leaf: labels, paragraphs and headings.

use crate::domain;
use crate::widgets::valid;
use palantir_core::widget::{Leaf, Recorder, Widget};
use palantir_core::{
    Align, Configure, FontFamily, FontSlant, FontWeight, Response, RgbaF32, Shape, TextInput,
    TextStyle, TextStyleOverrides, TextWrap,
};

/// Standalone shaped-text leaf for labels, paragraphs and headings. By default a single-line
/// label keeps its full natural width ([`TextWrap::SingleLine`]): its min-content is the full
/// line, so a Hug parent never shrinks it and a narrower committed width lets the line run past
/// the slot. [`Self::text_wrap`] opts into truncation or wrapping; widgets that should clip
/// (`Button`, `DragValue`) set `Truncate`.
///
/// # Styling
///
/// [`Self::style`] replaces every text axis at once (default: [`palantir_core::BaseTheme::text`]);
/// each axis also has its own setter ([`Self::color`], [`Self::font_size`], [`Self::family`],
/// [`Self::weight`], [`Self::slant`], [`Self::line_height_factor`]) overriding just that axis:
///
/// ```
/// # use palantir_core::{FontWeight, RgbaF32, Ui};
/// # use palantir_widgets::Text;
/// # fn demo<A>(ui: &mut Ui<A>) {
/// Text::new("hi")
///     .color(RgbaF32::hex(0xd94f4f))
///     .font_size(20.0)
///     .weight(FontWeight::BOLD)
///     .show(ui);
/// # }
/// ```
///
/// The font size is [`Self::font_size`], not `size`, which [`Configure::size`] uses for layout
/// extent.
#[derive(Debug)]
#[must_use = "a widget records nothing until `show`"]
pub struct Text<'a> {
    widget: Widget,
    text: TextInput<'a>,
    style: Option<&'a TextStyle>,
    overrides: TextStyleOverrides,
    wrap: TextWrap,
    align: Align,
}

impl<'a> Text<'a> {
    /// A run of `text`: a `&str`, a `String`, or an [`InternedStr`](palantir_core::InternedStr)
    /// from [`fmt!`](palantir_core::fmt).
    #[track_caller]
    pub fn new(text: impl Into<TextInput<'a>>) -> Self {
        Self {
            widget: Widget::new(),
            text: text.into(),
            style: None,
            overrides: TextStyleOverrides::NONE,
            wrap: TextWrap::SingleLine,
            align: Align::default(),
        }
    }

    /// Per-instance override of [`BaseTheme::text`](palantir_core::BaseTheme::text);
    /// `.style(&heading).color(red)` is that bundle in red.
    ///
    /// # Panics
    ///
    /// When a color or a number of the style breaks its kind.
    #[track_caller]
    pub fn style(mut self, s: impl Into<Option<&'a TextStyle>>) -> Self {
        self.style = valid::style(s);
        self
    }

    /// Fill color, overriding the resolved style's.
    ///
    /// # Panics
    ///
    /// Panics unless `color` is a [color](palantir_core::widget::domain::is_color).
    #[track_caller]
    pub const fn color(mut self, color: RgbaF32) -> Self {
        self.overrides.color = Some(domain::color(color));
        self
    }

    /// Font size in logical px, overriding the resolved style's; named apart from
    /// [`Configure::size`].
    ///
    /// # Panics
    ///
    /// Panics unless `px` is a [length](palantir_core::widget::domain::is_length).
    #[track_caller]
    pub const fn font_size(mut self, px: f32) -> Self {
        self.overrides.font_size = Some(domain::length(px));
        self
    }

    /// Line height as a multiple of the font size, overriding the resolved style's; `1.0` sets
    /// lines solid.
    ///
    /// # Panics
    ///
    /// Panics unless `factor` is [positive](palantir_core::widget::domain::is_positive).
    #[track_caller]
    pub const fn line_height_factor(mut self, factor: f32) -> Self {
        self.overrides.line_height_factor = Some(domain::positive(factor));
        self
    }

    /// Family to shape against, overriding the resolved style's.
    pub const fn family(mut self, family: FontFamily) -> Self {
        self.overrides.family = Some(family);
        self
    }

    /// Weight to shape against; [`Self::bold`] is `FontWeight::BOLD`.
    pub const fn weight(mut self, weight: FontWeight) -> Self {
        self.overrides.weight = Some(weight);
        self
    }

    /// Upright or italic; [`Self::italic`] is `FontSlant::Italic`.
    pub const fn slant(mut self, slant: FontSlant) -> Self {
        self.overrides.slant = Some(slant);
        self
    }

    /// Shape this run bold.
    pub const fn bold(mut self) -> Self {
        self.overrides.weight = Some(FontWeight::BOLD);
        self
    }

    /// Italic; the weight is untouched, so `.bold().italic()` is bold italic.
    pub const fn italic(mut self) -> Self {
        self.overrides.slant = Some(FontSlant::Italic);
        self
    }

    /// How the text handles a committed width narrower than its natural line; default
    /// [`TextWrap::SingleLine`].
    pub const fn text_wrap(mut self, wrap: TextWrap) -> Self {
        self.wrap = wrap;
        self
    }

    /// Position of the glyphs inside this widget's arranged rect, distinct from
    /// [`Configure::align`], which positions the widget. Meaningful only when the widget is
    /// Fixed larger than the text.
    pub fn text_align(mut self, a: impl Into<Align>) -> Self {
        self.align = a.into();
        self
    }

    /// Senses nothing until [`Configure::sense`] says otherwise.
    pub fn show(self, ui: &mut Recorder) -> Response {
        // Folded into a `TextStyle` so the `line_height_factor` formula has one owner.
        let style = self
            .overrides
            .apply(self.style.unwrap_or_else(|| &ui.theme().text));
        let color = style.color;
        let font = style.font();
        self.widget.show(ui, None, Leaf, |ui| {
            ui.add_shape(
                Shape::text(self.text, font)
                    .wrap(self.wrap)
                    .align(self.align),
                color,
            );
        })
    }
}

impl Configure for Text<'_> {
    #[inline]
    fn configure(&mut self) -> &mut Widget {
        self.widget.configure()
    }
}

#[cfg(test)]
mod tests {
    use crate::tests_kit::harness_kit;
    use crate::widgets::panel::Panel;
    use crate::widgets::text::Text;
    use glam::UVec2;
    use palantir_core::{Configure as _, Size, TextWrap, WidgetId};

    /// A run of 40 px, five glyphs of 8 at 16 pt, in a 30 px column: as it stands it keeps its one
    /// line, and told to wrap it takes a second, 16 px wide. A line is 19.2 px, and a run rounds its
    /// height up to a whole px.
    #[test]
    fn a_run_keeps_one_line_until_told_to_wrap() {
        let mut h = harness_kit::mono(UVec2::new(200, 100));
        let [bare, wrapping] = ["bare", "wrapping"].map(WidgetId::from_hash);
        h.frame(|ui| {
            Panel::vstack().auto_id().width(30.0).show(ui, |ui| {
                Text::new("ab cd").id(bare).show(ui);
                Text::new("ab cd")
                    .id(wrapping)
                    .text_wrap(TextWrap::WrapWithOverflow)
                    .show(ui);
            });
        });
        let sizes = [bare, wrapping].map(|id| h.layout_rect(id).expect("a run").size);
        assert_eq!(sizes, [Size::new(40.0, 20.0), Size::new(16.0, 39.0)]);
    }
}
