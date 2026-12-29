use std::fmt::Write as _;

use crate::internals::panic_probe;
use crate::primitives::brush::Brush;
use crate::primitives::brush::gradient::Gradient;
use crate::primitives::color::RgbaF32;
use crate::primitives::effect::backdrop_fallback::BackdropFallback;
use crate::primitives::effect::lens::Lens;
use crate::primitives::math::domain;
use crate::primitives::paint::border::Border;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::error::PaintError;
use crate::primitives::paint::material::Material;
use crate::primitives::paint::material::ink_bound::fallback_alpha;
use crate::theme::Theme;
use crate::theme::button::ButtonTheme;
use crate::theme::color_picker::ColorPickerTheme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::drag_value::DragValueTheme;
use crate::theme::float_material::FloatMaterial;
use crate::theme::focus_ring::FocusRingTheme;
use crate::theme::menu::MenuTheme;
use crate::theme::metrics::Metrics;
use crate::theme::modal::ModalTheme;
use crate::theme::palette::Palette;
use crate::theme::popup::PopupTheme;
use crate::theme::text_edit::TextEditTheme;
use crate::theme::text_style::TextStyle;
use crate::theme::tooltip::TooltipTheme;

/// WCAG 1.4.3: text against what it sits on
/// (<https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum>).
const TEXT: f32 = 4.5;
/// WCAG 1.4.11: a focus ring or a state mark against what it sits on
/// (<https://www.w3.org/WAI/WCAG22/Understanding/non-text-contrast>).
const GRAPHIC: f32 = 3.0;
/// Two surfaces a recipe stacks, so one reads apart from the other: the step Ayu Graphite holds
/// between its rungs.
const RUNG: f32 = 1.10;

/// One pair a recipe paints: `ink` over `ground` must clear `floor`.
#[derive(Debug)]
struct Pair {
    what: String,
    ink: RgbaF32,
    ground: RgbaF32,
    floor: f32,
}

impl Pair {
    fn new(what: impl Into<String>, ink: RgbaF32, ground: RgbaF32, floor: f32) -> Self {
        Self {
            what: what.into(),
            ink,
            ground,
            floor,
        }
    }

    fn misses(&self) -> bool {
        self.ink.contrast_ratio(self.ground) < self.floor
    }
}

fn solid(chrome: &Chrome) -> RgbaF32 {
    chrome.paint.fill.as_solid().expect("a solid fill")
}

/// Where a look's text lies.
#[derive(Clone, Copy, Debug)]
enum TextOn {
    /// On the look's own fill over this ground.
    Fill(RgbaF32),
    /// Beside the look's box, on this ground.
    Beside(RgbaF32),
}

/// The text a theme of `p` paints, each live state of each look on the ground it shows over and
/// each other text slot on its own, read from the theme so a recipe cannot part from the list. A
/// new slot of [`Theme`] fails to compile until it is placed here. The floats are opaque, as
/// their materials hold their ink by a bound of their own.
fn text_pairs(p: &Palette) -> Vec<Pair> {
    let opaque = Metrics {
        float_material: None,
        ..Metrics::DEFAULT
    };
    let theme = Theme::from_parts(p, &opaque);
    let Theme {
        button,
        checkbox,
        radio,
        segmented,
        switch,
        text_edit,
        drag_value,
        menu,
        menu_bar,
        modal,
        popup,
        color_picker,
        tooltip,
        tabs,
        dock,
        expander,
        text,
        window_bg,
        // No text of their own.
        scrollbar: _,
        combo_box: _,
        progress_bar: _,
        separator: _,
        slider: _,
        spinner: _,
        splitter: _,
        focus_ring: _,
        material_fallback: _,
        transition: _,
        panel_chrome: _,
        panel_clip: _,
    } = &theme;
    let page = *window_bg;
    let accent_button = ButtonTheme::accent(p, &opaque);
    let subtle_button = ButtonTheme::subtle(p, &opaque);
    let [menu_panel, popup_panel, picker_panel, modal_panel] = [
        &menu.panel,
        &popup.panel,
        &color_picker.popup.panel,
        &modal.panel,
    ]
    .map(solid);
    let tab_strip = solid(&tabs.strip);
    let track = solid(&segmented.track);
    let mut pairs = Vec::new();
    for (what, looks, on) in [
        ("button", &button.unselected, TextOn::Fill(page)),
        ("button, selected", &button.selected, TextOn::Fill(page)),
        (
            "accent button",
            &accent_button.unselected,
            TextOn::Fill(page),
        ),
        (
            "subtle button",
            &subtle_button.unselected,
            TextOn::Fill(page),
        ),
        ("checkbox", &checkbox.toggle.unchecked, TextOn::Beside(page)),
        (
            "checkbox, checked",
            &checkbox.toggle.checked,
            TextOn::Beside(page),
        ),
        ("radio", &radio.toggle.unchecked, TextOn::Beside(page)),
        (
            "radio, checked",
            &radio.toggle.checked,
            TextOn::Beside(page),
        ),
        ("switch", &switch.toggle.unchecked, TextOn::Beside(page)),
        ("switch, on", &switch.toggle.checked, TextOn::Beside(page)),
        (
            "segment",
            &segmented.segment.unselected,
            TextOn::Fill(track),
        ),
        (
            "segment, checked",
            &segmented.segment.selected,
            TextOn::Fill(solid(&segmented.pill).over(track)),
        ),
        ("text edit", &text_edit.looks, TextOn::Fill(page)),
        ("drag value", &drag_value.looks, TextOn::Fill(page)),
        ("menu row", &menu.item.unselected, TextOn::Fill(menu_panel)),
        (
            "menu row, picked",
            &menu.item.selected,
            TextOn::Fill(menu_panel),
        ),
        (
            "menu bar title",
            &menu_bar.title.unselected,
            TextOn::Fill(solid(&menu_bar.bar)),
        ),
        (
            "menu bar title, open",
            &menu_bar.title.selected,
            TextOn::Fill(solid(&menu_bar.bar)),
        ),
        ("tab", &tabs.unselected, TextOn::Fill(tab_strip)),
        ("tab, selected", &tabs.selected, TextOn::Fill(tab_strip)),
        ("expander", &expander.looks, TextOn::Fill(page)),
        (
            "picker value",
            &color_picker.value.looks,
            TextOn::Fill(picker_panel),
        ),
        (
            "picker hex",
            &color_picker.hex.looks,
            TextOn::Fill(picker_panel),
        ),
    ] {
        for (state, look) in [
            ("normal", &looks.normal),
            ("hovered", &looks.hovered),
            ("active", &looks.active),
        ] {
            let ground = match on {
                TextOn::Fill(under) => solid(&look.chrome).over(under),
                TextOn::Beside(ground) => ground,
            };
            let ink = look.text.apply(text).color;
            pairs.push(Pair::new(format!("{what} {state}"), ink, ground, TEXT));
        }
    }
    pairs.extend(
        [
            ("text on the window", text.color, page),
            (
                "text edit placeholder",
                text_edit.placeholder,
                solid(&text_edit.looks.normal.chrome),
            ),
            ("menu shortcut", menu.item.shortcut_ink(text), menu_panel),
            ("text on a popup", text.color, popup_panel),
            ("text on a modal", text.color, modal_panel),
            (
                "picker label",
                color_picker.label.apply(text).color,
                picker_panel,
            ),
            (
                "tooltip",
                tooltip.text.apply(text).color,
                solid(&tooltip.panel),
            ),
            (
                "tab ghost",
                dock.ghost.text.apply(text).color,
                solid(&dock.ghost.chrome),
            ),
        ]
        .map(|(what, ink, ground)| Pair::new(what, ink, ground, TEXT)),
    );
    pairs
}

/// The pairs that are no text slot's: the washes under text, the marks, the ring and the rungs.
fn drawn_pairs(p: &Palette) -> Vec<Pair> {
    let selection = TextEditTheme::from_parts(p, &Metrics::DEFAULT).selection;
    let drag_value = DragValueTheme::from_parts(p, &Metrics::DEFAULT);
    let range_fill = drag_value.range_fill;
    let ring = FocusRingTheme::from_parts(p, &Metrics::DEFAULT);
    let mut pairs = vec![
        Pair::new(
            "text on the selection wash",
            p.text,
            selection.over(p.element_mid),
            TEXT,
        ),
        Pair::new(
            "text on the selection wash of a drag value",
            p.text,
            drag_value
                .selection
                .over(solid(&drag_value.editor().looks.active.chrome)),
            TEXT,
        ),
        Pair::new(
            "text on the range fill",
            p.text,
            range_fill.over(p.element_mid),
            TEXT,
        ),
        Pair::new(
            "text on the hovered range fill",
            p.text,
            range_fill.over(p.element_strong),
            TEXT,
        ),
        // A check mark, a radio's dot, an on switch's knob.
        Pair::new("on_accent on accent", p.on_accent, p.accent, TEXT),
        // The segment pill on its track.
        Pair::new("accent on element_mid", p.accent, p.element_mid, GRAPHIC),
        Pair::new("window_bg to surround", p.window_bg, p.surround, RUNG),
        Pair::new("surround to element_mid", p.surround, p.element_mid, RUNG),
        Pair::new(
            "element_mid to element_strong",
            p.element_mid,
            p.element_strong,
            RUNG,
        ),
    ];
    for (what, ground) in [
        ("window_bg", p.window_bg),
        ("surround", p.surround),
        ("element_mid", p.element_mid),
    ] {
        let what = format!("border_focused on {what}");
        pairs.push(Pair::new(what, p.border_focused, ground, GRAPHIC));
    }
    // The band that shows better on each ground a ring lies over.
    for (what, ground) in [
        ("window_bg", p.window_bg),
        ("surround", p.surround),
        ("element_mid", p.element_mid),
        ("accent", p.accent),
    ] {
        let bands = [ring.color, ring.inner.color];
        let ink = bands
            .into_iter()
            .max_by(|a, b| {
                a.contrast_ratio(ground)
                    .total_cmp(&b.contrast_ratio(ground))
            })
            .expect("two bands");
        pairs.push(Pair::new(
            format!("focus ring on {what}"),
            ink,
            ground,
            GRAPHIC,
        ));
    }
    pairs
}

fn pairs(p: &Palette) -> Vec<Pair> {
    let mut pairs = text_pairs(p);
    pairs.extend(drawn_pairs(p));
    pairs
}

/// Each built-in palette clears every floor; a failure names each pair and its ratio.
#[test]
fn every_built_in_palette_clears_its_contrast_floors() {
    let mut misses = String::new();
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        for pair in pairs(Palette::stock(scheme)) {
            if pair.misses() {
                writeln!(
                    misses,
                    "{scheme:?}: {} is {:.3}:1, under {}:1",
                    pair.what,
                    pair.ink.contrast_ratio(pair.ground),
                    pair.floor
                )
                .unwrap();
            }
        }
    }
    assert!(misses.is_empty(), "{misses}");
}

/// The test reads what it claims: a palette with muted ink equal to its field fill fails on
/// exactly the slots that rest in muted ink, and on nothing else.
#[test]
fn a_palette_under_a_floor_fails_on_that_pair() {
    let palette = Palette {
        text_muted: Palette::DARK.element_mid,
        ..Palette::DARK
    };
    let failed: Vec<String> = pairs(&palette)
        .into_iter()
        .filter(Pair::misses)
        .map(|pair| pair.what)
        .collect();
    assert_eq!(
        failed,
        [
            "segment normal",
            "menu bar title normal",
            "tab normal",
            "text edit placeholder",
            "menu shortcut",
            "picker label",
        ]
    );
}

/// The two built-in palettes are what `stock` hands out, and they differ.
#[test]
fn stock_picks_each_built_in_palette() {
    assert_eq!(*Palette::stock(ColorScheme::Dark), Palette::DARK);
    assert_eq!(*Palette::stock(ColorScheme::Light), Palette::LIGHT);
    assert_ne!(Palette::DARK, Palette::LIGHT);
}

/// `Theme::stock` assembles each scheme's palette, the dark one from `Palette::DARK`.
#[test]
fn stock_themes_wear_their_scheme_palette() {
    let light = Theme::stock(ColorScheme::Light);
    assert_eq!(light.window_bg, Palette::LIGHT.window_bg);
    assert_eq!(light.switch.toggle.indicator, Palette::LIGHT.on_accent);
    assert_eq!(
        light.tooltip.panel.paint.shadow,
        Palette::LIGHT.float_shadow(&Metrics::DEFAULT)
    );
    let dark = Theme::stock(ColorScheme::Dark);
    assert_eq!(dark.window_bg, Palette::DARK.window_bg);
    assert_ne!(light, dark);
}

/// The stock text is the text `Theme::stock(scheme)` holds, and the stock floats wear the
/// stock material, in either scheme.
#[test]
fn the_stock_text_and_floats_are_the_stock_themes() {
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let t = Theme::stock(scheme);
        assert_eq!(TextStyle::stock(scheme), t.text, "{scheme:?}");
        // The stock floats wear the frost, none left opaque by an ink it cannot hold, over a
        // fallback of their own panel at the alpha that holds the ink they paint.
        for (float, panel, material) in [
            ("menu", &t.menu.panel, &t.menu.material),
            ("popup", &t.popup.panel, &t.popup.material),
            (
                "picker popup",
                &t.color_picker.popup.panel,
                &t.color_picker.popup.material,
            ),
            ("tooltip", &t.tooltip.panel, &t.tooltip.material),
            ("modal", &t.modal.panel, &t.modal.panel_material),
        ] {
            let material = material.as_ref().expect(float);
            assert_eq!(material.backdrop_blur, 20.0, "{float} {scheme:?}");
            let fill = panel.paint.fill.as_solid().expect(float);
            assert_eq!(fill.a, 184.0 / 255.0, "{float} {scheme:?}");
            let BackdropFallback::Brush(Brush::Solid(fallback)) = material.fallback else {
                panic!("{float} {scheme:?}: a fallback of its panel");
            };
            assert_eq!(fallback.with_alpha(1.0), fill.with_alpha(1.0), "{float}");
            assert_eq!(
                fallback.a,
                (fallback.a * 255.0).round() / 255.0,
                "{float}: on the grid"
            );
        }
    }
    assert_ne!(
        TextStyle::stock(ColorScheme::Dark).color,
        TextStyle::stock(ColorScheme::Light).color
    );
}

/// A theme's float material dresses exactly the five floating surfaces: each keeps its fill's color
/// at the fill's alpha, over the material whose bound holds its weakest ink (muted on a menu, the
/// picker and a bare popup, full on a tooltip and the modal), a ceiling under the dark palette's
/// light inks and a floor under the light palette's dark ones; every other slot is as the metrics
/// with no material build it. The material keeps its look: glass dresses the floats in glass.
#[test]
fn the_float_material_dresses_each_floating_surface_and_nothing_else() {
    let glass = FloatMaterial {
        material: Material::glass(Lens::WINDOW_GLASS),
        fill_alpha: 0.6,
    };
    for (scheme, float) in [
        (ColorScheme::Dark, FROSTED),
        (ColorScheme::Light, FROSTED),
        (ColorScheme::Dark, glass),
    ] {
        let p = Palette::stock(scheme);
        let built = |float_material| {
            Theme::from_parts(
                p,
                &Metrics {
                    float_material,
                    ..Metrics::DEFAULT
                },
            )
        };
        let opaque = built(None);
        let mut dressed = built(Some(float.clone()));
        let panels = |theme: &Theme| {
            [
                theme.menu.panel.clone(),
                theme.color_picker.popup.panel.clone(),
                theme.popup.panel.clone(),
                theme.tooltip.panel.clone(),
                theme.modal.panel.clone(),
            ]
        };
        let materials = |theme: &Theme| {
            [
                theme.menu.material.clone(),
                theme.color_picker.popup.material.clone(),
                theme.popup.material.clone(),
                theme.tooltip.material.clone(),
                theme.modal.panel_material.clone(),
            ]
        };
        assert_eq!(materials(&opaque), [const { None }; 5], "{scheme:?}");
        let inks = [p.text_muted, p.text_muted, p.text_muted, p.text, p.text];
        for (((before, after), worn), ink) in panels(&opaque)
            .into_iter()
            .zip(panels(&dressed))
            .zip(materials(&dressed))
            .zip(inks)
        {
            let solid = before.paint.fill.as_solid().expect("a solid fill");
            let fill = solid.with_alpha(0.6);
            assert_eq!(after.paint.fill.as_solid(), Some(fill), "{scheme:?}");
            let alpha = fallback_alpha(ink, solid);
            let material = float
                .material
                .clone()
                .with_fallback(solid.with_alpha(alpha));
            let want = match scheme {
                ColorScheme::Dark => material.with_max_luminance_for(ink, fill),
                ColorScheme::Light => material.with_min_luminance_for(ink, fill),
            };
            assert_eq!(worn, Some(want), "{scheme:?}");
            assert_eq!(after.paint.border, before.paint.border);
            assert_eq!(after.paint.shadow, before.paint.shadow);
        }
        dressed.menu.panel = opaque.menu.panel.clone();
        dressed.menu.material = None;
        dressed.color_picker.popup = opaque.color_picker.popup.clone();
        dressed.popup = opaque.popup.clone();
        dressed.tooltip.panel = opaque.tooltip.panel.clone();
        dressed.tooltip.material = None;
        dressed.modal.panel = opaque.modal.panel.clone();
        dressed.modal.panel_material = None;
        assert_eq!(dressed, opaque, "{scheme:?}: nothing else moved");
    }
}

/// A surface an app dresses itself is refused where the recipes leave one opaque: a gradient fill,
/// which has no one color to fill by, and a fill the material would not show through.
#[test]
fn dress_refuses_a_gradient_and_an_opaque_fill() {
    let solid = Chrome::new(RgbaF32::BLACK);
    let gradient = Chrome::new(Gradient::horizontal([RgbaF32::BLACK, RgbaF32::WHITE]));
    for (panel, fill_alpha, rule) in [
        (gradient, 0.6, "has a solid fill"),
        (solid, 1.0, "a fraction under 1"),
    ] {
        let float = FloatMaterial {
            fill_alpha,
            ..FROSTED
        };
        panic_probe::assert_panics_with(rule, || {
            float.dress(&mut panel.clone(), &mut None, RgbaF32::WHITE);
        });
    }
}

/// The frosted material the tests dress floats in: σ 20 under a 0.6 fill.
const FROSTED: FloatMaterial = FloatMaterial {
    material: Material::frosted(20.0),
    fill_alpha: 0.6,
};

/// The selection wash takes the most of the accent that keeps the text at 4.5:1 over a field, up
/// to 61/255: the dark palette's lime takes 27 (the wash at 27 holds 4.557:1, at 28 4.485:1), the
/// blue `#44b5ff` all 61 (4.527:1; 62 would read 4.495:1). A drag value's washes hold it on the
/// hovered chip's fill too, which its focused editor wears: the selection and the range fill, up to
/// 89/255, take 20 of the lime (4.529:1 there), and all they may of the light palette's.
#[test]
fn an_accent_wash_takes_what_the_text_allows() {
    let blue = Palette {
        accent: RgbaF32::hex(0x44b5ff),
        ..Palette::DARK
    };
    let selection = |p: &Palette| TextEditTheme::from_parts(p, &Metrics::DEFAULT).selection;
    let range_fill = |p: &Palette| DragValueTheme::from_parts(p, &Metrics::DEFAULT).range_fill;
    let value_selection = |p: &Palette| DragValueTheme::from_parts(p, &Metrics::DEFAULT).selection;
    for (p, wash, share) in [
        (&Palette::DARK, selection(&Palette::DARK), 27),
        (&blue, selection(&blue), 61),
        (&Palette::LIGHT, selection(&Palette::LIGHT), 61),
        (&Palette::DARK, value_selection(&Palette::DARK), 20),
        (&Palette::LIGHT, value_selection(&Palette::LIGHT), 61),
        (&Palette::DARK, range_fill(&Palette::DARK), 20),
        (&Palette::LIGHT, range_fill(&Palette::LIGHT), 89),
    ] {
        assert_eq!(wash, p.accent.with_alpha8(share));
    }
    // Text on a ground of its own ink reads on no share of the accent.
    assert_eq!(
        Palette::DARK.accent_wash(&[Palette::DARK.element_mid, Palette::DARK.text], 89),
        Palette::DARK.accent.with_alpha8(0)
    );
}

/// The ring takes the palette's focus color, not its accent, and an inner hairline of the ink on
/// the accent.
#[test]
fn the_focus_ring_wears_the_focus_color() {
    let p = Palette {
        border_focused: RgbaF32::hex(0x2f6fd0),
        ..Palette::DARK
    };
    let ring = FocusRingTheme::from_parts(&p, &Metrics::DEFAULT);
    assert_eq!(
        (ring.color, ring.width, ring.inner),
        (p.border_focused, 2.0, Border::new(p.on_accent, 1.0))
    );
}

/// A float material whose fill alpha is no fraction is refused by the theme and by each float's
/// own recipe, not left out of the floats; an opaque fill is one, and wears no material.
#[test]
fn from_parts_refuses_a_malformed_float_material() {
    let p = &Palette::DARK;
    let with_alpha = |fill_alpha| Metrics {
        float_material: Some(FloatMaterial {
            fill_alpha,
            ..FROSTED
        }),
        ..Metrics::DEFAULT
    };
    for alpha in [1.5, -0.1, f32::NAN] {
        let m = &with_alpha(alpha);
        let recipes: [fn(&Palette, &Metrics); 6] = [
            |p, m| _ = Theme::from_parts(p, m),
            |p, m| _ = MenuTheme::from_parts(p, m),
            |p, m| _ = PopupTheme::from_parts(p, m),
            |p, m| _ = ColorPickerTheme::from_parts(p, m),
            |p, m| _ = TooltipTheme::from_parts(p, m),
            |p, m| _ = ModalTheme::from_parts(p, m),
        ];
        for recipe in recipes {
            panic_probe::assert_panics_with(domain::FRACTION_RULE, || recipe(p, m));
        }
    }
    let blurred = Metrics {
        float_material: Some(FloatMaterial {
            material: Material::frosted(-1.0),
            ..FROSTED
        }),
        ..Metrics::DEFAULT
    };
    panic_probe::assert_panics_with(&PaintError::BackdropBlur.to_string(), || {
        _ = Theme::from_parts(p, &blurred);
    });
    let opaque = Theme::from_parts(p, &with_alpha(1.0));
    let mut worn = 0;
    opaque.materials(|_| worn += 1);
    assert_eq!(worn, 0);
    let mut frosted = 0;
    Theme::from_parts(p, &with_alpha(0.6)).materials(|_| frosted += 1);
    assert_eq!(frosted, 5, "premise: each float wears one");
}
