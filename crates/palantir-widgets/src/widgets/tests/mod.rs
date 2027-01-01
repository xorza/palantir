//! Rules the bundled widgets keep alike, as no trait holds them in step: chrome checks here,
//! `style` setters, and what a hostile theme file renders as.

mod caller_line;
mod deferred_commit;
mod responses;
mod style_override;
mod theme_file_values;
mod widget_core;

use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use crate::tests_kit::panics;
use crate::widgets::block::Block;
use crate::widgets::menu::Menu;
use crate::widgets::modal::Modal;
use crate::widgets::panel::Panel;
use crate::widgets::popup::Popup;
use crate::widgets::popup::popup_trigger::PopupTrigger;
use crate::widgets::scroll::Scroll;
use crate::widgets::splitter::split_size::SplitSize;
use crate::widgets::tooltip::Tooltip;
use glam::{UVec2, Vec2};
use palantir_core::widget::Lerp;
use palantir_core::{Chrome, Configure, Rect, RgbaF32, Sense, WidgetId};
use palantir_core::{Recording, Response, Window};
use palantir_host::Harness;
use std::time::Duration;

const SURFACE: UVec2 = UVec2::new(400, 300);
const ID: &str = "chrome-default";

const OWN_ID: WidgetId = WidgetId::named(ID);

/// A tooltip, a menu and a popup have their trigger sense what they wait for, a plain block too, as
/// a widget of an overlay's body does that a click closes it from.
#[test]
fn an_overlay_asks_its_trigger_for_its_sense() {
    type Overlay = fn(&Response, &mut Ui);
    type Input = fn(&mut Harness, Vec2);
    type Open = fn(&Window) -> bool;
    let cases: [(&str, Overlay, Sense, Input, Open); 5] = [
        (
            "tooltip",
            |block, ui| Tooltip::on(block, "tip").delay(Duration::ZERO).show(ui),
            Sense::HOVER,
            |h, at| _ = h.hover(at),
            |window| Tooltip::is_open(window, OWN_ID),
        ),
        (
            "empty tooltip",
            |block, ui| Tooltip::on(block, "").delay(Duration::ZERO).show(ui),
            Sense::NONE,
            |h, at| _ = h.hover(at),
            |window| Tooltip::is_open(window, OWN_ID),
        ),
        (
            "menu below",
            |block, ui| _ = Menu::below(block).show(ui, |_| ()),
            Sense::CLICK,
            |h, at| _ = h.click(at),
            |window| Menu::is_open(window, OWN_ID),
        ),
        (
            "context menu",
            |block, ui| _ = Menu::context(block).show(ui, |_| ()),
            Sense::CLICK,
            |h, at| _ = h.right_click(at),
            |window| Menu::is_open(window, OWN_ID),
        ),
        (
            "popup",
            |block, ui| _ = PopupTrigger::on(block).show(ui, |_| ()),
            Sense::CLICK,
            |h, at| _ = h.click(at),
            |window| PopupTrigger::is_open(window, OWN_ID),
        ),
    ];
    for (name, overlay, sense, input, open) in cases {
        let mut h = harness_kit::mono(SURFACE);
        let record = |ui: &mut Ui| {
            let block = Block::new().id(OWN_ID).size(40.0).show(ui);
            overlay(&block, ui);
        };
        h.frame(record);
        let sensed = h.widgets(None).first().map(|widget| widget.sense);
        assert_eq!(sensed, (sense != Sense::NONE).then_some(sense), "{name}");
        assert!(!open(h.window()), "{name}: closed at first");
        input(&mut h, Vec2::splat(20.0));
        h.frame(record);
        assert_eq!(open(h.window()), sense != Sense::NONE, "{name}");
    }

    let mut h = harness_kit::mono(SURFACE);
    let close = |ui: &mut Ui| {
        Modal::new().show(ui, |ui| {
            Block::new()
                .id(OWN_ID)
                .size(40.0)
                .show(ui)
                .closes_overlay(ui);
        });
    };
    h.frame(close);
    let widgets = h.widgets(None);
    let block = widgets.iter().find(|widget| widget.id == OWN_ID);
    assert_eq!(block.map(|widget| widget.sense), Some(Sense::CLICK));
}

/// Chrome values are checked where they enter a widget: NaN fill, negative border
/// width, a NaN or negative corner and NaN shadow blur each panic with their kind's rule. The
/// corner constructors refuse both, so the corners come from blends, which can make them.
#[test]
fn chrome_setters_check_the_chrome() {
    use palantir_core::widget::Animatable;
    use palantir_core::{Border, Corners, PaintError, Shadow};

    let bad: [(PaintError, Chrome); 6] = [
        (
            PaintError::Color,
            Chrome::new(RgbaF32::new(f32::NAN, 0.0, 0.0, 1.0)),
        ),
        (
            PaintError::BorderWidth,
            Chrome::new(RgbaF32::WHITE).with_border(Border::new(RgbaF32::WHITE, -1.0)),
        ),
        (
            PaintError::Corners,
            Chrome::rounded(
                RgbaF32::WHITE,
                Corners::lerp(&Corners::ZERO, &Corners::all(1.0), f32::NAN),
            ),
        ),
        (
            PaintError::Corners,
            Chrome::rounded(
                RgbaF32::WHITE,
                Animatable::sub(&Corners::all(1.0), &Corners::all(2.0)),
            ),
        ),
        (
            PaintError::ShadowBlur,
            Chrome::new(RgbaF32::WHITE).with_shadow(Shadow {
                blur: f32::NAN,
                ..Shadow::default()
            }),
        ),
        (
            PaintError::ShadowSpread,
            Chrome::new(RgbaF32::WHITE).with_shadow(Shadow {
                spread: 65520.0,
                ..Shadow::default()
            }),
        ),
    ];
    for (error, chrome) in bad {
        let rule = &error.to_string();
        panics::assert_with(rule, || Panel::vstack().chrome(chrome.clone()));
        panics::assert_with(rule, || Block::new().chrome(chrome.clone()));
    }
}

/// Every widget setter this crate checks panics with its kind's rule on a
/// value outside it, and takes the boundary value.
#[test]
fn widget_setters_check_their_kinds() {
    type Set = for<'a> fn(DragValue<'a, f64>, f64) -> DragValue<'a, f64>;

    use crate::domain;
    use crate::widgets::color_field::ColorField;
    use crate::widgets::color_picker::ColorPicker;
    use crate::widgets::color_strip::ColorStrip;
    use crate::widgets::color_swatch::ColorSwatch;
    use crate::widgets::dock::dock_state::DockState;
    use crate::widgets::dock::dock_view::DockView;
    use crate::widgets::drag_value::DragValue;
    use crate::widgets::editable_label::EditableLabel;
    use crate::widgets::radio_group::RadioGroup;
    use crate::widgets::separator::Separator;
    use crate::widgets::slider::Slider;
    use crate::widgets::spinner::Spinner;
    use crate::widgets::splitter::Splitter;
    use crate::widgets::text::Text;
    use crate::widgets::text_edit::TextEdit;
    use palantir_core::{Anchor, ColorCoords, Layer, Spacing, TranslateScale};

    const NAN_RED: RgbaF32 = RgbaF32::new(f32::NAN, 0.0, 0.0, 1.0);
    let length_cases: [fn(f32); 8] = [
        |v| drop(Scroll::both().gap(v)),
        |v| drop(Modal::new().gap(v)),
        |v| drop(Popup::new().gap(v)),
        |v| drop(RadioGroup::new(&0).gap(v)),
        |v| drop(Spinner::new().stroke_width(v)),
        |v| drop(Text::new("t").font_size(v)),
        |v| drop(EditableLabel::new("t").font_size(v)),
        |v| {
            let buf = String::new();
            drop(TextEdit::new(buf.as_str()).font_size(v));
        },
    ];
    for set in length_cases {
        set(0.0);
        for bad in [f32::NAN, f32::INFINITY, -1.0] {
            panics::assert_with(domain::LENGTH_RULE, || set(bad));
        }
    }
    let positive_cases: [fn(f32); 5] = [
        |v| drop(Scroll::both().held_at(Vec2::ZERO, v)),
        |v| {
            let mut h = harness_kit::mono(SURFACE);
            h.command(|commands| Scroll::set_zoom(commands, WidgetId::from_hash("s"), v));
        },
        |v| drop(Text::new("t").line_height_factor(v)),
        |v| drop(EditableLabel::new("t").line_height_factor(v)),
        |v| {
            let buf = String::new();
            drop(TextEdit::new(buf.as_str()).line_height_factor(v));
        },
    ];
    for set in positive_cases {
        set(f32::MIN_POSITIVE);
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            panics::assert_with(domain::POSITIVE_RULE, || set(bad));
        }
    }
    let color_cases: [fn(RgbaF32); 10] = [
        |c| drop(Spinner::new().color(c)),
        |c| drop(Separator::horizontal().color(c)),
        |c| drop(Text::new("t").color(c)),
        |c| drop(EditableLabel::new("t").color(c)),
        |c| drop(Modal::new().scrim(Chrome::new(c))),
        |c| drop(Modal::new().chrome(Chrome::new(c))),
        |c| drop(Popup::new().chrome(Chrome::new(c))),
        |c| drop(Menu::for_id(WidgetId::from_hash("t")).chrome(Chrome::new(c))),
        |c| {
            let trigger = Response::idle(WidgetId::from_hash("t"));
            drop(Tooltip::on(&trigger, "t").chrome(Chrome::new(c)));
        },
        |c| {
            let buf = String::new();
            drop(TextEdit::new(buf.as_str()).color(c));
        },
    ];
    for set in color_cases {
        set(RgbaF32::new(2.0, 0.0, 0.0, 1.0));
        panics::assert_with(domain::COLOR_RULE, || set(NAN_RED));
    }
    let shown_colors: [(u32, fn(RgbaF32)); 3] = [
        (line!(), |c| drop(ColorSwatch::new(c))),
        (line!(), |c| drop(ColorStrip::alpha(c))),
        (line!(), |c| drop(ColorPicker::new(c))),
    ];
    for (line, show) in shown_colors {
        show(RgbaF32::new(2.0, 0.0, 0.0, 1.0));
        let site = panics::site(domain::COLOR_RULE, || show(NAN_RED));
        assert_eq!(site, format!("{}:{line}", file!()), "at the caller");
    }
    let texel_cases: [fn(u32); 3] = [
        |n| drop(ColorPicker::new(RgbaF32::WHITE).texel_size(n)),
        |n| {
            let coords = ColorCoords::default();
            drop(ColorField::new(coords).texel_size(n));
        },
        |n| {
            let coords = ColorCoords::default();
            drop(ColorStrip::hue(coords).texel_size(n));
        },
    ];
    for set in texel_cases {
        set(16);
        for bad in [0, 3, 32] {
            panics::assert_with(domain::POWER_OF_TWO_RULE, || set(bad));
        }
    }

    let value = 0.0_f64;
    let _ = DragValue::new(value)
        .speed(f64::MIN_POSITIVE)
        .range(f64::NEG_INFINITY..=0.0);
    let positive: [Set; 2] = [|d, v| d.speed(v), |d, v| d.step(v)];
    for set in positive {
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            panics::assert_with(domain::POSITIVE_RULE, || {
                let value = 0.0_f64;
                drop(set(DragValue::new(value), bad));
            });
        }
    }
    panics::assert_with(domain::BOUNDS_RULE, || {
        let value = 0.0_f64;
        drop(DragValue::new(value).range(f64::NAN..=1.0));
    });

    let _ = Splitter::row(SplitSize::HALF)
        .min_pane(0.0)
        .min_ratio(0.0)
        .min_ratio(0.5);
    for (bad, rule) in [
        (-0.1, "a ratio floor must be at least 0.0"),
        (f32::NAN, "a ratio floor must be at least 0.0"),
        (0.6, "a ratio floor must be at most 0.5"),
    ] {
        panics::assert_with(rule, || {
            drop(Splitter::row(SplitSize::HALF).min_ratio(bad));
        });
    }
    let length: [fn(); 5] = [
        || drop(Splitter::row(SplitSize::HALF).min_pane(-1.0)),
        || drop(DockView::new(&DockState::new(0_u32)).min_pane(f32::NAN)),
        || drop(Scroll::both().content_margin(Spacing::new(0.0, -1.0, 0.0, 0.0))),
        || drop(Scroll::both().inset(Spacing::new(0.0, -1.0, 0.0, 0.0))),
        || {
            let _ = Anchor::below(Rect::ZERO).with_gap(f32::INFINITY);
        },
    ];
    for set in length {
        panics::assert_with(domain::LENGTH_RULE, set);
    }
    let edge_fraction = |fraction: f32| {
        drop(DockView::new(&DockState::new(0_u32)).edge_fraction(fraction));
    };
    edge_fraction(0.5);
    for bad in [-0.1, 0.6, f32::NAN] {
        panics::assert_with("edge_fraction must be in 0..=0.5", || {
            edge_fraction(bad);
        });
    }
    let offset: [fn(); 6] = [
        || drop(Scroll::both().held_at(Vec2::new(f32::NAN, 0.0), 1.0)),
        || {
            let mut h = harness_kit::mono(SURFACE);
            h.command(|commands| {
                Scroll::set_offset(commands, WidgetId::from_hash("s"), Vec2::new(0.0, f32::NAN));
            });
        },
        || {
            let mut h = harness_kit::mono(SURFACE);
            h.command(|commands| {
                Scroll::pan_by(commands, WidgetId::from_hash("s"), Vec2::new(f32::NAN, 0.0));
            });
        },
        || {
            let _ = Anchor::at_point(Vec2::new(0.0, f32::INFINITY));
        },
        || {
            let _ = Anchor::below(Rect::new(f32::NAN, 0.0, 4.0, 4.0));
        },
        || {
            let mut h = harness_kit::mono(SURFACE);
            h.command(|commands| {
                let at = Vec2::new(f32::NAN, 0.0);
                Menu::open_at(commands, WidgetId::from_hash("m"), at);
            });
        },
    ];
    for set in offset {
        panics::assert_with(domain::OFFSET_RULE, set);
    }
    panics::assert_with("a `Scroll` owns its descendants' transform", || {
        let mut h = harness_kit::mono(SURFACE);
        h.frame(|ui| {
            Scroll::vertical()
                .transform(TranslateScale::from_scale(2.0))
                .show(ui, |_| {});
        });
    });
    panics::assert_with(domain::OFFSET_RULE, || {
        let mut h = harness_kit::mono(SURFACE);
        h.frame(|ui| {
            let layer = ui.layer(Layer::Popup).at(Vec2::new(f32::NAN, 0.0));
            layer.show(|_| {});
        });
    });
    panics::assert_with(domain::EXTENT_RULE, || {
        let mut h = harness_kit::mono(SURFACE);
        h.frame(|ui| {
            ui.layer(Layer::Popup).max_size((-1.0, 10.0)).show(|_| {});
        });
    });
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        panics::assert_with(domain::POSITIVE_RULE, || {
            drop(Slider::new(0.5, 0.0..=1.0).step(bad));
        });
    }
}

/// A widget with its own input scope takes its keys under an application root's scope.
#[test]
fn a_scoped_widget_takes_its_keys_under_an_enclosing_scope() {
    use crate::widgets::button::Button;
    use crate::widgets::checkbox::Checkbox;
    use crate::widgets::color_button::ColorButton;
    use crate::widgets::color_field::ColorField;
    use crate::widgets::color_picker::ColorPicker;
    use crate::widgets::color_strip::ColorStrip;
    use crate::widgets::color_swatch::ColorSwatch;
    use crate::widgets::combo_box::ComboBox;
    use crate::widgets::expander::Expander;
    use crate::widgets::slider::Slider;
    use crate::widgets::splitter::Splitter;
    use crate::widgets::unit_axis;
    use palantir_core::{Axis, ColorCoords, ColorModel, Key, KeyFilter};

    fn under_root<A, R>(ui: &mut Ui<A>, body: impl FnOnce(&mut Ui<A>) -> R) -> R {
        Panel::vstack()
            .id(WidgetId::from_hash("app-root"))
            .input_scope(KeyFilter::ACCELERATOR)
            .show(ui, body)
            .inner
    }
    /// The axis widgets take their arrows from a parent that walks focus with them, as from the
    /// root's scope: each moves where the parent would have moved focus.
    fn under_arrows<A, R>(ui: &mut Ui<A>, body: impl FnOnce(&mut Ui<A>) -> R) -> R {
        under_root(ui, |ui| {
            Panel::hstack()
                .id(WidgetId::from_hash("arrow-row"))
                .arrow_focus(Axis::X)
                .show(ui, body)
                .inner
        })
    }
    /// Settle, focus `focus`, settle, press `key`, record two frames (a splitter's ratio lands a
    /// frame later). The actions given come back.
    fn press<A: 'static>(focus: WidgetId, key: Key, mut record: impl FnMut(&mut Ui<A>)) -> Vec<A> {
        let mut h = harness_kit::acting(SURFACE);
        h.frame(&mut record);
        h.focus(focus);
        h.frame(&mut record);
        h.key(key);
        h.frame(&mut record);
        h.frame(&mut record);
        h.take_actions()
    }
    let id = OWN_ID;

    let clicked = press(id, Key::Char(' '), |ui| {
        under_root(ui, |ui| {
            Button::unlabeled()
                .id(id)
                .size(40.0)
                .show(ui)
                .on_click(ui, |_| ());
        });
    });
    assert_eq!(clicked, [()], "Button");

    let clicked = press(id, Key::Enter, |ui| {
        under_root(ui, |ui| {
            ColorSwatch::new(RgbaF32::WHITE)
                .id(id)
                .show(ui)
                .on_click(ui, |_| ());
        });
    });
    assert_eq!(clicked, [()], "ColorSwatch");

    let toggled = press(id, Key::Char(' '), |ui| {
        under_root(ui, |ui| {
            Checkbox::new(false).id(id).show(ui).on_change(ui, |on| on);
        });
    });
    assert_eq!(toggled, [true], "Checkbox");

    let mut open = false;
    press(id.with("header"), Key::Enter, |ui: &mut Ui| {
        under_root(ui, |ui| {
            Expander::new("x").id(id).show(ui, |_| {});
        });
        open |= Expander::is_open(ui, id);
    });
    assert!(open, "Expander");

    let options = ["a", "b"];
    let mut listed = false;
    let picked = press(id, Key::ArrowDown, |ui| {
        under_root(ui, |ui| {
            ComboBox::new(&options[0], options, |text| *text)
                .id(id)
                .show(ui)
                .on_change(ui, |option| option);
        });
        listed |= ComboBox::is_open(ui, id);
    });
    assert!(listed, "ComboBox: Down opens the list");
    assert_eq!(picked, [""; 0], "and picks nothing");

    let color = RgbaF32::WHITE;
    let mut opened = false;
    press(id, Key::Enter, |ui: &mut Ui| {
        under_root(ui, |ui| {
            ColorButton::new(ColorPicker::new(color)).id(id).show(ui);
        });
        opened |= ColorButton::is_open(ui, id);
    });
    assert!(opened, "ColorButton");

    let stepped = press(id.with("divider"), Key::End, |ui| {
        under_arrows(ui, |ui| {
            Splitter::row(SplitSize::HALF)
                .id(id)
                .size((200.0, 50.0))
                .show(ui, |_, _| {})
                .on_commit(ui, |size| size);
        });
    });
    assert_eq!(stepped, [SplitSize::Ratio(1.0)], "Splitter: the whole span");

    let stepped = press(id, Key::ArrowRight, |ui| {
        under_arrows(ui, |ui| {
            Slider::new(50.0, 0.0..=100.0)
                .id(id)
                .show(ui)
                .on_commit(ui, |value| value);
        });
    });
    assert_eq!(stepped, [51.0], "Slider: a hundredth of the range");

    let coords = ColorCoords::from_color(RgbaF32::srgb(0.5, 0.25, 0.25), ColorModel::Hsv, 0.0);
    let stepped = press(id, Key::ArrowRight, |ui| {
        under_arrows(ui, |ui| {
            ColorField::new(coords)
                .id(id)
                .show(ui)
                .on_commit(ui, ColorCoords::saturation);
        });
    });
    assert_eq!(
        stepped,
        [coords.saturation() + unit_axis::STEP],
        "ColorField"
    );

    let color = RgbaF32::WHITE;
    let stepped = press(id, Key::ArrowLeft, |ui| {
        under_arrows(ui, |ui| {
            ColorStrip::alpha(color)
                .id(id)
                .show(ui)
                .on_commit(ui, |color| color.a);
        });
    });
    assert_eq!(stepped, [1.0 - unit_axis::STEP], "ColorStrip");
}
