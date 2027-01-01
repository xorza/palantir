//! A mistake in a style, a material or an effect panics at the app's own line, not at palantir's.

use glam::UVec2;

use crate::tests_kit::harness_kit::{self, Ui};
use crate::tests_kit::panics;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::button::Button;
use crate::widgets::checkbox::Checkbox;
use crate::widgets::color_button::ColorButton;
use crate::widgets::color_picker::ColorPicker;
use crate::widgets::color_swatch::ColorSwatch;
use crate::widgets::combo_box::ComboBox;
use crate::widgets::drag_value::DragValue;
use crate::widgets::menu::Menu;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::menu::menu_separator::MenuSeparator;
use crate::widgets::modal::Modal;
use crate::widgets::popup::Popup;
use crate::widgets::popup::popup_trigger::PopupTrigger;
use crate::widgets::progress_bar::ProgressBar;
use crate::widgets::separator::Separator;
use crate::widgets::spinner::Spinner;
use crate::widgets::switch::Switch;
use crate::widgets::tooltip::Tooltip;
use palantir_core::widget::ThemePart as _;
use palantir_core::{
    Brush, Chrome, ColorScheme, Configure, EffectName, EffectSource, FloatMaterial, Material,
    ReducedEffect, Response, RgbaF32, StatefulLook, WidgetId,
};

fn at(line: u32) -> String {
    format!("{}:{line}", file!())
}

/// The stock theme with `bad` in the look each widget here rests in.
fn broken(bad: RgbaF32) -> WidgetsTheme {
    let mut theme = WidgetsTheme::stock(ColorScheme::Dark);
    let spoil = |looks: &mut StatefulLook| looks.normal.chrome.paint.fill = Brush::Solid(bad);
    spoil(&mut theme.button.unselected);
    spoil(&mut theme.checkbox.toggle.unchecked);
    spoil(&mut theme.switch.toggle.unchecked);
    spoil(&mut theme.drag_value.looks);
    spoil(&mut theme.menu.item.unselected);
    spoil(&mut theme.color_picker.chip.unselected);
    theme.progress_bar.fill = bad;
    theme.separator.color = bad;
    theme.menu.separator.color = bad;
    theme.spinner.color = bad;
    theme
}

/// A theme with such a look is refused as it loads, so a broken one reaches a widget as its style.
#[test]
fn a_broken_style_panics_where_its_widget_is_shown() {
    const WHITE: RgbaF32 = RgbaF32::WHITE;
    type Show = fn(&mut Ui, &WidgetsTheme);
    let shows: [(u32, Show); 13] = [
        (line!() + 1, |ui, t| {
            _ = Button::unlabeled().style(&t.button).show(ui);
        }),
        (line!() + 2, |ui, t| {
            let button = Button::unlabeled().style(&t.button);
            _ = button.show_with(ui, |_, _| {});
        }),
        (line!() + 1, |ui, t| {
            _ = Checkbox::new(false).style(&t.checkbox).show(ui);
        }),
        (line!() + 1, |ui, t| {
            _ = Switch::new(false).style(&t.switch).show(ui);
        }),
        (line!() + 1, |ui, t| {
            _ = ColorSwatch::new(WHITE).style(&t.color_picker).show(ui);
        }),
        (line!() + 2, |ui, t| {
            let button = ColorButton::new(ColorPicker::new(WHITE));
            _ = button.style(&t.color_picker).show(ui);
        }),
        (line!() + 2, |ui, t| {
            let combo = ComboBox::new(&"a", ["a"], |text| *text);
            _ = combo.button_style(&t.button).show(ui);
        }),
        (line!() + 1, |ui, t| {
            _ = DragValue::new(0.0).style(&t.drag_value).show(ui);
        }),
        (line!() + 1, |ui, t| {
            _ = MenuItem::new("Copy").style(&t.menu.item).show(ui);
        }),
        (line!() + 1, |ui, t| {
            _ = MenuSeparator::new().style(&t.menu.separator).show(ui);
        }),
        (line!() + 1, |ui, t| {
            _ = ProgressBar::new(0.5).style(&t.progress_bar).show(ui);
        }),
        (line!() + 1, |ui, t| {
            _ = Separator::horizontal().style(&t.separator).show(ui);
        }),
        (line!() + 1, |ui, t| {
            _ = Spinner::new().style(&t.spinner).show(ui);
        }),
    ];
    for (line, show) in shows {
        // One the look's animation refuses, and one only the chrome does, past f16.
        for red in [f32::NAN, 1e6] {
            let theme = broken(RgbaF32::new(red, 0.0, 0.0, 1.0));
            let mut h = harness_kit::mono(UVec2::new(200, 100));
            let site = panics::site("finite", || h.frame(|ui| show(ui, &theme)));
            assert_eq!(site, at(line), "red {red}");
        }
    }
}

/// A float records in a closure, which names no caller, and a trigger's float shows a frame late: its
/// panel and its material are checked at its `show` all the same.
#[test]
fn a_broken_float_panics_where_it_is_shown() {
    type Slot = fn(&mut WidgetsTheme) -> (&mut Chrome, &mut Option<Material>);
    type Show = fn(&mut Ui, &WidgetsTheme);
    type Spoil = fn(&mut Chrome, &mut Option<Material>);
    fn trigger(ui: &mut Ui) -> Response {
        let id = WidgetId::from_hash("trigger");
        Button::unlabeled().id(id).show(ui)
    }
    let popup: Slot = |t| (&mut t.popup.panel, &mut t.popup.material);
    let menu: Slot = |t| (&mut t.menu.panel, &mut t.menu.material);
    let cases: [(&str, u32, Slot, Show); 7] = [
        ("popup", line!() + 1, popup, |ui, t| {
            _ = Popup::new().style(&t.popup).show(ui, |_| {});
        }),
        ("popup trigger", line!() + 2, popup, |ui, t| {
            let trigger = trigger(ui);
            _ = PopupTrigger::on(&trigger).style(&t.popup).show(ui, |_| {});
        }),
        ("menu", line!() + 1, menu, |ui, t| {
            _ = Menu::below(&trigger(ui)).style(&t.menu).show(ui, |_| {});
        }),
        (
            "modal panel",
            line!() + 2,
            |t| (&mut t.modal.panel, &mut t.modal.material),
            |ui, t| _ = Modal::new().style(&t.modal).show(ui, |_| {}),
        ),
        (
            "modal scrim",
            line!() + 2,
            |t| (&mut t.modal.scrim, &mut t.modal.scrim_material),
            |ui, t| _ = Modal::new().style(&t.modal).show(ui, |_| {}),
        ),
        (
            "tooltip",
            line!() + 2,
            |t| (&mut t.tooltip.panel, &mut t.tooltip.material),
            |ui, t| Tooltip::on(&trigger(ui), "tip").style(&t.tooltip).show(ui),
        ),
        (
            "color button",
            line!() + 10,
            |t| {
                (
                    &mut t.color_picker.popup.panel,
                    &mut t.color_picker.popup.material,
                )
            },
            |ui, t| {
                let button = ColorButton::new(ColorPicker::new(RgbaF32::WHITE));
                let button = button.style(&t.color_picker);
                _ = button.id(WidgetId::from_hash("trigger")).show(ui);
            },
        ),
    ];
    let spoils: [(&str, Spoil); 2] = [
        ("chrome", |chrome, _| {
            chrome.paint.fill = Brush::Solid(RgbaF32::new(f32::NAN, 0.0, 0.0, 1.0));
        }),
        ("material", |_, material| {
            *material = Some(Material {
                backdrop_blur: f32::NAN,
                ..Material::frosted(4.0)
            });
        }),
    ];
    for (label, line, slot, show) in cases {
        for (part, spoil) in spoils {
            let mut h = harness_kit::mono(UVec2::new(200, 100));
            let mut theme = WidgetsTheme::stock(ColorScheme::Dark);
            h.frame(|ui| show(ui, &theme));
            let id = WidgetId::from_hash("trigger");
            h.command(|commands| {
                PopupTrigger::open(commands, id);
                Menu::open(commands, id);
                ColorButton::open(commands, id);
            });
            let (chrome, material) = slot(&mut theme);
            spoil(chrome, material);
            let site = panics::site("finite", || h.frame(|ui| show(ui, &theme)));
            assert_eq!(site, at(line), "{label}: {part}");
        }
    }
}

/// An effect loaded over another's types or ahead of its alternative, one asked for by other types,
/// and a material no ink can be held over.
#[test]
fn a_wrong_effect_or_material_panics_at_its_call() {
    const RIPPLE: &str = "palantir.ripple";
    const INK: RgbaF32 = RgbaF32::WHITE;
    const FILL: RgbaF32 = RgbaF32::BLACK;
    fn name(text: &'static str) -> EffectName<()> {
        EffectName::named(text).unwrap()
    }
    fn after_missing() -> EffectSource<()> {
        EffectSource::new("not read").power_saver(ReducedEffect::Other(name("missing")))
    }
    fn opaque() -> FloatMaterial {
        FloatMaterial {
            material: Material::frosted(20.0),
            fill_alpha: 1.0,
        }
    }
    let frosted = || Material::frosted(20.0);
    let h = harness_kit::mono(UVec2::new(200, 100));
    let mut assets = h.assets();
    let site = panics::site("load it first", || {
        assets.load_effect(name("first"), after_missing())
    });
    assert_eq!(site, at(line!() - 2), "load");
    let site = panics::site("was loaded as", || assets.has_effect(name(RIPPLE)));
    assert_eq!(site, at(line!() - 1), "ask");
    let site = panics::site("under 1", || frosted().with_max_luminance_for(INK, FILL));
    assert_eq!(site, at(line!() - 1), "ceiling");
    let site = panics::site("under 1", || frosted().with_min_luminance_for(FILL, INK));
    assert_eq!(site, at(line!() - 1), "floor");
    let site = panics::site("under 1", || {
        opaque().dress(&mut Chrome::new(FILL), &mut None, INK);
    });
    assert_eq!(site, at(line!() - 2), "dress");
}
