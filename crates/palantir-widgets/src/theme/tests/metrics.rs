use glam::Vec2;

use palantir_core::AnimationSpec;

use crate::theme::Theme;
use palantir_core::{
    BackdropFallback, Brush, ColorScheme, Corners, FloatMaterial, Material, Metrics, Palette,
    RadiusSteps, RgbaF32, Shadow, ShadowGeometry, SpaceSteps, Spacing, StrokeSteps, TextSteps,
};

/// Steps no two of which are equal, and none equal to a default step, so each read names its step.
const DISTINCT: Metrics = Metrics {
    text: TextSteps {
        caption: 25.0,
        body: 27.0,
        title: 29.0,
    },
    space: SpaceSteps {
        xxs: 0.125,
        xs: 1.0,
        sm: 3.0,
        md: 5.0,
        lg: 7.0,
        xl: 9.0,
    },
    radius: RadiusSteps {
        mark: 11.0,
        control: 13.0,
        card: 15.0,
        float: 17.0,
    },
    stroke: StrokeSteps {
        hairline: 0.25,
        fine: 0.5,
        line: 0.75,
    },
    float_shadow: ShadowGeometry {
        offset: Vec2::new(19.0, 21.0),
        blur: 23.0,
    },
    float_material: Some(FloatMaterial {
        material: Material::blur(31.0),
        fill_alpha: 0.5,
    }),
    transition: AnimationSpec::MEDIUM,
};

#[test]
fn every_recipe_reads_its_geometry_from_the_metrics() {
    // A shadow color no stock palette has, so the cast shows it comes from the palette.
    let palette = Palette {
        shadow: RgbaF32::hex(0x123456),
        ..Palette::DARK
    };
    let t = Theme::from_parts(&palette, &DISTINCT);
    let row = Spacing::xy(5.0, 3.0);
    let paddings = [
        (
            "button",
            t.widgets.button.defaults.padding,
            Spacing::xy(5.0, 1.0),
        ),
        (
            "text edit",
            t.widgets.text_edit.defaults.padding,
            Spacing::xy(3.0, 1.0),
        ),
        (
            "drag value",
            t.widgets.drag_value.defaults.padding,
            Spacing::xy(5.0, 1.0),
        ),
        ("menu", t.widgets.menu.padding, Spacing::all(1.0)),
        ("menu item", t.widgets.menu.item.defaults.padding, row),
        (
            "menu separator",
            t.widgets.menu.separator.margin,
            Spacing::xy(0.0, 1.0),
        ),
        ("tooltip", t.widgets.tooltip.padding, Spacing::xy(5.0, 1.0)),
        ("modal", t.widgets.modal.padding, Spacing::all(9.0)),
        ("tab chip", t.widgets.tabs.chip_padding, row),
        (
            "tab strip",
            t.widgets.tabs.strip_padding,
            Spacing::new(3.0, 1.0, 3.0, 0.0),
        ),
        ("dock ghost", t.widgets.dock.ghost_padding, row),
        (
            "menu bar",
            t.widgets.menu_bar.bar_padding,
            Spacing::xy(3.0, 1.0),
        ),
        (
            "expander",
            t.widgets.expander.defaults.padding,
            Spacing::all(1.0),
        ),
        (
            "expander body",
            t.widgets.expander.body_padding,
            Spacing::new(0.0, 1.0, 0.0, 1.0),
        ),
        (
            "picker popup",
            t.widgets.color_picker.popup.padding,
            Spacing::all(3.0),
        ),
        ("popup", t.widgets.popup.padding, Spacing::all(3.0)),
        (
            "picker value",
            t.widgets.color_picker.value.defaults.padding,
            Spacing::all(1.0),
        ),
        (
            "picker hex",
            t.widgets.color_picker.hex.defaults.padding,
            Spacing::all(1.0),
        ),
    ];
    for (slot, got, want) in paddings {
        assert_eq!(got, want, "{slot} padding");
    }
    let lengths = [
        ("menu hint gap", t.widgets.menu.item.gap, 9.0),
        ("tooltip gap", t.widgets.tooltip.gap, 3.0),
        ("tab gap", t.widgets.tabs.gap, 1.0),
        ("tab label gap", t.widgets.tabs.label_gap, 3.0),
        ("tab trailing inset", t.widgets.tabs.trailing_inset, 1.0),
        ("checkbox gap", t.widgets.checkbox.toggle.gap, 3.0),
        ("expander gap", t.widgets.expander.gap, 3.0),
        ("expander indent", t.widgets.expander.indent, 11.0 + 3.0),
        ("combo gap", t.widgets.combo_box.gap, 5.0),
        ("scrollbar gap", t.widgets.scrollbar.gap, 1.0),
        (
            "dock preview radius",
            t.widgets.dock.preview.corners.top_left(),
            11.0,
        ),
        (
            "tab radius",
            t.widgets.tabs.unselected.normal.chrome.corners.top_left(),
            15.0,
        ),
        ("separator", t.widgets.separator.thickness, 0.25),
        ("splitter rule", t.widgets.splitter.rule_thickness, 0.25),
        (
            "picker chip ring",
            t.widgets
                .color_picker
                .chip
                .unselected
                .normal
                .chrome
                .paint
                .border
                .width,
            0.25,
        ),
        ("picker gap", t.widgets.color_picker.gap, 3.0),
        ("caret", t.widgets.text_edit.caret_width, 0.5),
        (
            "dock preview",
            t.widgets.dock.preview.paint.border.width,
            0.5,
        ),
        ("tab close", t.widgets.tabs.close_glyph_width, 0.5),
        ("combo arrow", t.widgets.combo_box.arrow_width, 0.5),
        ("spinner floor", t.widgets.spinner.min_stroke_width, 0.5),
        ("picker handle", t.widgets.color_picker.handle_width, 0.5),
        ("focus ring", t.base.focus_ring.width, 0.75),
        ("tab cap", t.widgets.tabs.cap_thickness, 0.75),
        ("tab caret", t.widgets.tabs.drop_mark_width, 0.75),
        ("check mark", t.widgets.checkbox.check_width, 0.75),
    ];
    for (slot, got, want) in lengths {
        assert_eq!(got, want, "{slot}");
    }
    assert_eq!(t.widgets.dock.ghost_offset, Vec2::new(5.0, 7.0));
    // Each float wears the material's blur, and its fill at the material's fill alpha over a
    // fallback of that fill at the alpha that holds its ink.
    for (slot, panel, material) in [
        ("menu", &t.widgets.menu.panel, &t.widgets.menu.material),
        ("popup", &t.widgets.popup.panel, &t.widgets.popup.material),
        (
            "picker popup",
            &t.widgets.color_picker.popup.panel,
            &t.widgets.color_picker.popup.material,
        ),
        (
            "tooltip",
            &t.widgets.tooltip.panel,
            &t.widgets.tooltip.material,
        ),
        (
            "modal",
            &t.widgets.modal.panel,
            &t.widgets.modal.panel_material,
        ),
    ] {
        let material = material.as_ref().expect(slot);
        assert_eq!(material.backdrop_blur, 31.0, "{slot} blur");
        let fill = panel.paint.fill.as_solid().expect(slot);
        assert_eq!(fill.a, 0.5, "{slot} fill");
        let BackdropFallback::Brush(Brush::Solid(fallback)) = material.fallback else {
            panic!("{slot}: a fallback of its panel");
        };
        assert_eq!(
            fallback.with_alpha(1.0),
            fill.with_alpha(1.0),
            "{slot} fallback"
        );
    }
    assert_eq!(
        t.base.text.font_size, 27.0,
        "the ambient text is the body tier"
    );
    let captions = [
        ("tooltip", t.widgets.tooltip.text.font_size),
        ("picker label", t.widgets.color_picker.label.font_size),
        (
            "picker value",
            t.widgets.color_picker.value.looks.normal.text.font_size,
        ),
        (
            "picker hex",
            t.widgets.color_picker.hex.looks.disabled.text.font_size,
        ),
    ];
    for (slot, size) in captions {
        assert_eq!(size, Some(25.0), "{slot} is the caption tier");
    }
    let chromes = [
        (
            "button",
            &t.widgets.button.unselected.normal.chrome,
            13.0,
            0.25,
        ),
        (
            "text edit",
            &t.widgets.text_edit.looks.normal.chrome,
            13.0,
            0.25,
        ),
        (
            "checkbox",
            &t.widgets.checkbox.toggle.unchecked.normal.chrome,
            13.0,
            0.25,
        ),
        ("tooltip", &t.widgets.tooltip.panel, 13.0, 0.25),
        ("menu", &t.widgets.menu.panel, 17.0, 0.25),
        (
            "picker popup",
            &t.widgets.color_picker.popup.panel,
            17.0,
            0.25,
        ),
        ("modal", &t.widgets.modal.panel, 17.0, 0.25),
        ("dock ghost", &t.widgets.dock.ghost.chrome, 15.0, 0.25),
    ];
    for (slot, chrome, radius, border) in chromes {
        assert_eq!(chrome.corners, Corners::all(radius), "{slot} corners");
        assert_eq!(chrome.paint.border.width, border, "{slot} border");
    }
    assert_eq!(
        t.widgets.menu.item.unselected.hovered.chrome.corners,
        Corners::all(13.0)
    );
    assert_eq!(
        t.widgets.tabs.close.hovered.chrome.corners,
        Corners::all(13.0)
    );
    assert_eq!(
        t.widgets.tabs.selected.normal.chrome.corners,
        Corners::top(15.0)
    );
    for (slot, animation) in [
        ("button", t.widgets.button.defaults.transition),
        (
            "menu bar title",
            t.widgets.menu_bar.title.defaults.transition,
        ),
        ("menu item", t.widgets.menu.item.defaults.transition),
        ("tab chip", t.widgets.tabs.defaults.transition),
        ("drag value", t.widgets.drag_value.defaults.transition),
    ] {
        assert_eq!(animation, DISTINCT.transition, "{slot} transition");
    }
    for (slot, shadow) in [
        ("tooltip", t.widgets.tooltip.panel.paint.shadow),
        ("menu", t.widgets.menu.panel.paint.shadow),
        (
            "picker popup",
            t.widgets.color_picker.popup.panel.paint.shadow,
        ),
        ("modal", t.widgets.modal.panel.paint.shadow),
    ] {
        assert_eq!(
            shadow,
            Shadow::drop(RgbaF32::hex(0x123456), Vec2::new(19.0, 21.0), 23.0),
            "{slot} shadow"
        );
    }
}

/// A float the material cannot hold its ink in keeps its opaque panel, as its `from_parts` falls
/// back: a mid-grey muted ink on the light popup needs a floor past white, which the bound refuses
/// as a case, not a panic.
#[test]
fn a_float_whose_ink_no_floor_holds_keeps_its_panel() {
    use crate::widgets::popup::popup_theme::PopupTheme;
    let mut palette = Palette::stock(ColorScheme::Light).clone();
    palette.text_muted = RgbaF32::hex(0x808080);
    let m = Metrics::DEFAULT;
    assert!(m.float_material.is_some(), "the stock metrics frost floats");
    assert_eq!(
        PopupTheme::from_parts(&palette, &m).panel,
        palette.popup_panel(&m)
    );
    let _ = Theme::from_parts(&palette, &m);
}

/// An opaque modal wears the popup panel, a rung under the buttons it holds, `element` against
/// their `element_mid`, so a button shows by its fill and not by its hairline alone.
#[test]
fn a_modal_sits_a_rung_under_its_buttons() {
    use crate::widgets::button::button_theme::ButtonTheme;
    use crate::widgets::modal::modal_theme::ModalTheme;
    let m = Metrics {
        float_material: None,
        ..Metrics::DEFAULT
    };
    for scheme in [ColorScheme::Dark, ColorScheme::Light] {
        let p = Palette::stock(scheme);
        let panel = ModalTheme::from_parts(p, &m).panel;
        assert_eq!(panel, p.popup_panel(&m), "{scheme:?}");
        assert_eq!(panel.paint.fill, p.element.into(), "{scheme:?}");
        let button = ButtonTheme::from_parts(p, &m)
            .unselected
            .normal
            .chrome
            .paint
            .fill;
        assert_eq!(button, p.element_mid.into(), "{scheme:?}");
        assert_ne!(panel.paint.fill, button, "{scheme:?}");
    }
}
