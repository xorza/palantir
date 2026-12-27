//! The theme bundle every widget styles from: one submodule per widget theme, over the shared
//! [`palette`], [`text_style`], [`text_style_overrides`] and [`look`] vocabulary.
//!
//! Plain look data: it knows no `Widget` or `Ui`, and `Widget::wear` applies a look.

pub(crate) mod button;
pub(crate) mod check_state;
pub(crate) mod checkbox;
pub(crate) mod close_shown;
pub(crate) mod color_picker;
pub(crate) mod color_scheme;
pub(crate) mod combo_box;
pub(crate) mod dock;
pub(crate) mod drag_value;
mod duration_codec;
pub(crate) mod error;
pub(crate) mod expander;
pub(crate) mod float_material;
pub(crate) mod focus_ring;
pub(crate) mod loaded_theme;
pub(crate) mod look;
pub(crate) mod menu;
pub(crate) mod menu_bar;
pub(crate) mod metrics;
pub(crate) mod modal;
pub(crate) mod palette;
pub(crate) mod popup;
pub(crate) mod progress_bar;
pub(crate) mod radio;
pub(crate) mod scrollbar;
pub(crate) mod segmented;
pub(crate) mod selection;
pub(crate) mod separator;
pub(crate) mod slider;
pub(crate) mod spinner;
pub(crate) mod splitter;
pub(crate) mod switch;
pub(crate) mod tabs;
pub(crate) mod text_edit;
pub(crate) mod text_style;
pub(crate) mod text_style_overrides;
mod theme_walk;
pub(crate) mod toggle;
pub(crate) mod tooltip;

use ::serde::de::Error as _;

use crate::animation::animation_spec::AnimationSpec;
use crate::effect::effect_registry::{EffectRegistry, MaterialFit};
use crate::primitives::color::RgbaF32;
use crate::primitives::effect::effect_kind::ColorEffect;
use crate::primitives::effect::effect_name::EffectName;
use crate::primitives::effect::effect_types::EffectTypes;
use crate::primitives::effect::press_params::PressParams;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::material::Material;
use crate::primitives::paint::material::ink_bound::fallback_alpha;
use crate::theme::button::ButtonTheme;
use crate::theme::checkbox::CheckboxTheme;
use crate::theme::color_picker::ColorPickerTheme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::combo_box::ComboBoxTheme;
use crate::theme::dock::DockTheme;
use crate::theme::drag_value::DragValueTheme;
use crate::theme::error::ThemeEffectError;
use crate::theme::expander::ExpanderTheme;
use crate::theme::float_material::FloatMaterial;
use crate::theme::focus_ring::FocusRingTheme;
use crate::theme::menu::MenuTheme;
use crate::theme::menu_bar::MenuBarTheme;
use crate::theme::metrics::Metrics;
use crate::theme::modal::ModalTheme;
use crate::theme::palette::Palette;
use crate::theme::popup::PopupTheme;
use crate::theme::progress_bar::ProgressBarTheme;
use crate::theme::radio::RadioTheme;
use crate::theme::scrollbar::ScrollbarTheme;
use crate::theme::segmented::SegmentedTheme;
use crate::theme::separator::SeparatorTheme;
use crate::theme::slider::SliderTheme;
use crate::theme::spinner::SpinnerTheme;
use crate::theme::splitter::SplitterTheme;
use crate::theme::switch::SwitchTheme;
use crate::theme::tabs::TabsTheme;
use crate::theme::text_edit::TextEditTheme;
use crate::theme::text_style::TextStyle;
use crate::theme::text_style_overrides::TextStyleOverrides;
use crate::theme::theme_walk::{SlotRef, ThemeText, ThemeWalk};
use crate::theme::tooltip::TooltipTheme;

/// Global theme, aggregating per-widget themes. Widgets read it from `Window::theme`.
///
/// # Overriding a widget's look
///
/// Every themed widget takes `.style(&XTheme)`, which replaces its whole bundle for that call. To
/// move one axis, build from the theme: `SpinnerTheme { color: red, ..ui.theme().spinner.clone() }`.
///
/// Some widgets expose one-axis hatches (e.g. [`Separator::color`](crate::Separator::color),
/// [`Text::bold`](crate::Text::bold)): an `Option<T>` merged over the resolved bundle at `show()`,
/// for per-call properties of one occurrence.
///
/// # Disabled state
///
/// The framework does not auto-dim disabled subtrees; widgets read the disabled flag themselves.
///
/// # Blending
///
/// [`Lerp::lerp`](crate::widget::Lerp::lerp) blends two themes as Flutter's `ThemeData.lerp` does:
/// colors, lengths, spacings, radii and font sizes blend, and a value with no blend switches at
/// `t = 0.5`. A [`Self::panel_chrome`] or text axis one end lacks blends from what that end shows.
#[derive(
    Clone, Debug, PartialEq, ::serde::Serialize, palantir_derive::Lerp, palantir_derive::ThemeWalk,
)]
#[animate(before_lerp = Self::share_text_axes)]
pub struct Theme {
    /// What every [`crate::Button`] wears; [`crate::ComboBox`] and [`crate::DragValue`] derive
    /// from it.
    pub button: ButtonTheme,
    /// The box and tick of every [`crate::Checkbox`].
    pub checkbox: CheckboxTheme,
    /// The pips of a [`crate::RadioGroup`].
    pub radio: RadioTheme,
    /// The track and segments of a [`crate::RadioGroup`] in
    /// [`RadioLook::Segment`](crate::RadioLook::Segment).
    pub segmented: SegmentedTheme,
    /// The track and knob of every [`crate::Switch`].
    pub switch: SwitchTheme,
    /// Track, thumb and gutter of every [`crate::Scroll`].
    pub scrollbar: ScrollbarTheme,
    /// What every [`crate::TextEdit`] wears; a stock [`Self::drag_value`] takes its caret,
    /// selection and placeholder.
    pub text_edit: TextEditTheme,
    /// [`crate::DragValue`]'s chip, and the editor it becomes ([`DragValueTheme::editor`]).
    pub drag_value: DragValueTheme,
    /// Panel and rows of every [`crate::Menu`], which every widget that drops a menu shows.
    pub menu: MenuTheme,
    /// The titles of every [`crate::MenuBar`]; its menus wear [`Self::menu`].
    pub menu_bar: MenuBarTheme,
    /// [`crate::ComboBox`] geometry; colors come from [`Self::button`] and [`Self::menu`].
    pub combo_box: ComboBoxTheme,
    /// Panel and backdrop of every [`crate::Modal`].
    pub modal: ModalTheme,
    /// Panel and padding of a [`crate::Popup`] no wrapper dresses.
    pub popup: PopupTheme,
    /// What the color picker and its parts wear.
    pub color_picker: ColorPickerTheme,
    /// Bubble and delay of every [`crate::Tooltip`].
    pub tooltip: TooltipTheme,
    /// Track and fill of every [`crate::ProgressBar`].
    pub progress_bar: ProgressBarTheme,
    /// Rule and margin of every [`crate::Separator`].
    pub separator: SeparatorTheme,
    /// Track, fill and knob of every [`crate::Slider`].
    pub slider: SliderTheme,
    /// Arc and period of every [`crate::Spinner`].
    pub spinner: SpinnerTheme,
    /// Grab band and rule of every [`crate::Splitter`].
    pub splitter: SplitterTheme,
    /// What every [`crate::TabStrip`], [`crate::TabbedView`] and [`crate::DockView`] pane wears.
    pub tabs: TabsTheme,
    /// [`crate::DockView`]'s drop preview and trailing chip; dividers read [`Self::splitter`],
    /// panes [`Self::tabs`].
    pub dock: DockTheme,
    /// [`crate::Expander`] header and body inset.
    pub expander: ExpanderTheme,
    /// Ring around the keyboard-focused widget.
    pub focus_ring: FocusRingTheme,
    /// Ambient text style every [`Text`](crate::Text) falls back to; other text slots are
    /// [`TextStyleOverrides`] over this.
    pub text: TextStyle,
    /// The window's background, which each frame clears to.
    pub window_bg: RgbaF32,
    /// What a [`Material`] that names no fallback paints in place of its fill while transparency
    /// is reduced ([`BackdropFallback::ThemeSurface`](crate::BackdropFallback::ThemeSurface)).
    /// From parts: the popup panel's fill at the least alpha that holds [`Palette::text`] at 4.5:1
    /// over any page, opaque where none does.
    pub material_fallback: RgbaF32,
    /// The spec a change to this theme runs under, whether [`Assets::load_theme`](crate::Assets::load_theme)
    /// or a scheme turn brought it, as CSS reads the new values of `transition-*`
    /// (<https://www.w3.org/TR/css-transitions-1/>). A blend holds one end's.
    #[animate(snap)]
    pub transition: AnimationSpec,
    /// Default chrome for in-tree containers (`Panel`, `Grid`) without chrome of their own. `None`
    /// leaves them unpainted; a popup reads [`Self::popup`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel_chrome: Option<Chrome>,
    /// Default clip mode for containers that set none; the rounded mask uses
    /// [`Self::panel_chrome`]'s `radius`.
    #[serde(skip_serializing_if = "is_clip_none")]
    #[animate(snap)]
    pub panel_clip: ClipMode,
}

const TEXT_SCALE_ERROR: &str = "text scale factor must be finite and positive";
const SCALED_TEXT_METRICS_ERROR: &str = "text scale would make font size or line height invalid";
const FACES_ERROR: &str = "every text slot over the theme's ambient text must make a valid face";

#[inline]
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's `skip_serializing_if` passes the field by reference"
)]
const fn is_clip_none(c: &ClipMode) -> bool {
    matches!(c, ClipMode::None)
}

#[inline]
fn text_scale_is_valid(scale: f32) -> bool {
    scale.is_finite() && scale > 0.0
}

impl Theme {
    /// Multiply every font size in the theme by `factor`. Relative and composing; colors, spacing
    /// and chrome are untouched.
    ///
    /// # Panics
    ///
    /// Panics if `factor` is not finite and positive, or would push a font size or line height
    /// outside what the shaper accepts. Checked before the first write.
    #[track_caller]
    pub fn scale_text(&mut self, factor: f32) {
        assert!(text_scale_is_valid(factor), "{TEXT_SCALE_ERROR}");
        assert!(self.faces_valid(factor), "{SCALED_TEXT_METRICS_ERROR}");
        let scale = |px: f32| px * factor;
        self.each_text_mut(&mut |text| match text {
            ThemeText::Style(style) => style.font_size = scale(style.font_size),
            ThemeText::Overrides(o) => o.font_size = o.font_size.map(scale),
        });
    }

    /// Dress every floating surface in `material`: the panels of menus and combo lists, the color
    /// picker's popup, a bare popup's panel, tooltips and the modal's panel. Each keeps its
    /// fill's color at the material's fill alpha, held so the weakest ink its recipe paints reads
    /// at WCAG 4.5:1 over any backdrop, read from this theme: a menu row's shortcut ink on a menu
    /// and on a bare popup, the picker's channel-name ink, the tooltip's text, and the ambient text
    /// on the modal.
    /// The stock themes dress them already in [`Metrics::float_material`]. One material for every
    /// float, as WinUI's flyouts, menus and tooltips wear acrylic
    /// (<https://learn.microsoft.com/windows/apps/design/style/acrylic>) and macOS's menus and
    /// popovers vibrancy. Refused: a helper in each app, which a new floating slot would miss.
    ///
    /// # Panics
    ///
    /// Unless the material holds its kinds, as a [`Material`] checks where it enters, and each
    /// float takes the material, as [`FloatMaterial::dress`] requires.
    #[track_caller]
    pub fn dress_floats(&mut self, material: &FloatMaterial) {
        material.validate();
        let Self {
            menu,
            color_picker,
            tooltip,
            modal,
            popup,
            text,
            // Not floating.
            button: _,
            checkbox: _,
            radio: _,
            segmented: _,
            switch: _,
            scrollbar: _,
            text_edit: _,
            drag_value: _,
            menu_bar: _,
            combo_box: _,
            progress_bar: _,
            separator: _,
            slider: _,
            spinner: _,
            splitter: _,
            tabs: _,
            dock: _,
            expander: _,
            focus_ring: _,
            window_bg: _,
            material_fallback: _,
            transition: _,
            panel_chrome: _,
            panel_clip: _,
        } = self;
        // A bare popup is filled with rows like a menu's.
        let shortcut = menu.item.shortcut_ink(text);
        for dressed in [
            menu.try_dress(material, text),
            color_picker.try_dress(material, text),
            popup.try_dress(material, shortcut),
            tooltip.try_dress(material, text),
            modal.try_dress(material, text),
        ] {
            if let Err(refusal) = dressed {
                refusal.refuse();
            }
        }
    }

    /// The effect each press slot names, in field order, once per slot that names it.
    pub(crate) fn press_effects(&self, mut f: impl FnMut(EffectName<PressParams>)) {
        self.each(&mut |slot| {
            if let SlotRef::Press(press) = slot {
                f(press.effect);
            }
        });
    }

    /// Each slot's material, in field order.
    pub(crate) fn materials(&self, mut f: impl FnMut(&Material)) {
        self.each(&mut |slot| {
            if let SlotRef::Material(material) = slot {
                f(material);
            }
        });
    }

    /// Whether `effects` paints every effect the theme names. The first slot in field order that
    /// fails names the error.
    pub(crate) fn check_effects(&self, effects: &EffectRegistry) -> Result<(), ThemeEffectError> {
        let press = EffectTypes::of::<PressParams, ColorEffect>();
        let mut checked = Ok(());
        self.press_effects(|name| {
            if checked.is_ok() {
                checked = match effects.types_of(name.erased()) {
                    None => Err(ThemeEffectError::UnloadedPress(name)),
                    Some(types) if types != press => Err(ThemeEffectError::NotPress(name)),
                    Some(_) => Ok(()),
                };
            }
        });
        self.materials(|material| {
            if checked.is_ok() {
                let effect = material.effect;
                let got = effect.count();
                checked = match effects.material_fit(effect) {
                    MaterialFit::Unloaded => Err(ThemeEffectError::UnloadedMaterial(effect)),
                    MaterialFit::NotMaterial => Err(ThemeEffectError::NotMaterial(effect)),
                    MaterialFit::Lanes(want) if want != got => {
                        Err(ThemeEffectError::MaterialParams { effect, want, got })
                    }
                    MaterialFit::Lanes(_) => Ok(()),
                };
            }
        });
        checked
    }

    /// Whether every text slot, its font sizes scaled by `factor`, makes a face the shaper accepts.
    /// An override valid alone can make an invalid face, as a leading factor of 1e-6 over a 14 px
    /// ambient makes a 1.4e-5 px line.
    fn faces_valid(&self, factor: f32) -> bool {
        let scale = |px: f32| px * factor;
        let ambient = self.text.with_font_size(scale(self.text.font_size));
        let mut valid = true;
        self.each(&mut |slot| {
            valid &= match slot {
                SlotRef::Style(style) => {
                    style.with_font_size(scale(style.font_size)).metrics_valid()
                }
                SlotRef::Overrides(o) => TextStyleOverrides {
                    font_size: o.font_size.map(scale),
                    ..*o
                }
                .apply(&ambient)
                .metrics_valid(),
                SlotRef::Press(_) | SlotRef::Material(_) => true,
            };
        });
        valid
    }

    /// Give each end of a lerp the text axes only the other end's overrides name, from its own
    /// [`Self::text`], so the lerp blends from what each end shows. What either end shows is
    /// unchanged. The derived `lerp` runs it.
    pub(crate) fn share_text_axes(a: &mut Self, b: &mut Self) {
        let (ambient_a, ambient_b) = (a.text, b.text);
        a.zip_text_mut(b, &mut |a, b| {
            if let (ThemeText::Overrides(a), ThemeText::Overrides(b)) = (a, b) {
                a.share_axes(&ambient_a, b, &ambient_b);
            }
        });
    }

    /// Assemble a full theme from a [`Palette`]'s colors and a [`Metrics`]' steps. The single
    /// source of the recipes: [`Self::stock`] is `from_parts` over a built-in palette and
    /// `Metrics::DEFAULT`.
    ///
    /// # Panics
    ///
    /// When a text step of `m` makes a face the shaper refuses, as a `body` of 0 would, or `m`'s
    /// float material does not hold its kinds or its fill alpha is no fraction.
    #[track_caller]
    pub fn from_parts(p: &Palette, m: &Metrics) -> Self {
        let theme = Self {
            button: ButtonTheme::from_parts(p, m),
            checkbox: CheckboxTheme::from_parts(p, m),
            radio: RadioTheme::from_parts(p, m),
            segmented: SegmentedTheme::from_parts(p, m),
            switch: SwitchTheme::from_parts(p, m),
            scrollbar: ScrollbarTheme::from_parts(p, m),
            text_edit: TextEditTheme::from_parts(p, m),
            drag_value: DragValueTheme::from_parts(p, m),
            menu: MenuTheme::from_parts(p, m),
            menu_bar: MenuBarTheme::from_parts(p, m),
            combo_box: ComboBoxTheme::from_parts(p, m),
            modal: ModalTheme::from_parts(p, m),
            popup: PopupTheme::from_parts(p, m),
            color_picker: ColorPickerTheme::from_parts(p, m),
            tooltip: TooltipTheme::from_parts(p, m),
            progress_bar: ProgressBarTheme::from_parts(p, m),
            separator: SeparatorTheme::from_parts(p, m),
            slider: SliderTheme::from_parts(p, m),
            spinner: SpinnerTheme::from_parts(p, m),
            splitter: SplitterTheme::from_parts(p, m),
            tabs: TabsTheme::from_parts(p, m),
            dock: DockTheme::from_parts(p, m),
            expander: ExpanderTheme::from_parts(p, m),
            focus_ring: FocusRingTheme::from_parts(p, m),
            text: TextStyle::from_parts(p, m),
            window_bg: p.window_bg,
            material_fallback: material_fallback(p, m),
            transition: AnimationSpec::THEME,
            panel_chrome: None,
            panel_clip: ClipMode::None,
        };
        assert!(theme.faces_valid(1.0), "{FACES_ERROR}");
        theme
    }

    /// The built-in look of `scheme`: its built-in palette over [`Metrics::DEFAULT`].
    pub fn stock(scheme: ColorScheme) -> Self {
        Self::from_parts(Palette::stock(scheme), &Metrics::DEFAULT)
    }
}

/// The popup panel's fill at the least alpha that holds the palette's text at 4.5:1 over any page,
/// opaque where none does.
fn material_fallback(p: &Palette, m: &Metrics) -> RgbaF32 {
    let surface = p
        .popup_panel(m)
        .paint
        .fill
        .as_solid()
        .expect("the popup panel's fill is a color");
    surface.with_alpha(fallback_alpha(p.text, surface))
}

/// [`Theme`] as a file holds it, read into a `Theme` by serde's remote derive
/// (<https://serde.rs/remote-derive.html>), so the compiler holds the field list whole. Each slot
/// checks itself as it reads, and [`Theme`]'s `Deserialize` then checks each override as the face
/// it makes over [`Theme::text`] ([`Theme::faces_valid`]). Refused: `#[serde(remote = "Self")]` on
/// `Theme`, whose derive adds a public `Theme::deserialize` that skips the check.
#[derive(Debug, ::serde::Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(remote = "Theme")]
struct UncheckedTheme {
    button: ButtonTheme,
    checkbox: CheckboxTheme,
    radio: RadioTheme,
    segmented: SegmentedTheme,
    switch: SwitchTheme,
    scrollbar: ScrollbarTheme,
    text_edit: TextEditTheme,
    drag_value: DragValueTheme,
    menu: MenuTheme,
    menu_bar: MenuBarTheme,
    combo_box: ComboBoxTheme,
    modal: ModalTheme,
    popup: PopupTheme,
    color_picker: ColorPickerTheme,
    tooltip: TooltipTheme,
    progress_bar: ProgressBarTheme,
    separator: SeparatorTheme,
    slider: SliderTheme,
    spinner: SpinnerTheme,
    splitter: SplitterTheme,
    tabs: TabsTheme,
    dock: DockTheme,
    expander: ExpanderTheme,
    focus_ring: FocusRingTheme,
    text: TextStyle,
    window_bg: RgbaF32,
    material_fallback: RgbaF32,
    transition: AnimationSpec,
    // Left out of a file when absent, as `Theme` writes them.
    #[serde(default)]
    panel_chrome: Option<Chrome>,
    #[serde(default)]
    panel_clip: ClipMode,
}

impl<'de> ::serde::Deserialize<'de> for Theme {
    fn deserialize<D: ::serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let theme = UncheckedTheme::deserialize(deserializer)?;
        if !theme.faces_valid(1.0) {
            return Err(D::Error::custom(FACES_ERROR));
        }
        Ok(theme)
    }
}

#[cfg(test)]
mod tests;
