//! Rules the bundled widgets keep alike, as no trait holds them in step: chrome checks here,
//! `style` setters, and what a hostile theme file renders as.

use crate::ui::recorder::Recording;
mod caller_line;
mod deferred_commit;
mod responses;
mod style_override;
mod theme_file_values;
mod widget_core;

use crate::host::harness::Harness;
use crate::primitives::color::{self, RgbaF32};
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::math::lerp::Lerp;
use crate::primitives::paint::chrome::Chrome;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::grid::Grid;
use crate::widgets::menu::Menu;
use crate::widgets::modal::Modal;
use crate::widgets::panel::Panel;
use crate::widgets::scroll::Scroll;
use crate::widgets::splitter::split_size::SplitSize;
use glam::{UVec2, Vec2};

const SURFACE: UVec2 = UVec2::new(400, 300);
const ID: &str = "chrome-default";

fn own_id() -> WidgetId {
    WidgetId::from_hash(ID)
}

/// Chrome values are checked where they enter a widget: NaN fill, negative border
/// width, a NaN or negative corner and NaN shadow blur each panic with their kind's rule. The
/// corner constructors refuse both, so the corners come from blends, which can make them.
#[test]
fn chrome_setters_check_the_chrome() {
    use crate::internals::panic_probe;
    use crate::primitives::geometry::corners::Corners;
    use crate::primitives::math::animatable::Animatable;
    use crate::primitives::math::domain;
    use crate::primitives::packed::serde::LaneCodec;
    use crate::primitives::paint::border::Border;
    use crate::primitives::paint::shadow::Shadow;

    let bad: [(&str, Chrome); 6] = [
        (
            color::CHANNEL_RULE,
            Chrome::new(RgbaF32::new(f32::NAN, 0.0, 0.0, 1.0)),
        ),
        (
            domain::LENGTH_RULE,
            Chrome::new(RgbaF32::WHITE).with_border(Border::new(RgbaF32::WHITE, -1.0)),
        ),
        (
            <Corners as LaneCodec>::LANE_RULE,
            Chrome::rounded(
                RgbaF32::WHITE,
                Corners::lerp(&Corners::ZERO, &Corners::all(1.0), f32::NAN),
            ),
        ),
        (
            <Corners as LaneCodec>::LANE_RULE,
            Chrome::rounded(
                RgbaF32::WHITE,
                Animatable::sub(&Corners::all(1.0), &Corners::all(2.0)),
            ),
        ),
        (
            domain::LENGTH_RULE,
            Chrome::new(RgbaF32::WHITE).with_shadow(Shadow {
                blur: f32::NAN,
                ..Shadow::default()
            }),
        ),
        (
            domain::LANE_RULE,
            Chrome::new(RgbaF32::WHITE).with_shadow(Shadow {
                spread: 65520.0,
                ..Shadow::default()
            }),
        ),
    ];
    for (rule, chrome) in bad {
        panic_probe::assert_panics_with(rule, || Panel::vstack().chrome(chrome.clone()));
        panic_probe::assert_panics_with(rule, || Block::new().chrome(chrome.clone()));
    }
}

/// Every widget setter this crate checks panics with its kind's rule on a
/// value outside it, and takes the boundary value.
#[test]
fn widget_setters_check_their_kinds() {
    use crate::internals::panic_probe;
    use crate::primitives::color::color_coords::ColorCoords;
    use crate::primitives::geometry::spacing::Spacing;
    use crate::primitives::geometry::translate_scale::TranslateScale;
    use crate::primitives::layout::anchor::Anchor;
    use crate::primitives::math::domain;
    use crate::scene::layer::Layer;
    use crate::widgets::color_field::ColorField;
    use crate::widgets::color_strip::ColorStrip;
    use crate::widgets::color_swatch::ColorSwatch;
    use crate::widgets::dock::dock_state::DockState;
    use crate::widgets::dock::dock_view::DockView;
    use crate::widgets::drag_value::DragValue;
    use crate::widgets::separator::Separator;
    use crate::widgets::slider::Slider;
    use crate::widgets::spinner::Spinner;
    use crate::widgets::splitter::Splitter;
    use crate::widgets::text::Text;
    use crate::widgets::text_edit::TextEdit;

    const NAN_RED: RgbaF32 = RgbaF32::new(f32::NAN, 0.0, 0.0, 1.0);
    let length_cases: [fn(f32); 3] = [
        |v| drop(Spinner::new().stroke_width(v)),
        |v| drop(Text::new("t").font_size(v)),
        |v| {
            let mut buf = String::new();
            drop(TextEdit::new(&mut buf).font_size(v));
        },
    ];
    for set in length_cases {
        set(0.0);
        for bad in [f32::NAN, f32::INFINITY, -1.0] {
            panic_probe::assert_panics_with(domain::LENGTH_RULE, || set(bad));
        }
    }
    let positive_cases: [fn(f32); 2] = [
        |v| drop(Text::new("t").line_height_factor(v)),
        |v| {
            let mut buf = String::new();
            drop(TextEdit::new(&mut buf).line_height_factor(v));
        },
    ];
    for set in positive_cases {
        set(f32::MIN_POSITIVE);
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            panic_probe::assert_panics_with(domain::POSITIVE_RULE, || set(bad));
        }
    }
    let color_cases: [fn(RgbaF32); 5] = [
        |c| drop(Spinner::new().color(c)),
        |c| drop(Separator::horizontal().color(c)),
        |c| drop(Text::new("t").color(c)),
        |c| drop(Modal::new().scrim(Chrome::new(c))),
        |c| {
            let mut buf = String::new();
            drop(TextEdit::new(&mut buf).color(c));
        },
    ];
    for set in color_cases {
        set(RgbaF32::new(2.0, 0.0, 0.0, 1.0));
        panic_probe::assert_panics_with(color::CHANNEL_RULE, || set(NAN_RED));
    }
    let shown_colors: [(u32, fn(RgbaF32)); 2] = [
        (line!(), |c| drop(ColorSwatch::new(c))),
        (line!(), |mut c| drop(ColorStrip::alpha(&mut c))),
    ];
    for (line, show) in shown_colors {
        show(RgbaF32::new(2.0, 0.0, 0.0, 1.0));
        let site = panic_probe::panic_site(color::CHANNEL_RULE, || show(NAN_RED));
        assert_eq!(site, format!("{}:{line}", file!()), "at the caller");
    }
    let texel_cases: [fn(u32); 2] = [
        |n| {
            let mut coords = ColorCoords::default();
            drop(ColorField::new(&mut coords).texel_size(n));
        },
        |n| {
            let mut coords = ColorCoords::default();
            drop(ColorStrip::hue(&mut coords).texel_size(n));
        },
    ];
    for set in texel_cases {
        set(16);
        for bad in [0, 3, 32] {
            panic_probe::assert_panics_with(domain::POWER_OF_TWO_RULE, || set(bad));
        }
    }

    let mut value = 0.0_f64;
    let _ = DragValue::new(&mut value)
        .speed(f64::MIN_POSITIVE)
        .range(f64::NEG_INFINITY..=0.0);
    let positive: [for<'a> fn(DragValue<'a>, f64) -> DragValue<'a>; 2] =
        [|d, v| d.speed(v), |d, v| d.step(v)];
    for set in positive {
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            panic_probe::assert_panics_with(domain::POSITIVE_RULE, || {
                let mut value = 0.0_f64;
                drop(set(DragValue::new(&mut value), bad));
            });
        }
    }
    panic_probe::assert_panics_with(domain::BOUNDS_RULE, || {
        let mut value = 0.0_f64;
        drop(DragValue::new(&mut value).range(f64::NAN..=1.0));
    });

    let mut ratio = SplitSize::HALF;
    let _ = Splitter::row(&mut ratio)
        .min_pane(0.0)
        .min_ratio(0.0)
        .min_ratio(0.5);
    for (bad, rule) in [
        (-0.1, "a ratio floor must be at least 0.0"),
        (f32::NAN, "a ratio floor must be at least 0.0"),
        (0.6, "a ratio floor must be at most 0.5"),
    ] {
        panic_probe::assert_panics_with(rule, || {
            let mut ratio = SplitSize::HALF;
            drop(Splitter::row(&mut ratio).min_ratio(bad));
        });
    }
    let length: [fn(); 4] = [
        || {
            let mut ratio = SplitSize::HALF;
            drop(Splitter::row(&mut ratio).min_pane(-1.0));
        },
        || {
            let state = DockState::new(0_u32);
            let mut operations = Vec::new();
            drop(
                DockView::emitting(WidgetId::from_hash("kinds.dock"), &state, &mut operations)
                    .min_pane(f32::NAN),
            );
        },
        || drop(Scroll::both().content_margin(Spacing::new(0.0, -1.0, 0.0, 0.0))),
        || {
            let _ = Anchor::below(Rect::ZERO).with_gap(f32::INFINITY);
        },
    ];
    for set in length {
        panic_probe::assert_panics_with(domain::LENGTH_RULE, set);
    }
    let edge_fraction = |fraction: f32| {
        let state = DockState::new(0_u32);
        let mut operations = Vec::new();
        drop(
            DockView::emitting(WidgetId::from_hash("kinds.dock"), &state, &mut operations)
                .edge_fraction(fraction),
        );
    };
    edge_fraction(0.5);
    for bad in [-0.1, 0.6, f32::NAN] {
        panic_probe::assert_panics_with("edge_fraction must be in 0..=0.5", || {
            edge_fraction(bad);
        });
    }
    let offset: [fn(); 5] = [
        || drop(Scroll::both().pan_by(Vec2::new(f32::NAN, 0.0))),
        || {
            let mut h = Harness::mono(SURFACE);
            Scroll::set_offset(
                h.ui_mut(),
                WidgetId::from_hash("s"),
                Vec2::new(0.0, f32::NAN),
            );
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
    use crate::primitives::brush::gradient::Gradient;
    use crate::primitives::brush::gradient::stops::Stop;
    use crate::primitives::color::color_coords::ColorCoords;
    use crate::primitives::color::color_model::ColorModel;
    use crate::primitives::layout::sizing::{SizeSpec, Sizing};
    use crate::primitives::layout::track::Track;
    use crate::scene::layer::Layer;
    use crate::shape::Shape;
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

    const OPTIONS: [&str; 2] = ["a", "b"];
    let mut h = Harness::mono(UVec2::new(800, 1200));
    let mut ratio = SplitSize::Ratio(f32::NAN);
    let gone = "gone";
    let (mut page, mut no_page) = (9_usize, 0_usize);
    let mut dragged = f64::NAN;
    let mut coords = ColorCoords::new(ColorModel::Okhsv, f32::NAN, f32::INFINITY, f32::NAN);
    let gradient = Gradient::horizontal([
        Stop::new(f32::NAN, RgbaF32::WHITE),
        Stop::new(f32::INFINITY, RgbaF32::BLACK),
    ]);
    let mut scene = |ui: &mut Ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("worst"))
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                ProgressBar::new(f32::NAN).show(ui);
                ProgressBar::new(f32::INFINITY).show(ui);
                Splitter::row(&mut ratio)
                    .size((Sizing::fixed(200.0), Sizing::fixed(40.0)))
                    .show(ui, |_, _| {});
                ComboBox::new(&gone, OPTIONS).show(ui);
                ComboBox::new(&gone, []).show(ui);
                TabbedView::new(&mut page, &OPTIONS)
                    .size((Sizing::fixed(200.0), Sizing::fixed(60.0)))
                    .show(ui, |ui, i| {
                        Text::new(OPTIONS[i]).show(ui);
                    });
                let no_tabs: [&str; 0] = [];
                TabbedView::new(&mut no_page, &no_tabs)
                    .size((Sizing::fixed(200.0), Sizing::fixed(60.0)))
                    .show(ui, |_, _| {});
                let items = [TabItem::new(TabKey::of(1), ui.intern("one"))];
                TabStrip::new(&items)
                    .selected_idx(5)
                    .show(ui, |ui, chip| chip.show_label(ui));
                Slider::new(f64::NAN, 10.0..=0.0).show(ui);
                DragValue::new(&mut dragged).range(5.0..=-5.0).show(ui);
                ColorField::new(&mut coords).show(ui);
                Grid::new()
                    .cols([Track::fixed(10.0).with_min(30.0).with_max(20.0)])
                    .rows([Track::HUG])
                    .show(ui, |ui| {
                        Block::new()
                            .min_size((50.0, 10.0))
                            .max_size((20.0, 5.0))
                            .show(ui);
                    });
                Block::new()
                    .size((Sizing::fixed(40.0), Sizing::fixed(10.0)))
                    .show(ui);
                ui.add_shape(
                    Shape::rect().at(Rect::new(0.0, 0.0, 40.0, 10.0)),
                    gradient.clone(),
                );
            });
    };
    h.frame(&mut scene);
    h.frame(&mut scene);

    for layer in Layer::PAINT_ORDER {
        for rect in &h.ui().plane_layout(layer).rect {
            assert!(
                rect.min.is_finite() && rect.size.w.is_finite() && rect.size.h.is_finite(),
                "{layer:?}: {rect:?}",
            );
        }
    }
    let paint = format!("{:?}", h.encode_paint());
    assert!(!paint.contains("NaN"), "a NaN reached paint");
    assert_eq!((page, no_page), (9, 0), "no binding was written back");
}

/// A widget with its own input scope takes its keys under an application root's scope.
#[test]
fn a_scoped_widget_takes_its_keys_under_an_enclosing_scope() {
    use crate::primitives::color::color_coords::ColorCoords;
    use crate::primitives::color::color_model::ColorModel;
    use crate::primitives::input::key_class::KeyFilter;
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::layout::axis::Axis;
    use crate::widgets::axis_keys::UNIT_STEP;
    use crate::widgets::button::Button;
    use crate::widgets::checkbox::Checkbox;
    use crate::widgets::color_button::ColorButton;
    use crate::widgets::color_field::ColorField;
    use crate::widgets::color_picker::ColorPicker;
    use crate::widgets::color_strip::ColorStrip;
    use crate::widgets::color_swatch::ColorSwatch;
    use crate::widgets::combo_box::{ComboBox, ComboBoxList};
    use crate::widgets::expander::Expander;
    use crate::widgets::slider::Slider;
    use crate::widgets::splitter::Splitter;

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
        h.ui_mut().set_focus(focus);
        h.frame(&mut record);
        h.key(key);
        h.frame(&mut record);
        h.frame(&mut record);
        h.take_actions()
    }
    let id = own_id();

    let mut clicks = 0;
    press(id, Key::Char(' '), |ui: &mut Ui| {
        let clicked = under_root(ui, |ui| Button::new().id(id).size(40.0).show(ui).clicked());
        clicks += usize::from(clicked);
    });
    assert_eq!(clicks, 1, "Button");

    let mut clicks = 0;
    press(id, Key::Enter, |ui: &mut Ui| {
        let clicked = under_root(ui, |ui| {
            ColorSwatch::new(RgbaF32::WHITE).id(id).show(ui).clicked()
        });
        clicks += usize::from(clicked);
    });
    assert_eq!(clicks, 1, "ColorSwatch");

    let toggled = press(id, Key::Char(' '), |ui| {
        under_root(ui, |ui| {
            let toggle = Checkbox::new(false).id(id).show(ui);
            toggle.on_change(ui, |on| on);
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
            let combo = ComboBox::new(&options[0], options).id(id).show(ui);
            combo.on_change(ui, |option| option);
        });
        listed |= ComboBoxList::is_open(ui, id);
    });
    assert!(listed, "ComboBox: Down opens the list");
    assert_eq!(picked, [""; 0], "and picks nothing");

    let mut color = RgbaF32::WHITE;
    let mut opened = false;
    press(id, Key::Enter, |ui: &mut Ui| {
        under_root(ui, |ui| {
            ColorButton::new(ColorPicker::new(&mut color))
                .id(id)
                .show(ui);
        });
        opened |= ColorButton::is_open(ui, id);
    });
    assert!(opened, "ColorButton");

    let mut ratio = SplitSize::HALF;
    press(id.with("divider"), Key::End, |ui: &mut Ui| {
        under_root(ui, |ui| {
            Splitter::row(&mut ratio)
                .id(id)
                .size((200.0, 50.0))
                .show(ui, |_, _| {});
        });
    });
    // End sends the seam past the last free pixel, which clamps to the whole span; the arranged
    // ratio read back next frame is `first / (first + 0)`.
    assert_eq!(ratio, SplitSize::Ratio(1.0), "Splitter");

    let stepped = press(id, Key::ArrowRight, |ui| {
        under_arrows(ui, |ui| {
            let slider = Slider::new(50.0, 0.0..=100.0).id(id).show(ui);
            slider.on_commit(ui, |value| value);
        });
    });
    assert_eq!(stepped, [51.0], "Slider: a hundredth of the range");

    let mut coords = ColorCoords::from_color(RgbaF32::srgb(0.5, 0.25, 0.25), ColorModel::Hsv, 0.0);
    let before = coords.saturation();
    press(id, Key::ArrowRight, |ui: &mut Ui| {
        under_arrows(ui, |ui| {
            ColorField::new(&mut coords).id(id).show(ui);
        });
    });
    assert_eq!(coords.saturation(), before + UNIT_STEP, "ColorField");

    let mut color = RgbaF32::WHITE;
    press(id, Key::ArrowLeft, |ui: &mut Ui| {
        under_arrows(ui, |ui| {
            ColorStrip::alpha(&mut color).id(id).show(ui);
        });
    });
    assert_eq!(color.a, 1.0 - UNIT_STEP, "ColorStrip");
}
