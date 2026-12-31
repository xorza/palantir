//! [`WidgetsTheme`]: the look of every stock widget.

use crate::widgets::button::button_theme::ButtonTheme;
use crate::widgets::checkbox::checkbox_theme::CheckboxTheme;
use crate::widgets::color_picker::color_picker_theme::ColorPickerTheme;
use crate::widgets::combo_box::combo_box_theme::ComboBoxTheme;
use crate::widgets::dock::dock_theme::DockTheme;
use crate::widgets::drag_value::drag_value_theme::DragValueTheme;
use crate::widgets::expander::expander_theme::ExpanderTheme;
use crate::widgets::menu::menu_theme::MenuTheme;
use crate::widgets::menu_bar::menu_bar_theme::MenuBarTheme;
use crate::widgets::modal::modal_theme::ModalTheme;
use crate::widgets::popup::popup_theme::PopupTheme;
use crate::widgets::progress_bar::progress_bar_theme::ProgressBarTheme;
use crate::widgets::radio_group::radio_theme::RadioTheme;
use crate::widgets::radio_group::segmented_theme::SegmentedTheme;
use crate::widgets::scroll::scrollbar_theme::ScrollbarTheme;
use crate::widgets::separator::separator_theme::SeparatorTheme;
use crate::widgets::slider::slider_theme::SliderTheme;
use crate::widgets::spinner::spinner_theme::SpinnerTheme;
use crate::widgets::splitter::splitter_theme::SplitterTheme;
use crate::widgets::switch::switch_theme::SwitchTheme;
use crate::widgets::tabs::tabs_theme::TabsTheme;
use crate::widgets::text_edit::text_edit_theme::TextEditTheme;
use crate::widgets::tooltip::tooltip_theme::TooltipTheme;
use palantir_core::widget::ThemePart;
use palantir_core::{Chrome, ClipMode, ColorScheme, Metrics, Palette};

/// The look of every stock widget, the [`ThemePart`] they read.
///
/// # Overriding a widget's look
///
/// Every themed widget takes `.style(&XTheme)`, which replaces its whole bundle for that call. To
/// move one axis, build from the theme:
/// `SpinnerTheme { color: red, ..ui.theme_part::<WidgetsTheme>().spinner.clone() }`.
///
/// Some widgets expose one-axis hatches (e.g. `Separator::color`,
/// `Text::bold`): an `Option<T>` merged over the resolved bundle at `show()`,
/// for per-call properties of one occurrence.
///
/// # Disabled state
///
/// The framework does not auto-dim disabled subtrees; widgets read the disabled flag themselves.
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
pub struct WidgetsTheme {
    /// What every `Button` wears; `ComboBox` and `DragValue` derive
    /// from it.
    pub button: ButtonTheme,
    /// The box and tick of every `Checkbox`.
    pub checkbox: CheckboxTheme,
    /// The pips of a `RadioGroup`.
    pub radio: RadioTheme,
    /// The track and segments of a `RadioGroup` in
    /// `RadioLook::Segment`.
    pub segmented: SegmentedTheme,
    /// The track and knob of every `Switch`.
    pub switch: SwitchTheme,
    /// Track, thumb and gutter of every `Scroll`.
    pub scrollbar: ScrollbarTheme,
    /// What every `TextEdit` wears; a stock [`Self::drag_value`] takes its caret,
    /// selection and placeholder.
    pub text_edit: TextEditTheme,
    /// `DragValue`'s chip, and the editor it becomes ([`DragValueTheme::editor`]).
    pub drag_value: DragValueTheme,
    /// Panel and rows of every `Menu`, which every widget that drops a menu shows.
    pub menu: MenuTheme,
    /// The titles of every `MenuBar`; its menus wear [`Self::menu`].
    pub menu_bar: MenuBarTheme,
    /// `ComboBox` geometry; colors come from [`Self::button`] and [`Self::menu`].
    pub combo_box: ComboBoxTheme,
    /// Panel and backdrop of every `Modal`.
    pub modal: ModalTheme,
    /// Panel and padding of a `Popup` no wrapper dresses.
    pub popup: PopupTheme,
    /// What the color picker and its parts wear.
    pub color_picker: ColorPickerTheme,
    /// Bubble and delay of every `Tooltip`.
    pub tooltip: TooltipTheme,
    /// Track and fill of every `ProgressBar`.
    pub progress_bar: ProgressBarTheme,
    /// Rule and margin of every `Separator`.
    pub separator: SeparatorTheme,
    /// Track, fill and knob of every `Slider`.
    pub slider: SliderTheme,
    /// Arc and period of every `Spinner`.
    pub spinner: SpinnerTheme,
    /// Grab band and rule of every `Splitter`.
    pub splitter: SplitterTheme,
    /// What every `TabStrip`, `TabbedView` and `DockView` pane wears.
    pub tabs: TabsTheme,
    /// `DockView`'s drop preview and trailing chip; dividers read [`Self::splitter`],
    /// panes [`Self::tabs`].
    pub dock: DockTheme,
    /// `Expander` header and body inset.
    pub expander: ExpanderTheme,
    /// Default chrome for in-tree containers (`Panel`, `Grid`) without chrome of their own. `None`
    /// leaves them unpainted; a popup reads [`Self::popup`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_chrome: Option<Chrome>,
    /// Default clip mode for containers that set none; the rounded mask uses
    /// [`Self::panel_chrome`]'s `radius`.
    #[serde(default, skip_serializing_if = "is_clip_none")]
    #[animate(snap)]
    pub panel_clip: ClipMode,
}

#[inline]
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's `skip_serializing_if` passes the field by reference"
)]
const fn is_clip_none(c: &ClipMode) -> bool {
    matches!(c, ClipMode::None)
}

impl WidgetsTheme {
    /// Assemble every widget's look from a [`Palette`]'s colors and a [`Metrics`]' steps.
    ///
    /// # Panics
    ///
    /// When `m`'s float material does not hold its kinds or its fill alpha is no fraction.
    #[track_caller]
    pub fn from_parts(p: &Palette, m: &Metrics) -> Self {
        Self {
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
            panel_chrome: None,
            panel_clip: ClipMode::None,
        }
    }
}

impl ThemePart for WidgetsTheme {
    /// The built-in look of `scheme`: its built-in palette over [`Metrics::DEFAULT`].
    fn stock(scheme: ColorScheme) -> Self {
        Self::from_parts(Palette::stock(scheme), &Metrics::DEFAULT)
    }
}
