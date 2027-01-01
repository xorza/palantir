use crate::tests_kit::harness_kit;
use crate::tests_kit::size_trio::SizeTrio;
use crate::theme::Theme;
use palantir_host::Harness;

use crate::widgets::panel::Panel;
use crate::widgets::separator::Separator;
use crate::widgets::separator::separator_theme::SeparatorTheme;
use glam::UVec2;
use palantir_core::{
    ColorScheme, Configure, HAlign, Rect, Size, Sizing, Spacing, VAlign, WidgetId,
};

/// `Separator` takes a per-instance `.style(&SeparatorTheme)` so `MenuSeparator` can hand its slot
/// down whole. `margin` fills in where the builder is silent and loses where it isn't: the menu
/// slot holds the rule off the rows, the in-flow slot is zero, `.margin(...)` beats both.
#[test]
fn instance_style_beats_the_global_slot_and_explicit_margin_beats_both() {
    let styled = SeparatorTheme {
        thickness: 3.0,
        margin: Spacing::xy(0.0, 5.0),
        ..Theme::stock(ColorScheme::Dark).widgets.separator
    };
    // Loudly different global slot; a styled rule must not reach it.
    let mut theme = harness_kit::theme();
    theme.widgets.separator.thickness = 11.0;
    theme.widgets.separator.margin = Spacing::all(9.0);
    let mut h: Harness = harness_kit::themed(UVec2::new(400, 300), theme);

    let [inherited, explicit, global, thick] =
        ["inherited", "explicit", "global", "thick"].map(WidgetId::from_hash);
    h.frame(|ui| {
        let col = Panel::vstack().auto_id().size(Sizing::FILL);
        col.show(ui, |ui| {
            let rule = |id| Separator::horizontal().id(id);
            rule(inherited).style(&styled).show(ui);
            rule(explicit).style(&styled).margin(Spacing::ZERO).show(ui);
            rule(global).show(ui);
            rule(thick).style(&styled).height(7.0).show(ui);
        });
    });

    for (id, want, why) in [
        (
            inherited,
            Rect::new(0.0, 5.0, 400.0, 3.0),
            "the styled bundle's margin fills in, and its thickness wins over the global 11",
        ),
        (
            explicit,
            Rect::new(0.0, 5.0 + 3.0 + 5.0, 400.0, 3.0),
            "an explicit margin beats the styled bundle",
        ),
        (
            global,
            Rect::new(9.0, 16.0 + 9.0, 400.0 - 2.0 * 9.0, 11.0),
            "an unstyled rule still reads the global slot",
        ),
        (
            thick,
            Rect::new(0.0, 36.0 + 9.0 + 5.0, 400.0, 7.0),
            "an explicit cross size beats the styled bundle's 3, and the Hug long axis still \
             stretches",
        ),
    ] {
        assert_eq!(h.layout_rect(id), Some(want), "{why}");
    }
}

/// An explicit `.size(...)` replaces the default size, and the stretch stays while the long axis
/// is `Hug`: a fixed rule is 50 × 3, an all-`Hug` one stretches to 400 at height 0, and an
/// untouched one stretches across the 400-wide FILL column at thickness 1.
#[test]
fn explicit_size_overrides_stretch_default() {
    let trio = SizeTrio::of((Sizing::fixed(50.0), Sizing::fixed(3.0)), |ui, id, size| {
        let mut rule = Separator::horizontal().id(id);
        if let Some(size) = size {
            rule = rule.size(size);
        }
        rule.show(ui);
    });
    assert_eq!(
        trio,
        SizeTrio {
            sized: Size::new(50.0, 3.0),
            hug: Size::new(400.0, 0.0),
            default: Size::new(400.0, 1.0),
        }
    );
}

/// The `Hug + Stretch` default is per-axis. In a 400x300 `ZStack` the untouched rule stretches to
/// 400 at thickness 1. `HAlign::Center` keeps width at `Hug`'s 0, centered at `(400 - 0) / 2`.
/// `VAlign::Bottom` leaves the horizontal axis `Auto`, still stretched, and pins the top at
/// `300 - 1`.
#[test]
fn a_callers_alignment_survives_the_stretch_default_axis_by_axis() {
    let mut h = harness_kit::mono(UVec2::new(400, 300));
    let [default, centered, bottom] = ["default", "centered", "bottom"].map(WidgetId::from_hash);
    h.frame(|ui| {
        let layers = Panel::zstack().auto_id().size(Sizing::FILL);
        layers.show(ui, |ui| {
            let rule = |id| Separator::horizontal().id(id);
            rule(default).show(ui);
            rule(centered).align(HAlign::Center).show(ui);
            rule(bottom).align(VAlign::Bottom).show(ui);
        });
    });
    for (id, want, why) in [
        (
            default,
            Rect::new(0.0, 0.0, 400.0, 1.0),
            "untouched rule stretches",
        ),
        (
            centered,
            Rect::new(200.0, 0.0, 0.0, 1.0),
            "an explicit horizontal alignment beats the stretch default",
        ),
        (
            bottom,
            Rect::new(0.0, 299.0, 400.0, 1.0),
            "a vertical alignment leaves the horizontal stretch in place",
        ),
    ] {
        assert_eq!(h.layout_rect(id), Some(want), "{why}");
    }
}
