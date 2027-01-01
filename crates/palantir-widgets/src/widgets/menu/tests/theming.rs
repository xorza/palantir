//! Row pitch, the shortcut gutter, separators, radius, and per-instance overrides of each.

use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use std::time::Duration;

use glam::Vec2;

use crate::theme::Theme;
use crate::widgets::block::Block;
use crate::widgets::menu::Menu;
use crate::widgets::menu::menu_item::MenuItem;
use crate::widgets::menu::menu_item_theme::MenuItemTheme;
use crate::widgets::menu::menu_separator::MenuSeparator;
use crate::widgets::menu::menu_theme::MenuTheme;
use crate::widgets::menu::tests::support::{SURFACE, TRIGGER_ID};
use crate::widgets::separator::separator_theme::SeparatorTheme;
use palantir_core::{
    Chrome, Configure, FontFamily, Material, Rect, RgbaF32, Shortcut, Size, SlotDefaults, Spacing,
    SrgbaU8, TextStyleOverrides, WidgetId,
};
use palantir_host::Harness;
use palantir_render::{DrawnPaint, DrawnPath};

/// A window in `theme` with a menu of `rows` open.
fn open(theme: Theme, rows: impl Fn(&mut Ui)) -> Harness {
    let mut h = harness_kit::themed(SURFACE, theme);
    h.command(|commands| Menu::open_at(commands, TRIGGER_ID, Vec2::new(20.0, 20.0)));
    h.prime(2, |ui| {
        Menu::for_id(TRIGGER_ID).show(ui, &rows);
    });
    h
}

/// `menu.gap` is the row pitch, `menu.item.gap` the label-to-shortcut floor; each moves only its
/// own axis.
#[test]
fn theme_gaps_drive_row_pitch_and_shortcut_gutter() {
    let ids = ["copy", "paste"].map(WidgetId::from_hash);
    let rows = |gap: f32, item_gap: f32| {
        let mut theme = harness_kit::theme();
        // Hug the content, or the theme's 160 px floor absorbs the widened gutter.
        theme.widgets.menu.min_width = 0.0;
        theme.widgets.menu.gap += gap;
        theme.widgets.menu.item.gap += item_gap;
        let h = open(theme, |ui| {
            let copy = MenuItem::new("Copy").id(ids[0]);
            copy.shortcut(Shortcut::ctrl('C')).show(ui);
            MenuItem::new("Paste").id(ids[1]).show(ui);
        });
        ids.map(|id| h.layout_rect(id).expect("a row"))
    };
    let before = rows(0.0, 0.0);
    let after = rows(6.0, 10.0);

    for (i, (a, b)) in after.iter().zip(&before).enumerate() {
        assert_eq!(a.size.w - b.size.w, 10.0, "row {i} width");
        assert_eq!(a.size.h, b.size.h, "row {i} height");
    }
    let pitch = |rows: [Rect; 2]| rows[1].min.y - rows[0].min.y;
    assert_eq!(
        pitch(after) - pitch(before),
        6.0,
        "row pitch grows by the menu gap delta",
    );
}

/// `MenuSeparator` wears `menu.separator`, never `theme.separator`.
#[test]
fn menu_separator_theme_drives_rule_geometry_and_color() {
    let ids = ["copy", "rule", "paste"].map(WidgetId::from_hash);
    let rule = RgbaF32::hex(0xff00ff);
    let mut theme = harness_kit::theme();
    theme.widgets.menu.separator = SeparatorTheme {
        color: rule,
        thickness: 3.0,
        margin: Spacing::xy(0.0, 7.0),
    };
    theme.widgets.separator.thickness = 11.0;
    theme.widgets.separator.color = RgbaF32::hex(0x00ff00);
    let h = open(theme, |ui| {
        MenuItem::new("Copy").id(ids[0]).show(ui);
        MenuSeparator::new().id(ids[1]).show(ui);
        MenuItem::new("Paste").id(ids[2]).show(ui);
    });
    let [first, separator, second] = ids.map(|id| h.layout_rect(id).expect("a row"));

    assert_eq!(separator.size.h, 3.0, "thickness is the rule's height");
    assert_eq!(
        separator.min.y - first.max().y,
        7.0,
        "margin.top clears the row above",
    );
    assert_eq!(
        second.min.y - separator.max().y,
        7.0,
        "margin.bottom clears the row below",
    );
    assert_eq!(
        h.face(ids[1]).map(|face| face.fill),
        Some(rule.to_srgba8()),
        "rule color comes off the menu"
    );
}

/// A live row's hint takes the theme's shortcut ink; a disabled row's dims with its label, and a
/// hovered row's lights with its label.
#[test]
fn a_disabled_rows_hint_dims_with_its_label() {
    let rows = [WidgetId::from_hash("live"), WidgetId::from_hash("dead")];
    let menu = |ui: &mut Ui| {
        Menu::for_id(TRIGGER_ID).show(ui, |ui| {
            for (id, disabled) in rows.into_iter().zip([false, true]) {
                MenuItem::new("Copy")
                    .id(id)
                    .disabled(disabled)
                    .shortcut_hint(Shortcut::ctrl('C'))
                    .show(ui);
            }
        });
    };
    let mut theme = harness_kit::theme();
    let item = &mut theme.widgets.menu.item;
    item.shortcut = TextStyleOverrides::NONE
        .with_color(RgbaF32::hex(0x00ff00))
        .with_family(FontFamily::MONO);
    for (look, ink) in [
        (&mut item.unselected.disabled, 0xff00ff),
        (&mut item.unselected.hovered, 0x0000ff),
    ] {
        look.text = look.text.with_color(RgbaF32::hex(ink));
    }
    let mut h = harness_kit::themed(SURFACE, theme);
    h.command(|commands| Menu::open_at(commands, TRIGGER_ID, Vec2::new(20.0, 20.0)));
    h.frame(menu);
    h.frame(menu);
    let family = |h: &Harness, id: WidgetId| h.words(id).font.family;
    let hint_color = |h: &Harness, id: WidgetId| h.words(id.with("shortcut")).color;
    for row in rows {
        assert_eq!(family(&h, row.with("shortcut")), FontFamily::MONO);
        assert_ne!(family(&h, row.with("label")), FontFamily::MONO);
    }
    assert_eq!(
        hint_color(&h, rows[0]),
        RgbaF32::hex(0x00ff00).to_srgba8(),
        "live"
    );
    assert_eq!(
        hint_color(&h, rows[1]),
        RgbaF32::hex(0xff00ff).to_srgba8(),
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
        RgbaF32::hex(0x0000ff).to_srgba8(),
        "hovered"
    );
}

/// `.style(...)` beats the global slot on every menu widget and writes nothing back; theme
/// `padding`/`margin` fill where the builder was silent and an explicit value wins.
#[test]
fn per_instance_style_overrides_global_menu_theme() {
    let mut global = harness_kit::theme();
    global.widgets.menu.material = None;
    let stock = &global.widgets.menu;
    let custom = MenuTheme {
        padding: Spacing::all(13.0),
        gap: 0.0,
        min_width: 220.0,
        item: MenuItemTheme {
            defaults: SlotDefaults {
                padding: Spacing::all(9.0),
                margin: Spacing::xy(2.0, 6.0),
                ..stock.item.defaults
            },
            ..stock.item.clone()
        },
        separator: SeparatorTheme {
            thickness: 5.0,
            margin: Spacing::ZERO,
            ..global.widgets.separator.clone()
        },
        material: Some(Material::frosted(7.0)),
        ..stock.clone()
    };
    let ids = ["copy", "rule", "bare"].map(WidgetId::from_hash);
    let menu = Menu::menu_id(TRIGGER_ID);
    let show = |ui: &mut Ui, styled: bool| {
        let of = |id: usize| ids[id].with(styled);
        let menu = Menu::for_id(TRIGGER_ID).style(styled.then_some(&custom));
        menu.show(ui, |ui| {
            let item = styled.then_some(&custom.item);
            let separator = styled.then_some(&custom.separator);
            MenuItem::new("Copy").id(of(0)).style(item).show(ui);
            MenuSeparator::new().id(of(1)).style(separator).show(ui);
            MenuItem::new("Bare")
                .id(of(2))
                .style(item)
                .padding(Spacing::ZERO)
                .margin(Spacing::ZERO)
                .show(ui);
        });
    };
    let mut h = harness_kit::themed(SURFACE, global.clone());
    h.command(|commands| Menu::open_at(commands, TRIGGER_ID, Vec2::new(20.0, 20.0)));
    h.frame(|ui| show(ui, true));

    let body = h.layout_rect(menu).expect("the menu");
    let [copy, rule, bare] = ids.map(|id| h.layout_rect(id.with(true)).expect("a row"));
    assert_eq!(body.size.w, 220.0, "width floor");
    // The styled 13 and the panel's 1 px stroke, then the row's margin.
    assert_eq!(copy.min - body.min, Vec2::new(14.0 + 2.0, 14.0 + 6.0));
    assert_eq!(copy.size.w, 220.0 - 2.0 * (14.0 + 2.0));
    assert_eq!(rule.min.y - copy.max().y, 6.0, "the row's margin below");
    assert_eq!(rule.size.h, 5.0, "rule thickness");
    // No padding and no margin of its own: as wide as the panel's inside, and a text line less than
    // the styled row by its 9 px on two edges.
    assert_eq!(bare.min, Vec2::new(body.min.x + 14.0, rule.max().y));
    assert_eq!(bare.size.w, 220.0 - 2.0 * 14.0);
    assert_eq!(copy.size.h - bare.size.h, 2.0 * 9.0);
    // The style's material, where the theme's menu wears none.
    let wears = |h: &Harness, by: WidgetId| {
        let drawn = h.drawn_by(by).into_iter();
        let boxes = drawn.filter_map(|drawn| match drawn.paint {
            DrawnPaint::Box { has_material, .. } => Some(has_material),
            _ => None,
        });
        boxes.collect::<Vec<_>>()
    };
    assert_eq!(wears(&h, menu.with("frame")), [true]);

    // The next menu with no style takes the theme's.
    h.frame(|ui| show(ui, false));
    let plain = h.layout_rect(menu).expect("the menu");
    let [copy, rule, _] = ids.map(|id| h.layout_rect(id.with(false)).expect("a row"));
    let theme = &global.widgets.menu;
    let edge = theme.padding.left() + theme.panel.paint.border.width;
    assert_eq!(plain.size.w, theme.min_width);
    assert_eq!(
        copy.min.x - plain.min.x,
        edge + theme.item.defaults.margin.left()
    );
    assert_eq!(rule.size.h, theme.separator.thickness);
    assert_eq!(wears(&h, menu), [false]);
}

/// The menu body takes its box from [`Configure`] (including `margin`) and its panel from
/// `chrome`; an explicit `.id(...)` beats the id derived from the trigger.
#[test]
fn explicit_zero_padding_and_minimum_override_menu_theme() {
    let mut h = harness_kit::mono(SURFACE);
    let row = WidgetId::from_hash("row");
    h.command(|commands| Menu::open_at(commands, TRIGGER_ID, Vec2::new(60.0, 60.0)));
    h.frame(|ui| {
        Menu::for_id(TRIGGER_ID)
            .chrome(Chrome::NONE)
            .padding(Spacing::ZERO)
            .margin(5.0)
            .min_size(Size::ZERO)
            .show(ui, |ui| {
                Block::new().id(row).size(10.0).show(ui);
            });
    });

    let derived = Menu::menu_id(TRIGGER_ID);
    // Its margin in from the point it opened at, and no larger than its 10 px row.
    let want = Some(Rect::new(65.0, 65.0, 10.0, 10.0));
    assert_eq!(h.layout_rect(derived), want);
    assert_eq!(h.layout_rect(row), want);
    assert_eq!(
        h.drawn_by(derived),
        [],
        "the caller's empty chrome wins over the theme's panel"
    );
    assert_eq!(
        h.rect(derived.with("frame")),
        None,
        "and wears none of the theme's material"
    );

    let explicit = WidgetId::from_hash("my-own-menu-body");
    let mut h = harness_kit::mono(SURFACE);
    h.command(|commands| Menu::open_at(commands, TRIGGER_ID, Vec2::new(60.0, 60.0)));
    h.frame(|ui| {
        Menu::for_id(TRIGGER_ID).id(explicit).show(ui, |_| {});
    });
    assert!(
        h.rect(explicit).is_some(),
        "an explicit id must reach the recorded menu body",
    );
    assert_eq!(
        h.rect(derived),
        None,
        "the trigger-derived id must not also be recorded",
    );
}

/// Every widget constructor is `#[track_caller]`: two separators on two lines take two ids.
#[test]
fn separators_take_their_call_site_ids() {
    use crate::widgets::panel::Panel;

    let mut h = harness_kit::mono(SURFACE);
    let ids = h.record_value(|ui| {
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
        Menu::for_id(TRIGGER_ID).show(ui, |ui| {
            for (id, picked) in rows.into_iter().zip([false, true]) {
                MenuItem::new("Row").id(id).selected(picked).show(ui);
            }
        });
    };
    let mut theme = harness_kit::theme();
    let item = &mut theme.widgets.menu.item;
    for (pack, ink) in [
        (&mut item.unselected, 0x00ff00),
        (&mut item.selected, 0xff00ff),
    ] {
        pack.normal.text = pack.normal.text.with_color(RgbaF32::hex(ink));
    }
    let mut h = harness_kit::themed(SURFACE, theme);
    h.command(|commands| Menu::open_at(commands, TRIGGER_ID, Vec2::new(20.0, 20.0)));
    h.frame(menu);
    h.frame(menu);
    let label_color = |id: WidgetId| h.words(id.with("label")).color;
    assert_eq!(label_color(rows[0]), RgbaF32::hex(0x00ff00).to_srgba8());
    assert_eq!(label_color(rows[1]), RgbaF32::hex(0xff00ff).to_srgba8());
}

/// Every row keeps the check gutter left of its label; a checked row ticks it in its label's ink
/// at the theme's points scaled by `check_size`, a picked row in the picked ink, a plain one
/// paints nothing. `check_size` and `check_gap` each move the label by their own delta, and
/// `check_width` is the tick's stroke.
#[test]
fn checked_and_picked_rows_tick_the_gutter_every_row_keeps() {
    /// A tick, its points from the corner of its gutter.
    #[derive(Debug, PartialEq)]
    struct Tick {
        points: Vec<Vec2>,
        width: f32,
        ink: SrgbaU8,
    }

    let rows = ["off", "on", "picked"].map(WidgetId::from_hash);
    let ink = RgbaF32::hex(0x00ff00);
    let picked_ink = RgbaF32::hex(0xff00ff);
    let menu = |edit: fn(&mut MenuItemTheme)| {
        let mut theme = harness_kit::theme();
        let item = &mut theme.widgets.menu.item;
        item.unselected.normal.text = item.unselected.normal.text.with_color(ink);
        item.selected.normal.text = item.selected.normal.text.with_color(picked_ink);
        edit(item);
        open(theme, |ui| {
            let states = [(false, false), (true, false), (false, true)];
            for (id, (checked, picked)) in rows.into_iter().zip(states) {
                let item = MenuItem::new("Row").id(id);
                item.checked(checked).selected(picked).show(ui);
            }
        })
    };
    let ticks = |h: &Harness, row: WidgetId| -> Vec<Tick> {
        let gutter = row.with("check");
        let corner = h.layout_rect(gutter).expect("gutter arranged").min;
        let drawn = h.drawn(gutter).into_iter().map(|drawn| match drawn.paint {
            DrawnPaint::Stroke {
                path: DrawnPath::Points(points),
                width,
                color,
                ..
            } => Tick {
                points: points.into_iter().map(|point| point - corner).collect(),
                width,
                ink: color.to_srgba8(),
            },
            other => panic!("the gutter holds the tick alone, not {other:?}"),
        });
        drawn.collect()
    };
    // Label inset from its row: the row's left padding, the gutter, then the gap after it.
    let label_inset = |h: &Harness, row: WidgetId| {
        let label = h.rect(row.with("label")).expect("label arranged");
        label.min.x - h.rect(row).expect("row arranged").min.x
    };
    let item = harness_kit::theme().widgets.menu.item;
    assert_eq!(item.check_size, 14.0, "the stock gutter is Body 14");
    assert_eq!(item.check_width, 2.0);
    let inset = item.defaults.padding.left() + 14.0 + item.check_gap;

    // Stock points in 14ths of the side, at 14 px: (2.5, 7.5), (5.5, 10.5), (11.5, 3.5).
    let tick = |scale: f32, width: f32, ink: RgbaF32| {
        let points = [(2.5, 7.5), (5.5, 10.5), (11.5, 3.5)];
        Tick {
            points: points.map(|point| Vec2::from(point) * scale).to_vec(),
            width,
            ink: ink.to_srgba8(),
        }
    };
    let h = menu(|_| {});
    assert_eq!(ticks(&h, rows[0]), [], "a plain row paints no tick");
    assert_eq!(ticks(&h, rows[1]), [tick(1.0, 2.0, ink)], "checked");
    assert_eq!(ticks(&h, rows[2]), [tick(1.0, 2.0, picked_ink)], "picked");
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
    let h = menu(|item| item.check_size = 28.0);
    assert_eq!(ticks(&h, rows[1]), [tick(2.0, 2.0, ink)]);
    assert_eq!(label_inset(&h, rows[0]), inset + 14.0);

    // The gap moves the label alone, the tick staying where it was.
    let h = menu(|item| item.check_gap += 5.0);
    assert_eq!(label_inset(&h, rows[0]), inset + 5.0);
    assert_eq!(ticks(&h, rows[1]), [tick(1.0, 2.0, ink)]);

    let h = menu(|item| item.check_width = 3.0);
    assert_eq!(ticks(&h, rows[1]), [tick(1.0, 3.0, ink)]);
}

/// In a row taller than its text the label and the shortcut stand in the middle, the latter in a
/// smaller size of its own.
#[test]
fn a_taller_row_centers_its_parts() {
    let mut theme = harness_kit::theme();
    theme.widgets.menu.item.shortcut.font_size = Some(9.0);
    let mut h = harness_kit::themed(SURFACE, theme);
    h.command(|commands| Menu::open_at(commands, TRIGGER_ID, Vec2::new(20.0, 20.0)));
    let row = WidgetId::from_hash("row");
    h.frame(|ui: &mut Ui| {
        Menu::for_id(TRIGGER_ID).show(ui, |ui| {
            let item = MenuItem::new("Copy").shortcut(Shortcut::ctrl('C')).id(row);
            item.size((200.0, 60.0)).show(ui);
        });
    });
    let middle = h.rect(row).expect("the row arranged").center().y;
    for part in ["lead", "shortcut"] {
        let rect = h.rect(row.with(part)).expect(part);
        assert_eq!(rect.center().y, middle, "{part}");
    }
}
