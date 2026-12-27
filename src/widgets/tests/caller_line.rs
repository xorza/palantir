//! A mistake in a style, a material or an effect panics at the app's own line, not at palantir's.

use crate::effect::effect_source::{EffectSource, ReducedEffect};
use crate::host::harness::Harness;
use crate::internals::panic_probe;
use crate::primitives::brush::Brush;
use crate::primitives::color::RgbaF32;
use crate::primitives::effect::effect_name::EffectName;
use crate::primitives::paint::material::Material;
use crate::theme::Theme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::float_material::FloatMaterial;
use crate::theme::look::stateful_look::StatefulLook;
use crate::ui::internals::Ui;
use crate::widgets::button::Button;
use crate::widgets::checkbox::Checkbox;
use crate::widgets::color_button::ColorButton;
use crate::widgets::color_picker::ColorPicker;
use crate::widgets::color_swatch::ColorSwatch;
use crate::widgets::combo_box::ComboBox;
use crate::widgets::drag_value::DragValue;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::menu::menu_separator::MenuSeparator;
use crate::widgets::progress_bar::ProgressBar;
use crate::widgets::separator::Separator;
use crate::widgets::spinner::Spinner;
use crate::widgets::switch::Switch;
use glam::UVec2;

fn at(line: u32) -> String {
    format!("{}:{line}", file!())
}

/// The stock theme with `bad` in the look each widget here rests in.
fn broken(bad: RgbaF32) -> Theme {
    let mut theme = Theme::stock(ColorScheme::Dark);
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

#[test]
fn a_broken_style_panics_where_its_widget_is_shown() {
    const WHITE: RgbaF32 = RgbaF32::WHITE;
    type Show = fn(&mut Ui);
    let shows: [(u32, Show); 13] = [
        (line!(), |ui| _ = Button::new().show(ui)),
        (line!(), |ui| _ = Button::new().show_with(ui, |_, _| {})),
        (line!(), |ui| _ = Checkbox::new(&mut false).show(ui)),
        (line!(), |ui| _ = Switch::new(&mut false).show(ui)),
        (line!(), |ui| _ = ColorSwatch::new(WHITE).show(ui)),
        (line!() + 1, |ui| {
            _ = ColorButton::new(ColorPicker::new(&mut { WHITE })).show(ui);
        }),
        (line!(), |ui| _ = ComboBox::new(&mut "a", ["a"]).show(ui)),
        (line!(), |ui| _ = DragValue::new(&mut 0.0).show(ui)),
        (line!(), |ui| _ = MenuItem::new("Copy").show(ui)),
        (line!(), |ui| _ = MenuSeparator::new().show(ui)),
        (line!(), |ui| _ = ProgressBar::new(0.5).show(ui)),
        (line!(), |ui| _ = Separator::horizontal().show(ui)),
        (line!(), |ui| _ = Spinner::new().show(ui)),
    ];
    for (line, show) in shows {
        // One the look's animation refuses, and one only the chrome does, past f16.
        for red in [f32::NAN, 1e6] {
            let mut h = Harness::mono(UVec2::new(200, 100));
            *h.ui_mut().theme_mut() = broken(RgbaF32::new(red, 0.0, 0.0, 1.0));
            let site = panic_probe::panic_site("finite", || h.frame(show));
            assert_eq!(site, at(line), "red {red}");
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
    let mut h = Harness::mono(UVec2::new(200, 100));
    let mut assets = h.assets();
    let ui = h.ui_mut();
    let site = panic_probe::panic_site("load it first", || {
        assets.load_effect(name("first"), after_missing())
    });
    assert_eq!(site, at(line!() - 2), "load");
    let site = panic_probe::panic_site("was loaded as", || assets.has_effect(name(RIPPLE)));
    assert_eq!(site, at(line!() - 1), "ask");
    let site = panic_probe::panic_site("under 1", || frosted().with_max_luminance_for(INK, FILL));
    assert_eq!(site, at(line!() - 1), "ceiling");
    let site = panic_probe::panic_site("under 1", || frosted().with_min_luminance_for(FILL, INK));
    assert_eq!(site, at(line!() - 1), "floor");
    let site = panic_probe::panic_site("under 1", || ui.theme_mut().dress_floats(&opaque()));
    assert_eq!(site, at(line!() - 1), "dress");
}
