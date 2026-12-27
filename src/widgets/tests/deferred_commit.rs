//! The deferred-commit contract every gesture-driven value widget keeps: a caller that re-seeds
//! its draft each frame and adopts it only on `committed` sees one commit per gesture, carrying
//! the final value.

use crate::host::harness::Harness;
use crate::host::harness::test_internals::Passes;
use crate::primitives::color::RgbaF32;
use crate::primitives::color::color_coords::ColorCoords;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::layout::sizing::Sizing;
use crate::ui::internals::Ui;
use crate::widget_core::configure::Configure;
use crate::widget_core::value_response::ValueResponse;
use crate::widgets::color_field::ColorField;
use crate::widgets::color_strip::ColorStrip;
use crate::widgets::drag_value::DragValue;
use crate::widgets::editable_label::EditableLabel;
use crate::widgets::slider::Slider;
use crate::widgets::text_edit::TextEdit;
use glam::{UVec2, Vec2};

const ID: &str = "deferred-commit";

/// A caller that keeps a canonical value, shows the widget over a draft of it each record pass,
/// and adopts the draft only on `committed`, as an undo-aware app does.
trait DeferredCaller {
    fn frame(&mut self, h: &mut Harness) -> Passes<ValueResponse>;
    /// The canonical value, as the row reads it.
    fn reading(&self) -> Vec2;
}

#[derive(Debug)]
struct Deferred<T> {
    canonical: T,
    show: fn(&mut Ui, &mut T) -> ValueResponse,
    read: fn(&T) -> Vec2,
}

impl<T: Clone> DeferredCaller for Deferred<T> {
    fn frame(&mut self, h: &mut Harness) -> Passes<ValueResponse> {
        let Self {
            canonical, show, ..
        } = self;
        h.frame_passes(|ui| {
            let mut draft = canonical.clone();
            let edges = show(ui, &mut draft);
            if edges.committed {
                *canonical = draft;
            }
            edges
        })
    }

    fn reading(&self) -> Vec2 {
        (self.read)(&self.canonical)
    }
}

/// One widget under the contract: its window, its gesture, and the values a deferred caller ends
/// on. `press_writes` is false for a widget a press alone leaves, as a drag value's scrub starts
/// past the drag threshold; `clicked` is `None` for one a click does not write.
#[derive(Debug)]
struct Row {
    label: &'static str,
    surface: UVec2,
    caller: fn() -> Box<dyn DeferredCaller>,
    start: Vec2,
    press: Vec2,
    drags: [Vec2; 2],
    press_writes: bool,
    dragged: Vec2,
    clicked: Option<Vec2>,
}

fn slider() -> Box<dyn DeferredCaller> {
    Box::new(Deferred {
        canonical: 0.0_f64,
        show: |ui, value| {
            Slider::new(value, 0.0..=1.0)
                .size((Sizing::fixed(118.0), Sizing::fixed(18.0)))
                .id(WidgetId::from_hash(ID))
                .show(ui)
        },
        read: |value| Vec2::new(*value as f32, 0.0),
    })
}

fn drag_value() -> Box<dyn DeferredCaller> {
    Box::new(Deferred {
        canonical: 10.0_f64,
        show: |ui, value| {
            DragValue::new(value)
                .editable(false)
                .speed(1.0)
                .decimals(2)
                .size((Sizing::fixed(100.0), Sizing::fixed(40.0)))
                .id(WidgetId::from_hash(ID))
                .show(ui)
        },
        read: |value| Vec2::new(*value as f32, 0.0),
    })
}

fn color_field() -> Box<dyn DeferredCaller> {
    let canonical = ColorCoords::default()
        .with_hue(0.3)
        .with_saturation(0.2)
        .with_value(0.2);
    Box::new(Deferred {
        canonical,
        show: |ui, coords| ColorField::new(coords).id(WidgetId::from_hash(ID)).show(ui),
        read: |coords| Vec2::new(coords.saturation(), coords.value()),
    })
}

fn alpha_strip() -> Box<dyn DeferredCaller> {
    Box::new(Deferred {
        canonical: RgbaF32::hex(0x4cd3ff).with_alpha(1.0),
        show: |ui, color| {
            ColorStrip::alpha(color)
                .id(WidgetId::from_hash(ID))
                .show(ui)
        },
        read: |color| Vec2::new(color.a, 0.0),
    })
}

/// A drag writes on every frame and commits once, on the release, in one record pass; a
/// deferred caller holds its value until then, takes the final one, and reads no signal after. The
/// pointer leaves the window before the release, which then has no position of its own.
/// A click commits the value its press wrote. The slider's track runs 100 px from x 9, so x 59,
/// 79 and 89 are 0.5, 0.7 and 0.8. The drag value scrubs 1 a pixel from 10: 20 and then 25 px
/// right are 30 and 35. The 208 × 160 field reads saturation across and value up: (104, 80) is
/// (0.5, 0.5), (156, 120) is (0.75, 0.25) and (156, 40) is (0.75, 0.75). The 208 px alpha bar
/// reads x / 208: 52, 104 and 156 are 0.25, 0.5 and 0.75.
#[test]
fn a_gesture_commits_once_with_its_final_value() {
    let rows = [
        Row {
            label: "slider",
            surface: UVec2::new(118, 18),
            caller: slider,
            start: Vec2::ZERO,
            press: Vec2::new(59.0, 9.0),
            drags: [Vec2::new(79.0, 9.0), Vec2::new(89.0, 9.0)],
            press_writes: true,
            dragged: Vec2::new(0.8, 0.0),
            clicked: Some(Vec2::new(0.5, 0.0)),
        },
        Row {
            label: "drag value",
            surface: UVec2::new(300, 100),
            caller: drag_value,
            start: Vec2::new(10.0, 0.0),
            press: Vec2::new(50.0, 20.0),
            drags: [Vec2::new(70.0, 20.0), Vec2::new(75.0, 20.0)],
            press_writes: false,
            dragged: Vec2::new(35.0, 0.0),
            clicked: None,
        },
        Row {
            label: "color field",
            surface: UVec2::new(208, 160),
            caller: color_field,
            start: Vec2::new(0.2, 0.2),
            press: Vec2::new(104.0, 80.0),
            drags: [Vec2::new(156.0, 120.0), Vec2::new(156.0, 40.0)],
            press_writes: true,
            dragged: Vec2::new(0.75, 0.75),
            clicked: Some(Vec2::new(0.5, 0.5)),
        },
        Row {
            label: "alpha strip",
            surface: UVec2::new(208, 14),
            caller: alpha_strip,
            start: Vec2::new(1.0, 0.0),
            press: Vec2::new(52.0, 7.0),
            drags: [Vec2::new(104.0, 7.0), Vec2::new(156.0, 7.0)],
            press_writes: true,
            dragged: Vec2::new(0.75, 0.0),
            clicked: Some(Vec2::new(0.25, 0.0)),
        },
    ];
    for row in rows {
        let label = row.label;

        let mut h = Harness::mono(row.surface);
        let mut caller = (row.caller)();
        caller.frame(&mut h);
        h.press(row.press, PointerButton::Left);
        caller.frame(&mut h).a().assert_signals(
            row.press_writes,
            false,
            &format!("{label}: press"),
        );
        // `changed` is a level: a pointer held still re-writes the draft the caller re-seeded.
        caller.frame(&mut h).a().assert_signals(
            row.press_writes,
            false,
            &format!("{label}: held still"),
        );
        for at in row.drags {
            h.drag_to(at);
            caller
                .frame(&mut h)
                .a()
                .assert_signals(true, false, &format!("{label}: drag to {at}"));
            assert_eq!(caller.reading(), row.start, "{label}: no adoption mid-drag");
        }
        h.pointer_left();
        caller
            .frame(&mut h)
            .a()
            .assert_signals(true, false, &format!("{label}: the pointer left"));
        h.release(PointerButton::Left);
        let released = caller.frame(&mut h);
        assert!(released.a().committed, "{label}: the release commits");
        assert_eq!(released.count_where(|e| e.committed), 1, "{label}: once");
        assert_eq!(caller.reading(), row.dragged, "{label}: the final value");
        caller.frame(&mut h).a().assert_signals(
            false,
            false,
            &format!("{label}: no residual signals"),
        );
        assert_eq!(caller.reading(), row.dragged, "{label}");

        let Some(clicked) = row.clicked else {
            continue;
        };
        let mut h = Harness::mono(row.surface);
        let mut caller = (row.caller)();
        caller.frame(&mut h);
        h.press(row.press, PointerButton::Left);
        caller
            .frame(&mut h)
            .a()
            .assert_signals(true, false, &format!("{label}: a click's press"));
        assert_eq!(caller.reading(), row.start, "{label}");
        h.release(PointerButton::Left);
        let released = caller.frame(&mut h);
        assert_eq!(released.count_where(|e| e.committed), 1, "{label}: a click");
        assert_eq!(
            caller.reading(),
            clicked,
            "{label}: the value the click wrote"
        );
        caller
            .frame(&mut h)
            .a()
            .assert_signals(false, false, &format!("{label}: after the click"));
    }
}

/// The left press owns the value: an arrow under it is taken and moves nothing, and the release
/// commits once what the pointer asked for. A drag value scrubbed 20 px from 10 holds 30 and the
/// slider pressed at its middle 0.5; the field's and the strip's presses are at 0.5 and 0.25.
#[test]
fn an_arrow_under_a_held_press_moves_nothing() {
    use crate::primitives::input::keyboard::key::Key;

    type Caller = fn() -> Box<dyn DeferredCaller>;

    let rows: [(&str, UVec2, Caller, Vec2, f32, Vec2); 4] = [
        (
            "slider",
            UVec2::new(118, 18),
            slider,
            Vec2::new(59.0, 9.0),
            0.0,
            Vec2::new(0.5, 0.0),
        ),
        (
            "drag value",
            UVec2::new(300, 100),
            drag_value,
            Vec2::new(50.0, 20.0),
            20.0,
            Vec2::new(30.0, 0.0),
        ),
        (
            "color field",
            UVec2::new(208, 160),
            color_field,
            Vec2::new(104.0, 80.0),
            0.0,
            Vec2::splat(0.5),
        ),
        (
            "alpha strip",
            UVec2::new(208, 14),
            alpha_strip,
            Vec2::new(52.0, 7.0),
            0.0,
            Vec2::new(0.25, 0.0),
        ),
    ];
    for (label, surface, caller, press, travel, want) in rows {
        let mut h = Harness::mono(surface);
        let mut caller = caller();
        caller.frame(&mut h);
        h.ui_mut().set_focus(WidgetId::from_hash(ID));
        caller.frame(&mut h);
        h.press(press, PointerButton::Left);
        caller.frame(&mut h);
        if travel > 0.0 {
            h.drag_to(press + Vec2::new(travel, 0.0));
            caller.frame(&mut h);
        }
        for key in [Key::ArrowUp, Key::ArrowRight] {
            h.key(key);
            let keyed = caller.frame(&mut h);
            assert_eq!(keyed.count_where(|e| e.committed), 0, "{label}: {key:?}");
        }
        h.release(PointerButton::Left);
        let released = caller.frame(&mut h);
        assert_eq!(released.count_where(|e| e.committed), 1, "{label}");
        assert_eq!(caller.reading(), want, "{label}");
    }
}

/// A deferred caller's drag value opened and left with nothing typed commits nothing, by a press
/// elsewhere or by Enter; with 7 typed, either commits it once.
#[test]
fn an_editor_commits_a_deferred_change_once() {
    use crate::primitives::input::keyboard::key::Key;

    for typed in [false, true] {
        for enter in [false, true] {
            let label = format!("typed {typed}, Enter {enter}");
            let mut h = Harness::mono(UVec2::new(300, 100));
            let mut caller = Deferred {
                canonical: 5.0_f64,
                show: |ui, value| {
                    DragValue::new(value)
                        .size((Sizing::fixed(100.0), Sizing::fixed(40.0)))
                        .id(WidgetId::from_hash(ID))
                        .show(ui)
                },
                read: |value| Vec2::new(*value as f32, 0.0),
            };
            caller.frame(&mut h);
            h.click(WidgetId::from_hash(ID));
            caller.frame(&mut h);
            caller.frame(&mut h);
            assert!(DragValue::is_editing(h.ui(), WidgetId::from_hash(ID)));
            if typed {
                h.key(Key::Char('7'));
                caller.frame(&mut h);
            }
            if enter {
                h.key(Key::Enter);
            } else {
                h.click(Vec2::new(200.0, 80.0));
            }
            let mut commits = 0;
            for _ in 0..3 {
                let passes = caller.frame(&mut h);
                commits += passes.count_where(|e| e.committed);
                assert!(typed || passes.count_where(|e| e.changed) == 0, "{label}");
            }
            assert_eq!(commits, usize::from(typed), "{label}");
            assert!(!DragValue::is_editing(h.ui(), WidgetId::from_hash(ID)));
            let want = if typed { 7.0 } else { 5.0 };
            assert_eq!(caller.canonical, want, "{label}");
        }
    }
}

/// A press on the bare surface ends an edit the caller does not take: the frame that hands it over
/// painted it, so it asks for the one that shows the caller's text or number again.
#[test]
fn a_refused_edit_asks_for_the_frame_without_it() {
    use crate::primitives::input::keyboard::key::Key;
    type Show<'a> = &'a dyn Fn(&mut Ui);

    let id = WidgetId::from_hash(ID);
    let size = (Sizing::fixed(100.0), Sizing::fixed(40.0));
    let shows: [(&str, Show<'_>); 3] = [
        ("buffered field", &|ui| {
            TextEdit::buffered("5").id(id).size(size).show(ui);
        }),
        ("editable label", &|ui| {
            EditableLabel::new("5").id(id).size(size).show(ui);
        }),
        ("drag value", &|ui| {
            DragValue::new(&mut 5.0).id(id).size(size).show(ui);
        }),
    ];
    for (label, show) in shows {
        let mut h = Harness::mono(UVec2::new(300, 100));
        h.frame(show);
        if label == "editable label" {
            EditableLabel::start_editing(h.ui_mut(), id);
        } else {
            h.click(id);
        }
        h.prime(2, show);
        assert_eq!(h.ui().focused(), Some(id), "{label}: premise");
        h.key(Key::Char('7'));
        h.frame(show);
        assert_ne!(TextEdit::draft(h.ui(), id), Some("5"), "{label}: premise");
        h.press(Vec2::new(200.0, 80.0), PointerButton::Left);
        assert!(h.frame(show).repaint_requested, "{label}");
        assert!(!h.frame(show).repaint_requested, "{label}: once");
        if label == "buffered field" {
            assert_eq!(TextEdit::draft(h.ui(), id), Some("5"));
        }
        assert!(!EditableLabel::is_editing(h.ui(), id));
        assert!(!DragValue::is_editing(h.ui(), id));
    }
}

/// A commit is of a change, as HTML's `change` event is. Each widget starts at its largest
/// value, where an arrow key toward that bound moves nothing and commits nothing. A click then
/// moves the value to its spot and commits; a second click on the same spot moves nothing and
/// commits nothing. The slider's track runs 100 px from x 9, so x 59 is 0.5; the 208 × 160
/// field reads (104, 80) as saturation 0.5, value 0.5; the 208 px alpha bar reads x 104 as 0.5.
/// A drag value's scrub that comes back to where it began commits nothing either.
#[test]
fn a_gesture_that_moves_nothing_commits_nothing() {
    use crate::primitives::input::keyboard::key::Key;
    type Show = fn(&mut Ui, &mut Vec2) -> ValueResponse;
    type Spot = Option<(Vec2, Vec2)>;

    let id = WidgetId::from_hash(ID);
    let slider: Show = |ui, v| {
        let mut value = f64::from(v.x);
        let edges = Slider::new(&mut value, 0.0..=1.0)
            .size((Sizing::fixed(118.0), Sizing::fixed(18.0)))
            .id(WidgetId::from_hash(ID))
            .show(ui);
        v.x = value as f32;
        edges
    };
    let drag_value: Show = |ui, v| {
        let mut value = f64::from(v.x);
        let edges = DragValue::new(&mut value)
            .editable(false)
            .speed(1.0)
            .range(0.0..=10.0)
            .size((Sizing::fixed(100.0), Sizing::fixed(40.0)))
            .id(WidgetId::from_hash(ID))
            .show(ui);
        v.x = value as f32;
        edges
    };
    let field: Show = |ui, v| {
        let mut coords = ColorCoords::default()
            .with_hue(0.3)
            .with_saturation(v.x)
            .with_value(v.y);
        let edges = ColorField::new(&mut coords)
            .id(WidgetId::from_hash(ID))
            .show(ui);
        *v = Vec2::new(coords.saturation(), coords.value());
        edges
    };
    let strip: Show = |ui, v| {
        let mut color = RgbaF32::hex(0x4cd3ff).with_alpha(v.x);
        let edges = ColorStrip::alpha(&mut color)
            .id(WidgetId::from_hash(ID))
            .show(ui);
        v.x = color.a;
        edges
    };
    let rows: [(&str, UVec2, Show, Vec2, Spot); 4] = [
        (
            "slider",
            UVec2::new(118, 18),
            slider,
            Vec2::new(1.0, 0.0),
            Some((Vec2::new(59.0, 9.0), Vec2::new(0.5, 0.0))),
        ),
        (
            "drag value",
            UVec2::new(300, 100),
            drag_value,
            Vec2::new(10.0, 0.0),
            None,
        ),
        (
            "color field",
            UVec2::new(208, 160),
            field,
            Vec2::ONE,
            Some((Vec2::new(104.0, 80.0), Vec2::splat(0.5))),
        ),
        (
            "alpha strip",
            UVec2::new(208, 14),
            strip,
            Vec2::new(1.0, 0.0),
            Some((Vec2::new(104.0, 7.0), Vec2::new(0.5, 0.0))),
        ),
    ];
    for (label, surface, show, start, spot) in rows {
        let mut h = Harness::mono(surface);
        let mut value = start;
        h.frame_value(|ui| show(ui, &mut value));
        h.ui_mut().set_focus(id);
        h.key(Key::ArrowRight);
        let keyed = h.frame_value(|ui| show(ui, &mut value));
        assert_eq!(value, start, "{label}: the key moves nothing at the bound");
        keyed.assert_signals(false, false, &format!("{label}: key at the bound"));

        let click = |h: &mut Harness, value: &mut Vec2, at: Vec2| {
            h.press(at, PointerButton::Left);
            h.frame_value(|ui| show(ui, value));
            h.release(PointerButton::Left);
            h.frame_value(|ui| show(ui, value)).committed
        };
        if let Some((at, there)) = spot {
            assert!(click(&mut h, &mut value, at), "{label}: a click that moves");
            assert_eq!(value, there, "{label}: the click's spot");
            assert!(
                !click(&mut h, &mut value, at),
                "{label}: a click on the spot the value holds"
            );
            assert_eq!(value, there, "{label}: the second click leaves it");
        } else {
            // The scrub goes 20 px right, clamped at 10, then back to where it began.
            h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
            h.frame_value(|ui| show(ui, &mut value));
            h.drag_to(Vec2::new(70.0, 20.0));
            h.frame_value(|ui| show(ui, &mut value));
            h.hover(Vec2::new(50.0, 20.0));
            h.frame_value(|ui| show(ui, &mut value));
            h.release(PointerButton::Left);
            let released = h.frame_value(|ui| show(ui, &mut value));
            assert_eq!(value, start, "{label}: the scrub comes back");
            assert!(!released.committed, "{label}: a scrub that moves nothing");
        }
    }
}
