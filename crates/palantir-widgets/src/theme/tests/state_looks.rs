use std::ptr;

use crate::theme::Theme;
use crate::widgets::button::button_theme::ButtonTheme;
use palantir_core::widget::Selection;
use palantir_core::{
    Chrome, ColorScheme, Corners, Engagement, FontFamily, Metrics, Palette, PressState, Response,
    RgbaF32, Spacing, TextStyleOverrides, WidgetId, WidgetLook,
};

/// A response hovered, pressed and disabled as the flags say.
fn response(pointer_over: bool, pressed: bool, disabled: bool) -> Response {
    let mut response = Response::idle(WidgetId::from_hash("probe"));
    response.pointer_over = pointer_over;
    response.disabled = disabled;
    if pressed {
        response.left = PressState::Held;
    }
    response
}

/// A button picks its resting or selected pack, then the pressed precedence inside it. The
/// recipe's selected pack wears the pressed look in every live state, so it differs from the
/// resting pack at rest and under the pointer.
#[test]
fn button_theme_pick_precedence() {
    let theme = Theme::stock(ColorScheme::Dark).widgets.button;
    for (selection, pack) in [
        (Selection::Unselected, &theme.unselected),
        (Selection::Selected, &theme.selected),
    ] {
        let cases: &[(Response, &WidgetLook, &str)] = &[
            (response(false, false, false), &pack.normal, "normal"),
            (response(true, false, false), &pack.hovered, "hovered"),
            (
                response(true, true, false),
                &pack.active,
                "pressed > hovered",
            ),
            (
                response(false, false, true),
                &pack.disabled,
                "disabled (idle)",
            ),
            (
                response(true, true, true),
                &pack.disabled,
                "disabled wins all",
            ),
        ];
        for (state, expected, label) in cases {
            assert!(
                ptr::eq(theme.look(state, selection), *expected),
                "{selection:?} {label}: look should return the matching slot",
            );
        }
    }
    assert_eq!(theme.selected.normal, theme.unselected.active);
    assert_eq!(theme.selected.hovered, theme.unselected.active);
    assert_ne!(theme.selected.normal, theme.unselected.normal);
    assert_ne!(theme.selected.hovered, theme.unselected.hovered);
}

#[test]
fn text_edit_theme_pick_precedence() {
    let theme = Theme::stock(ColorScheme::Dark).widgets.text_edit;
    let state = |focused, pointer_over, disabled| {
        let mut state = response(pointer_over, false, disabled);
        state.focused = focused;
        state
    };
    let cases: &[(Response, &WidgetLook, &str)] = &[
        (state(false, false, false), &theme.looks.normal, "normal"),
        (state(false, true, false), &theme.looks.hovered, "hovered"),
        (state(true, false, false), &theme.looks.active, "focused"),
        (
            state(true, true, false),
            &theme.looks.active,
            "focused wins hover",
        ),
        (
            state(false, false, true),
            &theme.looks.disabled,
            "disabled (unfocused)",
        ),
        (
            state(true, true, true),
            &theme.looks.disabled,
            "disabled wins focus",
        ),
    ];
    for (state, expected, label) in cases {
        assert!(
            ptr::eq(theme.look(state), *expected),
            "{label}: look should return the matching slot",
        );
    }

    // The engagement names the active state: a hovered press engages a button's pack, not a field's.
    let pressed = response(true, true, false);
    assert!(ptr::eq(
        theme.looks.pick(&pressed, Engagement::Focused),
        &raw const theme.looks.hovered,
    ));
    assert!(ptr::eq(
        theme.looks.pick(&pressed, Engagement::Pressed),
        &raw const theme.looks.active,
    ));
}

/// A flat field drops its padding, margin and every state's chrome, and keeps its caret,
/// selection and every state's text.
#[test]
fn a_flat_text_edit_keeps_only_its_text_and_caret() {
    let field = Theme::stock(ColorScheme::Dark).widgets.text_edit;
    let flat = field.flat();
    assert_eq!(flat.defaults.padding, Spacing::ZERO);
    assert_eq!(flat.defaults.margin, Spacing::ZERO);
    assert_eq!(flat.defaults.transition, field.defaults.transition);
    let (mut flat_looks, mut looks) = (flat.looks.clone(), field.looks.clone());
    for (flat_look, look) in flat_looks.each_mut().into_iter().zip(looks.each_mut()) {
        assert_eq!(flat_look.chrome, Chrome::NONE);
        assert_eq!(flat_look.text, look.text);
    }
    assert_eq!(
        (
            flat.caret,
            flat.caret_width,
            flat.selection,
            flat.placeholder
        ),
        (
            field.caret,
            field.caret_width,
            field.selection,
            field.placeholder
        )
    );
}

/// [`ToggleTheme`]'s pick needs an input the response can't supply: a `Selection` chooses the
/// look pack, then the four-state precedence runs inside it. Asserts the pack switching on the
/// selection, the precedence within each, and that the packs never resolve to the same slot.
#[test]
fn toggle_theme_pick_selects_pack_then_state() {
    let theme = Theme::stock(ColorScheme::Dark).widgets.checkbox.toggle;
    let cases: &[(Response, Selection, &WidgetLook, &str)] = &[
        (
            response(false, false, false),
            Selection::Unselected,
            &theme.unchecked.normal,
            "unchecked normal",
        ),
        (
            response(true, false, false),
            Selection::Unselected,
            &theme.unchecked.hovered,
            "unchecked hovered",
        ),
        (
            response(false, false, false),
            Selection::Selected,
            &theme.checked.normal,
            "checked normal",
        ),
        (
            response(true, false, false),
            Selection::Selected,
            &theme.checked.hovered,
            "checked hovered",
        ),
        (
            response(true, true, false),
            Selection::Selected,
            &theme.checked.active,
            "checked: pressed > hovered",
        ),
        (
            response(true, true, true),
            Selection::Selected,
            &theme.checked.disabled,
            "checked: disabled wins all",
        ),
    ];
    for (state, checked, expected, label) in cases {
        assert!(
            ptr::eq(theme.look(state, *checked), *expected),
            "{label}: look should return the matching slot",
        );
    }

    // The selection alone decides: one state, two packs.
    let idle = response(false, false, false);
    assert!(
        !ptr::eq(
            theme.look(&idle, Selection::Unselected),
            theme.look(&idle, Selection::Selected)
        ),
        "checked and unchecked must not resolve to the same look",
    );
    assert_eq!(Selection::from(true), Selection::Selected);
    assert_eq!(Selection::from(false), Selection::Unselected);
}

/// [`TabsTheme`] picks the selected chip's pack, then the pressed precedence inside it; the
/// strip's focus picks the cap color.
#[test]
fn tabs_theme_pick_selects_pack_then_state_and_cap() {
    let theme = Theme::stock(ColorScheme::Dark).widgets.tabs;
    let idle = Response::idle(WidgetId::from_hash("probe"));
    let pressed = response(true, true, false);
    let cases: &[(&Response, Selection, &WidgetLook, &str)] = &[
        (
            &idle,
            Selection::Selected,
            &theme.selected.normal,
            "selected",
        ),
        (
            &idle,
            Selection::Unselected,
            &theme.unselected.normal,
            "unselected",
        ),
        (
            &pressed,
            Selection::Unselected,
            &theme.unselected.active,
            "unselected: pressed",
        ),
    ];
    for (state, selection, expected, label) in cases {
        assert!(
            ptr::eq(theme.look(state, *selection), *expected),
            "{label}: look should return the matching slot",
        );
    }
    // The strip rides the `surround` band, and an unselected chip on it is a ghost: no fill at
    // rest, `element_mid` under the pointer.
    assert_eq!(theme.strip, Chrome::new(Palette::DARK.surround));
    assert_eq!(
        theme.unselected.normal.chrome.paint.fill,
        Chrome::NONE.paint.fill
    );
    assert_eq!(
        theme.unselected.hovered.chrome.paint.fill,
        Palette::DARK.element_mid.into()
    );
    assert_eq!(Selection::from(true), Selection::Selected);
    assert_eq!(Selection::from(false), Selection::Unselected);
    assert_eq!(theme.cap_focused, Palette::DARK.accent);
    assert_eq!(theme.cap_unfocused, Palette::DARK.element_strong);
    assert_ne!(Palette::DARK.accent, Palette::DARK.element_strong);
}

/// A drag value's editor is its chip: the same looks with focus worn as hover, the same box, and
/// the caret and selection the theme names; the picker's channel values name the
/// mono face and caption size, and inherit every other text axis.
#[test]
fn a_drag_value_editor_wears_its_chips_looks() {
    use crate::theme::Theme;

    let theme = Theme::from_parts(&Palette::DARK, &Metrics::DEFAULT);
    for value in [&theme.widgets.drag_value, &theme.widgets.color_picker.value] {
        let editor = value.editor();
        assert_eq!(editor.looks.normal, value.looks.normal);
        assert_eq!(editor.looks.hovered, value.looks.hovered);
        assert_eq!(
            editor.looks.active, value.looks.hovered,
            "focus wears hover"
        );
        assert_eq!(editor.looks.disabled, value.looks.disabled);
        assert_eq!(editor.defaults, value.defaults);
        assert_eq!(
            (editor.caret, editor.caret_width, editor.selection),
            (value.caret, value.caret_width, value.selection)
        );
    }
    assert_ne!(
        theme.widgets.drag_value.looks.active, theme.widgets.drag_value.looks.hovered,
        "the chip's pressed look is its own, so the mapping shows"
    );
    assert_eq!(
        theme.widgets.color_picker.value.looks.normal.text,
        TextStyleOverrides {
            family: Some(FontFamily::MONO),
            font_size: Some(12.0),
            ..TextStyleOverrides::NONE
        },
        "the face and size are the picker's, every other axis the theme's",
    );
}

/// Every bundled text slot past `BaseTheme::text` names at most the color, so size, face and
/// leading follow `BaseTheme::text` even when set after `from_parts`. By-design exceptions, in walk
/// order: the picker's mono 12 px values on the value chip and the hex field (four states each) and
/// its mono 12 px captions; the tooltip's 12 px.
#[test]
fn bundled_text_inherits_every_axis_but_color() {
    use crate::theme::Theme;
    use palantir_core::widget::{ThemeSlot, ThemeSlots as _, ThemeText};

    let mono = TextStyleOverrides {
        family: Some(FontFamily::MONO),
        ..TextStyleOverrides::NONE
    };
    let mut expected = vec![mono.with_font_size(12.0); 9];
    expected.push(TextStyleOverrides::NONE.with_font_size(12.0));

    let mut theme = Theme::stock(ColorScheme::Dark);
    let mut named = Vec::new();
    theme.widgets.each_text_mut(&mut |text| {
        if let ThemeText::Overrides(o) = text {
            let past_color = TextStyleOverrides { color: None, ..*o };
            if !past_color.is_empty() {
                named.push(past_color);
            }
        }
    });
    assert_eq!(named, expected);
    // The read-only walk visits the same slots, in the same order.
    let mut read = Vec::new();
    theme.widgets.each_slot(&mut |slot| {
        if let ThemeSlot::Overrides(o) = slot {
            let past_color = TextStyleOverrides { color: None, ..*o };
            if !past_color.is_empty() {
                read.push(past_color);
            }
        }
    });
    assert_eq!(read, expected);

    // An app at 13 px: an inactive tab names a muted color at rest and none when pressed; both
    // shape at 13 px.
    theme.base.text = theme.base.text.with_font_size(13.0);
    let p = Palette::DARK;
    let rest = theme
        .widgets
        .tabs
        .unselected
        .normal
        .to_animated(theme.base.text)
        .text;
    let pressed = theme
        .widgets
        .tabs
        .unselected
        .active
        .to_animated(theme.base.text)
        .text;
    let disabled = theme
        .widgets
        .text_edit
        .looks
        .disabled
        .to_animated(theme.base.text)
        .text;
    assert_eq!(rest, theme.base.text.with_color(p.text_muted));
    assert_eq!(pressed, theme.base.text);
    assert_eq!(disabled, theme.base.text.with_color(p.text_disabled));

    // A menu-bar title rests in the muted ink and takes the full ink lit, hovered or open; a flat
    // button's disabled label is the disabled ink, not the full one.
    let shade = |look: &WidgetLook| look.to_animated(theme.base.text).text.color;
    let bar = &theme.widgets.menu_bar;
    assert_eq!(
        [
            &bar.title.unselected.normal,
            &bar.title.unselected.hovered,
            &bar.title.selected.normal,
        ]
        .map(shade),
        [p.text_muted, p.text, p.text],
    );
    let flat = ButtonTheme::subtle(&p, &Metrics::DEFAULT);
    assert_eq!(shade(&flat.unselected.disabled), p.text_disabled);
    assert_eq!(shade(&flat.unselected.normal), p.text);
}

/// The accent button rests on the accent under `on_accent`; hovered and pressed it moves 12 % and
/// 24 % away from that ink, to white under the dark palette's dark `on_accent` and to black under
/// the light palette's white, so its label's contrast only rises; disabled and selected it is the
/// standard button's.
#[test]
fn the_accent_button_fills_with_the_accent_and_moves_away_from_its_ink() {
    for p in [Palette::DARK, Palette::LIGHT] {
        let stock = ButtonTheme::from_parts(&p, &Metrics::DEFAULT);
        let accent = ButtonTheme::accent(&p, &Metrics::DEFAULT);
        let looks = &accent.unselected;
        let fill = |look: &WidgetLook| look.chrome.paint.fill.as_solid().expect("a solid fill");
        let away = if p == Palette::DARK { 1.0 } else { 0.0 };
        let mixed = |t: f32| {
            RgbaF32::new(
                p.accent.r + (away - p.accent.r) * t,
                p.accent.g + (away - p.accent.g) * t,
                p.accent.b + (away - p.accent.b) * t,
                1.0,
            )
        };
        assert_eq!(
            [&looks.normal, &looks.hovered, &looks.active].map(fill),
            [p.accent, mixed(0.12), mixed(0.24)],
        );
        for look in [&looks.normal, &looks.hovered, &looks.active] {
            assert_eq!(look.text.color, Some(p.on_accent));
            assert_eq!(
                look.chrome.paint.border.color,
                fill(look),
                "no outline of another color"
            );
        }
        let ratio = |look: &WidgetLook| p.on_accent.contrast_ratio(fill(look));
        assert!(ratio(&looks.normal) < ratio(&looks.hovered));
        assert!(ratio(&looks.hovered) < ratio(&looks.active));
        assert_eq!(looks.disabled, stock.unselected.disabled);
        assert_eq!(accent.selected, stock.selected);
        assert_eq!(accent.defaults, stock.defaults);
    }
}

/// The stock segment track in either scheme: an accent pill on an `element_mid` track, the checked
/// label in `on_accent` over a clear chrome so the pill shows through, and a spring that slides it.
#[test]
fn the_stock_segment_pill_is_the_accent() {
    for scheme in ColorScheme::ALL {
        let p = Palette::stock(scheme);
        let theme = Theme::stock(scheme).widgets.segmented;
        assert_eq!(
            theme.pill.paint.fill.as_solid(),
            Some(p.accent),
            "{scheme:?}"
        );
        assert_eq!(
            theme.track.paint.fill.as_solid(),
            Some(p.element_mid),
            "{scheme:?}"
        );
        for look in [
            &theme.segment.selected.normal,
            &theme.segment.selected.hovered,
            &theme.segment.selected.active,
        ] {
            assert_eq!(
                look.chrome.paint.fill.as_solid(),
                Some(RgbaF32::TRANSPARENT)
            );
            assert_eq!(look.text.color, Some(p.on_accent), "{scheme:?}");
        }
        assert_eq!(
            theme.segment.unselected.normal.text.color,
            Some(p.text_muted)
        );
        // Disabled and checked, a veil of half the track dims the pill under halved ink.
        let disabled = &theme.segment.selected.disabled;
        assert_eq!(
            disabled.chrome.paint.fill.as_solid(),
            Some(p.element_mid.with_alpha8(128)),
            "{scheme:?}"
        );
        assert_eq!(disabled.text.color, Some(p.on_accent.with_alpha8(128)));
        assert!(!theme.slide.is_instant(), "{scheme:?}: the pill slides");
    }
}

/// A row and a close button keep their corners in every state, so a focus ring over one at rest is
/// round and a hover fades out in the shape it came in: at a control radius of 13 each carries 13.
#[test]
fn a_look_transparent_at_rest_keeps_its_corners() {
    let mut metrics = Metrics::default();
    metrics.radius.control = 13.0;
    let theme = Theme::from_parts(Palette::stock(ColorScheme::Dark), &metrics);
    for (looks, name) in [
        (&theme.widgets.menu.item.unselected, "menu row"),
        (&theme.widgets.menu.item.selected, "picked menu row"),
        (&theme.widgets.expander.looks, "expander header"),
        (&theme.widgets.tabs.close, "tab close"),
    ] {
        for look in looks.clone().each_mut() {
            assert_eq!(look.chrome.corners, Corners::all(13.0), "{name}");
        }
    }
}
