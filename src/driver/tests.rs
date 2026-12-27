use std::cmp::Ordering;
use std::convert::Infallible;
use std::num::NonZeroU32;
use std::time::Duration;

use glam::{UVec2, Vec2};

use crate::driver::agent_window::AgentWindow;
use crate::driver::error::{LocateError, PlayError, StepError};
use crate::driver::locate_miss::LocateMiss;
use crate::driver::locator::{Found, Locate, Locator, Reach};
use crate::driver::play::{self, Stage};
use crate::driver::play_step::PlayStep;
use crate::host::harness::Harness;
use crate::internals::recorded_app;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::{PointerButton, PointerKind};
use crate::primitives::input::sense::Sense;
use crate::primitives::input::shortcut::{Shortcut, ShortcutMods};
use crate::primitives::input::zoom_factor::ZoomFactor;
use crate::primitives::layout::clip_mode::ClipMode;
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::ui::internals::Ui;
use crate::ui::shown_frame::ShownFrame;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::button::Button;
use crate::widgets::modal::Modal;
use crate::widgets::panel::Panel;
use crate::widgets::scroll::Scroll;
use crate::widgets::text::Text;

/// Buttons 60 × 20 on a canvas: "One" at (10, 10), "Two" at (10, 40), two "Twin" at (10, 70) and
/// (10, 100), "Over" recorded on top of "Under" at (100, 10), a "Label" that only hovers on top of
/// "Behind" at (100, 40), a "Dup" under "Cover" at (100, 70) and another "Dup" free at (100, 100),
/// a disabled "Off" at (200, 70), and "Hidden" placed below a 40 × 20 clip at (200, 10).
fn scene(ui: &mut Ui) {
    let button = |ui: &mut Ui, id: &str, label: &str, pos: Vec2| {
        Button::new()
            .id(WidgetId::from_hash(id))
            .label(label)
            .size((Sizing::fixed(60.0), Sizing::fixed(20.0)))
            .at(pos)
            .disabled(label == "Off")
            .show(ui);
    };
    Panel::canvas()
        .auto_id()
        .size(SizeSpec::FILL)
        .show(ui, |ui| {
            button(ui, "one", "One", Vec2::new(10.0, 10.0));
            button(ui, "two", "Two", Vec2::new(10.0, 40.0));
            button(ui, "twin-a", "Twin", Vec2::new(10.0, 70.0));
            button(ui, "twin-b", "Twin", Vec2::new(10.0, 100.0));
            button(ui, "under", "Under", Vec2::new(100.0, 10.0));
            button(ui, "over", "Over", Vec2::new(100.0, 10.0));
            button(ui, "behind", "Behind", Vec2::new(100.0, 40.0));
            Text::new("Label")
                .id(WidgetId::from_hash("label"))
                .sense(Sense::HOVER)
                .at(Vec2::new(100.0, 40.0))
                .show(ui);
            button(ui, "dup-covered", "Dup", Vec2::new(100.0, 70.0));
            button(ui, "cover", "Cover", Vec2::new(100.0, 70.0));
            button(ui, "dup-free", "Dup", Vec2::new(100.0, 100.0));
            button(ui, "off", "Off", Vec2::new(200.0, 70.0));
            Panel::canvas()
                .auto_id()
                .size((Sizing::fixed(40.0), Sizing::fixed(20.0)))
                .at(Vec2::new(200.0, 10.0))
                .clip(ClipMode::Rect)
                .show(ui, |ui| {
                    button(ui, "hidden", "Hidden", Vec2::new(0.0, 50.0));
                });
        });
}

fn primed() -> Harness {
    let mut h = Harness::new(UVec2::new(400, 300));
    h.prime(2, scene);
    h
}

fn find(h: &Harness, locator: &Locator) -> Result<Found, LocateError> {
    locator.find(&(), h.shown())
}

fn text(text: &str) -> Locator {
    Locator::from(text)
}

/// A widget found by its text and by its id is its visible rect, pressed at the center; a point is
/// itself with an empty rect; an offset moves both the rect and the point.
#[test]
fn a_locator_finds_a_widget_by_text_id_and_point() {
    let h = primed();
    let one = Found::center_of(Rect::new(10.0, 10.0, 60.0, 20.0));
    assert_eq!(find(&h, &text("One")), Ok(one));
    assert_eq!(find(&h, &WidgetId::from_hash("one").into()), Ok(one));
    let point = Vec2::new(3.0, 4.0);
    assert_eq!(
        find(&h, &point.into()),
        Ok(Found {
            rect: Rect::new(3.0, 4.0, 0.0, 0.0),
            point,
        })
    );
    assert_eq!(
        find(&h, &text("One").offset(Vec2::new(5.0, -2.0))),
        Ok(Found {
            rect: Rect::new(15.0, 8.0, 60.0, 20.0),
            point: Vec2::new(45.0, 18.0),
        })
    );
}

/// Two widgets showing one text are ambiguous, each listed at its center; `nth` picks by paint
/// order and refuses an index past them. An id names one place, at 0. The pick comes before the
/// offset in either order of the calls, offsets add, and a second pick replaces the first.
#[test]
fn nth_picks_among_ambiguous_matches() {
    let h = primed();
    assert_eq!(
        find(&h, &text("Twin")),
        Err(LocateError::Ambiguous {
            locator: r#"Text("Twin")"#.to_owned(),
            matches: vec![
                find(&h, &text("Twin").nth(0)).unwrap(),
                find(&h, &text("Twin").nth(1)).unwrap(),
            ],
        })
    );
    let nth = |n| text("Twin").nth(n);
    assert_eq!(
        find(&h, &nth(1)),
        Ok(Found::center_of(Rect::new(10.0, 100.0, 60.0, 20.0)))
    );
    assert_eq!(
        find(&h, &nth(2)),
        Err(LocateError::NoNth {
            locator: r#"Text("Twin").nth(2)"#.to_owned(),
            count: 2,
        })
    );
    let of_id = |n| Locator::from(WidgetId::from_hash("one")).nth(n);
    assert_eq!(
        find(&h, &of_id(0)),
        Ok(Found::center_of(Rect::new(10.0, 10.0, 60.0, 20.0)))
    );
    assert_eq!(
        find(&h, &of_id(1)),
        Err(LocateError::NoNth {
            locator: format!("Id({:?}).nth(1)", WidgetId::from_hash("one")),
            count: 1,
        })
    );
    // The second twin at (40, 110), moved by (5, -2) and (1, 1).
    let moved = Ok(Found {
        rect: Rect::new(16.0, 99.0, 60.0, 20.0),
        point: Vec2::new(46.0, 109.0),
    });
    let by = Vec2::new(5.0, -2.0);
    assert_eq!(find(&h, &nth(1).offset(by).offset(Vec2::ONE)), moved);
    assert_eq!(
        find(&h, &text("Twin").offset(by).nth(0).offset(Vec2::ONE).nth(1)),
        moved
    );
}

/// A widget under another is covered at its center, and a text that a covered widget and a free
/// one show finds the free one; one only a clip shows is off screen; a text no widget shows lists
/// the visible texts that contain it, or the first ten; an id no interactive widget has lists
/// nothing. A press refuses a disabled widget, which a hover still finds.
#[test]
fn a_locator_says_why_it_found_nothing() {
    let h = primed();
    assert_eq!(
        find(&h, &text("Under")),
        Err(LocateError::Covered {
            locator: r#"Text("Under")"#.to_owned(),
            point: Vec2::new(130.0, 20.0),
        })
    );
    assert!(find(&h, &text("Over")).is_ok());
    assert_eq!(
        find(&h, &text("Dup")),
        Ok(Found::center_of(Rect::new(100.0, 100.0, 60.0, 20.0)))
    );
    assert!(
        find(&h, &text("Behind")).is_ok(),
        "a label that only hovers takes no press from the button under it"
    );
    assert_eq!(
        find(&h, &text("Hidden")),
        Err(LocateError::OffScreen {
            locator: r#"Text("Hidden")"#.to_owned()
        })
    );
    let listed = |texts: &[&str]| texts.iter().map(|text| (*text).to_owned()).collect();
    assert_eq!(
        find(&h, &text("tw")),
        Err(LocateError::NotFound {
            locator: r#"Text("tw")"#.to_owned(),
            nearest: listed(&["Two", "Twin", "Twin"]),
        })
    );
    assert_eq!(
        find(&h, &text("zzz")),
        Err(LocateError::NotFound {
            locator: r#"Text("zzz")"#.to_owned(),
            nearest: listed(&[
                "One", "Two", "Twin", "Twin", "Under", "Over", "Behind", "Label", "Dup", "Cover"
            ]),
        })
    );
    assert!(matches!(
        find(&h, &WidgetId::from_hash("absent").into()),
        Err(LocateError::NotFound { nearest, .. }) if nearest.is_empty()
    ));
    let off = text("Off");
    assert_eq!(
        off.point_for(&(), h.shown(), Reach::Press),
        Err(LocateError::Disabled {
            locator: r#"Text("Off")"#.to_owned()
        })
    );
    assert_eq!(
        off.point_for(&(), h.shown(), Reach::Hover),
        Ok(Vec2::new(230.0, 80.0))
    );
    assert_eq!(
        text("One").point_for(&(), h.shown(), Reach::Press),
        Ok(Vec2::new(40.0, 20.0))
    );
}

/// An offset place is tested where it lands: a 200 × 40 row that clicks, with a button over its
/// center (100, 20), is covered there, free at (10, 20), and covered at (180, 20) by a sibling over
/// its last 40 px. Past its edge nothing covers it, as the place is beside it.
#[test]
fn an_offset_widget_is_reached_where_it_lands() {
    let row = WidgetId::from_hash("row");
    let mut h = Harness::new(UVec2::new(400, 300));
    h.prime(2, |ui| {
        Panel::canvas()
            .auto_id()
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                let block = |ui: &mut Ui, id, pos, size: (f32, f32)| {
                    Block::new()
                        .id(id)
                        .sense(Sense::CLICK)
                        .size(size)
                        .at(pos)
                        .show(ui);
                };
                block(ui, row, Vec2::ZERO, (200.0, 40.0));
                let button = WidgetId::from_hash("button");
                block(ui, button, Vec2::new(80.0, 10.0), (40.0, 20.0));
                let sibling = WidgetId::from_hash("sibling");
                block(ui, sibling, Vec2::new(160.0, 0.0), (40.0, 40.0));
            });
    });
    for (x, reached) in [(0.0, false), (-90.0, true), (80.0, false), (110.0, true)] {
        let locator = Locator::from(row).offset(Vec2::new(x, 0.0));
        let point = Vec2::new(100.0 + x, 20.0);
        let want = if reached {
            Ok(Found {
                rect: Rect::new(x, 0.0, 200.0, 40.0),
                point,
            })
        } else {
            Err(LocateError::Covered {
                locator: format!("{locator:?}"),
                point,
            })
        };
        assert_eq!(find(&h, &locator), want, "{x}");
    }
}

/// A widget that only scrolls is reached at its center, (50, 50), whatever lies inside it, a scroll
/// of its own included, and under a widget that takes no scroll; a dialog takes the scroll from it,
/// so a play that scrolls or pinches there fails at its step. One that only takes focus is covered
/// by what a press lands on.
#[test]
fn a_scroll_under_a_dialog_is_covered() {
    let list = WidgetId::from_hash("list");
    let field = WidgetId::from_hash("field");
    let scene = |ui: &mut Ui, nested: bool, label: bool, dialog: bool, press: bool| {
        Panel::canvas()
            .auto_id()
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                Scroll::vertical().id(list).size(100.0).show(ui, |ui| {
                    if nested {
                        let inner = Scroll::vertical().id(WidgetId::from_hash("inner"));
                        inner.size(100.0).show(ui, |ui| {
                            Block::new().auto_id().size((50.0, 300.0)).show(ui);
                        });
                    }
                    Block::new().auto_id().size((50.0, 300.0)).show(ui);
                });
                if label {
                    let label = Block::new().auto_id().sense(Sense::CLICK);
                    label.size(100.0).show(ui);
                }
                let at = Vec2::new(200.0, 0.0);
                Block::new()
                    .id(field)
                    .focusable(true)
                    .size(20.0)
                    .at(at)
                    .show(ui);
                if press {
                    let over = Block::new().auto_id().sense(Sense::CLICK);
                    over.size(20.0).at(at).show(ui);
                }
            });
        if dialog {
            Modal::new().show(ui, |ui| {
                Block::new().auto_id().size(20.0).show(ui);
            });
        }
    };
    let locator = Locator::from(list);
    let covered = LocateError::Covered {
        locator: format!("{locator:?}"),
        point: Vec2::new(50.0, 50.0),
    };
    for (nested, label, dialog) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let mut h = Harness::new(UVec2::new(400, 300));
        let record = |ui: &mut Ui| scene(ui, nested, label, dialog, false);
        h.prime(3, record);
        let mut app = recorded_app(record);
        let found = find(&h, &locator).map(|found| found.point);
        let played = [
            PlayStep::Scroll {
                at: locator.clone(),
                delta: WheelDelta::pixels(Vec2::new(0.0, 10.0)),
            },
            PlayStep::Pinch {
                at: locator.clone(),
                factor: ZoomFactor::new(1.5).unwrap(),
            },
        ]
        .map(|action| h.session(&mut app).play(&[action]).map(drop));
        let label = format!("nested {nested}, label {label}, dialog {dialog}");
        if dialog {
            assert_eq!(found, Err(covered.clone()), "{label}");
            let refused = Err(StepError {
                step: 0,
                source: PlayError::Locate(covered.clone()),
            });
            assert_eq!(played, [refused.clone(), refused], "{label}");
        } else {
            assert_eq!(found, Ok(Vec2::new(50.0, 50.0)), "{label}");
            assert_eq!(played, [Ok(()), Ok(())], "{label}");
        }
    }
    for press in [false, true] {
        let mut h = Harness::new(UVec2::new(400, 300));
        h.prime(2, |ui| scene(ui, false, false, false, press));
        assert_eq!(
            find(&h, &field.into()).is_ok(),
            !press,
            "a press over it: {press}"
        );
    }
}

#[derive(Clone, Debug)]
struct Slot(usize);

impl Locate<Vec<Rect>> for Slot {
    fn find_all(
        &self,
        app: &Vec<Rect>,
        _shown: ShownFrame<'_>,
        out: &mut Vec<Found>,
    ) -> Result<(), LocateMiss> {
        match self.0.cmp(&app.len()) {
            Ordering::Less => {
                out.extend(app.iter().skip(self.0).map(|rect| Found::center_of(*rect)));
                Ok(())
            }
            Ordering::Equal => Err(LocateMiss::not_found("slot", ["Slot 0", "Slot 1"])),
            Ordering::Greater => Err(LocateMiss::Refused {
                reason: "it was never made".to_owned(),
            }),
        }
    }
}

/// A place that names nothing and returns no error of its own.
#[derive(Clone, Debug)]
struct Nowhere;

impl Locate<Vec<Rect>> for Nowhere {
    fn find_all(
        &self,
        _app: &Vec<Rect>,
        _shown: ShownFrame<'_>,
        _out: &mut Vec<Found>,
    ) -> Result<(), LocateMiss> {
        Ok(())
    }
}

/// An app's place resolves through its `Locate`: one match is found, several are ambiguous until
/// `nth` picks one, and a miss of its own gains the whole locator's text. One that returns `Ok`
/// with nothing reads as `NotFound` with no nearest, alone and under `nth`.
#[test]
fn an_app_names_its_own_places() {
    let h = primed();
    let app = vec![
        Rect::new(0.0, 0.0, 10.0, 10.0),
        Rect::new(20.0, 0.0, 10.0, 10.0),
    ];
    let slot = |n| Locator::app(Slot(n));
    let shown = h.shown();
    assert_eq!(slot(1).find(&app, shown), Ok(Found::center_of(app[1])));
    assert!(matches!(
        slot(0).find(&app, shown),
        Err(LocateError::Ambiguous { matches, .. }) if matches.len() == 2
    ));
    assert_eq!(
        slot(0).nth(1).find(&app, shown),
        Ok(Found::center_of(app[1]))
    );
    assert_eq!(
        slot(2).nth(1).find(&app, shown),
        Err(LocateError::NotFound {
            locator: "App(Slot(2)).nth(1)".to_owned(),
            nearest: vec!["Slot 0".to_owned(), "Slot 1".to_owned()],
        })
    );
    assert_eq!(
        slot(3).find(&app, shown),
        Err(LocateError::Refused {
            locator: "App(Slot(3))".to_owned(),
            reason: "it was never made".to_owned(),
        })
    );
    let nowhere = |locator: &str| {
        Err(LocateError::NotFound {
            locator: locator.to_owned(),
            nearest: Vec::new(),
        })
    };
    let named = Locator::app(Nowhere);
    assert_eq!(named.find(&app, shown), nowhere("App(Nowhere)"));
    assert_eq!(
        named.nth(0).find(&app, shown),
        nowhere("App(Nowhere).nth(0)")
    );
}

/// Each error tells the reader what to change, and quotes the locator as it is built.
#[test]
fn locate_errors_read_as_corrections() {
    let built: Locator = Locator::text("Save").nth(1).offset(Vec2::new(3.0, -4.5));
    let locator = format!("{built:?}");
    assert_eq!(locator, r#"Text("Save").nth(1).offset(3, -4.5)"#);
    let point: Locator = Locator::point(Vec2::new(1.0, 2.0));
    assert_eq!(format!("{point:?}"), "Point(1, 2)");
    let at = |rect| Found::center_of(rect);
    for (error, reads) in [
        (
            LocateError::NotFound {
                locator: locator.clone(),
                nearest: vec!["a".to_owned(), "b".to_owned()],
            },
            "matches nothing; the nearest are: a, b",
        ),
        (
            LocateError::NotFound {
                locator: locator.clone(),
                nearest: Vec::new(),
            },
            "matches nothing",
        ),
        (
            LocateError::Ambiguous {
                locator: locator.clone(),
                matches: vec![
                    at(Rect::new(30.0, 70.0, 20.0, 20.0)),
                    at(Rect::new(30.5, 100.0, 20.0, 20.0)),
                ],
            },
            "matches 2 places; pick one with nth: 0: at (40, 80), 1: at (40.5, 110)",
        ),
        (
            LocateError::OffScreen {
                locator: locator.clone(),
            },
            "is clipped out of view; scroll it into view",
        ),
        (
            LocateError::Covered {
                locator: locator.clone(),
                point: Vec2::new(1.0, 2.5),
            },
            "lies under another widget at (1, 2.5); close what covers it",
        ),
        (
            LocateError::Disabled {
                locator: locator.clone(),
            },
            "is disabled; a press there does nothing",
        ),
        (
            LocateError::NoNth {
                locator: locator.clone(),
                count: 1,
            },
            "picks past its last match; it has 1",
        ),
        (
            LocateError::Refused {
                locator: locator.clone(),
                reason: "its page is closed".to_owned(),
            },
            "has no place: its page is closed",
        ),
    ] {
        assert_eq!(error.to_string(), format!("{locator} {reads}"));
    }
}

/// What a [`ScriptedStage`] saw, in order.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Seen {
    Mods(Modifiers),
    Press,
    Release,
    MoveTo(f32),
    KeyDown(Key),
    KeyUp(Key),
    Frame,
    Settle,
    Space,
    Noted,
}

/// A window whose frames fail from `fail_from` on, as a remote's do once a native dialog holds the
/// window's thread, each failure naming its frame in `waited`.
#[derive(Debug, Default)]
struct ScriptedStage {
    fail_from: Option<u64>,
    frames: u64,
    seen: Vec<Seen>,
}

impl Stage<Infallible> for ScriptedStage {
    fn point(&mut self, at: &Locator, _reach: Reach) -> Result<Vec2, PlayError> {
        Ok(at
            .as_point()
            .unwrap_or_else(|| panic!("the table names points: {at:?}")))
    }

    fn input(&mut self, event: InputEvent<'_>) {
        self.seen.push(match event {
            InputEvent::ModifiersChanged(mods) => Seen::Mods(mods),
            InputEvent::PointerPressed {
                button: PointerButton::Left,
                kind: PointerKind::Mouse,
            } => Seen::Press,
            InputEvent::PointerReleased(PointerButton::Left) => Seen::Release,
            InputEvent::PointerMoved(point) => Seen::MoveTo(point.x),
            InputEvent::KeyDown { key, .. } => Seen::KeyDown(key),
            InputEvent::KeyUp { key } => Seen::KeyUp(key),
            event => panic!("the table sends no {event:?}"),
        });
    }

    fn frame(&mut self) -> Result<(), PlayError> {
        self.seen.push(Seen::Frame);
        let frame = self.frames;
        self.frames += 1;
        if self.fail_from.is_some_and(|from| frame >= from) {
            return Err(PlayError::NoFrame {
                waited: Duration::from_millis(frame),
            });
        }
        Ok(())
    }

    fn settle(&mut self) -> Result<(), PlayError> {
        self.seen.push(Seen::Settle);
        Ok(())
    }

    fn wait(&mut self, _dt: Duration) -> Result<(), PlayError> {
        panic!("the table waits for nothing");
    }

    fn space_press(&mut self) -> Result<(), PlayError> {
        self.seen.push(Seen::Space);
        Ok(())
    }

    fn note_press(&mut self) {
        self.seen.push(Seen::Noted);
    }
}

/// A frame that fails mid-step leaves nothing held: each press and key still comes back up and the
/// modifiers clear, a drag takes no move past the failure, no later frame runs, the first failure
/// is the step's error, and a press still counts for the next one's spacing. Only a `KeyDown` that
/// succeeds keeps its key down; a step with no modifiers leaves held ones held.
#[test]
fn a_failed_frame_releases_what_the_step_holds() {
    use Seen::{Frame, MoveTo, Noted, Press, Release, Settle, Space};

    let chord = Shortcut::ctrl('O');
    let (down, up) = (Seen::KeyDown(chord.key), Seen::KeyUp(chord.key));
    let (ctrl, none) = (Seen::Mods(Modifiers::CTRL), Seen::Mods(Modifiers::NONE));
    let mods = chord.mods;
    let plain = Shortcut::key(chord.key);
    let at = Locator::point(Vec2::new(10.0, 0.0));
    let drag = PlayStep::Drag {
        from: at.clone(),
        to: Locator::point(Vec2::new(30.0, 0.0)),
        button: PointerButton::Left,
        mods,
        steps: NonZeroU32::new(2).unwrap(),
    };
    let plain_drag = PlayStep::Drag {
        from: at.clone(),
        to: Locator::point(Vec2::new(30.0, 0.0)),
        button: PointerButton::Left,
        mods: ShortcutMods::NONE,
        steps: NonZeroU32::MIN,
    };
    let click = PlayStep::Click {
        at: at.clone(),
        button: PointerButton::Left,
        mods,
    };
    let plain_click = PlayStep::click(at.clone());
    let hover = [MoveTo(10.0), Settle, Space];
    let one_click = [Press, Frame, Release, Frame];
    let cases: [(&str, PlayStep, Option<u64>, Vec<Seen>); 19] = [
        (
            "a key up",
            PlayStep::KeyUp(chord),
            None,
            vec![ctrl, up, none, Settle],
        ),
        (
            "a key with no modifiers",
            PlayStep::Key(plain),
            None,
            vec![down, Frame, up, Settle],
        ),
        (
            "a key down with no modifiers",
            PlayStep::KeyDown(plain),
            None,
            vec![down, Frame, Settle],
        ),
        (
            "a key up with no modifiers",
            PlayStep::KeyUp(plain),
            None,
            vec![up, Settle],
        ),
        (
            "a click with no modifiers",
            plain_click,
            None,
            [&hover[..], &one_click[..], &[Noted, Settle]].concat(),
        ),
        (
            "a drag with no modifiers",
            plain_drag,
            None,
            [
                &hover[..],
                &[
                    Press,
                    Frame,
                    MoveTo(30.0),
                    Frame,
                    Release,
                    Frame,
                    Noted,
                    Settle,
                ],
            ]
            .concat(),
        ),
        (
            "a key",
            PlayStep::Key(chord),
            None,
            vec![ctrl, down, Frame, up, none, Settle],
        ),
        (
            "a key's frame fails",
            PlayStep::Key(chord),
            Some(0),
            vec![ctrl, down, Frame, up, none],
        ),
        (
            "a key down",
            PlayStep::KeyDown(chord),
            None,
            vec![ctrl, down, Frame, none, Settle],
        ),
        (
            "a key down's frame fails",
            PlayStep::KeyDown(chord),
            Some(0),
            vec![ctrl, down, Frame, up, none],
        ),
        (
            "a drag",
            drag.clone(),
            None,
            [
                &hover[..],
                &[
                    ctrl,
                    Press,
                    Frame,
                    MoveTo(20.0),
                    Frame,
                    MoveTo(30.0),
                    Frame,
                    Release,
                    Frame,
                    none,
                    Noted,
                    Settle,
                ],
            ]
            .concat(),
        ),
        (
            "a drag's press frame fails",
            drag.clone(),
            Some(0),
            [&hover[..], &[ctrl, Press, Frame, Release, none, Noted]].concat(),
        ),
        (
            "a drag's first move fails",
            drag.clone(),
            Some(1),
            [
                &hover[..],
                &[
                    ctrl,
                    Press,
                    Frame,
                    MoveTo(20.0),
                    Frame,
                    Release,
                    none,
                    Noted,
                ],
            ]
            .concat(),
        ),
        (
            "a drag's release frame fails",
            drag,
            Some(3),
            [
                &hover[..],
                &[
                    ctrl,
                    Press,
                    Frame,
                    MoveTo(20.0),
                    Frame,
                    MoveTo(30.0),
                    Frame,
                    Release,
                    Frame,
                    none,
                    Noted,
                ],
            ]
            .concat(),
        ),
        (
            "a click",
            click.clone(),
            None,
            [
                &hover[..],
                &[ctrl, Press, Frame, Release, Frame, none, Noted, Settle],
            ]
            .concat(),
        ),
        (
            "a click's press frame fails",
            click.clone(),
            Some(0),
            [&hover[..], &[ctrl, Press, Frame, Release, none, Noted]].concat(),
        ),
        (
            "a click's release frame fails",
            click,
            Some(1),
            [
                &hover[..],
                &[ctrl, Press, Frame, Release, Frame, none, Noted],
            ]
            .concat(),
        ),
        (
            "a double click, its four edges at once",
            PlayStep::DoubleClick(at.clone()),
            None,
            [
                &hover[..],
                &[Press, Release, Press, Release, Frame, Noted, Settle],
            ]
            .concat(),
        ),
        (
            "a double click's frame fails",
            PlayStep::DoubleClick(at),
            Some(0),
            [&hover[..], &[Press, Release, Press, Release, Frame, Noted]].concat(),
        ),
    ];
    for (label, action, fail_from, want) in cases {
        let mut stage = ScriptedStage {
            fail_from,
            ..ScriptedStage::default()
        };
        let played = play::play(&mut stage, &action);
        let error = fail_from.map(|frame| PlayError::NoFrame {
            waited: Duration::from_millis(frame),
        });
        assert_eq!(played.err(), error, "{label}");
        assert_eq!(stage.seen, want, "{label}");
    }
}

/// A typed text goes in 256 characters at a time, 512 of the 1024 events a window holds back, each
/// burst settled before the next: 300 are 256, a settle and 44; 256 are one burst.
#[test]
fn a_long_text_settles_between_its_bursts() {
    let typed =
        |count: usize| [Seen::KeyDown(Key::Char('b')), Seen::KeyUp(Key::Char('b'))].repeat(count);
    for (count, want) in [
        (256, [typed(256), vec![Seen::Settle]].concat()),
        (
            300,
            [
                typed(256),
                vec![Seen::Settle],
                typed(44),
                vec![Seen::Settle],
            ]
            .concat(),
        ),
    ] {
        let mut stage = ScriptedStage::default();
        play::play(&mut stage, &PlayStep::Type("b".repeat(count))).unwrap();
        assert_eq!(stage.seen, want, "{count}");
    }
}

/// A typed character's key: a printing one is its `Char`, a newline Enter and a tab Tab, as a
/// keyboard types them; any other control character, escape and NUL among them, types no key.
#[test]
fn a_typed_character_is_the_key_a_keyboard_types_it_with() {
    for (c, key) in [
        ('a', Some(Key::Char('a'))),
        (' ', Some(Key::Char(' '))),
        ('ζ', Some(Key::Char('ζ'))),
        ('\n', Some(Key::Enter)),
        ('\t', Some(Key::Tab)),
        ('\u{1b}', None),
        ('\r', None),
        ('\0', None),
    ] {
        assert_eq!(play::typed_key(c), key, "{c:?}");
    }
}
