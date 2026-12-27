use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::host::harness::test_internals::Moves;
use crate::input::test_internals::{Heard, listen};
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::drag::{Drag, DragPhase};
use crate::primitives::input::interaction::press_state::PressState;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::{PointerButton, PointerKind};
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::sizing::Sizing;
use crate::ui::Ui;
use crate::widget_core::configure::Configure;
use crate::widgets::{block::Block, panel::Panel};

const LEFT: PointerButton = PointerButton::Left;

fn id() -> WidgetId {
    WidgetId::from_hash("target")
}

/// A 100 px square at the origin that hears each edge, on a surface it does not fill.
fn target(sense: Sense) -> impl Fn(&mut Ui<Heard>) + Copy {
    move |ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            let block = Block::new().id(id()).size(100.0).sense(sense).show(ui);
            listen(block, ui);
        });
    }
}

const DRAGS: Sense = Sense::DRAG;

fn state(h: &Harness<Heard>, button: PointerButton) -> PressState {
    h.shown().response_for(id()).button(button)
}

/// The click a row hears: no public row is a middle click's.
fn clicked(button: PointerButton) -> Vec<Heard> {
    match button {
        PointerButton::Middle => Vec::new(),
        PointerButton::Left | PointerButton::Right => vec![Heard::Click(button, 1)],
    }
}

/// Every button drags alike, on a draggable beside a second one the press misses:
/// - with no press, and after a press that moves 2.2 px, under the 4 px threshold, there is no
///   drag, and that release is a click;
/// - a press at (20, 30) moved to (80, 70) starts one: the travel is (60, 40), and the second
///   draggable hears nothing;
/// - the next frame, at (300, 200) past the target's rect, it is (280, 170);
/// - the release ends the drag for that button alone, once.
#[test]
fn each_button_latches_tracks_and_isolates_a_drag() {
    let scene = |ui: &mut Ui<Heard>| {
        Panel::hstack().auto_id().show(ui, |ui| {
            for name in ["target", "other"] {
                let block = Block::new()
                    .id(WidgetId::from_hash(name))
                    .size(100.0)
                    .sense(DRAGS)
                    .show(ui);
                listen(block, ui);
            }
        });
    };
    for button in PointerButton::ALL {
        let mut h = Harness::acting(UVec2::new(400, 400));
        h.frame(scene);
        h.hover(Vec2::new(50.0, 50.0));
        assert_eq!(h.acts(scene), [], "{button:?}: no press");

        h.press(Vec2::new(50.0, 50.0), button);
        h.hover(Vec2::new(52.0, 51.0));
        assert_eq!(h.acts(scene), [Heard::Press(button, 1)]);
        assert_eq!(state(&h, button), PressState::Held, "under the threshold");
        h.release(button);
        assert_eq!(h.acts(scene), clicked(button), "the short one is a click");
        h.advance_past_double_click();

        h.press(Vec2::new(20.0, 30.0), button);
        h.drag_to(Vec2::new(80.0, 70.0));
        let travel = Vec2::new(60.0, 40.0);
        assert_eq!(
            h.acts(scene),
            [
                Heard::Press(button, 1),
                Heard::Drag(button, DragPhase::Started, travel)
            ]
        );
        assert_eq!(state(&h, button), PressState::Dragged { travel });

        h.drag_to(Vec2::new(300.0, 200.0));
        let travel = Vec2::new(280.0, 170.0);
        assert_eq!(
            h.acts(scene),
            [Heard::Drag(button, DragPhase::Moved, travel)]
        );
        assert_eq!(state(&h, button), PressState::Dragged { travel });

        h.release(button);
        assert_eq!(
            h.acts(scene),
            [Heard::Drag(button, DragPhase::Stopped, travel)]
        );
        assert_eq!(state(&h, button), PressState::None);
        assert_eq!(h.acts(scene), [], "{button:?}: it ends once");
    }
}

/// A press stays held by its widget wherever the pointer goes, and shows as pressed while the
/// pointer is over it.
#[test]
fn held_is_rect_independent_unlike_pressed() {
    let clickable = target(Sense::CLICK);
    let mut h = Harness::acting(UVec2::new(400, 400));
    let read = |h: &mut Harness<Heard>| {
        h.frame(clickable);
        let response = h.shown().response_for(id());
        (response.left.is_held(), response.is_pressed())
    };
    h.frame(clickable);
    h.hover(Vec2::new(50.0, 50.0));
    assert_eq!(read(&mut h), (false, false));
    h.on_input(InputEvent::PointerPressed {
        button: LEFT,
        kind: PointerKind::Mouse,
    });
    assert_eq!(read(&mut h), (true, true));
    h.drag_to(Vec2::new(300.0, 300.0));
    assert_eq!(read(&mut h), (true, false), "off the rect");
    h.release(LEFT);
    assert_eq!(read(&mut h), (false, false));
}

/// Leaving the surface mid-drag is the gesture working, not ending: the drag keeps its travel, read
/// off the press and not the pointer that is gone, and ends at the release alone, so a gesture that
/// commits there is not split into two undo entries.
#[test]
fn a_drag_survives_the_pointer_leaving_the_surface() {
    let draggable = target(DRAGS);
    let mut h = Harness::acting(UVec2::new(200, 200));
    h.frame(draggable);
    h.press(Vec2::new(40.0, 40.0), LEFT);
    h.drag_to(Vec2::new(90.0, 40.0));
    h.pointer_left();
    let travel = Vec2::new(50.0, 0.0);
    assert_eq!(
        h.acts(draggable),
        [
            Heard::Press(LEFT, 1),
            Heard::Drag(LEFT, DragPhase::Started, travel)
        ]
    );
    assert_eq!(state(&h, LEFT), PressState::Dragged { travel });

    h.hover(Vec2::new(100.0, 40.0));
    let travel = Vec2::new(60.0, 0.0);
    assert_eq!(
        h.acts(draggable),
        [Heard::Drag(LEFT, DragPhase::Moved, travel)],
        "it goes on, and starts no second"
    );
    h.release(LEFT);
    assert_eq!(
        h.acts(draggable),
        [Heard::Drag(LEFT, DragPhase::Stopped, travel)]
    );
}

/// Each latched button reports its own drag: two latched together each measure from their own
/// press, and one's release leaves the other's drag as it was.
#[test]
fn each_latched_button_reports_its_own_drag() {
    const MIDDLE: PointerButton = PointerButton::Middle;
    let draggable = target(DRAGS);
    let mut h = Harness::acting(UVec2::new(300, 300));
    h.frame(draggable);
    h.press(Vec2::new(20.0, 20.0), LEFT);
    h.drag_to(Vec2::new(40.0, 20.0));
    h.on_input(InputEvent::PointerPressed {
        button: MIDDLE,
        kind: PointerKind::Mouse,
    });
    h.drag_to(Vec2::new(100.0, 60.0));

    // Left goes (100, 60) - (20, 20), middle (100, 60) - (40, 20).
    let (by_left, by_middle) = (Vec2::new(80.0, 40.0), Vec2::new(60.0, 40.0));
    assert_eq!(
        h.acts(draggable),
        [
            Heard::Press(LEFT, 1),
            Heard::Drag(LEFT, DragPhase::Started, Vec2::new(20.0, 0.0)),
            Heard::Press(MIDDLE, 1),
            Heard::Drag(LEFT, DragPhase::Moved, by_left),
            Heard::Drag(MIDDLE, DragPhase::Started, by_middle),
        ]
    );

    h.release(LEFT);
    assert_eq!(
        h.acts(draggable),
        [Heard::Drag(LEFT, DragPhase::Stopped, by_left)]
    );
    assert_eq!(state(&h, MIDDLE), PressState::Dragged { travel: by_middle });
}

#[test]
fn a_press_that_misses_every_widget_drags_none() {
    let draggable = target(DRAGS);
    let mut h = Harness::acting(UVec2::new(400, 400));
    h.frame(draggable);
    h.press(Vec2::new(200.0, 200.0), LEFT);
    h.drag_to(Vec2::new(50.0, 50.0));
    assert_eq!(h.acts(draggable), []);
    assert_eq!(state(&h, LEFT), PressState::None);
}

/// A card on a canvas that its drag moves: an app keeps where it stood at the start and adds the
/// travel.
#[derive(Clone, Copy, Debug)]
struct Card {
    pos: Vec2,
    anchor: Vec2,
}

impl Card {
    const fn at(x: f32, y: f32) -> Self {
        let pos = Vec2::new(x, y);
        Self { pos, anchor: pos }
    }

    fn id(idx: usize) -> WidgetId {
        WidgetId::from_hash(("card", idx))
    }
}

/// A step of the drag of the card at an index.
#[derive(Clone, Copy, Debug)]
struct Dragged(usize, Drag);

impl Moves<Vec<Card>> for Dragged {
    fn apply(&self, cards: &mut Vec<Card>) {
        let Self(idx, drag) = *self;
        let card = &mut cards[idx];
        if drag.phase == DragPhase::Started {
            card.anchor = card.pos;
        }
        card.pos = card.anchor + drag.travel;
    }
}

/// A dragged card shows where the pointer has it in the frame of the move, through the release and
/// a second drag from its new place, and the card beside it stays.
#[test]
fn a_dragged_card_follows_the_pointer_in_its_frame() {
    let mut h = Harness::acting::<Dragged>(UVec2::new(400, 400));
    let mut cards = vec![Card::at(20.0, 20.0), Card::at(200.0, 20.0)];
    let mut show = |h: &mut Harness<Dragged>| {
        h.frame_over(&mut cards, |ui, cards: &Vec<Card>| {
            Panel::canvas()
                .size((Sizing::fixed(400.0), Sizing::fixed(400.0)))
                .show(ui, |ui| {
                    for (idx, card) in cards.iter().enumerate() {
                        Block::new()
                            .id(Card::id(idx))
                            .size(60.0)
                            .at(card.pos)
                            .sense(DRAGS)
                            .show(ui)
                            .on_drag(ui, LEFT, move |drag| Dragged(idx, drag));
                    }
                });
        });
        [0, 1].map(|idx| h.rect(Card::id(idx)).unwrap().min)
    };
    let still = Vec2::new(20.0, 20.0);
    show(&mut h);
    h.press(Vec2::new(220.0, 40.0), LEFT);
    h.drag_to(Vec2::new(260.0, 40.0));
    assert_eq!(show(&mut h), [still, Vec2::new(240.0, 20.0)]);
    h.release(LEFT);
    assert_eq!(show(&mut h), [still, Vec2::new(240.0, 20.0)]);
    h.press(Vec2::new(260.0, 40.0), LEFT);
    h.drag_to(Vec2::new(280.0, 50.0));
    assert_eq!(show(&mut h), [still, Vec2::new(260.0, 30.0)]);
}

/// A row tells a released drag from one cut off, and hears the end once. Losing the surface's focus
/// ends the gesture and forgets the modifiers, as an unfocused surface never reports the release;
/// the button presses again after it.
#[test]
fn a_drag_tells_a_release_from_a_cut() {
    let draggable = target(DRAGS);
    for (end, phase) in [
        (InputEvent::PointerReleased(LEFT), DragPhase::Stopped),
        (InputEvent::SurfaceFocusLost, DragPhase::Cut),
        (InputEvent::PointerCanceled(LEFT), DragPhase::Cut),
    ] {
        let mut h = Harness::acting(UVec2::new(200, 200));
        h.frame(draggable);
        h.on_input(InputEvent::ModifiersChanged(Modifiers::CTRL));
        h.press(Vec2::new(40.0, 40.0), LEFT);
        h.drag_to(Vec2::new(80.0, 40.0));
        h.acts(draggable);
        h.on_input(end);
        let ended = Heard::Drag(LEFT, phase, Vec2::new(40.0, 0.0));
        assert_eq!(h.acts(draggable), [ended]);
        assert_eq!(state(&h, LEFT), PressState::None);
        assert_eq!(h.acts(draggable), []);
        let kept = if matches!(end, InputEvent::SurfaceFocusLost) {
            Modifiers::NONE
        } else {
            Modifiers::CTRL
        };
        assert_eq!(h.ui().input().peek_modifiers(), kept, "{end:?}");
        h.press(Vec2::new(40.0, 40.0), LEFT);
        h.frame(draggable);
        assert!(state(&h, LEFT).is_held(), "{end:?}: a new press");
    }
}

/// The system taking back a press that has not dragged clicks nothing, and a cancel of a button not
/// held is nothing.
#[test]
fn a_canceled_press_clicks_nothing() {
    let draggable = target(DRAGS);
    let mut h = Harness::acting(UVec2::new(200, 200));
    h.frame(draggable);
    let cancel = InputEvent::PointerCanceled(LEFT);
    assert!(!h.on_input(cancel).repaint_requested, "nothing was held");
    h.press(Vec2::new(40.0, 40.0), LEFT);
    assert_eq!(h.acts(draggable), [Heard::Press(LEFT, 1)]);
    assert!(h.on_input(cancel).repaint_requested);
    assert_eq!(h.acts(draggable), []);
    assert_eq!(state(&h, LEFT), PressState::None);
    h.press(Vec2::new(40.0, 40.0), LEFT);
    h.frame(draggable);
    assert!(
        state(&h, LEFT).is_held(),
        "the harness forgot the press too"
    );
}

/// Only a widget that senses `DRAG` drags. A press at (50, 20) on the target, moved the 4 px
/// threshold or 150 px off it, then released there:
#[test]
fn only_a_widget_that_senses_a_drag_drags() {
    let (click, both) = (Sense::CLICK, Sense::CLICK | DRAGS);
    let clicks = &[Heard::Click(LEFT, 1)][..];
    let by = |phase, x| Heard::Drag(LEFT, phase, Vec2::new(x, 0.0));
    let started = &[by(DragPhase::Started, 4.0)][..];
    let stopped = &[by(DragPhase::Stopped, 4.0)][..];
    for (sense, travel, moved, ended) in [
        (click, 4.0, &[][..], clicks),
        (click, 150.0, &[], &[]),
        (both, 4.0, started, stopped),
        (both, 3.99, &[], clicks),
        (DRAGS, 0.0, &[], clicks),
        (DRAGS, 4.0, started, stopped),
    ] {
        let label = format!("{sense:?} moved {travel}");
        let scene = target(sense);
        let mut h = Harness::acting(UVec2::new(400, 200));
        h.frame(scene);
        let press = Vec2::new(50.0, 20.0);
        h.press(press, LEFT);
        h.acts(scene);
        h.hover(press + Vec2::new(travel, 0.0));
        assert_eq!(h.acts(scene), moved, "{label}");
        h.release(LEFT);
        assert_eq!(h.acts(scene), ended, "{label}: the end");
    }
}

/// A second press that slips past the threshold clicks as a first one, not as a double click, and
/// the press after it starts a run of its own. All land in one double-click interval.
#[test]
fn a_slipped_second_press_is_no_double_click() {
    let clickable = target(Sense::CLICK);
    let mut h = Harness::acting(UVec2::new(200, 200));
    h.frame(clickable);
    let at = Vec2::new(50.0, 50.0);
    h.click(at);
    h.acts(clickable);
    h.press(at, LEFT);
    assert_eq!(h.acts(clickable), [Heard::Press(LEFT, 2)], "it chains");
    h.hover(at + Vec2::new(4.0, 0.0));
    h.release(LEFT);
    assert_eq!(
        h.acts(clickable),
        [Heard::Click(LEFT, 1)],
        "the slip ends it"
    );
    h.press(at, LEFT);
    assert_eq!(h.acts(clickable), [Heard::Press(LEFT, 1)]);
}

/// A widget that leaves the tree under a press that has not dragged is not clicked, and holds no
/// press when it comes back.
#[test]
fn a_press_whose_widget_left_is_gone() {
    let draggable = target(DRAGS);
    let mut h = Harness::acting(UVec2::new(200, 200));
    h.frame(draggable);
    h.press(Vec2::new(40.0, 40.0), LEFT);
    assert_eq!(h.acts(|_| {}), [Heard::Press(LEFT, 1)]);
    assert_eq!(h.acts(draggable), []);
    assert_eq!(state(&h, LEFT), PressState::None);
}
