use glam::{UVec2, Vec2};

use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use crate::theme::Theme;
use crate::widgets::button::Button;
use crate::widgets::button::button_theme::ButtonTheme;
use crate::widgets::panel::Panel;
use crate::widgets::text::Text;
use palantir_core::{
    AnimationSpec, Chrome, ColorScheme, Configure, DragPhase, Key, KeyFilter, PointerButton,
    PressState, Rect, RgbaF32, Sense, Shortcut, ShortcutMods, Size, SlotDefaults, Spacing,
    StatefulLook, TextStyleOverrides, TextWrap, WidgetId, WidgetLook,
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
