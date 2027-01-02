use crate::tests_kit::harness_kit::{self, HarnessKit as _, Ui};
use crate::tests_kit::taking::Taking;
use std::convert::Infallible;

use glam::{UVec2, Vec2};

use crate::widgets::block::Block;
use crate::widgets::button::Button;
use crate::widgets::panel::Panel;
use crate::widgets::popup::popup_trigger::PopupTrigger;
use palantir_core::{Configure, Key, Rect, Response, Sizing, UiCommands, WidgetId, Window};
use palantir_host::Harness;

const SURFACE: UVec2 = UVec2::new(400, 300);

const TRIGGER_ID: WidgetId = WidgetId::named("popup-trigger");

fn scene(ui: &mut Ui, disabled: bool) -> Option<i32> {
    let trigger = Button::new("open")
        .id(TRIGGER_ID)
        .disabled(disabled)
        .show(ui);
    let shown = PopupTrigger::on(&trigger).show(ui, |_| 7);
    assert_eq!(shown.id, PopupTrigger::popup_id(TRIGGER_ID));
    if shown.inner.is_none() {
        assert_eq!(shown.making(), Response::<Infallible>::idle(shown.id));
    }
    shown.inner
}

fn trigger_center(h: &Harness) -> Vec2 {
    h.rect(TRIGGER_ID).expect("trigger arranged").center()
}

/// A click opens the popup; a second lands outside and dismisses it, each in the click's own frame.
#[test]
fn a_click_toggles_and_the_body_runs_only_while_open() {
    let mut h = harness_kit::mono(SURFACE);
    assert_eq!(h.record_value(|ui| scene(ui, false)), None);
    assert!(!PopupTrigger::is_open(h.window(), TRIGGER_ID));

    let at = trigger_center(&h);
    h.click(at);
    let opened = h.record_value(|ui| scene(ui, false));
    assert_eq!(opened, Some(7), "the click opens it");
    assert!(PopupTrigger::is_open(h.window(), TRIGGER_ID));

    let steady = h.record_value(|ui| scene(ui, false));
    assert_eq!(steady, Some(7), "it stays open");

    h.click(at);
    let closed = h.record_value(|ui| scene(ui, false));
    assert_eq!(closed, None, "a second click closes it");
    assert!(!PopupTrigger::is_open(h.window(), TRIGGER_ID));
}

/// A programmatic open shows in the next record; a disabled trigger closes an open popup without
/// running its body.
#[test]
fn open_close_and_a_disabled_trigger() {
    let mut h = harness_kit::mono(SURFACE);
    h.frame(|ui| {
        scene(ui, false);
    });

    h.command(|commands| PopupTrigger::open(commands, TRIGGER_ID));
    assert_eq!(h.record_value(|ui| scene(ui, false)), Some(7));

    let disabled = h.record_value(|ui| scene(ui, true));
    assert_eq!(disabled, None, "disabled closes it");
    assert!(!PopupTrigger::is_open(h.window(), TRIGGER_ID));
    let enabled = h.record_value(|ui| scene(ui, false));
    assert_eq!(enabled, None, "and it stays closed once enabled again");

    h.command(|commands| {
        PopupTrigger::open(commands, TRIGGER_ID);
        PopupTrigger::close(commands, TRIGGER_ID);
    });
    assert_eq!(h.record_value(|ui| scene(ui, false)), None);
}

/// A closed popup answers under the id it opens by, one that its place in the record gives as well.
#[test]
fn a_closed_popup_has_the_id_it_opens_under() {
    let scene = |ui: &mut Ui| {
        let trigger = Button::new("open").id(TRIGGER_ID).show(ui);
        let shown = PopupTrigger::on(&trigger).id_salt("panel").show(ui, |_| ());
        (shown.id, shown.inner.is_some())
    };
    let mut h = harness_kit::mono(SURFACE);
    let (closed, open) = h.record_value(scene);
    assert!(!open);
    assert_ne!(closed, PopupTrigger::popup_id(TRIGGER_ID));
    h.command(|commands| PopupTrigger::open(commands, TRIGGER_ID));
    assert_eq!(h.record_value(scene), (closed, true));
    assert!(h.rect(closed).is_some());
}

/// A keyboard-opened popup takes focus and returns it to the trigger on Escape; a click-opened
/// one leaves focus on the trigger.
#[test]
fn a_keyboard_open_moves_focus_in_and_a_click_open_does_not() {
    use crate::widgets::block::Block;
    use palantir_core::Key;

    let item = WidgetId::from_hash("popup-item");
    let record = |ui: &mut Ui| {
        let trigger = Button::new("open").id(TRIGGER_ID).show(ui);
        PopupTrigger::on(&trigger).show(ui, |ui| {
            Block::new().id(item).size(20.0).focusable(true).show(ui);
        });
    };

    let mut h = harness_kit::mono(SURFACE);
    h.frame(record);
    h.key(Key::Tab);
    h.frame(record);
    assert_eq!(h.window().focused(), Some(TRIGGER_ID));
    h.key(Key::Enter);
    h.frame(record);
    assert!(PopupTrigger::is_open(h.window(), TRIGGER_ID));
    assert_eq!(
        h.window().focused(),
        Some(item),
        "the keyboard's open moves focus in"
    );
    h.key(Key::Escape);
    h.frame(record);
    h.frame(record);
    assert!(!PopupTrigger::is_open(h.window(), TRIGGER_ID));
    assert_eq!(
        h.window().focused(),
        Some(TRIGGER_ID),
        "closing gives it back"
    );

    let mut h = harness_kit::mono(SURFACE);
    h.frame(record);
    let at = trigger_center(&h);
    h.click(at);
    h.frame(record);
    assert!(PopupTrigger::is_open(h.window(), TRIGGER_ID));
    h.frame(record);
    assert_eq!(
        h.window().focused(),
        Some(TRIGGER_ID),
        "a click's open leaves focus"
    );
    // The focus a click gave shows no ring; the key that then opens the popup makes it show.
    h.key(Key::Escape);
    h.frame(record);
    h.frame(record);
    assert!(!PopupTrigger::is_open(h.window(), TRIGGER_ID));
    assert_eq!(h.window().focused(), Some(TRIGGER_ID));
    assert!(!h.window().is_focus_visible(), "a click shows no ring");
    h.key(Key::Enter);
    h.frame(record);
    assert_eq!(
        h.window().focused(),
        Some(item),
        "the key's open moves focus in"
    );
    assert!(h.window().is_focus_visible(), "and its ring shows");
}

/// A popup and a context menu on one trigger keep a row each, and a close from outside gives the
/// keys back: a key on the next frame reaches the main layer.
#[test]
fn an_outside_close_gives_the_keys_back_and_each_kind_keeps_its_row() {
    use crate::widgets::menu::Menu;
    use palantir_core::{Key, Shortcut};

    #[derive(Clone, Copy, Debug)]
    struct Drive {
        name: &'static str,
        open: fn(&mut UiCommands),
        close: fn(&mut UiCommands),
        is_open: fn(&Window) -> bool,
    }
    let popup = Drive {
        name: "popup",
        open: |commands| PopupTrigger::open(commands, TRIGGER_ID),
        close: |commands| PopupTrigger::close(commands, TRIGGER_ID),
        is_open: |window| PopupTrigger::is_open(window, TRIGGER_ID),
    };
    let menu = Drive {
        name: "menu",
        open: |commands| Menu::open_at(commands, TRIGGER_ID, Vec2::new(200.0, 150.0)),
        close: |commands| Menu::close(commands, TRIGGER_ID),
        is_open: |window| Menu::is_open(window, TRIGGER_ID),
    };
    let x = Shortcut::key(Key::Char('x'));
    let record = |ui: &mut palantir_core::Ui<()>| {
        ui.on_shortcut(x, |_| ());
        let trigger = Button::new("open").id(TRIGGER_ID).show(ui);
        PopupTrigger::on(&trigger).show(ui, |_| ());
        Menu::context(&trigger).show(ui, |_| ());
    };

    for (this, other) in [(popup, menu), (menu, popup)] {
        let name = this.name;
        let mut h = harness_kit::acting(SURFACE);
        h.frame(record);
        h.command(this.open);
        h.frame(record);
        assert!((this.is_open)(h.window()), "{name}: open");
        assert!(
            !(other.is_open)(h.window()),
            "{name}: the other kind's row stays closed"
        );

        h.key(Key::Char('x'));
        assert_eq!(
            h.frame_actions(record),
            [],
            "{name}: premise, the open overlay holds the keys"
        );

        h.command(this.close);
        assert!(!(this.is_open)(h.window()), "{name}: closed");
        h.frame(record);
        h.key(Key::Char('x'));
        assert_eq!(
            h.frame_actions(record),
            [()],
            "{name}: the next key reaches the main layer"
        );

        h.command(this.open);
        h.command(other.open);
        h.command(this.close);
        assert!(
            !(this.is_open)(h.window()),
            "{name}: closed beside the other"
        );
        assert!(
            (other.is_open)(h.window()),
            "{name}: its close leaves the other kind's open"
        );
    }
}

/// `Menu::open_at` as a row's own click has the app reopen the menu it closed: it moves there in the
/// click's frame, holds the keys, and the first Escape closes it.
#[test]
fn a_menu_reopened_by_its_own_row_stands() {
    use crate::widgets::menu::Menu;
    use crate::widgets::menu::menu_item::MenuItem;
    use palantir_core::Commands;

    const POINT: Vec2 = Vec2::new(100.0, 150.0);

    let id = TRIGGER_ID;
    let row = WidgetId::from_hash("move-row");
    for by_key in [false, true] {
        let mut h = harness_kit::acting(SURFACE);
        let moves = |(): &mut (), (), commands: &mut Commands<()>| {
            Menu::open_at(commands, TRIGGER_ID, POINT);
        };
        let mut app = Taking::new((), moves, |ui: &mut Ui<()>, (): &()| {
            let trigger = Button::new("open").id(TRIGGER_ID).show(ui);
            Menu::below(&trigger).show(ui, |ui| {
                let row = MenuItem::new("Move").id(row);
                row.show(ui).on_click(ui, |_| ());
            });
        });
        h.frame_taking(&mut app);
        if by_key {
            h.key(Key::Tab);
            h.frame_taking(&mut app);
            h.key(Key::Enter);
        } else {
            h.click(id);
        }
        h.frame_taking(&mut app);
        h.frame_taking(&mut app);
        let below = h.rect(Menu::menu_id(id)).expect("premise: open").min;
        assert_ne!(below, POINT);
        if by_key {
            assert_eq!(h.window().focused(), Some(row), "premise: on its row");
            h.key(Key::Enter);
        } else {
            h.click(row);
        }
        for frame in 0..3 {
            h.frame_taking(&mut app);
            let menu = h.rect(Menu::menu_id(id)).map(|rect| rect.min);
            assert_eq!(menu, Some(POINT), "by key {by_key}, frame {frame}");
        }
        h.key(Key::Escape);
        h.frame_taking(&mut app);
        assert!(!Menu::is_open(h.window(), id), "by key {by_key}");
    }
}

/// An overlay hangs from where its trigger is in the frame's own layout: a trigger at the right edge
/// of a surface that narrows from 400 to 300 holds the popup where a fresh window of 300 puts it, in
/// a second pass. A trigger that stands still takes one, and a popup open before its trigger has a
/// rect shows in that frame.
#[test]
fn a_popup_follows_its_trigger_in_the_frame_that_moves_it() {
    let body = WidgetId::from_hash("popup-body");
    let scene = |ui: &mut Ui| {
        Panel::hstack().auto_id().size(Sizing::FILL).show(ui, |ui| {
            Block::new().auto_id().size((Sizing::FILL, 10.0)).show(ui);
            let trigger = Button::unlabeled()
                .id(TRIGGER_ID)
                .size((40.0, 20.0))
                .show(ui);
            PopupTrigger::on(&trigger).show(ui, |ui| {
                Block::new().id(body).size((30.0, 30.0)).show(ui);
            });
        });
    };
    let passes = |h: &mut Harness| {
        let mut passes = 0;
        let report = h.frame(|ui| {
            passes += 1;
            scene(ui);
        });
        assert!(!report.repaint_requested);
        passes
    };
    let narrow = UVec2::new(300, 300);
    let mut fresh = harness_kit::mono(narrow);
    fresh.command(|commands| PopupTrigger::open(commands, TRIGGER_ID));
    assert_eq!(passes(&mut fresh), 2, "the trigger got its first rect");
    let want = fresh.rect(body).expect("the popup shows at once");
    assert_eq!(passes(&mut fresh), 1);
    assert_eq!(fresh.rect(body), Some(want));

    let mut h = harness_kit::mono(SURFACE);
    passes(&mut h);
    h.command(|commands| PopupTrigger::open(commands, TRIGGER_ID));
    assert_eq!(passes(&mut h), 1);
    assert_eq!(h.rect(body).unwrap().min.x, want.min.x + 100.0);
    h.resize(narrow);
    assert_eq!(passes(&mut h), 2);
    assert_eq!(h.rect(body), Some(want));
}

/// A trigger whose rect no layout gives, here a copy an app moved, asks for no pass.
#[test]
fn a_trigger_rect_of_the_apps_own_asks_for_no_pass() {
    let mut h = harness_kit::mono(SURFACE);
    let mut passes = 0;
    let mut scene = |ui: &mut Ui| {
        passes += 1;
        let mut trigger = Button::unlabeled()
            .id(TRIGGER_ID)
            .size((40.0, 20.0))
            .show(ui);
        trigger.rect = Some(Rect::new(200.0, 100.0, 10.0, 10.0));
        PopupTrigger::on(&trigger).show(ui, |ui| {
            Block::new().auto_id().size((30.0, 30.0)).show(ui);
        });
    };
    h.frame(&mut scene);
    h.command(|commands| PopupTrigger::open(commands, TRIGGER_ID));
    for _ in 0..3 {
        assert!(!h.frame(&mut scene).repaint_requested);
    }
    assert_eq!(passes, 4);
}

/// Two popups of their own ids on one trigger keep an open state each: a click opens both, and each
/// press after it, which lands outside, closes the topmost, as of any two popups. A call by the
/// trigger's id opens the first that records alone.
#[test]
fn two_popups_on_one_trigger_open_apart() {
    let scene = |ui: &mut Ui| {
        let trigger = Button::new("open").id(TRIGGER_ID).show(ui);
        ["first", "second"].map(|id| {
            let popup = PopupTrigger::on(&trigger).id(WidgetId::from_hash(id));
            popup.show(ui, |_| ()).inner.is_some()
        })
    };
    let mut h = harness_kit::mono(SURFACE);
    assert_eq!(h.record_value(scene), [false, false]);
    h.click(trigger_center(&h));
    assert_eq!(h.record_value(scene), [true, true]);
    assert!(PopupTrigger::is_open(h.window(), TRIGGER_ID));
    h.click(trigger_center(&h));
    assert_eq!(h.record_value(scene), [true, false]);
    h.click(trigger_center(&h));
    assert_eq!(h.record_value(scene), [false, false]);
    assert!(!PopupTrigger::is_open(h.window(), TRIGGER_ID));
    h.command(|commands| PopupTrigger::open(commands, TRIGGER_ID));
    assert_eq!(h.record_value(scene), [true, false]);
}

/// A popup does not open by itself later: not one asked for while its trigger is away, and not one
/// the app stopped recording while it was open, with its trigger or beside it. `for_id` names an id
/// no widget has, as an app keys a menu on a thing of its own.
#[test]
fn a_popup_that_went_away_does_not_come_back_open() {
    use crate::widgets::menu::Menu;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Shown {
        Both,
        TriggerAlone,
        Nothing,
    }
    let scene = |ui: &mut Ui, shown: Shown, by_id: bool| {
        if shown == Shown::Nothing {
            return false;
        }
        if by_id {
            return shown == Shown::Both
                && Menu::for_id(TRIGGER_ID).show(ui, |_| ()).inner.is_some();
        }
        let trigger = Button::new("open").id(TRIGGER_ID).show(ui);
        shown == Shown::Both && Menu::context(&trigger).show(ui, |_| ()).inner.is_some()
    };
    let open = |h: &mut Harness| {
        h.command(|commands| Menu::open_at(commands, TRIGGER_ID, Vec2::splat(100.0)));
    };
    for by_id in [false, true] {
        for away in [Shown::Nothing, Shown::TriggerAlone] {
            let case = format!("{away:?}, by id {by_id}");
            let mut h = harness_kit::mono(SURFACE);
            // The second round asks where the first left what it kept.
            for _ in 0..2 {
                h.record_value(|ui| scene(ui, away, by_id));
                open(&mut h);
                assert!(Menu::is_open(h.window(), TRIGGER_ID), "{case}");
                h.record_value(|ui| scene(ui, away, by_id));
                assert!(!Menu::is_open(h.window(), TRIGGER_ID), "asked: {case}");
                assert!(!h.record_value(|ui| scene(ui, Shown::Both, by_id)));

                open(&mut h);
                for _ in 0..3 {
                    assert!(h.record_value(|ui| scene(ui, Shown::Both, by_id)));
                    assert!(Menu::is_open(h.window(), TRIGGER_ID));
                }
                h.record_value(|ui| scene(ui, away, by_id));
                assert!(!Menu::is_open(h.window(), TRIGGER_ID), "left: {case}");
                assert!(!h.record_value(|ui| scene(ui, Shown::Both, by_id)));
            }
        }
    }
}

/// A hidden or a collapsed popup lays no barrier, so a press reaches what is under it.
#[test]
fn an_unseen_popup_blocks_nothing() {
    use palantir_core::Visibility;

    for (visibility, under) in [
        (Visibility::Visible, false),
        (Visibility::Hidden, true),
        (Visibility::Collapsed, true),
    ] {
        let mut h = harness_kit::mono(SURFACE);
        h.command(|commands| PopupTrigger::open(commands, TRIGGER_ID));
        h.prime(2, |ui| {
            let trigger = Button::new("open").id(TRIGGER_ID).show(ui);
            let popup = PopupTrigger::on(&trigger).visibility(visibility);
            popup.show(ui, |_| ());
        });
        let hit = h.hit_at(trigger_center(&h));
        assert_eq!(hit == Some(TRIGGER_ID), under, "{visibility:?}");
    }
}
