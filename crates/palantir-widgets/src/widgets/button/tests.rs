use std::cell::Cell;

use glam::{UVec2, Vec2};

use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use crate::theme::Theme;
use crate::widgets::button::Button;
use crate::widgets::button::button_theme::ButtonTheme;
use crate::widgets::glyph::Glyph;
use crate::widgets::panel::Panel;
use crate::widgets::text::Text;
use palantir_core::{
    Align, AnimationSpec, Chrome, ColorScheme, Configure, DragPhase, HAlign, Key, KeyFilter,
    PointerButton, PressState, Rect, RgbaF32, Sense, Shortcut, ShortcutMods, Size, SlotDefaults,
    Spacing, StatefulLook, TextStyleOverrides, TextWrap, VAlign, WidgetId, WidgetLook,
};

/// Two bare buttons in a row: the one with zero spacings of its own takes no room, and the other,
/// by the theme's 8 px of padding and 4 of margin, starts 4 px in and is 2 × 8 on a side.
#[test]
fn explicit_zero_spacing_overrides_theme_spacing() {
    let mut theme = ButtonTheme {
        defaults: SlotDefaults {
            padding: Spacing::all(8.0),
            margin: Spacing::all(4.0),
            ..Theme::stock(ColorScheme::Dark).widgets.button.defaults
        },
        ..Theme::stock(ColorScheme::Dark).widgets.button
    };
    theme.unselected.normal.chrome = Chrome::NONE;

    let mut h = harness_kit::mono(UVec2::new(200, 120));
    let [explicit, inherited] = ["explicit", "inherited"].map(WidgetId::from_hash);
    h.frame(|ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            Button::unlabeled()
                .id(explicit)
                .style(&theme)
                .padding(Spacing::ZERO)
                .margin(Spacing::ZERO)
                .show(ui);
            Button::unlabeled().id(inherited).style(&theme).show(ui);
        });
    });
    assert_eq!(
        [explicit, inherited].map(|id| h.layout_rect(id).unwrap()),
        [Rect::ZERO, Rect::new(4.0, 4.0, 16.0, 16.0)]
    );
}

/// A Button is a Tab stop a click focuses; a focused one is clicked by Space and Enter once per
/// press, while an unfocused or disabled one takes neither. It takes no other key
/// from the app's scope around it: a letter reaches the app, and Enter does not.
#[test]
fn space_and_enter_click_a_focused_button() {
    let id = WidgetId::from_hash("button");
    let record = |disabled: bool| {
        move |ui: &mut Ui<&'static str>| {
            let button = Button::unlabeled().id(id).size((80.0, 30.0));
            button.disabled(disabled).show(ui).on_click(ui, |_| "click");
        }
    };
    let mut h = harness_kit::acting(UVec2::new(200, 80));
    h.frame(record(false));
    h.key(Key::Char(' '));
    assert_eq!(
        h.frame_actions(record(false)),
        [""; 0],
        "unfocused: Space is not a click"
    );

    let at = h.center(id);
    h.click(at);
    assert_eq!(
        h.frame_actions(record(false)),
        ["click"],
        "the click itself"
    );
    assert_eq!(h.window().focused(), Some(id), "a click focuses a button");
    for key in [Key::Char(' '), Key::Enter] {
        h.key(key);
        assert_eq!(
            h.frame_actions(record(false)),
            ["click"],
            "{key:?} clicks it"
        );
        assert_eq!(
            h.frame_actions(record(false)),
            [""; 0],
            "{key:?}: once per press"
        );
    }
    // A key acts by the class the scope takes: Shift keeps Space and Enter in their classes, so
    // they click; Ctrl makes a chord, which the button leaves to the app.
    for (shortcut, clicks) in [
        (
            Shortcut::new(ShortcutMods::SHIFT, Key::Char(' ')),
            &["click"][..],
        ),
        (Shortcut::new(ShortcutMods::SHIFT, Key::Enter), &["click"]),
        (Shortcut::new(ShortcutMods::CTRL, Key::Char(' ')), &[]),
    ] {
        h.key(shortcut);
        assert_eq!(h.frame_actions(record(false)), clicks, "{shortcut:?}");
    }
    let with_keys = |ui: &mut Ui<&'static str>| {
        record(false)(ui);
        ui.on_key(Key::Char('f'), |_| "f");
        ui.on_key(Key::Enter, |_| "enter");
    };
    // With no scope of the app's own, the button's is the only one: a row outside it gets what
    // the button does not take, as the app's scope does.
    for scoped in [true, false] {
        let app = |ui: &mut Ui<&'static str>| {
            if scoped {
                Panel::vstack()
                    .id(WidgetId::from_hash("app"))
                    .input_scope(KeyFilter::ALL)
                    .show(ui, with_keys);
            } else {
                with_keys(ui);
            }
        };
        h.frame(app);
        h.key(Key::Char('f'));
        assert_eq!(
            h.frame_actions(app),
            ["f"],
            "scoped {scoped}: f reaches the app"
        );
        h.key(Key::Enter);
        assert_eq!(
            h.frame_actions(app),
            ["click"],
            "scoped {scoped}: Enter clicks the button, and the app gets none"
        );
    }
    h.frame(record(true));
    h.key(Key::Enter);
    assert_eq!(
        h.frame_actions(record(true)),
        [""; 0],
        "a disabled button takes no key"
    );
}

/// `show_with`'s paint gets the ink of the look the state resolved, in the resting pack or, for a
/// selected button, the selected one. Each look carries a
/// color of its own, so each case names its look; no transition, so a state change shows at once.
#[test]
fn show_with_hands_its_paint_the_states_ink() {
    let inked = |rgb: u32| WidgetLook {
        chrome: Chrome::NONE,
        text: TextStyleOverrides::NONE.with_color(RgbaF32::hex(rgb)),
    };
    let pack = |base: u32| StatefulLook {
        normal: inked(base),
        hovered: inked(base + 1),
        active: inked(base + 2),
        disabled: inked(base + 3),
    };
    let theme = ButtonTheme {
        unselected: pack(0x100),
        selected: pack(0x200),
        gap: 0.0,
        defaults: SlotDefaults {
            transition: AnimationSpec::SNAP,
            ..Theme::stock(ColorScheme::Dark).widgets.button.defaults
        },
    };
    let id = WidgetId::from_hash("button");
    let ink = |selected: bool, disabled: bool| {
        let theme = &theme;
        move |ui: &mut Ui| {
            let mut ink = None;
            Button::unlabeled()
                .id(id)
                .size((80.0, 30.0))
                .style(theme)
                .selected(selected)
                .disabled(disabled)
                .show_with(ui, |_, text| ink = Some(text.color));
            ink.expect("the button paints")
        }
    };
    let mut h = harness_kit::mono(UVec2::new(200, 80));
    assert_eq!(h.record_value(ink(false, false)), RgbaF32::hex(0x100));
    assert_eq!(h.record_value(ink(true, false)), RgbaF32::hex(0x200));
    let at = h.center(id);
    h.hover(at);
    assert_eq!(h.record_value(ink(false, false)), RgbaF32::hex(0x101));
    assert_eq!(h.record_value(ink(true, false)), RgbaF32::hex(0x201));
    assert_eq!(h.record_value(ink(true, true)), RgbaF32::hex(0x203));
}

/// A label wider than its button's `Fixed` width truncates to one line (`TextWrap::Truncate`)
/// rather than overflow or wrap, cut to the 80 px button less 2 × 12 padding and 2 × 1 border:
/// 54 px of room.
#[test]
fn a_label_truncates_to_one_line_in_a_narrow_button() {
    const LABEL: &str = "the quick brown fox";

    let mut h = harness_kit::mono(UVec2::new(400, 400));
    let [button, bare] = ["button", "bare"].map(WidgetId::from_hash);
    h.frame(|ui| {
        Panel::vstack().auto_id().width(80.0).show(ui, |ui| {
            Button::new(LABEL).id(button).show(ui);
            let text = Text::new(LABEL).id(bare);
            text.text_wrap(TextWrap::Truncate).width(54.0).show(ui);
        });
    });
    // One line: the stock 19.203125 px line, its block rounded up to 20 px.
    assert_eq!(h.window().theme().text.line_height(), 19.203_125);
    let label = h.words(button).rect;
    assert_eq!(label.size, Size::new(54.0, 20.0));
    assert_eq!(
        label.size,
        h.words(bare).rect.size,
        "as a text cut to 54 px"
    );
}

/// An icon keeps its square in a narrow button, and the label is cut or wrapped in what is left of
/// the 54 px: less the icon's 19.203125 and the gap of 8, 26.796875.
#[test]
fn an_icon_leaves_the_label_the_rest_of_a_narrow_button() {
    let id = WidgetId::from_hash("button");
    for (wrap, lines) in [(TextWrap::Truncate, 1), (TextWrap::WrapWithOverflow, 2)] {
        let mut h = harness_kit::mono(UVec2::new(400, 400));
        h.frame(|ui| {
            Panel::vstack().auto_id().width(80.0).show(ui, |ui| {
                Button::new("abc def")
                    .icon(Glyph::Painted(&|_, _| ()))
                    .text_wrap(wrap)
                    .id(id)
                    .show(ui);
            });
        });
        let line = h.window().theme().text.line_height();
        let [icon, label] = ["icon", "label"].map(|part| h.layout_rect(id.with(part)).unwrap());
        assert_eq!(icon.size, Size::new(line, line), "{wrap:?}");
        assert_eq!(label.min.x, icon.max().x + 8.0, "{wrap:?}");
        assert!(label.max().x <= 67.0, "{wrap:?}: {label:?}");
        assert_eq!((label.size.h / line).floor(), lines as f32, "{wrap:?}");
    }
}

/// An icon moves the label along the row alone, by what `text_align` leaves it of the icon's
/// 19.203125 and the gap of 8: all at the left, half in the middle, none at the right. Across it
/// the label stands as one with no icon does, at each alignment.
#[test]
fn an_icon_moves_the_label_along_the_row_alone() {
    let ids = ["plain", "iconed"].map(WidgetId::from_hash);
    for (h_align, share) in [
        (HAlign::Auto, 1.0),
        (HAlign::Left, 1.0),
        (HAlign::Center, 0.5),
        (HAlign::Right, 0.0),
    ] {
        for v_align in [VAlign::Auto, VAlign::Top, VAlign::Center, VAlign::Bottom] {
            let mut h = harness_kit::mono(UVec2::new(400, 200));
            h.frame(|ui| {
                for id in ids {
                    let mut button = Button::new("open").id(id).size((200.0, 60.0));
                    if id == ids[1] {
                        button = button.icon(Glyph::Painted(&|_, _| ()));
                    }
                    button.text_align(Align::new(h_align, v_align)).show(ui);
                }
            });
            let corner = |id| h.layout_rect(id).unwrap().min;
            let plain = h.words(ids[0]).rect.min - corner(ids[0]);
            let iconed = corner(ids[1].with("label")) - corner(ids[1]);
            let moved = Vec2::new(share * (19.203_125 + 8.0), 0.0);
            assert_eq!(iconed - plain, moved, "{h_align:?} {v_align:?}");
        }
    }
}

/// A Space under a held left press on the focused button adds no click: the press keeps its
/// gesture, its drag included, and makes its own edge on release.
#[test]
fn an_activation_key_under_a_held_press_keeps_the_gesture() {
    #[derive(Debug, PartialEq)]
    enum Heard {
        Click,
        Drag(DragPhase, Vec2),
    }

    let id = WidgetId::from_hash("button");
    let record = |ui: &mut Ui<Heard>| {
        let button = Button::unlabeled().id(id).size((80.0, 30.0));
        let button = button.sense(Sense::CLICK | Sense::DRAG).show(ui);
        button
            .on_click(ui, |_| Heard::Click)
            .on_drag(ui, PointerButton::Left, |drag| {
                Heard::Drag(drag.phase, drag.travel)
            })
            .left
    };
    let mut h = harness_kit::acting(UVec2::new(200, 80));
    let _ = h.record_value(record);
    let at = h.center(id);
    h.click(at);
    let _ = h.record_value(record);
    assert_eq!(h.window().focused(), Some(id));

    let travel = Vec2::new(10.0, 0.0);
    h.press(at, PointerButton::Left);
    h.drag_to(at + travel);
    let _ = h.record_value(record);
    h.take_actions();
    h.key(Key::Char(' '));
    assert_eq!(
        h.record_value(record),
        PressState::Dragged { travel },
        "the press holds and its drag runs on"
    );
    assert_eq!(h.take_actions(), [], "Space adds no click under it");

    h.release(PointerButton::Left);
    assert_eq!(h.record_value(record), PressState::None);
    assert_eq!(
        h.take_actions(),
        [Heard::Drag(DragPhase::Stopped, travel)],
        "the release ends the drag with no click"
    );
}

/// An icon stands `gap` before the label in a square of its line's height, the two placed together
/// by `text_align` in what the padding leaves: 200 × 40 less 10 on each side is 180 × 20. The label
/// is four of the mono shaper's 8 px characters at 16 px, so the two are `line + 6 + 32` wide.
#[test]
fn an_icon_stands_before_the_label_and_aligns_with_it() {
    let theme = ButtonTheme {
        unselected: StatefulLook {
            normal: WidgetLook {
                chrome: Chrome::NONE,
                text: TextStyleOverrides::NONE
                    .with_font_size(16.0)
                    .with_color(RgbaF32::hex(0x123456)),
            },
            ..Theme::stock(ColorScheme::Dark).widgets.button.unselected
        },
        gap: 6.0,
        ..Theme::stock(ColorScheme::Dark).widgets.button
    };
    let id = WidgetId::from_hash("button");
    for (align, lead) in [
        (Align::LEFT, 0.0),
        (Align::CENTER, 0.5),
        (Align::RIGHT, 1.0),
    ] {
        let text = Cell::new(None);
        let mut h = harness_kit::mono(UVec2::new(400, 100));
        h.frame(|ui| {
            Button::new("open")
                .icon(Glyph::Painted(&|_, style| text.set(Some(*style))))
                .id(id)
                .style(&theme)
                .text_align(align)
                .padding(10.0)
                .size((200.0, 40.0))
                .show(ui);
        });
        let text = text.get().expect("the icon paints");
        assert_eq!(text.color, RgbaF32::hex(0x123456));
        let line = text.line_height();
        let left = 10.0 + lead * (180.0 - (line + 6.0 + 32.0));
        let top = 10.0 + 0.5 * (20.0 - line);
        assert_eq!(
            h.layout_rect(id.with("icon")),
            Some(Rect::new(left, top, line, line)),
            "{align:?}"
        );
        // A run is as high as its line rounded up to a pixel, so the two share a center.
        let label = h.layout_rect(id.with("label")).unwrap();
        let center = Vec2::new(left + line + 6.0 + 16.0, 20.0);
        assert_eq!((label.center(), label.size.w), (center, 32.0), "{align:?}");
    }
}
