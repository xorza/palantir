//! The contract every gesture-driven value widget keeps, for an app that takes a value only on its
//! commit: one commit a gesture, with the final value.

use glam::{UVec2, Vec2};

use crate::host::harness::Harness;
use crate::primitives::color::RgbaF32;
use crate::primitives::color::color_coords::ColorCoords;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::layout::sizing::Sizing;
use crate::ui::Ui;
use crate::ui::edit::Edit;
use crate::ui::edit::test_internals::Given;
use crate::widget_core::configure::Configure;
use crate::widgets::color_field::ColorField;
use crate::widgets::color_strip::ColorStrip;
use crate::widgets::drag_value::DragValue;
use crate::widgets::editable_label::EditableLabel;
use crate::widgets::text_edit::TextEdit;

const ID: &str = "deferred-commit";

/// One widget under the contract: its window, the value it starts at, and how it is shown and read.
#[expect(clippy::type_complexity, reason = "one fn over one event type")]
struct Subject<T> {
    label: &'static str,
    surface: UVec2,
    start: T,
    show: fn(&mut Ui<Edit<T>>, &T) -> Response<Edit<T>>,
    read: fn(&T) -> Vec2,
}

/// A subject's harness, and the value its app keeps.
struct Bench<'s, T> {
    subject: &'s Subject<T>,
    h: Harness<Edit<T>>,
    kept: T,
}

impl<'s, T: Clone + 'static> Bench<'s, T> {
    fn new(subject: &'s Subject<T>) -> Self {
        let mut bench = Self {
            subject,
            h: Harness::acting(subject.surface),
            kept: subject.start.clone(),
        };
        bench.frame();
        bench
    }

    fn frame(&mut self) -> Given<T> {
        let show = self.subject.show;
        self.h.frame_deferred(&mut self.kept, |ui, value| {
            show(ui, value).on_event(ui, Clone::clone);
        })
    }

    fn reading(&self) -> Vec2 {
        (self.subject.read)(&self.kept)
    }

    /// One frame, whose changes and commits must be `changes` then `commits`, by their readings.
    #[track_caller]
    fn expect(&mut self, changes: &[Vec2], commits: &[Vec2], step: &str) {
        let label = format!("{}: {step}", self.subject.label);
        let given = self.frame().0;
        let read = self.subject.read;
        let of = |committed: bool| -> Vec<Vec2> {
            let edits = given.iter().filter_map(|edit| match edit {
                Edit::Changed(value) => (!committed).then(|| read(value)),
                Edit::Committed(value) => committed.then(|| read(value)),
            });
            edits.collect()
        };
        assert_eq!(of(false), changes, "{label}: changes");
        assert_eq!(of(true), commits, "{label}: commits");
    }
}

/// Scrubs 1 a pixel, up to 100.
fn drag_value(start: f64) -> Subject<f64> {
    Subject {
        label: "drag value",
        surface: UVec2::new(300, 100),
        start,
        show: |ui, value| {
            DragValue::new(*value)
                .editable(false)
                .range(0.0..=100.0)
                .size((Sizing::fixed(100.0), Sizing::fixed(40.0)))
                .id(WidgetId::from_hash(ID))
                .show(ui)
        },
        read: |value| Vec2::new(*value as f32, 0.0),
    }
}

/// Reads saturation across its 208 px and value up its 160.
fn color_field(saturation: f32, value: f32) -> Subject<ColorCoords> {
    Subject {
        label: "color field",
        surface: UVec2::new(208, 160),
        start: ColorCoords::default()
            .with_hue(0.3)
            .with_saturation(saturation)
            .with_value(value),
        show: |ui, coords| {
            ColorField::new(*coords)
                .id(WidgetId::from_hash(ID))
                .show(ui)
        },
        read: |coords| Vec2::new(coords.saturation(), coords.value()),
    }
}

/// Reads x / 208.
fn alpha_strip() -> Subject<RgbaF32> {
    Subject {
        label: "alpha strip",
        surface: UVec2::new(208, 14),
        start: RgbaF32::hex(0x4cd3ff).with_alpha(1.0),
        show: |ui, color| {
            ColorStrip::alpha(*color)
                .id(WidgetId::from_hash(ID))
                .show(ui)
        },
        read: |color| Vec2::new(color.a, 0.0),
    }
}

/// A gesture: a press, what it writes if anything, and drags with what each of them writes.
struct Gesture {
    press: Vec2,
    pressed: Option<Vec2>,
    drags: [(Vec2, Vec2); 2],
}

/// A drag gives each value it passes and commits once, on the release, the last one; the app holds
/// its own until then. A pointer held still gives nothing, and neither does one that leaves the
/// window before the release, which then has no position of its own. A click commits the value its
/// press wrote.
#[test]
fn a_gesture_commits_once_with_its_final_value() {
    // 20 and then 25 px right of the press are 30 and 35.
    let scrub = Gesture {
        press: Vec2::new(50.0, 20.0),
        pressed: None,
        drags: [
            (Vec2::new(70.0, 20.0), Vec2::new(30.0, 0.0)),
            (Vec2::new(75.0, 20.0), Vec2::new(35.0, 0.0)),
        ],
    };
    commits_once(&drag_value(10.0), &scrub);
    let across = Gesture {
        press: Vec2::new(104.0, 80.0),
        pressed: Some(Vec2::splat(0.5)),
        drags: [
            (Vec2::new(156.0, 120.0), Vec2::new(0.75, 0.25)),
            (Vec2::new(156.0, 40.0), Vec2::splat(0.75)),
        ],
    };
    commits_once(&color_field(0.2, 0.2), &across);
    let along = Gesture {
        press: Vec2::new(52.0, 7.0),
        pressed: Some(Vec2::new(0.25, 0.0)),
        drags: [
            (Vec2::new(104.0, 7.0), Vec2::new(0.5, 0.0)),
            (Vec2::new(156.0, 7.0), Vec2::new(0.75, 0.0)),
        ],
    };
    commits_once(&alpha_strip(), &along);
}

fn commits_once<T: Clone + 'static>(subject: &Subject<T>, gesture: &Gesture) {
    let mut bench = Bench::new(subject);
    let start = bench.reading();
    bench.h.press(gesture.press, PointerButton::Left);
    bench.expect(gesture.pressed.as_slice(), &[], "the press");
    bench.expect(&[], &[], "held still");
    for (at, value) in gesture.drags {
        bench.h.drag_to(at);
        bench.expect(&[value], &[], "a drag");
        assert_eq!(bench.reading(), start, "{}: mid-drag", subject.label);
    }
    let [_, (_, last)] = gesture.drags;
    bench.h.pointer_left();
    bench.expect(&[], &[], "the pointer left");
    bench.h.release(PointerButton::Left);
    bench.expect(&[], &[last], "the release");
    assert_eq!(bench.reading(), last, "{}", subject.label);
    bench.expect(&[], &[], "after it");

    let mut bench = Bench::new(subject);
    bench.h.press(gesture.press, PointerButton::Left);
    bench.expect(gesture.pressed.as_slice(), &[], "a click's press");
    bench.h.release(PointerButton::Left);
    bench.expect(&[], gesture.pressed.as_slice(), "a click");
    bench.expect(&[], &[], "after the click");
}

/// The left press owns the value: an arrow under it is taken and moves nothing, and the release
/// commits once what the pointer asked for.
#[test]
fn an_arrow_under_a_held_press_moves_nothing() {
    let center = Vec2::new(50.0, 20.0);
    let scrubbed = Vec2::new(30.0, 0.0);
    keeps_to_the_press(&drag_value(10.0), center, 20.0, scrubbed);
    let middle = Vec2::new(104.0, 80.0);
    keeps_to_the_press(&color_field(0.2, 0.2), middle, 0.0, Vec2::splat(0.5));
    let quarter = Vec2::new(52.0, 7.0);
    keeps_to_the_press(&alpha_strip(), quarter, 0.0, Vec2::new(0.25, 0.0));
}

fn keeps_to_the_press<T: Clone + 'static>(
    subject: &Subject<T>,
    press: Vec2,
    travel: f32,
    want: Vec2,
) {
    let mut bench = Bench::new(subject);
    bench.h.ui_mut().set_focus(WidgetId::from_hash(ID));
    bench.frame();
    bench.h.press(press, PointerButton::Left);
    if travel > 0.0 {
        bench.h.drag_to(press + Vec2::new(travel, 0.0));
    }
    bench.expect(&[want], &[], "the press");
    for key in [Key::ArrowUp, Key::ArrowRight] {
        bench.h.key(key);
        bench.expect(&[], &[], &format!("{key:?}"));
    }
    bench.h.release(PointerButton::Left);
    bench.expect(&[], &[want], "the release");
}

/// A commit is of a change, as HTML's `change` event is. Each widget starts at its largest value,
/// where an arrow toward that bound gives nothing. A click on another spot then moves the value and
/// commits it, and a second one there gives nothing; a scrub that comes back to where it began
/// commits nothing either.
#[test]
fn a_gesture_that_moves_nothing_commits_nothing() {
    let subject = drag_value(100.0);
    let mut bench = Bench::new(&subject);
    stays_at_the_bound(&mut bench);
    bench.h.press(Vec2::new(50.0, 20.0), PointerButton::Left);
    bench.h.drag_to(Vec2::new(70.0, 20.0));
    bench.expect(&[], &[], "past the bound");
    bench.h.drag_to(Vec2::new(30.0, 20.0));
    bench.expect(&[Vec2::new(80.0, 0.0)], &[], "out");
    bench.h.hover(Vec2::new(50.0, 20.0));
    bench.expect(&[Vec2::new(100.0, 0.0)], &[], "back");
    bench.h.release(PointerButton::Left);
    bench.expect(&[], &[], "the release");

    let subject = color_field(1.0, 1.0);
    let mut bench = Bench::new(&subject);
    stays_at_the_bound(&mut bench);
    commits_a_spot_once(&mut bench, Vec2::new(104.0, 80.0), Vec2::splat(0.5));
    let subject = alpha_strip();
    let mut bench = Bench::new(&subject);
    stays_at_the_bound(&mut bench);
    commits_a_spot_once(&mut bench, Vec2::new(104.0, 7.0), Vec2::new(0.5, 0.0));
}

fn stays_at_the_bound<T: Clone + 'static>(bench: &mut Bench<'_, T>) {
    bench.h.ui_mut().set_focus(WidgetId::from_hash(ID));
    bench.h.key(Key::ArrowRight);
    bench.expect(&[], &[], "a key at the bound");
}

fn commits_a_spot_once<T: Clone + 'static>(bench: &mut Bench<'_, T>, at: Vec2, want: Vec2) {
    for (values, step) in [
        (&[want][..], "a click that moves"),
        (&[], "one that does not"),
    ] {
        bench.h.press(at, PointerButton::Left);
        bench.h.release(PointerButton::Left);
        bench.expect(values, values, step);
    }
}

/// A drag value opened and left with nothing typed gives nothing, by a press elsewhere or by Enter;
/// with 7 typed, either commits it once.
#[test]
fn an_editor_commits_a_deferred_change_once() {
    let id = WidgetId::from_hash(ID);
    let subject = Subject {
        show: |ui, value| {
            DragValue::new(*value)
                .size((Sizing::fixed(100.0), Sizing::fixed(40.0)))
                .id(WidgetId::from_hash(ID))
                .show(ui)
        },
        ..drag_value(5.0)
    };
    let seven = &[Vec2::new(7.0, 0.0)][..];
    for typed in [false, true] {
        for enter in [false, true] {
            let mut bench = Bench::new(&subject);
            bench.h.click(id);
            bench.expect(&[], &[], "the click");
            assert!(DragValue::is_editing(bench.h.ui(), id));
            let values = if typed { seven } else { &[] };
            if typed {
                bench.h.key(Key::Char('7'));
            }
            bench.expect(values, &[], "typed");
            if enter {
                bench.h.key(Key::Enter);
            } else {
                bench.h.click(Vec2::new(200.0, 80.0));
            }
            bench.expect(&[], values, &format!("typed {typed}, Enter {enter}"));
            assert!(!DragValue::is_editing(bench.h.ui(), id));
            bench.expect(&[], &[], "after it");
        }
    }
}

/// A press on the bare surface ends an edit the app does not take: the frame that ends it shows the
/// app's text or number again, and asks for no other.
#[test]
fn a_refused_edit_ends_on_the_apps_value() {
    type Show = fn(&mut Ui<()>, WidgetId);

    const SIZE: (Sizing, Sizing) = (Sizing::fixed(100.0), Sizing::fixed(40.0));

    let id = WidgetId::from_hash(ID);
    let shows: [(&str, Show); 3] = [
        ("field", |ui, id| {
            TextEdit::new("5").id(id).size(SIZE).show(ui);
        }),
        ("editable label", |ui, id| {
            EditableLabel::new("5").id(id).size(SIZE).show(ui);
        }),
        ("drag value", |ui, id| {
            DragValue::new(5.0).id(id).size(SIZE).show(ui);
        }),
    ];
    for (label, show) in shows {
        let mut h = Harness::acting::<()>(UVec2::new(300, 100));
        let show = |ui: &mut Ui<()>| show(ui, id);
        h.frame(show);
        if label == "editable label" {
            h.command(|commands| EditableLabel::start_editing(commands, id));
        } else {
            h.click(id);
        }
        h.prime(2, show);
        assert_eq!(h.ui().focused(), Some(id), "{label}: premise");
        h.key(Key::Char('7'));
        h.frame(show);
        assert_ne!(TextEdit::draft(h.ui(), id), Some("5"), "{label}: premise");
        h.press(Vec2::new(200.0, 80.0), PointerButton::Left);
        assert!(!h.frame(show).repaint_requested, "{label}");
        if label == "field" {
            assert_eq!(TextEdit::draft(h.ui(), id), Some("5"));
        }
        assert!(!EditableLabel::is_editing(h.ui(), id));
        assert!(!DragValue::is_editing(h.ui(), id));
    }
}
