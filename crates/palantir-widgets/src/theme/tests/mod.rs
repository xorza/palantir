mod floors;
mod lerp;
mod metrics;
mod serialization;
mod state_looks;
mod text_scale;
mod tooltip;

use ron::ser::PrettyConfig;
use serde::Serialize;

use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use crate::theme::Theme;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::button::button_theme::ButtonTheme;
use crate::widgets::checkbox::checkbox_theme::CheckboxTheme;
use crate::widgets::drag_value::drag_value_theme::DragValueTheme;
use crate::widgets::menu::menu_item_theme::MenuItemTheme;
use crate::widgets::menu::menu_theme::MenuTheme;
use crate::widgets::modal::modal_theme::ModalTheme;
use crate::widgets::progress_bar::progress_bar_theme::ProgressBarTheme;
use crate::widgets::radio_group::radio_theme::RadioTheme;
use crate::widgets::scroll::scrollbar_theme::ScrollbarTheme;
use crate::widgets::separator::separator_theme::SeparatorTheme;
use crate::widgets::slider::slider_theme::SliderTheme;
use crate::widgets::spinner::spinner_theme::SpinnerTheme;
use crate::widgets::splitter::splitter_theme::SplitterTheme;
use crate::widgets::switch::switch_theme::SwitchTheme;
use crate::widgets::text_edit::text_edit_theme::TextEditTheme;
use crate::widgets::toggle_row::toggle_theme::ToggleTheme;
use crate::widgets::tooltip::tooltip_theme::TooltipTheme;
use glam::UVec2;
use palantir_core::{AnimationSpec, Easing, ThemeSet};
use ron::ser;
use static_assertions::assert_not_impl_any;
use std::time::Duration;

assert_not_impl_any!(Theme: Copy);
assert_not_impl_any!(ButtonTheme: Copy);
assert_not_impl_any!(MenuTheme: Copy);
assert_not_impl_any!(MenuItemTheme: Copy);
assert_not_impl_any!(DragValueTheme: Copy);
assert_not_impl_any!(ModalTheme: Copy);
assert_not_impl_any!(ProgressBarTheme: Copy);
assert_not_impl_any!(ScrollbarTheme: Copy);
assert_not_impl_any!(SeparatorTheme: Copy);
assert_not_impl_any!(SliderTheme: Copy);
assert_not_impl_any!(SpinnerTheme: Copy);
assert_not_impl_any!(SplitterTheme: Copy);
assert_not_impl_any!(TextEditTheme: Copy);
assert_not_impl_any!(CheckboxTheme: Copy);
assert_not_impl_any!(RadioTheme: Copy);
assert_not_impl_any!(SwitchTheme: Copy);
assert_not_impl_any!(ToggleTheme: Copy);
assert_not_impl_any!(TooltipTheme: Copy);

/// A theme as RON text.
fn pretty<T: Serialize>(value: &T) -> String {
    ser::to_string_pretty(value, PrettyConfig::default()).expect("serialize")
}

/// `theme` as a set shows it once `edit` ran on the set.
fn as_a_set(theme: &Theme, edit: impl FnOnce(&mut ThemeSet)) -> Theme {
    let mut set = ThemeSet::from(theme.clone());
    edit(&mut set);
    read_back(&set)
}

/// The theme `set` was made of.
fn read_back(set: &ThemeSet) -> Theme {
    let widgets = set.part::<WidgetsTheme>().expect("made of a theme");
    Theme {
        base: set.base().clone(),
        widgets: WidgetsTheme::clone(&widgets),
    }
}

/// `theme` with its text scaled by `factor`.
fn scaled(theme: &Theme, factor: f32) -> Theme {
    as_a_set(theme, |set| set.scale_text(factor))
}

/// The blend of `from` and `to` a window shows at `t` of its way. It runs under a linear transition
/// in place of theirs, which must be one, as a blend of two is not seen here.
#[track_caller]
fn blend(from: &Theme, to: &Theme, t: f32) -> Theme {
    // Within the 0.1 s an animation moves in one frame, and a power of two, so `t` comes back exact.
    const LENGTH: Duration = Duration::from_micros(62_500);
    let transition = from.base.transition;
    assert_eq!(to.base.transition, transition);
    let under = |theme: &Theme| {
        let mut theme = theme.clone();
        theme.base.transition = AnimationSpec::duration(LENGTH, Easing::Linear);
        theme
    };
    let mut h = harness_kit::dressed(harness_kit::mono(UVec2::splat(10)), under(from));
    let show = |ui: &mut Ui| ui.theme_part::<WidgetsTheme>();
    // A window snaps to a theme that changes before its second frame is done.
    h.prime(2, |ui| _ = show(ui));
    let mut h = harness_kit::dressed(h, under(to));
    h.record_value(show);
    h.advance(LENGTH.mul_f32(t));
    let widgets = WidgetsTheme::clone(&h.record_value(show));
    let mut base = h.window().theme().clone();
    base.transition = transition;
    Theme { base, widgets }
}
