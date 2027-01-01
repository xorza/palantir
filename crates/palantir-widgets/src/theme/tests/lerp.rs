//! A theme's lerp: what blends, what switches halfway, and the text axes one end leaves to the
//! ambient style.

use std::time::Duration;

use glam::Vec2;

use crate::theme::Theme;
use crate::theme::tests::blend;
use crate::theme::tests::scaled;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::tabs::tabs_theme::CloseShown;
use palantir_core::widget::domain::is_font_length;
use palantir_core::widget::{Lerp, ThemePart as _, ThemeSlot, ThemeSlots as _};
use palantir_core::{
    AnimationSpec, Brush, Chrome, ClipMode, ColorScheme, Corners, FontFamily, FontSlant,
    FontWeight, RgbaF32, ShadowKind, Size, Spacing, TextStyle,
};

const RED: RgbaF32 = RgbaF32::new(1.0, 0.0, 0.0, 1.0);

/// Every text slot resolved over its theme's ambient style, in walk order.
fn resolved_text(theme: &Theme) -> Vec<TextStyle> {
    let ambient = theme.base.text;
    let mut styles = vec![ambient];
    theme.widgets.each_slot(&mut |slot| match slot {
        ThemeSlot::Style(style) => styles.push(*style),
        ThemeSlot::Overrides(o) => styles.push(o.apply(&ambient)),
        ThemeSlot::Size(size) => styles.push(ambient.with_font_size(size)),
        ThemeSlot::Press(_) | ThemeSlot::Material(_) => {}
    });
    styles
}

/// The stock themes come back exactly at either end, the light one's every color included. Each
/// step between makes valid faces, also at twice the text size.
#[test]
fn a_lerp_ends_on_either_theme() {
    let (dark, light) = (
        Theme::stock(ColorScheme::Dark),
        Theme::stock(ColorScheme::Light),
    );
    assert_eq!(blend(&dark, &light, 0.0), dark);
    assert_eq!(blend(&dark, &light, 1.0), light);
    assert_ne!(blend(&dark, &light, 0.5), dark);

    for factor in [1.0, 0.5, 2.0] {
        let scaled = scaled(&light, factor);
        for t in [0.25, 0.5, 0.75] {
            let step = blend(&dark, &scaled, t);
            for face in resolved_text(&step) {
                assert!(is_font_length(face.font_size), "{factor}× at {t}: {face:?}");
                assert!(
                    is_font_length(face.line_height()),
                    "{factor}× at {t}: {face:?}"
                );
            }
        }
    }
}

/// Numbers, spacings, radii, arrays, sizes and colors blend; a field the ends share stays
/// exactly itself.
#[test]
fn the_midpoint_of_a_built_pair_blends_every_value() {
    let mut a = Theme::stock(ColorScheme::Dark);
    let mut b = a.clone();
    a.base.focus_ring.width = 1.0;
    b.base.focus_ring.width = 3.0;
    a.widgets.button.defaults.padding = Spacing::all(4.0);
    b.widgets.button.defaults.padding = Spacing::xy(8.0, 12.0);
    a.widgets.checkbox.check_points = [Vec2::ZERO, Vec2::new(2.0, 2.0), Vec2::new(4.0, 0.0)];
    b.widgets.checkbox.check_points = [
        Vec2::new(2.0, 0.0),
        Vec2::new(2.0, 6.0),
        Vec2::new(8.0, 4.0),
    ];
    a.base.text.font_size = 14.0;
    b.base.text.font_size = 18.0;
    a.base.text.line_height_factor = 1.0;
    b.base.text.line_height_factor = 2.0;
    a.widgets.menu.panel.corners = Corners::all(4.0);
    b.widgets.menu.panel.corners = Corners::all(8.0);
    a.widgets.tooltip.max_size = Size::new(280.0, f32::INFINITY);
    b.widgets.tooltip.max_size = Size::new(320.0, 200.0);
    b.base.window_bg = RED;

    let mid = blend(&a, &b, 0.5);
    // 1 + 2·½ = 2.
    assert_eq!(mid.base.focus_ring.width, 2.0);
    // (4, 4, 4, 4) + ((8, 12, 8, 12) − (4, 4, 4, 4))·½.
    assert_eq!(mid.widgets.button.defaults.padding, Spacing::xy(6.0, 8.0));
    assert_eq!(
        mid.widgets.checkbox.check_points,
        [
            Vec2::new(1.0, 0.0),
            Vec2::new(2.0, 4.0),
            Vec2::new(6.0, 2.0)
        ]
    );
    // 14 + 4·½ = 16; 1 + 1·½ = 1.5.
    assert_eq!(mid.base.text.font_size, 16.0);
    assert_eq!(mid.base.text.line_height_factor, 1.5);
    assert_eq!(mid.widgets.menu.panel.corners, Corners::all(6.0));
    // 280 + 40·½ = 300; the unbounded height switches to `b`'s at ½.
    assert_eq!(mid.widgets.tooltip.max_size, Size::new(300.0, 200.0));
    assert_eq!(
        mid.base.window_bg,
        RgbaF32::lerp(&a.base.window_bg, &RED, 0.5),
    );
    assert_ne!(mid.base.window_bg, a.base.window_bg);
    assert_eq!(mid.widgets.slider, a.widgets.slider);
    assert_eq!(mid.widgets.tabs, a.widgets.tabs);
}

/// A value with no blend shows `a`'s below `t = 0.5` and `b`'s from it, an infinite width among them:
/// `∞ + (200 − ∞)·t` is no number.
#[test]
fn values_with_no_blend_switch_halfway() {
    let mut a = Theme::stock(ColorScheme::Dark);
    let mut b = a.clone();
    a.widgets.panel_clip = ClipMode::None;
    b.widgets.panel_clip = ClipMode::Rect;
    a.widgets.tabs.close_shown = CloseShown::Always;
    b.widgets.tabs.close_shown = CloseShown::SelectedOrHovered;
    a.widgets.tabs.max_width = f32::INFINITY;
    b.widgets.tabs.max_width = 200.0;
    a.widgets.spinner.period = Duration::from_secs(1);
    b.widgets.spinner.period = Duration::from_secs(2);
    a.widgets.tooltip.delay = Duration::from_millis(500);
    b.widgets.tooltip.delay = Duration::from_millis(900);
    a.widgets.button.defaults.transition = AnimationSpec::FAST;
    b.widgets.button.defaults.transition = AnimationSpec::SNAP;
    b.base.text.family = FontFamily::MONO;
    b.base.text.weight = FontWeight::BOLD;
    b.base.text.slant = FontSlant::Italic;
    b.widgets.button.unselected.normal.chrome.paint.shadow.kind =
        match a.widgets.button.unselected.normal.chrome.paint.shadow.kind {
            ShadowKind::Drop => ShadowKind::Inset,
            ShadowKind::Inset => ShadowKind::Drop,
        };

    for (t, want) in [(0.25, &a), (0.49, &a), (0.5, &b), (0.75, &b)] {
        let mix = blend(&a, &b, t);
        assert_eq!(mix.widgets.panel_clip, want.widgets.panel_clip, "{t}");
        assert_eq!(
            mix.widgets.tabs.close_shown, want.widgets.tabs.close_shown,
            "{t}"
        );
        assert_eq!(
            mix.widgets.tabs.max_width, want.widgets.tabs.max_width,
            "{t}"
        );
        assert_eq!(
            mix.widgets.spinner.period, want.widgets.spinner.period,
            "{t}"
        );
        assert_eq!(mix.widgets.tooltip.delay, want.widgets.tooltip.delay, "{t}");
        assert_eq!(
            mix.widgets.button.defaults.transition, want.widgets.button.defaults.transition,
            "{t}"
        );
        assert_eq!(mix.base.text.family, want.base.text.family, "{t}");
        assert_eq!(mix.base.text.weight, want.base.text.weight, "{t}");
        assert_eq!(mix.base.text.slant, want.base.text.slant, "{t}");
        assert_eq!(
            mix.widgets
                .button
                .unselected
                .normal
                .chrome
                .paint
                .shadow
                .kind,
            want.widgets
                .button
                .unselected
                .normal
                .chrome
                .paint
                .shadow
                .kind,
            "{t}"
        );
    }
}

/// A panel chrome that appears fades in through `Chrome::NONE`: halfway its fill is at half
/// alpha.
#[test]
fn an_appearing_panel_chrome_is_half_there_halfway() {
    let mut a = Theme::stock(ColorScheme::Dark);
    a.widgets.panel_chrome = None;
    let mut b = a.clone();
    b.widgets.panel_chrome = Some(Chrome::new(RED));
    let mid = blend(&a, &b, 0.5)
        .widgets
        .panel_chrome
        .expect("a blend, not an absence");
    assert_eq!(
        mid.paint.fill,
        RgbaF32::lerp(&RgbaF32::TRANSPARENT, &RED, 0.5).into()
    );
    let Brush::Solid(fill) = mid.paint.fill else {
        panic!("a solid fill blends to a solid fill");
    };
    assert_eq!(fill.a, 0.5);
}

/// A blend in place is the blend, bit for bit, at every phase. The buffer starts as a third theme,
/// so nothing it held stays.
#[test]
fn a_blend_in_place_is_the_blend() {
    let a = WidgetsTheme::stock(ColorScheme::Dark);
    let b = scaled(&Theme::stock(ColorScheme::Light), 1.25).widgets;
    let third = scaled(&Theme::stock(ColorScheme::Light), 0.5).widgets;
    let exact = |theme: &WidgetsTheme| ron::to_string(theme).unwrap();
    for t in [0.0, 0.1, 0.37, 0.49, 0.5, 0.9, 1.0] {
        let mut out = third.clone();
        WidgetsTheme::lerp_into(&a, &b, t, &mut out);
        assert_eq!(exact(&out), exact(&WidgetsTheme::lerp(&a, &b, t)), "{t}");
    }
}
