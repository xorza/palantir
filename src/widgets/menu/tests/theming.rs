//! Row pitch, the shortcut gutter, separators, radius, and per-instance overrides of each.

use std::time::Duration;

use glam::Vec2;

use crate::host::harness::Harness;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::size::Size;
use crate::primitives::geometry::spacing::Spacing;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::shortcut::Shortcut;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::material::Material;
use crate::scene::layer::Layer;
use crate::shape::paint::closed_paint::ClosedPaint;
use crate::shape::paint::lowered_brush::LoweredBrush;
use crate::shape::record::ShapeRecord;
use crate::text::font_family::FontFamily;
use crate::theme::Theme;
use crate::theme::color_scheme::ColorScheme;
use crate::theme::look::slot_defaults::SlotDefaults;
use crate::theme::menu::MenuTheme;
use crate::theme::menu::menu_item::MenuItemTheme;
use crate::theme::separator::SeparatorTheme;
use crate::theme::text_style_overrides::TextStyleOverrides;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::menu::Menu;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::menu::menu_separator::MenuSeparator;
use crate::widgets::menu::tests::support::{MenuRow, SURFACE, menu_body, menu_rows, trigger_id};

/// `menu.gap` is the row pitch, `menu.item.gap` the label-to-shortcut floor; each moves only its
/// own axis.
#[test]
fn theme_gaps_drive_row_pitch_and_shortcut_gutter() {
    fn menu(ui: &mut Ui) {
        Menu::for_id(trigger_id()).show(ui, |ui| {
            MenuItem::new("Copy").shortcut(Shortcut::ctrl('C')).show(ui);
            MenuItem::new("Paste").show(ui);
        });
    }

    let mut h = Harness::mono(SURFACE);
    // Hug the content, or the theme's 160 px floor absorbs the widened gutter.
    h.ui_mut().theme_mut().menu.min_width = 0.0;
    h.command(|commands| Menu::open_at(commands, trigger_id(), Vec2::new(20.0, 20.0)));
    h.frame(menu);
    let before = menu_rows(&h, trigger_id());
    assert_eq!(before.len(), 2, "two rows recorded");

    h.ui_mut().theme_mut().menu.gap += 6.0;
    h.ui_mut().theme_mut().menu.item.gap += 10.0;
    h.frame(menu);
    let after = menu_rows(&h, trigger_id());

    for (i, (a, b)) in after.iter().zip(&before).enumerate() {
        assert_eq!(a.rect.size.w - b.rect.size.w, 10.0, "row {i} width");
        assert_eq!(a.rect.size.h, b.rect.size.h, "row {i} height");
    }
    let pitch_before = before[1].rect.min.y - before[0].rect.min.y;
    let pitch_after = after[1].rect.min.y - after[0].rect.min.y;
    assert_eq!(
        pitch_after - pitch_before,
        6.0,
        "row pitch grows by the menu gap delta",
    );

    // A caller's gap wins over the item theme's: `0.0` takes the whole themed gutter out.
    h.frame(|ui| {
        Menu::for_id(trigger_id()).show(ui, |ui| {
            MenuItem::new("Copy")
                .shortcut(Shortcut::ctrl('C'))
                .gap(0.0)
                .show(ui);
        });
    });
    let flush = menu_rows(&h, trigger_id());
    let item_gap = h.ui().theme().menu.item.gap;
    assert_eq!(
        after[0].rect.size.w - flush[0].rect.size.w,
        item_gap,
        "caller gap"
    );
}

/// An explicit `.gap(0.0)` differs from never setting one: flush rows at `0.0`, the theme gap
/// otherwise.
#[test]
fn an_explicit_zero_gap_beats_the_theme_default() {
    fn rows(h: &mut Harness, gap: Option<f32>) -> Vec<MenuRow> {
        h.frame(|ui| {
            let mut menu = Menu::for_id(trigger_id());
            if let Some(g) = gap {
                menu = menu.gap(g);
            }
            menu.show(ui, |ui| {
                MenuItem::new("Copy").show(ui);
                MenuItem::new("Paste").show(ui);
            });
        });
        menu_rows(h, trigger_id())
    }

    let mut h = Harness::mono(SURFACE);
    h.ui_mut().theme_mut().menu.gap = 7.0;
    h.command(|commands| Menu::open_at(commands, trigger_id(), Vec2::new(20.0, 20.0)));

    let unset = rows(&mut h, None);
    assert_eq!(unset.len(), 2);
    let unset_pitch = unset[1].rect.min.y - unset[0].rect.min.y;
    assert_eq!(unset_pitch, unset[0].rect.size.h + 7.0, "themed pitch");

    let zeroed = rows(&mut h, Some(0.0));
    let zero_pitch = zeroed[1].rect.min.y - zeroed[0].rect.min.y;
    assert_eq!(zero_pitch, zeroed[0].rect.size.h, "explicit 0.0 pitch");
    assert_ne!(unset_pitch, zero_pitch);

    let wide = rows(&mut h, Some(20.0));
    let wide_pitch = wide[1].rect.min.y - wide[0].rect.min.y;
    assert_eq!(
        wide_pitch,
        wide[0].rect.size.h + 20.0,
        "explicit 20.0 pitch",
    );
}

/// `MenuSeparator` wears `menu.separator`, never `theme.separator`.
#[test]
fn menu_separator_theme_drives_rule_geometry_and_color() {
    fn menu(ui: &mut Ui) {
        Menu::for_id(trigger_id()).show(ui, |ui| {
            MenuItem::new("Copy").show(ui);
            MenuSeparator::new().show(ui);
            MenuItem::new("Paste").show(ui);
        });
    }

    let mut h = Harness::mono(SURFACE);
    let rule = RgbaF32::hex(0xff00ff);
    h.ui_mut().theme_mut().menu.separator = SeparatorTheme {
        color: rule,
        thickness: 3.0,
        margin: Spacing::xy(0.0, 7.0),
    };
    h.ui_mut().theme_mut().separator.thickness = 11.0;
    h.ui_mut().theme_mut().separator.color = RgbaF32::hex(0x00ff00);

    h.command(|commands| Menu::open_at(commands, trigger_id(), Vec2::new(20.0, 20.0)));
    h.frame(menu);
    let rows = menu_rows(&h, trigger_id());
    assert_eq!(rows.len(), 3, "two rows plus the separator between them");
    let [first, separator, second] = [rows[0], rows[1], rows[2]];

    assert_eq!(separator.rect.size.h, 3.0, "thickness is the rule's height");
    assert_eq!(
        separator.rect.min.y - first.rect.max().y,
        7.0,
        "margin.top clears the row above",
    );
    assert_eq!(
        second.rect.min.y - separator.rect.max().y,
        7.0,
        "margin.bottom clears the row below",
    );

    let chrome = h
        .ui()
        .tree(Layer::Menu)
        .chrome(separator.node)
        .expect("separator chrome");
    let LoweredBrush::Solid(fill) = chrome.fill else {
        panic!("the menu rule paints a solid fill");
    };
    assert_eq!(fill, rule.to_f16(), "rule color comes off the menu");
}

/// A live row's hint takes the theme's shortcut ink; a disabled row's dims with its label, and a
/// hovered row's lights with its label.
#[test]
fn a_disabled_rows_hint_dims_with_its_label() {
    let rows = [WidgetId::from_hash("live"), WidgetId::from_hash("dead")];
    let menu = |ui: &mut Ui| {
        Menu::for_id(trigger_id()).show(ui, |ui| {
            for (id, disabled) in rows.into_iter().zip([false, true]) {
                MenuItem::new("Copy")
                    .id(id)
                    .disabled(disabled)
                    .shortcut_hint(Shortcut::ctrl('C'))
                    .show(ui);
            }
        });
    };
    let mut h = Harness::mono(SURFACE);
    let theme = h.ui_mut().theme_mut();
    theme.menu.item.shortcut = TextStyleOverrides::NONE
        .with_color(RgbaF32::hex(0x00ff00))
        .with_family(FontFamily::MONO);
    theme.menu.item.unselected.disabled.text = theme
        .menu
        .item
        .unselected
        .disabled
        .text
        .with_color(RgbaF32::hex(0xff00ff));
    theme.menu.item.unselected.hovered.text = theme
        .menu
        .item
        .unselected
        .hovered
        .text
        .with_color(RgbaF32::hex(0x0000ff));
    h.command(|commands| Menu::open_at(commands, trigger_id(), Vec2::new(20.0, 20.0)));
    h.frame(menu);
    h.frame(menu);
    let text_of = |h: &Harness, id: WidgetId| {
        let node = h.ui().forest().node_for_widget_id(Layer::Menu, id);
        h.ui()
            .tree(Layer::Menu)
            .shapes_of(node)
            .find_map(|shape| match shape {
                ShapeRecord::Text { color, font, .. } => Some((*color, font.family)),
                _ => None,
            })
            .expect("one text shape")
    };
    let hint_color = |h: &Harness, id: WidgetId| text_of(h, id.with("shortcut")).0;
    for row in rows {
        let (hint, label) = (
            text_of(&h, row.with("shortcut")),
            text_of(&h, row.with("label")),
        );
        assert_ne!(hint.1, label.1, "the hint's own face");
    }
    assert_eq!(
        text_of(&h, rows[0].with("shortcut")).1,
        text_of(&h, rows[1].with("shortcut")).1,
        "one face, live or disabled"
    );
    assert_eq!(
        hint_color(&h, rows[0]),
        RgbaF32::hex(0x00ff00).to_f16(),
        "live"
    );
    assert_eq!(
        hint_color(&h, rows[1]),
        RgbaF32::hex(0xff00ff).to_f16(),
        "disabled"
    );
    let live = h.rect(rows[0]).expect("the live row arranged").center();
    h.hover(live);
    h.frame(menu);
    h.frame(menu);
    // Two frames a 100 ms step apart pass the row's 120 ms hover ease, so the hint reads the
    // settled look.
    for _ in 0..2 {
        h.advance(Duration::from_millis(100));
        h.frame(menu);
    }
    assert_eq!(
        hint_color(&h, rows[0]),
        RgbaF32::hex(0x0000ff).to_f16(),
        "hovered"
    );
}

/// `.style(...)` beats the global slot on every menu widget and writes nothing back; theme
/// `padding`/`margin` fill where the builder was silent and an explicit value wins.
#[test]
fn per_instance_style_overrides_global_menu_theme() {
    let custom = MenuTheme {
        padding: Spacing::all(13.0),
        min_width: 220.0,
        item: MenuItemTheme {
            defaults: SlotDefaults {
                padding: Spacing::all(9.0),
                margin: Spacing::xy(2.0, 6.0),
                ..Theme::stock(ColorScheme::Dark).menu.item.defaults
            },
            ..Theme::stock(ColorScheme::Dark).menu.item
        },
        separator: SeparatorTheme {
            thickness: 5.0,
            ..Theme::stock(ColorScheme::Dark).separator
        },
        material: Some(Material::frosted(7.0)),
        ..Theme::stock(ColorScheme::Dark).menu
    };

    let mut h = Harness::mono(SURFACE);
    h.command(|commands| Menu::open_at(commands, trigger_id(), Vec2::new(20.0, 20.0)));
    h.frame(|ui| {
        Menu::for_id(trigger_id()).style(&custom).show(ui, |ui| {
            MenuItem::new("Copy").style(&custom.item).show(ui);
            MenuSeparator::new().style(&custom.separator).show(ui);
            MenuItem::new("Bare")
                .style(&custom.item)
                .padding(Spacing::ZERO)
                .margin(Spacing::ZERO)
                .show(ui);
        });
    });

    let body = menu_body(&h, trigger_id());
    let rows = menu_rows(&h, trigger_id());
    let tree = h.ui().tree(Layer::Menu);
    let layout = tree.records.layout();
    // Recorded padding is the styled 13 plus the panel's 1 px stroke, which `Tree` folds in.
    assert_eq!(
        layout[body.idx()].padding,
        Spacing::all(14.0),
        "panel padding"
    );
    assert_eq!(
        h.ui().plane_layout(Layer::Menu).rect[body.idx()].size.w,
        220.0,
        "width floor"
    );
    assert_eq!(
        layout[rows[0].node.idx()].padding,
        Spacing::all(9.0),
        "row padding"
    );
    assert_eq!(
        layout[rows[0].node.idx()].margin,
        Spacing::xy(2.0, 6.0),
        "row margin"
    );
    assert_eq!(rows[1].rect.size.h, 5.0, "rule thickness");
    // The style's material draws under its panel, as the first shape of the menu's frame.
    let frame = h
        .node_of(Menu::menu_id(trigger_id()).with("frame"))
        .expect("the menu wears its style's material in a frame")
        .node;
    let first = tree.records.shape_span()[frame.idx()].start;
    let ShapeRecord::Closed {
        paint: ClosedPaint::Fill(paint),
        ..
    } = &tree.shapes.records[first as usize]
    else {
        panic!("the frame's first shape is the panel");
    };
    let worn = paint
        .material
        .expect("the panel's shape wears the material");
    assert_eq!(
        worn.capture.sigma, 7.0,
        "the style's material, not the global one"
    );
    assert_eq!(
        layout[rows[2].node.idx()].padding,
        Spacing::ZERO,
        "explicit row padding wins over the theme's 9"
    );
    assert_eq!(
        layout[rows[2].node.idx()].margin,
        Spacing::ZERO,
        "explicit row margin wins over the theme's 2/6"
    );

    let default = Theme::stock(ColorScheme::Dark).menu;
    let global = &h.ui().theme().menu;
    assert_eq!(global.padding, default.padding);
    assert_eq!(global.min_width, default.min_width);
    assert_eq!(global.item.defaults.padding, default.item.defaults.padding);
    assert_eq!(global.separator.thickness, default.separator.thickness);
}

/// The menu body takes its box from [`Configure`] (including `margin`) and its panel from
/// `chrome`; an explicit `.id(...)` beats the id derived from the trigger.
#[test]
fn explicit_zero_padding_and_minimum_override_menu_theme() {
    let mut h = Harness::mono(SURFACE);
    h.command(|commands| Menu::open_at(commands, trigger_id(), Vec2::new(60.0, 60.0)));
    h.frame(|ui| {
        Menu::for_id(trigger_id())
            .chrome(Chrome::NONE)
            .padding(Spacing::ZERO)
            .margin(Spacing::all(5.0))
            .min_size(Size::ZERO)
            .show(ui, |_| {});
    });

    let derived = Menu::menu_id(trigger_id());
    let menu = h.node_of(derived).expect("context menu body node");
    assert_eq!(menu.plane.layer, Layer::Menu);
    let tree = h.ui().tree(Layer::Menu);
    let idx = menu.node.idx();
    assert_eq!(tree.records.layout()[idx].padding, Spacing::ZERO);
    assert_eq!(tree.records.layout()[idx].margin, Spacing::all(5.0));
    assert_eq!(tree.bounds(menu.node).min_size, Size::ZERO);
    assert!(
        tree.chrome(menu.node).is_none(),
        "the caller's empty chrome wins over the theme's panel"
    );
    assert_eq!(
        h.node_of(derived.with("frame")),
        None,
        "and wears none of the theme's material"
    );

    let explicit = WidgetId::from_hash("my-own-menu-body");
    let mut h = Harness::mono(SURFACE);
    h.command(|commands| Menu::open_at(commands, trigger_id(), Vec2::new(60.0, 60.0)));
    h.frame(|ui| {
        Menu::for_id(trigger_id()).id(explicit).show(ui, |_| {});
    });
    assert_eq!(
        h.node_of(explicit).map(|at| at.plane.layer),
        Some(Layer::Menu),
        "an explicit id must reach the recorded menu body",
    );
    assert_eq!(
        h.node_of(derived),
        None,
        "the trigger-derived id must not also be recorded",
    );
}

/// Every widget constructor is `#[track_caller]`: two separators on two lines take two ids.
#[test]
fn separators_take_their_call_site_ids() {
    use crate::widgets::panel::Panel;

    let mut h = Harness::mono(SURFACE);
    let ids = h.frame_value(|ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("seps"))
            .show(ui, |ui| {
                let first = MenuSeparator::new().show(ui).id;
                let second = MenuSeparator::new().show(ui).id;
                (first, second)
            })
            .inner
    });
    assert_ne!(ids.0, ids.1);
    assert_ne!(ids.1, ids.0.with(1), "not an occurrence of the first");
}

/// The pick wears the item theme's selected pack and the other rows its unselected one, read off
/// the label ink of each row.
#[test]
fn the_picked_row_wears_the_selected_look() {
    let rows = [WidgetId::from_hash("one"), WidgetId::from_hash("two")];
    let menu = |ui: &mut Ui| {
        Menu::for_id(trigger_id()).show(ui, |ui| {
            for (id, picked) in rows.into_iter().zip([false, true]) {
                MenuItem::new("Row").id(id).selected(picked).show(ui);
            }
        });
    };
    let mut h = Harness::mono(SURFACE);
    let theme = h.ui_mut().theme_mut();
    for (pack, ink) in [
        (&mut theme.menu.item.unselected, 0x00ff00),
        (&mut theme.menu.item.selected, 0xff00ff),
    ] {
        pack.normal.text = pack.normal.text.with_color(RgbaF32::hex(ink));
    }
    h.command(|commands| Menu::open_at(commands, trigger_id(), Vec2::new(20.0, 20.0)));
    h.frame(menu);
    h.frame(menu);
    let label_color = |h: &Harness, id: WidgetId| {
        let node = h
            .ui()
            .forest()
            .node_for_widget_id(Layer::Menu, id.with("label"));
        h.ui()
            .tree(Layer::Menu)
            .shapes_of(node)
            .find_map(|shape| match shape {
                ShapeRecord::Text { color, .. } => Some(*color),
                _ => None,
            })
            .expect("the label records one text shape")
    };
    assert_eq!(label_color(&h, rows[0]), RgbaF32::hex(0x00ff00).to_f16());
    assert_eq!(label_color(&h, rows[1]), RgbaF32::hex(0xff00ff).to_f16());
}

/// Every row keeps the check gutter left of its label; a checked row ticks it in its label's ink
/// at the theme's points scaled by `check_size`, a picked row in the picked ink, a plain one
/// paints nothing. `check_size` and `check_gap` each move the label by their own delta, and
/// `check_width` is the tick's stroke.
#[test]
fn checked_and_picked_rows_tick_the_gutter_every_row_keeps() {
    use crate::shape::geometry::stroke_geometry::StrokeGeometry;

    let rows = [
        WidgetId::from_hash("off"),
        WidgetId::from_hash("on"),
        WidgetId::from_hash("picked"),
    ];
    let menu = |ui: &mut Ui| {
        Menu::for_id(trigger_id()).show(ui, |ui| {
            for (id, (checked, picked)) in
                rows.into_iter()
                    .zip([(false, false), (true, false), (false, true)])
            {
                MenuItem::new("Row")
                    .id(id)
                    .checked(checked)
                    .selected(picked)
                    .show(ui);
            }
        });
    };
    let ink = RgbaF32::hex(0x00ff00);
    let picked_ink = RgbaF32::hex(0xff00ff);
    let mut h = Harness::mono(SURFACE);
    let item = &mut h.ui_mut().theme_mut().menu.item;
    item.unselected.normal.text = item.unselected.normal.text.with_color(ink);
    item.selected.normal.text = item.selected.normal.text.with_color(picked_ink);
    assert_eq!(item.check_size, 14.0, "the stock gutter is Body 14");
    h.command(|commands| Menu::open_at(commands, trigger_id(), Vec2::new(20.0, 20.0)));
    h.frame(menu);
    h.frame(menu);

    let ticks = |h: &Harness, row: WidgetId, ink: RgbaF32| -> Vec<Vec<Vec2>> {
        let width = h.ui().theme().menu.item.check_width;
        let node = h
            .ui()
            .forest()
            .node_for_widget_id(Layer::Menu, row.with("check"));
        let store = h.ui().record_store();
        h.ui()
            .tree(Layer::Menu)
            .shapes_of(node)
            .map(|shape| match shape {
                ShapeRecord::Stroke {
                    geometry: StrokeGeometry::Polyline(polyline),
                    stroke,
                } => {
                    assert_eq!(stroke.color, ink.to_f16(), "the tick takes the label's ink");
                    assert_eq!(stroke.width, width);
                    store.polyline_points[polyline.points.range()].to_vec()
                }
                other => panic!("the gutter holds the tick alone, not {other:?}"),
            })
            .collect()
    };
    // Label inset from its row: the row's left padding, the gutter, then the gap after it.
    let label_inset = |h: &Harness, row: WidgetId| {
        let label = h.rect(row.with("label")).expect("label arranged");
        label.min.x - h.rect(row).expect("row arranged").min.x
    };
    let item = h.ui().theme().menu.item.clone();
    let inset = item.defaults.padding.left() + 14.0 + item.check_gap;

    assert_eq!(
        ticks(&h, rows[0], ink),
        Vec::<Vec<Vec2>>::new(),
        "a plain row paints no tick"
    );
    // Stock points in 14ths of the side, at 14 px: (2.5, 7.5), (5.5, 10.5), (11.5, 3.5).
    let stock_tick = vec![vec![
        Vec2::new(2.5, 7.5),
        Vec2::new(5.5, 10.5),
        Vec2::new(11.5, 3.5),
    ]];
    assert_eq!(ticks(&h, rows[1], ink), stock_tick, "checked");
    assert_eq!(ticks(&h, rows[2], picked_ink), stock_tick, "picked");
    for row in rows {
        assert_eq!(label_inset(&h, row), inset, "row {row:?} keeps the gutter");
        let gutter = h.rect(row.with("check")).expect("gutter arranged");
        assert_eq!(gutter.size, Size::new(14.0, 14.0));
        let label = h.rect(row.with("label")).expect("label arranged");
        assert_eq!(
            gutter.center().y,
            label.center().y,
            "the tick centers on the label"
        );
    }

    // Twice the side: twice each point, and the label moves by the 14 px the gutter grew.
    h.ui_mut().theme_mut().menu.item.check_size = 28.0;
    h.frame(menu);
    assert_eq!(
        ticks(&h, rows[1], ink)[0],
        vec![
            Vec2::new(5.0, 15.0),
            Vec2::new(11.0, 21.0),
            Vec2::new(23.0, 7.0)
        ],
    );
    assert_eq!(label_inset(&h, rows[0]), inset + 14.0);

    // The gap moves the label alone, the tick staying where it was.
    h.ui_mut().theme_mut().menu.item.check_gap += 5.0;
    h.frame(menu);
    assert_eq!(label_inset(&h, rows[0]), inset + 14.0 + 5.0);
    assert_eq!(ticks(&h, rows[1], ink)[0][0], Vec2::new(5.0, 15.0));

    // `ticks` holds the stroke to the theme's width: 2 px stock, then 3 px.
    assert_eq!(item.check_width, 2.0);
    h.ui_mut().theme_mut().menu.item.check_width = 3.0;
    h.frame(menu);
    assert_eq!(ticks(&h, rows[1], ink).len(), 1);
}
