//! A mistake in a style, a material or an effect panics at the app's own line, not at palantir's.

use glam::UVec2;

use crate::tests_kit::harness_kit;
use crate::tests_kit::panics;
use crate::theme::widgets_theme::WidgetsTheme;
use crate::widgets::button::Button;
use crate::widgets::checkbox::Checkbox;
use crate::widgets::color_button::ColorButton;
use crate::widgets::color_field::ColorField;
use crate::widgets::color_picker::ColorPicker;
use crate::widgets::color_strip::ColorStrip;
use crate::widgets::color_swatch::ColorSwatch;
use crate::widgets::combo_box::ComboBox;
use crate::widgets::dock::dock_state::DockState;
use crate::widgets::dock::dock_view::DockView;
use crate::widgets::drag_value::DragValue;
use crate::widgets::editable_label::EditableLabel;
use crate::widgets::expander::Expander;
use crate::widgets::menu::Menu;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::menu::menu_separator::MenuSeparator;
use crate::widgets::menu_bar::MenuBar;
use crate::widgets::modal::Modal;
use crate::widgets::popup::Popup;
use crate::widgets::popup::popup_trigger::PopupTrigger;
use crate::widgets::progress_bar::ProgressBar;
use crate::widgets::radio_group::pip_look::PipLook;
use crate::widgets::radio_group::{RadioGroup, RadioLook};
use crate::widgets::scroll::Scroll;
use crate::widgets::separator::Separator;
use crate::widgets::slider::Slider;
use crate::widgets::spinner::Spinner;
use crate::widgets::splitter::Splitter;
use crate::widgets::splitter::split_size::SplitSize;
use crate::widgets::switch::Switch;
use crate::widgets::tabs::tab_strip::TabStrip;
use crate::widgets::tabs::tabbed_view::TabbedView;
use crate::widgets::text::Text;
use crate::widgets::text_edit::TextEdit;
use crate::widgets::tooltip::Tooltip;
use palantir_core::widget::ThemePart as _;
use palantir_core::{
    Brush, Chrome, ColorCoords, ColorModel, ColorScheme, EffectName, EffectSource, FloatMaterial,
    Material, ReducedEffect, Response, RgbaF32, Spacing, TextStyle, WidgetId,
};

fn at(line: u32) -> String {
    format!("{}:{line}", file!())
}

/// Each setter that takes a style refuses a bad value at the app's line that gives it, naming the
/// field, whether or not this frame would draw it.
#[test]
fn a_bad_value_in_a_style_panics_where_the_style_is_given() {
    type Give<'a> = &'a dyn Fn();
    const BAD: f32 = f32::NAN;
    const RED: RgbaF32 = RgbaF32::new(BAD, 0.0, 0.0, 1.0);
    let mut theme = WidgetsTheme::stock(ColorScheme::Dark);
    theme.button.selected.hovered.chrome.paint.fill = Brush::Solid(RED);
    theme.checkbox.check_points[1].y = BAD;
    theme.color_picker.handle_outer = RED;
    theme.combo_box.arrow_width = -1.0;
    theme.dock.ghost_offset.x = f32::INFINITY;
    theme.drag_value.range_fill = RED;
    theme.expander.arrow_open_angle = BAD;
    theme.menu.item.check_width = -1.0;
    theme.menu.separator.thickness = BAD;
    theme.menu.material = Some(Material::frosted(4.0));
    theme.menu.material.as_mut().unwrap().backdrop_blur = BAD;
    theme.menu_bar.gap = f32::INFINITY;
    theme.modal.scrim.paint.fill = Brush::Solid(RED);
    theme.popup.padding = Spacing::new(1.0, -1.0, 1.0, 1.0);
    // A length on its own, and a radius too large for the box it makes.
    theme.progress_bar.thickness = 140_000.0;
    theme.radio.dot_inset = BAD;
    theme.scrollbar.min_thumb = -1.0;
    theme.segmented.segment.gap = BAD;
    theme.separator.color = RED;
    theme.slider.disabled.knob = RED;
    theme.spinner.width_ratio = 1.5;
    theme.splitter.grab_thickness = 1e30;
    theme.switch.track_aspect = BAD;
    theme.tabs.max_width = BAD;
    theme.text_edit.caret_width = BAD;
    theme.tooltip.max_size.h = BAD;
    let text = TextStyle::stock(ColorScheme::Dark).with_font_size(BAD);
    let t = &theme;

    let trigger = &Response::idle(WidgetId::from_hash("trigger"));
    let dock = &DockState::new(0_u32);
    let coords = ColorCoords::new(ColorModel::Okhsv, 0.0, 0.0, 1.0);
    let segment = RadioLook::Segment(Some(&t.segmented));
    let combo = || ComboBox::new(&"a", ["a"], |text| *text);
    let tabs = || TabbedView::new(0, &["a"], |text| *text);
    let button = || ColorButton::new(ColorPicker::new(RgbaF32::WHITE));
    let picker = &t.color_picker;
    #[rustfmt::skip] // One line a case, whose `line!()` is its call's.
    let cases: [(u32, &str, Give<'_>); 39] = [
        (line!(), "chrome", &|| _ = Button::new("").style(&t.button)),
        (line!(), "check_points", &|| _ = Checkbox::new(true).style(&t.checkbox)),
        (line!(), "handle_outer", &|| _ = button().style(picker)),
        (line!(), "handle_outer", &|| _ = ColorField::new(coords).style(picker)),
        (line!(), "handle_outer", &|| _ = ColorPicker::new(RgbaF32::WHITE).style(picker)),
        (line!(), "handle_outer", &|| _ = ColorStrip::hue(coords).style(picker)),
        (line!(), "handle_outer", &|| _ = ColorSwatch::new(RgbaF32::WHITE).style(picker)),
        (line!(), "arrow_width", &|| _ = combo().style(&t.combo_box)),
        (line!(), "chrome", &|| _ = combo().button_style(&t.button)),
        (line!(), "material", &|| _ = combo().menu_style(&t.menu)),
        (line!(), "ghost_offset", &|| _ = DockView::new(dock).style(&t.dock)),
        (line!(), "max_width", &|| _ = DockView::new(dock).tabs_style(&t.tabs)),
        (line!(), "material", &|| _ = DockView::new(dock).menu_style(&t.menu)),
        (line!(), "range_fill", &|| _ = DragValue::new(0.0).style(&t.drag_value)),
        (line!(), "caret_width", &|| _ = EditableLabel::new("").style(&t.text_edit)),
        (line!(), "arrow_open_angle", &|| _ = Expander::new("").style(&t.expander)),
        (line!(), "material", &|| _ = Menu::below(trigger).style(&t.menu)),
        (line!(), "gap", &|| _ = MenuBar::new().style(&t.menu_bar)),
        (line!(), "material", &|| _ = MenuBar::new().menu_style(&t.menu)),
        (line!(), "check_width", &|| _ = MenuItem::new("").style(&t.menu.item)),
        (line!(), "thickness", &|| _ = MenuSeparator::new().style(&t.menu.separator)),
        (line!(), "scrim", &|| _ = Modal::new().style(&t.modal)),
        (line!(), "padding", &|| _ = Popup::new().style(&t.popup)),
        (line!(), "padding", &|| _ = PopupTrigger::on(trigger).style(&t.popup)),
        (line!(), "thickness", &|| _ = ProgressBar::new(0.5).style(&t.progress_bar)),
        (line!(), "dot_inset", &|| _ = PipLook::default().with_style(&t.radio)),
        (line!(), "gap", &|| _ = RadioGroup::new(&0).look(segment)),
        (line!(), "min_thumb", &|| _ = Scroll::vertical().style(&t.scrollbar)),
        (line!(), "color", &|| _ = Separator::horizontal().style(&t.separator)),
        (line!(), "knob", &|| _ = Slider::new(0.0, 0.0..=1.0).style(&t.slider)),
        (line!(), "width_ratio", &|| _ = Spinner::new().style(&t.spinner)),
        (line!(), "grab_thickness", &|| _ = Splitter::row(SplitSize::HALF).style(&t.splitter)),
        (line!(), "track_aspect", &|| _ = Switch::new(true).style(&t.switch)),
        (line!(), "max_width", &|| _ = TabStrip::new(&[]).style(&t.tabs)),
        (line!(), "material", &|| _ = TabStrip::new(&[]).menu_style(&t.menu)),
        (line!(), "max_width", &|| _ = tabs().style(&t.tabs)),
        (line!(), "material", &|| _ = tabs().menu_style(&t.menu)),
        (line!(), "caret_width", &|| _ = TextEdit::new("").style(&t.text_edit)),
        (line!(), "max_size", &|| _ = Tooltip::on(trigger, "").style(&t.tooltip)),
    ];
    for (line, field, give) in cases {
        let site = panics::site(&format!("`{field}`: "), give);
        assert_eq!(site, at(line), "{field}");
    }
    let site = panics::site(
        "a length must be finite, not negative, and at most 8192",
        || Text::new("").style(&text),
    );
    assert_eq!(site, at(line!() - 2), "a text style has no fields to name");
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
