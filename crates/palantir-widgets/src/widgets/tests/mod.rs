//! Rules the bundled widgets keep alike, as no trait holds them in step: chrome checks here,
//! `style` setters, and what a hostile theme file renders as.

use std::time::Duration;

use crate::layouts::track::Track;
use palantir_core::{Recording, Response};
mod caller_line;
mod deferred_commit;
mod responses;
mod style_override;
mod theme_file_values;
mod widget_core;

use crate::widgets::block::Block;
use crate::widgets::grid::Grid;
use crate::widgets::menu::Menu;
use crate::widgets::modal::Modal;
use crate::widgets::panel::Panel;
use crate::widgets::popup::Popup;
use crate::widgets::popup::popup_trigger::PopupTrigger;
use crate::widgets::scroll::Scroll;
use crate::widgets::splitter::split_size::SplitSize;
use crate::widgets::tooltip::Tooltip;
use glam::{UVec2, Vec2};
use palantir_core::internals::Ui;
use palantir_core::widget::Lerp;
use palantir_core::{Chrome, Configure, Rect, RgbaF32, Sense, WidgetId};
use palantir_host::Harness;

const SURFACE: UVec2 = UVec2::new(400, 300);
const ID: &str = "chrome-default";

const OWN_ID: WidgetId = WidgetId::named(ID);

/// A tooltip, a menu and a popup have their trigger sense what they wait for, a plain block too, as
/// a widget of an overlay's body does that a click closes it from.
#[test]
fn an_overlay_asks_its_trigger_for_its_sense() {
    type Overlay = fn(&Response, &mut Ui);
    type Input = fn(&mut Harness, Vec2);
    type Open = fn(&Ui) -> bool;
    let cases: [(&str, Overlay, Sense, Input, Open); 5] = [
        (
            "tooltip",
            |block, ui| Tooltip::on(block, "tip").delay(Duration::ZERO).show(ui),
            Sense::HOVER,
            |h, at| _ = h.hover(at),
            |ui| Tooltip::is_open(ui, OWN_ID),
        ),
        (
            "empty tooltip",
            |block, ui| Tooltip::on(block, "").delay(Duration::ZERO).show(ui),
            Sense::NONE,
            |h, at| _ = h.hover(at),
            |ui| Tooltip::is_open(ui, OWN_ID),
        ),
        (
            "menu below",
            |block, ui| _ = Menu::below(block).show(ui, |_| ()),
            Sense::CLICK,
            |h, at| _ = h.click(at),
            |ui| Menu::is_open(ui, OWN_ID),
        ),
        (
            "context menu",
            |block, ui| _ = Menu::context(block).show(ui, |_| ()),
            Sense::CLICK,
            |h, at| _ = h.right_click(at),
            |ui| Menu::is_open(ui, OWN_ID),
        ),
        (
            "popup",
            |block, ui| _ = PopupTrigger::on(block).show(ui, |_| ()),
            Sense::CLICK,
            |h, at| _ = h.click(at),
            |ui| PopupTrigger::is_open(ui, OWN_ID),
        ),
    ];
    for (name, overlay, sense, input, open) in cases {
        let mut h = Harness::mono(SURFACE);
        let record = |ui: &mut Ui| {
            let block = Block::new().id(OWN_ID).size(40.0).show(ui);
            overlay(&block, ui);
        };
        h.frame(record);
        let sensed = h.widgets(None).first().map(|widget| widget.sense);
        assert_eq!(sensed, (sense != Sense::NONE).then_some(sense), "{name}");
        assert!(!open(h.ui()), "{name}: closed at first");
        input(&mut h, Vec2::splat(20.0));
        h.frame(record);
        assert_eq!(open(h.ui()), sense != Sense::NONE, "{name}");
    }

    let mut h = Harness::mono(SURFACE);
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
    use palantir_core::suite_internals::panic_probe;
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
        panic_probe::assert_panics_with(rule, || Panel::vstack().chrome(chrome.clone()));
        panic_probe::assert_panics_with(rule, || Block::new().chrome(chrome.clone()));
    }
}

/// Every widget setter this crate checks panics with its kind's rule on a
/// value outside it, and takes the boundary value.
#[test]
fn widget_setters_check_their_kinds() {
    type Set = for<'a> fn(DragValue<'a, f64>, f64) -> DragValue<'a, f64>;

    use crate::domain::{BOUNDS_RULE, COLOR_RULE, POWER_OF_TWO_RULE};
    use crate::widgets::color_field::ColorField;
    use crate::widgets::color_strip::ColorStrip;
    use crate::widgets::color_swatch::ColorSwatch;
    use crate::widgets::dock::dock_state::DockState;
    use crate::widgets::dock::dock_view::DockView;
    use crate::widgets::drag_value::DragValue;
    use crate::widgets::editable_label::EditableLabel;
    use crate::widgets::separator::Separator;
    use crate::widgets::slider::Slider;
    use crate::widgets::spinner::Spinner;
    use crate::widgets::splitter::Splitter;
    use crate::widgets::text::Text;
    use crate::widgets::text_edit::TextEdit;
    use palantir_core::internals::domain;
    use palantir_core::suite_internals::panic_probe;
    use palantir_core::{Anchor, ColorCoords, Layer, Spacing, TranslateScale};

    const NAN_RED: RgbaF32 = RgbaF32::new(f32::NAN, 0.0, 0.0, 1.0);
    let length_cases: [fn(f32); 4] = [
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
            panic_probe::assert_panics_with(domain::LENGTH_RULE, || set(bad));
        }
    }
    let positive_cases: [fn(f32); 3] = [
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
            panic_probe::assert_panics_with(domain::POSITIVE_RULE, || set(bad));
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
        panic_probe::assert_panics_with(COLOR_RULE, || set(NAN_RED));
    }
    let shown_colors: [(u32, fn(RgbaF32)); 2] = [
        (line!(), |c| drop(ColorSwatch::new(c))),
        (line!(), |c| drop(ColorStrip::alpha(c))),
    ];
    for (line, show) in shown_colors {
        show(RgbaF32::new(2.0, 0.0, 0.0, 1.0));
        let site = panic_probe::panic_site(COLOR_RULE, || show(NAN_RED));
        assert_eq!(site, format!("{}:{line}", file!()), "at the caller");
    }
    let texel_cases: [fn(u32); 2] = [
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
            panic_probe::assert_panics_with(POWER_OF_TWO_RULE, || set(bad));
        }
    }

    let value = 0.0_f64;
    let _ = DragValue::new(value)
        .speed(f64::MIN_POSITIVE)
        .range(f64::NEG_INFINITY..=0.0);
    let positive: [Set; 2] = [|d, v| d.speed(v), |d, v| d.step(v)];
    for set in positive {
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            panic_probe::assert_panics_with(domain::POSITIVE_RULE, || {
                let value = 0.0_f64;
                drop(set(DragValue::new(value), bad));
            });
        }
    }
    panic_probe::assert_panics_with(BOUNDS_RULE, || {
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
        panic_probe::assert_panics_with(rule, || {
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
        panic_probe::assert_panics_with(domain::LENGTH_RULE, set);
    }
    let edge_fraction = |fraction: f32| {
        drop(DockView::new(&DockState::new(0_u32)).edge_fraction(fraction));
    };
    edge_fraction(0.5);
    for bad in [-0.1, 0.6, f32::NAN] {
        panic_probe::assert_panics_with("edge_fraction must be in 0..=0.5", || {
            edge_fraction(bad);
        });
    }
    let offset: [fn(); 5] = [
        || drop(Scroll::both().held_at(Vec2::new(f32::NAN, 0.0), 1.0)),
        || {
            let mut h = Harness::mono(SURFACE);
            h.command(|commands| {
                Scroll::set_offset(commands, WidgetId::from_hash("s"), Vec2::new(0.0, f32::NAN));
            });
        },
        || {
            let _ = Anchor::at_point(Vec2::new(0.0, f32::INFINITY));
        },
        || {
            let _ = Anchor::below(Rect::new(f32::NAN, 0.0, 4.0, 4.0));
        },
        || {
            let mut h = Harness::mono(SURFACE);
            h.command(|commands| {
                let at = Vec2::new(f32::NAN, 0.0);
                Menu::open_at(commands, WidgetId::from_hash("m"), at);
            });
        },
    ];
    for set in offset {
        panic_probe::assert_panics_with(domain::OFFSET_RULE, set);
    }
    panic_probe::assert_panics_with("a `Scroll` owns its descendants' transform", || {
        let mut h = Harness::mono(SURFACE);
        h.frame(|ui| {
            Scroll::vertical()
                .transform(TranslateScale::from_scale(2.0))
                .show(ui, |_| {});
        });
    });
    panic_probe::assert_panics_with(domain::OFFSET_RULE, || {
        let mut h = Harness::mono(SURFACE);
        h.ui_mut()
            .layer(Layer::Popup)
            .at(Vec2::new(f32::NAN, 0.0))
            .show(|_| {});
    });
    panic_probe::assert_panics_with(domain::EXTENT_RULE, || {
        let mut h = Harness::mono(SURFACE);
        h.ui_mut()
            .layer(Layer::Popup)
            .max_size((-1.0, 10.0))
            .show(|_| {});
    });
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        panic_probe::assert_panics_with(domain::POSITIVE_RULE, || {
            drop(Slider::new(0.5, 0.0..=1.0).step(bad));
        });
    }
}

/// At worst-case input (NaN/infinite fractions, stale indices and values no option equals, empty
/// lists, reversed ranges) each coercing widget still lays out and paints, and no NaN reaches a
/// rect or paint call (the capture's `Debug` text shows a NaN in any field).
#[test]
fn coercing_inputs_at_their_worst_paint_no_nan() {
    use crate::widgets::color_field::ColorField;
    use crate::widgets::combo_box::ComboBox;
    use crate::widgets::drag_value::DragValue;
    use crate::widgets::progress_bar::ProgressBar;
    use crate::widgets::slider::Slider;
    use crate::widgets::splitter::Splitter;
    use crate::widgets::tabs::tab_item::TabItem;
    use crate::widgets::tabs::tab_key::TabKey;
    use crate::widgets::tabs::tab_strip::TabStrip;
    use crate::widgets::tabs::tabbed_view::TabbedView;
    use crate::widgets::text::Text;
    use palantir_core::suite_internals::layer;
    use palantir_core::{ColorCoords, ColorModel, Gradient, Shape, Sizing, Stop};

    const OPTIONS: [&str; 2] = ["a", "b"];
    let mut h = Harness::mono(UVec2::new(800, 1200));
    let gone = "gone";
    let dragged = f64::NAN;
    let coords = ColorCoords::new(ColorModel::Okhsv, f32::NAN, f32::INFINITY, f32::NAN);
    let gradient = Gradient::horizontal([
        Stop::new(f32::NAN, RgbaF32::WHITE),
        Stop::new(f32::INFINITY, RgbaF32::BLACK),
    ]);
    let mut scene = |ui: &mut Ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("worst"))
            .size(Sizing::FILL)
            .show(ui, |ui| {
                ProgressBar::new(f32::NAN).show(ui);
                ProgressBar::new(f32::INFINITY).show(ui);
                Splitter::row(SplitSize::Ratio(f32::NAN))
                    .size((200.0, 40.0))
                    .show(ui, |_, _| {});
                ComboBox::new(&gone, OPTIONS, |text| *text).show(ui);
                ComboBox::new(&gone, [], |text| *text).show(ui);
                TabbedView::new(9, &OPTIONS, |name| name)
                    .size((200.0, 60.0))
                    .show(ui, |ui, i| {
                        Text::new(OPTIONS[i]).show(ui);
                    });
                let no_tabs: [&str; 0] = [];
                TabbedView::new(0, &no_tabs, |name| name)
                    .size((200.0, 60.0))
                    .show(ui, |_, _| {});
                let items = [TabItem::new(TabKey::from_hash(1), ui.intern("one"))];
                TabStrip::new(&items)
                    .selected_idx(5)
                    .show(ui, |ui, chip| chip.show_label(ui));
                Slider::new(f64::NAN, 10.0..=0.0).show(ui);
                DragValue::new(dragged).range(5.0..=-5.0).show(ui);
                ColorField::new(coords).show(ui);
                Grid::new()
                    .cols(&[Track::fixed(10.0).with_min(30.0).with_max(20.0)])
                    .rows(&[Track::HUG])
                    .show(ui, |grid| {
                        Block::new()
                            .min_size((50.0, 10.0))
                            .max_size((20.0, 5.0))
                            .show(grid.ui());
                    });
                Block::new().size((40.0, 10.0)).show(ui);
                ui.add_shape(
                    Shape::rect().at(Rect::new(0.0, 0.0, 40.0, 10.0)),
                    gradient.clone(),
                );
            });
    };
    h.frame(&mut scene);
    h.frame(&mut scene);

    for layer in layer::PAINT_ORDER {
        for rect in &h.ui().plane_layout(layer).rect {
            assert!(
                rect.min.is_finite() && rect.size.w.is_finite() && rect.size.h.is_finite(),
                "{layer:?}: {rect:?}",
            );
        }
    }
    let paint = format!("{:?}", h.encode_paint());
    assert!(!paint.contains("NaN"), "a NaN reached paint");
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
        let mut h = Harness::acting(SURFACE);
        h.frame(&mut record);
        h.ui_mut().focus(focus);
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
