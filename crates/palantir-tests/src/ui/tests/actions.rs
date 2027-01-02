//! The rows of a record, the actions they give `App::update`, and the commands it asks for.

use std::array;
use std::cell::{Cell, RefCell};
use std::fmt;
use std::mem;
use std::rc::Rc;
use std::time::Duration;
use std::vec;

use glam::{UVec2, Vec2};

use crate::ui::tests::support;
use palantir_core::internals::{DRAG_THRESHOLD, INTER, panic_probe};
use palantir_core::parts::{FrameProcessing, ui};
use palantir_core::widget::{HandlerCtx, Leaf, Widget, WidgetInput};
use palantir_core::{
    App, Assets, Click, Commands, Configure, DragPhase, EffectName, EffectSource, Frame, Image,
    ImageHandle, InputEvent, Key, KeyFilter, KeyText, Modifiers, OpenEdit, PointerButton,
    PointerEvent, PointerWake, Rect, Response, Screenshot, ScreenshotError, Sense, Shortcut,
    Sizing, TabEnd, TextShaper, Ui, UiCommands, UserScale, WheelDelta, WidgetId, Window,
    WindowCommand, WindowSettings, WindowToken, ZoomFactor,
};
use palantir_host::internals::{MAX_CARRIED_FRAMES, MAX_ROUNDS};
use palantir_host::{AgentWindow, Harness, HarnessDepth};
use palantir_render::internals::headless_test_gpu;
use palantir_widgets::{Block, Button, Canvas, MenuItem, Modal, Panel, Text};

const SURFACE: UVec2 = UVec2::new(200, 200);
/// Inside a 40 x 40 widget at the origin, and a spot off every widget.
const INSIDE: Vec2 = Vec2::new(10.0, 20.0);
const OUTSIDE: Vec2 = Vec2::new(150.0, 150.0);

fn harness<A: 'static>() -> Harness<A> {
    Harness::builder(SURFACE)
        .actions::<A>()
        .shaper(TextShaper::mono())
        .build()
}

const A: WidgetId = WidgetId::named("a");

const B: WidgetId = WidgetId::named("b");

type Update<A> = Box<dyn FnMut(&Window, A, &mut Commands<A>)>;

/// An app that runs `update` for each action and counts its hooks.
struct Scripted<A, R> {
    update: Update<A>,
    record: R,
    /// How many actions each `update` took.
    updates: Vec<usize>,
    records: Cell<u32>,
    /// Whether the last frame asked for another.
    asked: bool,
}

impl<A, R> fmt::Debug for Scripted<A, R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Scripted")
    }
}

impl<A: 'static, R: Fn(&mut Ui<A>)> Scripted<A, R> {
    fn new(record: R, update: impl FnMut(&Window, A, &mut Commands<A>) + 'static) -> Self {
        Self {
            update: Box::new(update),
            record,
            updates: Vec::new(),
            records: Cell::new(0),
            asked: false,
        }
    }

    /// Run a frame and return what it alone did: the actions of each `update`, and the records.
    fn frame(&mut self, h: &mut Harness<A>) -> (Vec<usize>, u32) {
        self.updates.clear();
        self.records.set(0);
        self.asked = h.frame_app(self).repaint_requested;
        (self.updates.clone(), self.records.get())
    }
}

impl<A: 'static, R: Fn(&mut Ui<A>)> App for Scripted<A, R> {
    type Action = A;

    fn update(&mut self, window: &Window, actions: vec::Drain<'_, A>, commands: &mut Commands<A>) {
        self.updates.push(actions.len());
        for action in actions {
            (self.update)(window, action, commands);
        }
    }

    fn record(&self, frame: Frame<'_, A>) {
        self.records.set(self.records.get() + 1);
        (self.record)(ui::of_frame(frame));
    }
}

/// Every row of a widget that takes the focus, each naming itself and what it took.
fn every_row(ui: &mut Ui<String>) {
    let at = |click: Click| format!("{}x{} {}", click.at.x, click.at.y, click.count);
    Block::new()
        .id(A)
        .size(40.0)
        .focusable(true)
        .show(ui)
        .on_hover(ui, |on| format!("hover {on}"))
        .on_focus(ui, |on| format!("focus {on}"))
        .on_press(ui, PointerButton::Left, move |c| format!("press {}", at(c)))
        .on_click(ui, move |c| format!("click {}", at(c)))
        .on_double_click(ui, move |c| format!("double {}", at(c)))
        .on_right_click(ui, move |c| format!("secondary {}", at(c)))
        .on_drag(ui, PointerButton::Left, |d| {
            format!("{:?} {}x{}", d.phase, d.travel.x, d.travel.y)
        })
        .on_scroll(ui, |s| format!("scroll {}", s.wheel.pixels.y));
    ui.on_shortcut(Shortcut::ctrl('S'), |_| "save".to_owned());
    ui.on_key(Key::Home, |press| format!("home {}", press.repeat));
    ui.on_key_release(Key::Home, |()| "home up".to_owned());
}

/// An app's action, with that of a page in it, and in that one the action of a part.
#[derive(Debug, PartialEq)]
enum Nested {
    Page(Page),
    Own,
}

#[derive(Debug, PartialEq)]
enum Page {
    Part(usize, Part),
    Own,
}

#[derive(Debug, PartialEq)]
enum Part {
    Click,
    Key,
}

/// Each row's action goes out through the maps it was recorded in, innermost first, in an overlay of
/// the body too, and a row after a body gives the action from ahead of it. Two maps of one closure
/// keep what each captured.
#[test]
fn a_map_takes_the_rows_of_its_body() {
    let mut h = harness::<Nested>();
    let record = |ui: &mut Ui<Nested>, over: bool| {
        let inner = ui.map(Nested::Page, |ui| {
            for idx in [3, 4] {
                let part = |ui: &mut Ui<Part>| {
                    if idx == 3 {
                        let block = Block::new().id(A).size(40.0).show(ui);
                        block.on_click(ui, |_| Part::Click);
                    } else if over {
                        Modal::new().show(ui, |ui| {
                            let block = Block::new().id(B).size(40.0).show(ui);
                            block.on_click(ui, |_| Part::Click);
                        });
                    }
                    ui.on_key(Key::Home, |_| Part::Key);
                };
                ui.map(move |part| Page::Part(idx, part), part);
            }
            ui.on_key(Key::End, |_| Page::Own);
            7
        });
        assert_eq!(inner, 7);
        ui.on_key(Key::End, |_| Nested::Own);
    };
    let part = |idx, part| Nested::Page(Page::Part(idx, part));
    assert_eq!(h.acts(|ui| record(ui, false)), []);
    h.click(INSIDE);
    h.key(Shortcut::key(Key::Home));
    h.key(Shortcut::key(Key::End));
    let keys = [
        part(3, Part::Click),
        part(3, Part::Key),
        part(4, Part::Key),
        Nested::Page(Page::Own),
        Nested::Own,
    ];
    assert_eq!(h.acts(|ui| record(ui, false)), keys);
    assert_eq!(h.acts(|ui| record(ui, true)), []);
    h.click(B);
    assert_eq!(h.acts(|ui| record(ui, true)), [part(4, Part::Click)]);
}

/// A response its body returns takes the app's own row outside the map, over two record passes as
/// over one.
#[test]
fn a_response_out_of_a_map_takes_the_rows_around_it() {
    for relayout in [false, true] {
        let mut h = harness::<Nested>();
        let record = |ui: &mut Ui<Nested>| {
            if relayout {
                ui.request_relayout();
            }
            let block = ui.map(Nested::Page, |ui| {
                let block = Block::new().id(A).size(40.0).show(ui);
                block.on_click(ui, |_| Page::Own)
            });
            block.on_click(ui, |_| Nested::Own);
        };
        assert_eq!(h.acts(record), []);
        h.click(INSIDE);
        let clicked = [Nested::Page(Page::Own), Nested::Own];
        assert_eq!(h.acts(record), clicked, "relayout: {relayout}");
    }
}

/// Each map adds its digit, so the order of the maps shows where no type tells them apart. One whose
/// body panicked takes no row after it.
#[test]
fn a_map_ends_with_its_body() {
    let mut h = harness::<u32>();
    let record = |ui: &mut Ui<u32>| {
        ui.map(
            |n| 10 * n + 1,
            |ui| {
                ui.map(
                    |n| 10 * n + 2,
                    |ui: &mut Ui<u32>| ui.on_key(Key::Home, |_| 3),
                );
                panic_probe::assert_panics_with("a body that fails", || {
                    ui.map(
                        |n: u32| 10 * n + 9,
                        |_: &mut Ui<u32>| panic!("a body that fails"),
                    );
                });
                ui.on_key(Key::Home, |_| 4);
            },
        );
        ui.on_key(Key::Home, |_| 5);
    };
    assert!(h.acts(record).is_empty());
    h.key(Shortcut::key(Key::Home));
    assert_eq!(h.acts(record), [321, 41, 5]);
}

/// A container's rows are its own response's, and what its body returned comes through a chain of
/// them.
#[test]
fn a_container_takes_rows_and_keeps_what_its_body_gave() {
    let mut h = harness::<char>();
    let mut inner = None;
    let mut acts = |h: &mut Harness<char>| {
        h.acts(|ui| {
            let shown = Panel::vstack()
                .id(A)
                .size(40.0)
                .show(ui, |_| 7)
                .on_click(ui, |_| 'c')
                .on_press(ui, PointerButton::Left, |_| 'p');
            assert_eq!(shown.id, A);
            inner = Some(shown.inner);
        })
    };
    assert_eq!(acts(&mut h), []);
    h.click(INSIDE);
    assert_eq!(acts(&mut h), ['p', 'c']);
    assert_eq!(inner, Some(7));
}

/// Each row alone has a plain block sense what it waits for, whether it is recorded after the block
/// or ahead of it. A `sense` of the block's own stays beside it, and narrows the wheel alone.
#[test]
fn a_row_asks_for_its_sense() {
    type Row = fn(Response, &mut Ui<char>) -> Response;
    type Input = fn(&mut Harness<char>);
    struct Case {
        name: &'static str,
        /// The block's own sense.
        own: Sense,
        row: Row,
        /// What the block senses with the row.
        sense: Sense,
        input: Input,
        acts: &'static [char],
    }
    const WHEEL: Sense = Sense::SCROLL.union(Sense::PINCH);
    let scroll: Row = |r, ui| r.on_scroll(ui, |_| 's');
    let click: Input = |h| _ = h.click(INSIDE);
    let wheel: Input = |h| _ = h.scroll(INSIDE, WheelDelta::pixels(Vec2::new(0.0, 12.0)));
    let pinch: Input = |h| _ = h.pinch(INSIDE, ZoomFactor::new(2.0).unwrap());
    let case = |name, own, row, sense, input, acts| Case {
        name,
        own,
        row,
        sense,
        input,
        acts,
    };
    let cases = [
        case(
            "hover",
            Sense::NONE,
            |r, ui| r.on_hover(ui, |_| 'h'),
            Sense::HOVER,
            |h| _ = h.hover(INSIDE),
            &['h'],
        ),
        case(
            "press",
            Sense::NONE,
            |r, ui| r.on_press(ui, PointerButton::Middle, |_| 'p'),
            Sense::CLICK,
            |h| _ = h.press(INSIDE, PointerButton::Middle),
            &['p'],
        ),
        case(
            "click",
            Sense::NONE,
            |r, ui| r.on_click(ui, |_| 'c'),
            Sense::CLICK,
            click,
            &['c'],
        ),
        case(
            "double click",
            Sense::NONE,
            |r, ui| r.on_double_click(ui, |_| 'd'),
            Sense::CLICK,
            |h| _ = h.double_click(INSIDE),
            &['d'],
        ),
        case(
            "right click",
            Sense::NONE,
            |r, ui| r.on_right_click(ui, |_| 'r'),
            Sense::CLICK,
            |h| _ = h.right_click(INSIDE),
            &['r'],
        ),
        case(
            "drag",
            Sense::CLICK,
            |r, ui| r.on_drag(ui, PointerButton::Left, |_| 'm'),
            Sense::CLICK.union(Sense::DRAG),
            |h| {
                h.press(INSIDE, PointerButton::Left);
                h.drag_to(OUTSIDE);
            },
            &['m'],
        ),
        case("wheel", Sense::NONE, scroll, WHEEL, wheel, &['s']),
        case("pinch", Sense::NONE, scroll, WHEEL, pinch, &['s']),
        case(
            "a pinch alone",
            Sense::PINCH,
            scroll,
            Sense::PINCH,
            pinch,
            &['s'],
        ),
        case(
            "a wheel past it",
            Sense::PINCH,
            scroll,
            Sense::PINCH,
            wheel,
            &[],
        ),
        case("none", Sense::NONE, |r, _| r, Sense::NONE, click, &[]),
    ];
    for Case {
        name,
        own,
        row,
        sense,
        input,
        acts,
    } in cases
    {
        for ahead in [false, true] {
            let mut h = harness::<char>();
            let record = |ui: &mut Ui<char>| {
                if ahead {
                    row(ui.response_for(A), ui);
                }
                let shown = Block::new().id(A).size(40.0).sense(own).show(ui);
                if !ahead {
                    row(shown, ui);
                }
            };
            h.frame(record);
            let sensed = h.widgets(None).first().map(|widget| widget.sense);
            let want = (sense != Sense::NONE).then_some(sense);
            assert_eq!(sensed, want, "{name}, ahead {ahead}");
            input(&mut h);
            assert_eq!(h.acts(record), acts, "{name}, ahead {ahead}");
        }
    }
}

/// Each row runs for its own edge alone, in the frame of the edge, and each edge gives its rows in
/// the order the edges came.
#[test]
fn a_row_meets_exactly_its_edge() {
    let mut h = harness::<String>();
    h.frame(every_row);
    let mut step = |input: &dyn Fn(&mut Harness<String>), want: &[&str]| {
        input(&mut h);
        h.frame(every_row);
        assert_eq!(h.take_actions(), want);
    };
    step(&|h| _ = h.hover(INSIDE), &["hover true"]);
    step(
        &|h| _ = h.press(INSIDE, PointerButton::Left),
        &["focus true", "press 10x20 1"],
    );
    step(&|h| _ = h.release(PointerButton::Left), &["click 10x20 1"]);
    step(
        &|h| {
            h.press(INSIDE, PointerButton::Left);
            h.release(PointerButton::Left);
        },
        &["press 10x20 2", "click 10x20 2", "double 10x20 2"],
    );
    step(&|h| _ = h.right_click(INSIDE), &["secondary 10x20 1"]);
    step(&|_| (), &[]);
    step(&|h| _ = h.key(Shortcut::ctrl('S')), &["save"]);
    step(&|h| _ = h.key(Key::Char('s')), &[]);
    step(&|h| _ = h.key(Key::Home), &["home false", "home up"]);
    step(
        &|h| _ = h.scroll(INSIDE, WheelDelta::pixels(Vec2::new(0.0, 12.0))),
        &["scroll 12"],
    );
    step(&|h| _ = h.hover(OUTSIDE), &["hover false"]);
}

/// A drag gives its start, one step a frame for its moves, and its stop, each with the travel since
/// the press.
#[test]
fn a_drag_gives_its_steps_in_order() {
    let mut h = harness::<String>();
    h.frame(every_row);
    h.press(INSIDE, PointerButton::Left);
    h.frame(every_row);
    h.take_actions();
    let far = DRAG_THRESHOLD * 2.0;

    h.hover(INSIDE + Vec2::new(far, 0.0));
    h.frame(every_row);
    assert_eq!(h.take_actions(), [format!("Started {far}x0")]);

    // Two moves of one frame are one step, at the place of the last.
    h.hover(INSIDE + Vec2::new(far, 1.0));
    h.hover(INSIDE + Vec2::new(far, 2.0));
    h.frame(every_row);
    assert_eq!(h.take_actions(), [format!("Moved {far}x2")]);

    h.release(PointerButton::Left);
    h.frame(every_row);
    assert_eq!(h.take_actions(), [format!("Stopped {far}x2")]);
}

/// A layout that moves what lies under the still pointer of a drag gives the drag a step, in the frame
/// after, with the new target; one that moves nothing under it gives none.
#[test]
fn a_drag_hears_of_a_target_the_layout_moved() {
    let mut h = harness::<String>();
    let frame = |h: &mut Harness<String>, target_x: f32| {
        h.frame(|ui| {
            Canvas::new().size(Sizing::FILL).show(ui, |canvas| {
                let ui = canvas.ui();
                Block::new()
                    .id(A)
                    .size(40.0)
                    .sense(Sense::DRAG)
                    .show(ui)
                    .on_drag(ui, PointerButton::Left, |d| {
                        format!("{:?} {}", d.phase, d.over == Some(B))
                    });
                canvas.at((target_x, 0.0), |ui| {
                    Block::new().id(B).size(40.0).sense(Sense::HOVER).show(ui)
                });
            });
        });
        h.take_actions()
    };
    frame(&mut h, 60.0);
    h.press(INSIDE, PointerButton::Left);
    h.hover(Vec2::new(110.0, 20.0));
    assert_eq!(frame(&mut h, 60.0), ["Started false"]);
    assert_eq!(frame(&mut h, 60.0), Vec::<String>::new());
    assert_eq!(frame(&mut h, 90.0), Vec::<String>::new());
    assert_eq!(frame(&mut h, 90.0), ["Moved true"]);
    assert_eq!(frame(&mut h, 90.0), Vec::<String>::new());
    h.release(PointerButton::Left);
    assert_eq!(frame(&mut h, 90.0), ["Stopped true"]);
}

/// Every frame palantir asks for, from one of `record` on, and what its rows gave in them.
fn settled(h: &mut Harness<String>, record: impl Fn(&mut Ui<String>)) -> Vec<String> {
    let mut told = Vec::new();
    for _ in 0..MAX_CARRIED_FRAMES {
        let asked = h.frame(&record).repaint_requested;
        told.extend(h.take_actions());
        if !asked {
            return told;
        }
    }
    panic!("the frames do not end: {told:?}");
}

/// A hover row under a still pointer.
fn hover_row(ui: &mut Ui<String>, id: WidgetId, name: &'static str, disabled: bool) {
    Block::new()
        .id(id)
        .size(40.0)
        .sense(Sense::HOVER)
        .disabled(disabled)
        .show(ui)
        .on_hover(ui, move |on| format!("{name} {on}"));
}

/// Two widgets that change places under a still pointer are told of it once each, and so is a drag
/// over them of its target, also where a second pass of the frame read the new layout already.
#[test]
fn a_layout_tells_of_what_it_moved_under_the_pointer() {
    for (drags, relayouts) in [(false, false), (false, true), (true, false), (true, true)] {
        let at = format!("drags {drags}, relayouts {relayouts}");
        let mut h = harness::<String>();
        let scene = |ui: &mut Ui<String>, swapped: bool, relayouts: bool| {
            if relayouts {
                ui.request_relayout();
            }
            Panel::vstack().show(ui, |ui| {
                let mut pair = [(A, "a"), (B, "b")];
                if swapped {
                    pair.reverse();
                }
                for (id, name) in pair {
                    hover_row(ui, id, name, false);
                }
                Block::new()
                    .id(WidgetId::named("dragged"))
                    .size(40.0)
                    .sense(Sense::DRAG)
                    .show(ui)
                    .on_drag(ui, PointerButton::Left, |d| {
                        format!("{:?} {}", d.phase, d.over == Some(B))
                    });
            });
        };
        h.frame(|ui| scene(ui, false, false));
        if drags {
            h.press(Vec2::new(10.0, 100.0), PointerButton::Left);
        }
        h.hover(INSIDE);
        let came = settled(&mut h, |ui| scene(ui, false, false));
        let first = Cell::new(relayouts);
        let moved = settled(&mut h, |ui| scene(ui, true, first.replace(false)));
        if drags {
            assert_eq!(came, ["Started false"], "{at}");
            assert_eq!(moved, ["Moved true"], "{at}");
        } else {
            assert_eq!(came, ["a true"], "{at}");
            assert_eq!(moved, ["a false", "b true"], "{at}");
        }
    }
}

/// A widget that comes, is disabled and is enabled under a still pointer is told of each once, in the
/// frames palantir asks for: a cold window's first, whose pointer came before it, too.
#[test]
fn a_hover_follows_what_a_record_says_of_a_widget() {
    let mut h = Harness::builder(SURFACE)
        .actions::<String>()
        .shaper(TextShaper::mono())
        .cold(true)
        .build();
    h.hover(INSIDE);
    for (disabled, want) in [(false, "a true"), (true, "a false"), (false, "a true")] {
        let told = settled(&mut h, |ui| hover_row(ui, A, "a", disabled));
        assert_eq!(told, [want], "disabled {disabled}");
    }
    assert_eq!(settled(&mut h, |_| ()), ["a false"], "it left");
}

/// A widget whose own hover row moves it from under the pointer, or has it leave, comes back in the
/// frame after without end. Nothing else drives those frames, so they count as a hover loop.
#[test]
fn a_hover_row_that_moves_its_widget_away_is_a_loop() {
    for leaves in [false, true] {
        let away = Rc::new(Cell::new(false));
        let set = Rc::clone(&away);
        let mut app = Scripted::new(
            |ui: &mut Ui<bool>| {
                if away.get() && leaves {
                    return;
                }
                Panel::vstack().show(ui, |ui| {
                    if away.get() {
                        Block::new().id(B).size(40.0).show(ui);
                    }
                    Block::new()
                        .id(A)
                        .size(40.0)
                        .sense(Sense::HOVER)
                        .show(ui)
                        .on_hover(ui, |on| on);
                });
            },
            move |_, on, _| set.set(on),
        );
        let mut h = harness::<bool>();
        app.frame(&mut h);
        h.hover(INSIDE);
        panic_probe::assert_panics_with("a hover loop", || {
            for _ in 0..3 * MAX_CARRIED_FRAMES {
                app.frame(&mut h);
            }
        });
    }
}

/// A modifier that goes down or up while a drag stands still is a step of it, once each; with no
/// drag it is none.
#[test]
fn a_drag_hears_a_modifier_change() {
    let mut h = harness::<String>();
    let frame = |h: &mut Harness<String>| {
        h.frame(|ui| {
            Block::new()
                .id(A)
                .size(40.0)
                .sense(Sense::DRAG)
                .show(ui)
                .on_drag(ui, PointerButton::Left, |d| {
                    format!("{:?} {}", d.phase, d.mods.contains(Modifiers::SHIFT))
                });
        });
        h.take_actions()
    };
    frame(&mut h);
    h.hold_modifiers(Modifiers::SHIFT);
    assert_eq!(frame(&mut h), Vec::<String>::new());
    h.hold_modifiers(Modifiers::NONE);
    h.press(INSIDE, PointerButton::Left);
    h.hover(INSIDE + Vec2::new(DRAG_THRESHOLD * 2.0, 0.0));
    assert_eq!(frame(&mut h), ["Started false"]);
    for (mods, want) in [
        (Modifiers::SHIFT, vec!["Moved true"]),
        (Modifiers::SHIFT, vec![]),
        (Modifiers::NONE, vec!["Moved false"]),
    ] {
        h.hold_modifiers(mods);
        assert_eq!(frame(&mut h), want);
    }
}

/// A widget that leaves the record ends what it had begun at the rows it had: its drag is cut, its
/// focus and its hover go. So too after a frame that recorded nothing, a caret's blink, and where the
/// record without it takes a second pass.
#[test]
fn a_widget_that_leaves_ends_what_it_began() {
    let far = DRAG_THRESHOLD * 2.0;
    let half = Duration::from_millis(500);
    let shown = |ui: &mut Ui<String>| {
        every_row(ui);
        Panel::vstack()
            .auto_id()
            .show(ui, |ui| support::add_blink_shape(ui, half));
    };
    for (blinks, relayouts) in [(false, false), (true, false), (false, true), (true, true)] {
        let at = format!("blinks {blinks}, relayouts {relayouts}");
        let mut h = harness::<String>();
        h.frame(shown);
        h.press(INSIDE, PointerButton::Left);
        h.hover(INSIDE + Vec2::new(far, 0.0));
        h.frame(shown);
        h.take_actions();
        if blinks {
            let blink = h.set_time(half).frame_recorded(shown);
            assert_eq!(blink.processing, FrameProcessing::PaintOnly, "{at}");
        }

        let left = h.frame_recorded(|ui| {
            if relayouts {
                ui.request_relayout();
            }
        });
        let passes = if relayouts {
            FrameProcessing::DoubleLayout
        } else {
            FrameProcessing::SingleLayout
        };
        assert_eq!(left.processing, passes, "{at}");
        assert_eq!(
            h.take_actions(),
            Vec::<String>::new(),
            "{at}: the record was made"
        );
        h.frame(|_| ());
        assert_eq!(
            h.take_actions(),
            [
                format!("{:?} {far}x0", DragPhase::Cut),
                "focus false".to_owned(),
                "hover false".to_owned(),
            ],
            "{at}"
        );
        h.release(PointerButton::Left);
        h.frame(|_| ());
        assert_eq!(h.take_actions(), Vec::<String>::new(), "{at}");
    }
}

/// A disabled widget gives nothing but the end of a hover or a focus it had.
#[test]
fn a_disabled_widget_gives_only_what_ends() {
    let show = |ui: &mut Ui<String>, disabled: bool| {
        Panel::vstack().disabled(disabled).show(ui, every_row);
    };
    let mut h = harness::<String>();
    h.frame(|ui| show(ui, false));
    h.click(INSIDE);
    h.frame(|ui| show(ui, false));
    h.take_actions();

    h.frame(|ui| show(ui, true));
    h.click(INSIDE);
    h.frame(|ui| show(ui, true));
    h.click(INSIDE);
    h.scroll(INSIDE, WheelDelta::pixels(Vec2::new(0.0, 12.0)));
    h.frame(|ui| show(ui, true));
    assert_eq!(h.take_actions(), ["focus false", "hover false"]);
}

/// A click on a widget with a row records its frame once, and the record shows what `update` made of
/// it.
#[test]
fn a_click_that_meets_a_row_records_once() {
    let count = Rc::new(Cell::new(0));
    let shown = Rc::new(Cell::new(0));
    let (counted, seen) = (Rc::clone(&count), Rc::clone(&count));
    let show = Rc::clone(&shown);
    let mut app = Scripted::new(
        move |ui: &mut Ui<()>| {
            show.set(seen.get());
            Button::unlabeled()
                .id(A)
                .size(40.0)
                .show(ui)
                .on_click(ui, |_| ());
        },
        move |_, (), _| counted.set(counted.get() + 1),
    );
    let mut h = harness::<()>();
    h.hover(INSIDE);
    app.frame(&mut h);
    h.press(INSIDE, PointerButton::Left);
    app.frame(&mut h);
    h.release(PointerButton::Left);
    assert_eq!(app.frame(&mut h), (vec![1], 1));
    assert_eq!((count.get(), shown.get()), (1, 1));
}

/// Enter and Space click a focused button, once for a held key; a menu row's chord clicks it, and a
/// disabled row takes none.
#[test]
fn a_key_that_acts_on_a_widget_is_its_click() {
    let record = |ui: &mut Ui<&'static str>| {
        Button::unlabeled()
            .id(A)
            .size(40.0)
            .show(ui)
            .on_click(ui, |_| "button");
        MenuItem::new("copy")
            .shortcut(Shortcut::ctrl('C'))
            .show(ui)
            .on_click(ui, |_| "copy");
        MenuItem::new("cut")
            .disabled(true)
            .shortcut(Shortcut::ctrl('X'))
            .show(ui)
            .on_click(ui, |_| "cut");
    };
    let mut h = harness();
    h.frame(record);
    h.ui_mut().focus(A);
    h.frame(record);
    for key in [
        Shortcut::from(Key::Enter),
        Shortcut::from(Key::Char(' ')),
        Shortcut::ctrl('C'),
        Shortcut::ctrl('X'),
    ] {
        h.key(key);
        h.frame(record);
    }
    h.key_down(Key::Enter);
    h.on_input(InputEvent::KeyDown {
        key: Key::Enter,
        repeat: true,
        physical: Key::Enter,
        text: KeyText::EMPTY,
    });
    h.frame(record);
    assert_eq!(h.take_actions(), ["button", "button", "copy", "button"]);
}

/// A chord recorded in the page is not heard under a dialog, whose own is; nor is a watch of every
/// key or of the pointer.
#[test]
fn a_modal_cuts_the_page_s_rows_off() {
    let record = |ui: &mut Ui<String>, open: bool| {
        ui.on_shortcut(Shortcut::ctrl('S'), |_| "page".to_owned());
        ui.on_keys(|press| format!("page {:?}", press.key));
        ui.on_pointer(PointerWake::BUTTONS, |event| match event {
            PointerEvent::Pressed { .. } => "page down".to_owned(),
            _ => "page up".to_owned(),
        });
        if open {
            Modal::new().show(ui, |ui| {
                ui.on_shortcut(Shortcut::ctrl('S'), |_| "dialog".to_owned());
                Block::new().size(40.0).show(ui);
            });
        }
    };
    let mut h = harness::<String>();
    for (open, want) in [
        (
            false,
            &["page", "page Char('S')", "page down", "page up"][..],
        ),
        (true, &["dialog"][..]),
    ] {
        h.prime(2, |ui| record(ui, open));
        h.key(Shortcut::ctrl('S'));
        h.frame(|ui| record(ui, open));
        h.click(Vec2::new(5.0, 5.0));
        h.frame(|ui| record(ui, open));
        assert_eq!(h.take_actions(), want, "open: {open}");
    }
}

/// A press carries where the pointer was as it came, whatever moves after it in the frame, and no
/// place with the pointer off the window.
#[test]
fn a_press_carries_the_place_of_the_pointer() {
    let record = |ui: &mut Ui<Option<Vec2>>| {
        ui.on_shortcut(Shortcut::ctrl('V'), |press| press.pointer_pos);
    };
    let mut h = harness::<Option<Vec2>>();
    h.frame(record);
    h.key(Shortcut::ctrl('V'));
    h.hover(INSIDE);
    h.key(Shortcut::ctrl('V'));
    h.hover(Vec2::new(90.0, 80.0));
    h.frame(record);
    assert_eq!(h.take_actions(), [None, Some(INSIDE)]);
    h.on_input(InputEvent::PointerLeft);
    h.key(Shortcut::ctrl('V'));
    h.frame(record);
    assert_eq!(h.take_actions(), [None]);
}

/// Holds a count, which each key adds one to and hands over; Escape asks for the focus to go, and
/// `answers` has it answer each focus it takes by giving it to another.
fn count(
    answers: &mut Option<WidgetId>,
    state: &mut u32,
    input: WidgetInput<'_>,
    ctx: &mut HandlerCtx<'_, u32>,
) {
    match input {
        WidgetInput::Key(press) if press.key == Key::Escape => ctx.commands.clear_focus(),
        WidgetInput::Key(_) => {
            *state += 1;
            ctx.events.push(*state);
        }
        WidgetInput::Pasted(text) => ctx.events.push(text.len() as u32),
        WidgetInput::Commit => ctx.events.push(*state + 100),
        WidgetInput::Focus(true) => {
            if let Some(next) = *answers {
                ctx.commands.focus(next);
            }
        }
        _ => {}
    }
}

fn counter(ui: &mut Ui<String>, id: WidgetId, answers: Option<WidgetId>) {
    let mut widget = Widget::new()
        .id(id)
        .size(40.0)
        .sense(Sense::CLICK)
        .focusable(true)
        .input_scope(KeyFilter::ALL);
    let response = widget.respond(ui, answers, count);
    widget.record(ui, None, Leaf, |_| ());
    response
        .on_event(ui, |count| format!("count {count}"))
        .on_focus(ui, |on| format!("focus {on}"));
}

/// Two keys of one frame move a widget's state two steps, each step's event given before the next
/// key; what the widget asks for is carried out before the next edge.
#[test]
fn a_handler_takes_the_edges_one_by_one() {
    let record = |ui: &mut Ui<String>| counter(ui, A, None);
    let mut h = harness::<String>();
    h.frame(record);
    h.click(INSIDE);
    h.frame(record);
    assert_eq!(h.take_actions(), ["focus true"]);
    h.key(Key::Char('x'));
    h.key(Key::Char('y'));
    h.key(Key::Escape);
    h.frame(record);
    h.frame(record);
    assert_eq!(h.take_actions(), ["count 1", "count 2", "focus false"]);
    assert_eq!(h.state::<u32>(A), Some(&2));
}

/// The rows of an edge run ahead of the handler that takes the same edge, though a widget makes its
/// handler first, and the rows of what the handler makes of it after. One `fn` for the clicks of two
/// buttons runs once for each.
#[test]
fn the_rows_of_an_edge_run_ahead_of_its_handler() {
    fn clicked(_: Click) -> &'static str {
        "clicked"
    }
    let record = |ui: &mut Ui<&'static str>| {
        let mut widget = Widget::new().id(A).size(40.0).sense(Sense::CLICK);
        let response = widget.respond(ui, (), |(), (): &mut (), input, ctx| {
            if let WidgetInput::Click(PointerButton::Left, _) = input {
                ctx.events.push("made");
            }
        });
        widget.record(ui, None, Leaf, |_| ());
        response
            .on_event(ui, |made| made)
            .on_click(ui, clicked)
            .on_right_click(ui, clicked);
    };
    let mut h = harness::<&'static str>();
    h.frame(record);
    h.click(INSIDE);
    h.frame(record);
    assert_eq!(h.take_actions(), ["clicked", "made"]);
    h.right_click(INSIDE);
    h.frame(record);
    assert_eq!(h.take_actions(), ["clicked"]);
}

/// A focus a handler moves shows its ring for a key and keeps it as it is for a click, whether it goes
/// to another widget, into one, or stays.
#[test]
fn a_focus_moved_for_a_key_shows_its_ring() {
    let inner = B.with("inner");
    for (to, lands) in [(A, A), (inner, inner), (B, inner)] {
        let record = |ui: &mut Ui<String>| {
            let mut from = Widget::new()
                .id(A)
                .size(40.0)
                .sense(Sense::CLICK)
                .focusable(true);
            let _: Response<String> = from.respond(ui, to, |&mut to, (): &mut (), input, ctx| {
                if let WidgetInput::Key(_) | WidgetInput::Click(..) = input {
                    if to == B {
                        ctx.commands.focus_within(to, TabEnd::First);
                    } else {
                        ctx.commands.focus(to);
                    }
                }
            });
            from.input_scope(KeyFilter::TEXT)
                .record(ui, None, Leaf, |_| ());
            Panel::vstack().id(B).show(ui, |ui| {
                Panel::vstack()
                    .id(inner)
                    .size(40.0)
                    .focusable(true)
                    .show(ui, |_| ());
            });
        };
        for by_key in [false, true] {
            let mut h = harness::<String>();
            h.frame(record);
            h.click(INSIDE);
            h.frame(record);
            assert!(!h.ui().is_focus_visible(), "{to:?}: premise");
            if by_key {
                h.ui_mut().focus(A);
                h.key(Key::Char('x'));
                h.frame(record);
            }
            assert_eq!(h.ui().focused(), Some(lands), "{to:?}, by a key: {by_key}");
            assert_eq!(h.ui().is_focus_visible(), by_key, "{to:?}");
        }
    }
}

/// A focus a widget moves for an event of its part shows the ring where a key made the event, and
/// keeps it as it is where a click did, as a handler of the part itself does.
#[test]
fn a_focus_moved_for_an_event_shows_its_ring_by_what_made_the_event() {
    let whole = WidgetId::from_hash("whole");
    let record = |ui: &mut Ui<String>| {
        let mut part = Widget::new()
            .id(A)
            .size(40.0)
            .sense(Sense::CLICK)
            .focusable(true);
        let part_says: Response<u32> = part.respond(ui, (), |(), (): &mut (), input, ctx| {
            if let WidgetInput::Key(_) | WidgetInput::Click(..) = input {
                ctx.events.push(1);
            }
        });
        part.input_scope(KeyFilter::TEXT)
            .record(ui, None, Leaf, |_| ());
        let mut around = Widget::new().id(whole);
        let _: Response<String> = around.response(ui).making().handle_events(
            ui,
            &part_says,
            (),
            |(), (): &mut (), _, ctx| {
                ctx.commands.focus(B);
            },
        );
        around.record(ui, None, Leaf, |_| ());
        Panel::vstack()
            .id(B)
            .size(40.0)
            .focusable(true)
            .show(ui, |_| ());
    };
    for by_key in [false, true] {
        let mut h = harness::<String>();
        h.frame(record);
        h.click(INSIDE);
        h.frame(record);
        if by_key {
            assert!(!h.ui().is_focus_visible(), "premise");
            h.ui_mut().focus(A);
            h.key(Key::Char('x'));
            h.frame(record);
        }
        let shown = (h.ui().focused(), h.ui().is_focus_visible());
        assert_eq!(shown, (Some(B), by_key));
    }
}

/// With nothing focused no ring shows, also after a key cleared the focus, so the press after it,
/// which asks for no frame, changes nothing a record reads.
#[test]
fn no_ring_shows_with_nothing_focused() {
    let record = |ui: &mut Ui<String>| {
        let mut from = Widget::new().id(A).size(40.0).focusable(true);
        let _: Response<String> = from.respond(ui, (), |(), (): &mut (), input, ctx| {
            if let WidgetInput::Key(_) = input {
                ctx.commands.clear_focus();
            }
        });
        from.input_scope(KeyFilter::TEXT)
            .record(ui, None, Leaf, |_| ());
    };
    let mut h = harness::<String>();
    h.frame(record);
    h.key(Key::Tab);
    h.frame(record);
    assert!(h.ui().is_focus_visible(), "premise: Tab shows it");
    h.key(Key::Char('x'));
    h.frame(record);
    let shown = |h: &Harness<String>| (h.ui().focused(), h.ui().is_focus_visible());
    assert_eq!(shown(&h), (None, false));
    let asked = h.press(OUTSIDE, PointerButton::Left);
    assert!(!asked.repaint_requested);
    assert_eq!(shown(&h), (None, false));
}

/// A click by command is the widget's own: its handler and its rows take it. One disabled takes
/// none, and one a button holds clicks once, as it lifts.
#[test]
fn a_click_by_command_goes_as_a_key_s_does() {
    for (disabled, held, clicks) in [(false, false, 1), (true, false, 0), (false, true, 1)] {
        let record = |ui: &mut Ui<String>| {
            let mut widget = Widget::new()
                .id(A)
                .size(40.0)
                .sense(Sense::CLICK)
                .disabled(disabled);
            let response = widget.respond(ui, (), |(), (): &mut (), input, ctx| {
                if let WidgetInput::Click(PointerButton::Left, _) = input {
                    ctx.events.push(());
                }
            });
            widget.record(ui, None, Leaf, |_| ());
            response
                .on_event(ui, |()| "made".to_owned())
                .on_click(ui, |_| "clicked".to_owned());
        };
        let mut h = harness::<String>();
        h.prime(2, record);
        if held {
            h.press(INSIDE, PointerButton::Left);
            h.frame(record);
        }
        h.command(|commands| commands.click(A));
        h.frame(record);
        if held {
            assert_eq!(h.take_actions(), [""; 0], "it waits for the button");
            h.release(PointerButton::Left);
            h.frame(record);
        }
        let want = ["clicked", "made"].repeat(clicks);
        assert_eq!(h.take_actions(), want, "disabled {disabled}, held {held}");
    }
}

/// Two widgets that hand the focus back and forth would never end.
#[test]
#[should_panic(expected = "widgets answer each other's commands without end")]
fn handlers_that_answer_each_other_without_end_panic() {
    let record = |ui: &mut Ui<String>| {
        counter(ui, A, Some(B));
        counter(ui, B, Some(A));
    };
    let mut h = harness::<String>();
    h.frame(record);
    h.click(INSIDE);
    h.frame(record);
}

/// A widget takes the events of its part, of each type apart, and gives on as its own those it
/// passes, through as many wholes as pass them, all in the order recorded: the outer takes it ahead
/// of the row recorded last. A widget that makes two types has a row for each.
#[test]
fn a_whole_gives_on_what_its_part_makes() {
    let (whole, outer) = (WidgetId::from_hash("whole"), WidgetId::from_hash("outer"));
    let record = |ui: &mut Ui<String>| {
        counter(ui, A, None);
        let [part, inner, outermost] =
            [A, whole, outer].map(|id| ui.response_for(id).making::<u32>());
        inner.pass_events(ui, &part);
        outermost.pass_events(ui, &inner);
        inner.handle_events(
            ui,
            &part.making(),
            (),
            |(), (): &mut (), _: &String, ctx| {
                ctx.events.push(9);
            },
        );
        inner
            .making()
            .handle_events(ui, &part, 1, |first, (): &mut (), count, ctx| {
                ctx.events.push(*count == *first);
            });
        ui.response_for(whole)
            .making::<u32>()
            .on_event(ui, |count| format!("whole {count}"))
            .making::<bool>()
            .on_event(ui, |first| format!("whole first {first}"));
        ui.response_for(outer)
            .making::<u32>()
            .on_event(ui, |count| format!("outer {count}"));
    };
    let mut h = harness::<String>();
    h.frame(record);
    h.click(INSIDE);
    h.key(Key::Char('x'));
    h.frame(record);
    assert_eq!(
        h.take_actions(),
        [
            "focus true",
            "count 1",
            "outer 1",
            "whole 1",
            "whole first true"
        ]
    );
}

/// A whole may give the kind of event its part does, one part in another through handlers of one
/// type: each event a handler makes goes all the way out before the one made after it.
#[test]
fn a_whole_makes_its_part_s_kind_of_event_at_any_depth() {
    let ids: [WidgetId; 4] = array::from_fn(|depth| WidgetId::from_hash(("nested", depth)));
    let record = |ui: &mut Ui<String>| {
        let mut inner = Widget::new().id(ids[0]).size(40.0).sense(Sense::CLICK);
        let response = inner.respond(ui, (), |(), (): &mut (), input, ctx| {
            if let WidgetInput::Click(..) = input {
                ctx.events.extend([1_u32, 5]);
            }
        });
        inner.record(ui, None, Leaf, |_| ());
        let mut part = response;
        for (depth, &id) in ids.iter().enumerate().skip(1) {
            let whole = ui.response_for(id).making::<u32>();
            whole.handle_events(ui, &part, 10, |by, (): &mut (), count, ctx| {
                ctx.events.extend([*count * *by, *count * *by + 1]);
            });
            whole.on_event(ui, move |count| format!("{depth}: {count}"));
            part = whole;
        }
    };
    let mut h = harness::<String>();
    h.prime(2, record);
    h.click(INSIDE);
    h.frame(record);
    let mut want = Vec::new();
    for count in [1, 5] {
        for one in [count * 10, count * 10 + 1] {
            want.push(format!("1: {one}"));
            for two in [one * 10, one * 10 + 1] {
                want.push(format!("2: {two}"));
                want.extend([two * 10, two * 10 + 1].map(|three| format!("3: {three}")));
            }
        }
    }
    assert_eq!(h.take_actions(), want);
}

/// A widget that takes its own events, or two that take each other's, would never end, in any
/// build.
#[test]
fn widgets_that_take_each_other_s_events_panic() {
    let [first, second] = ["first", "second"].map(WidgetId::from_hash);
    for (passes, other) in [
        (true, first),
        (false, first),
        (true, second),
        (false, second),
    ] {
        let record = |ui: &mut Ui<String>| {
            let mut widget = Widget::new().id(first).size(40.0).sense(Sense::CLICK);
            let _: Response<u32> = widget.respond(ui, (), |(), (): &mut (), input, ctx| {
                if let WidgetInput::Click(..) = input {
                    ctx.events.push(1);
                }
            });
            widget.record(ui, None, Leaf, |_| ());
            for (part, whole) in [(first, other), (other, first)] {
                let [part, whole] = [part, whole].map(|id| ui.response_for(id).making::<u32>());
                if passes {
                    whole.pass_events(ui, &part);
                } else {
                    whole.handle_events(ui, &part, (), |(), (): &mut (), count, ctx| {
                        ctx.events.push(*count);
                    });
                }
            }
        };
        panic_probe::assert_panics_with("widgets take each other's events without end", || {
            let mut h = harness::<String>();
            h.prime(2, record);
            h.click(INSIDE);
            h.frame(record);
        });
    }
}

/// A chord's row has the open edit hand over first, unless it says to leave it; a close request's
/// row always does, and keeps the window.
#[test]
fn a_chord_and_a_close_take_the_open_edit_first() {
    let record = |ui: &mut Ui<String>, asks: bool| {
        Panel::vstack().input_scope(KeyFilter::NONE).show(ui, |ui| {
            let mut widget = Widget::new().id(A).size(40.0).focusable(true);
            let response = widget.respond(ui, None, count);
            widget.record(ui, None, Leaf, |_| ());
            response.on_event(ui, |count| format!("count {count}"));
        });
        ui.on_shortcut(Shortcut::ctrl('S'), |_| "save".to_owned());
        ui.on_shortcut_with(Shortcut::ctrl('P'), OpenEdit::Keep, |_| "zoom".to_owned());
        if asks {
            ui.on_close_request(|()| "close".to_owned());
        }
    };
    let mut h = harness::<String>();
    h.frame(|ui| record(ui, true));
    h.ui_mut().focus(A);
    h.frame(|ui| record(ui, true));
    h.key(Shortcut::ctrl('P'));
    h.key(Shortcut::ctrl('S'));
    h.frame(|ui| record(ui, true));
    assert_eq!(h.take_actions(), ["zoom", "count 100", "save"]);

    h.request_close();
    h.frame(|ui| record(ui, true));
    assert_eq!(h.take_actions(), ["count 100", "close"]);
    assert_eq!(h.window_commands(), []);

    h.frame(|ui| record(ui, false));
    h.request_close();
    h.frame(|ui| record(ui, false));
    assert_eq!(h.window_commands(), [WindowCommand::Close(Harness::WINDOW)]);
}

/// What `update` asks for is done in the order asked, each with what it brings about, and what it
/// brings back runs in the same frame.
#[test]
fn commands_run_in_order_in_their_frame() {
    let log = Rc::new(RefCell::new(Vec::<String>::new()));
    let kept = Rc::clone(&log);
    let mut app = Scripted::new(
        |ui: &mut Ui<String>| {
            ui.on_shortcut(Shortcut::ctrl('G'), |_| "go".to_owned());
            counter(ui, A, None);
            counter(ui, B, None);
        },
        move |window, action, commands| {
            if action == "go" {
                assert_eq!(window.rect(A).map(|rect| rect.size.w), Some(40.0));
                commands.send("first".to_owned());
                commands.focus(A);
                commands.copy_text("four");
                commands.paste_into(A);
                commands.paste_text(|text| format!("pasted {text:?}"));
                commands.commit_edit();
                commands.change_state(B, |count: &mut u32| *count = 7);
                commands.focus(B);
                commands.close_window(WindowToken(3));
                commands.send("last".to_owned());
            }
            kept.borrow_mut().push(action);
        },
    );
    let mut h = harness::<String>();
    app.frame(&mut h);
    h.key(Shortcut::ctrl('G'));
    assert_eq!(app.frame(&mut h), (vec![1, 8], 1));
    assert_eq!(
        *log.borrow(),
        [
            "go",
            "first",
            "focus true",
            "count 4",
            "pasted Ok(Some(\"four\"))",
            "count 100",
            "focus false",
            "focus true",
            "last",
        ],
    );
    assert_eq!(h.state::<u32>(B), Some(&7));
    assert_eq!(h.ui().focused(), Some(B));
    assert_eq!(h.window_commands(), [WindowCommand::Close(WindowToken(3))]);
}

/// An app can take its [`UiCommands`] out, as it derefs to them: what it takes is not done, and
/// what it sent, before or after, comes back in order with what is left.
#[test]
fn commands_taken_out_leave_what_was_sent() {
    let log = Rc::new(RefCell::new(Vec::<u32>::new()));
    let kept = Rc::clone(&log);
    let mut app = Scripted::new(
        |ui: &mut Ui<u32>| {
            ui.on_shortcut(Shortcut::ctrl('G'), |_| 0);
            Block::new().id(A).focusable(true).size(40.0).show(ui);
        },
        move |_, action, commands| {
            if action == 0 {
                commands.focus(A);
                commands.commit_edit();
                commands.send(1);
                drop(mem::take::<UiCommands>(commands));
                commands.close_window(WindowToken(3));
                commands.send(2);
            }
            kept.borrow_mut().push(action);
        },
    );
    let mut h = harness::<u32>();
    app.frame(&mut h);
    h.key(Shortcut::ctrl('G'));
    assert_eq!(app.frame(&mut h), (vec![1, 2], 1));
    assert_eq!(*log.borrow(), [0, 1, 2]);
    assert_eq!(h.window().focused(), None, "taken out");
    assert_eq!(h.window_commands(), [WindowCommand::Close(WindowToken(3))]);
}

/// Moves the focus to the last stop under a panel, with no ring, as no key of the panel moved it.
#[test]
fn a_command_enters_a_subtree_by_its_last_stop() {
    let panel = WidgetId::from_hash("panel");
    let mut app = Scripted::new(
        move |ui: &mut Ui<()>| {
            ui.on_shortcut(Shortcut::ctrl('G'), |_| ());
            Panel::hstack().id(panel).show(ui, |ui| {
                for id in [A, B] {
                    Button::unlabeled().id(id).size(40.0).show(ui);
                }
            });
        },
        move |_, (), commands| commands.focus_within(panel, TabEnd::Last),
    );
    let mut h = harness::<()>();
    app.frame(&mut h);
    h.key(Shortcut::ctrl('G'));
    app.frame(&mut h);
    assert_eq!(h.ui().focused(), Some(B));
    assert!(!h.ui().is_focus_visible());
}

/// An action that sends another in each round runs [`MAX_ROUNDS`] times a frame, the rest left for
/// the next; past [`MAX_CARRIED_FRAMES`] frames of it the app has a loop.
#[test]
fn rounds_stop_at_their_limit_and_go_on_in_the_next_frame() {
    let record = |ui: &mut Ui<u32>| {
        ui.on_shortcut(Shortcut::ctrl('G'), |_| 0);
    };
    let run = |last: u32, frames: usize| -> (Vec<Vec<usize>>, bool) {
        let mut app = Scripted::new(record, move |_, n, commands| {
            if n < last {
                commands.send(n + 1);
            }
        });
        let mut h = harness::<u32>();
        app.frame(&mut h);
        h.key(Shortcut::ctrl('G'));
        let updates = (0..frames).map(|_| app.frame(&mut h).0).collect();
        (updates, app.asked)
    };
    let ten = u32::try_from(MAX_ROUNDS).unwrap() + 1;
    assert_eq!(run(ten, 2), (vec![vec![1; MAX_ROUNDS], vec![1, 1]], false),);
    assert_eq!(run(u32::MAX, 1), (vec![vec![1; MAX_ROUNDS]], true));
}

/// Sends itself 0 as it starts, and `n + 1` for each `n` below 9.
#[derive(Debug, Default)]
struct Countdown {
    taken: Vec<u32>,
}

impl App for Countdown {
    type Action = u32;

    fn update(&mut self, _: &Window, actions: vec::Drain<'_, u32>, commands: &mut Commands<u32>) {
        if self.taken.is_empty() && actions.len() == 0 {
            commands.send(0);
        }
        for n in actions {
            self.taken.push(n);
            if n < 9 {
                commands.send(n + 1);
            }
        }
    }

    fn record(&self, _: Frame<'_, u32>) {}
}

/// What a first frame's rounds leave has the next one go on, in a cold window as in a warm one,
/// whose warmup drops only what its own record asked. Ten actions: the first of the 8 rounds sends
/// 0 and the seven after it take 0 to 6, so the next frame takes 7 to 9.
#[test]
fn actions_left_over_in_a_first_frame_take_the_next() {
    for cold in [false, true] {
        let builder = Harness::builder(SURFACE)
            .actions::<u32>()
            .shaper(TextShaper::mono());
        let mut h = builder.cold(cold).build();
        let mut app = Countdown::default();
        assert!(h.frame_app(&mut app).repaint_requested, "cold: {cold}");
        assert_eq!(app.taken, [0, 1, 2, 3, 4, 5, 6], "cold: {cold}");
        assert!(!h.frame_app(&mut app).repaint_requested, "cold: {cold}");
        assert_eq!(app.taken, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9], "cold: {cold}");
    }
}

#[test]
#[should_panic(expected = "an action loop: `App::update` answered its own actions")]
fn an_app_that_answers_itself_in_every_frame_is_a_loop() {
    let mut app = Scripted::new(
        |ui: &mut Ui<()>| ui.on_shortcut(Shortcut::ctrl('G'), |_| ()),
        |_, (), commands| commands.send(()),
    );
    let mut h = harness::<()>();
    app.frame(&mut h);
    h.key(Shortcut::ctrl('G'));
    // The first frame is the key's, which no loop drives.
    for _ in 0..=MAX_CARRIED_FRAMES + 1 {
        app.frame(&mut h);
    }
}

/// The shape a skip is asked in: Ctrl+K refused, and what else the frame has.
fn skipping(ui: &mut Ui<bool>) {
    ui.on_shortcut(Shortcut::ctrl('K'), |_| true);
    ui.on_shortcut(Shortcut::ctrl('J'), |_| false);
    Button::unlabeled()
        .id(A)
        .size(40.0)
        .show(ui)
        .on_click(ui, |_| true);
}

/// A frame whose actions change nothing records nothing where the app says so, and shows on; one
/// where anything else moved records all the same.
#[test]
fn a_skip_records_nothing_unless_something_moved() {
    let app = || {
        Scripted::new(skipping, |_, skip: bool, commands| {
            if skip {
                commands.skip_record();
            }
        })
    };
    let mut h = harness::<bool>();
    h.frames_mut().trust_skips();
    let mut app = app();
    app.frame(&mut h);

    h.key(Shortcut::ctrl('K'));
    assert_eq!(app.frame(&mut h), (vec![1], 0), "skipped");
    h.key(Shortcut::ctrl('J'));
    assert_eq!(app.frame(&mut h), (vec![1], 1), "not asked");
    h.key(Shortcut::ctrl('K'));
    h.hover(INSIDE);
    assert_eq!(app.frame(&mut h), (vec![1], 1), "the hover moved");
    h.click(INSIDE);
    assert_eq!(app.frame(&mut h), (vec![0, 1], 2), "a button's look moved");
    h.key(Shortcut::ctrl('K'));
    h.frames_mut().request_frame();
    assert_eq!(app.frame(&mut h), (vec![1], 1), "a repaint is due");
}

/// A skip asked in an `update` that changed what the window was recorded under records all the same: a
/// font or an effect loaded, an image rewritten.
#[test]
fn a_skip_records_what_its_update_loaded() {
    const PLAIN: &str = "fn effect(input: EffectInput) -> EffectOutput {
        return EffectOutput(vec4<f32>(1.0), vec4<f32>(0.0));
    }";
    type Loads = fn(&mut Assets, &ImageHandle, &Image);
    let image = Image::blank(UVec2::new(2, 2));
    let loads: [(&str, Loads, u32); 4] = [
        ("nothing", |_, _, _| (), 0),
        (
            "a font",
            |assets, _, _| {
                assets.load_font(INTER).unwrap();
            },
            1,
        ),
        (
            "an effect",
            |assets, _, _| {
                let plain: EffectName<()> = EffectName::named("plain").unwrap();
                assets.load_effect(plain, EffectSource::new(PLAIN)).unwrap();
            },
            1,
        ),
        (
            "an image",
            |assets, handle, image| assets.update_image(handle, image).unwrap(),
            1,
        ),
    ];
    for (what, load, records) in loads {
        let mut h = Harness::builder(SURFACE)
            .actions::<bool>()
            .shaper(TextShaper::new())
            .build();
        h.frames_mut().trust_skips();
        let mut assets = h.assets();
        let handle = assets.load_image(&image).unwrap();
        let image = image.clone();
        let mut app = Scripted::new(skipping, move |_, _, commands| {
            load(&mut assets, &handle, &image);
            commands.skip_record();
        });
        app.frame(&mut h);
        h.key(Shortcut::ctrl('K'));
        assert_eq!(app.frame(&mut h), (vec![1], records), "{what}");
    }
}

/// The harness records a skipped frame all the same, and finds the one that would have shown
/// something else.
#[test]
#[should_panic(expected = "`Commands::skip_record` in a frame whose record")]
fn a_wrong_skip_panics_in_a_harness() {
    let count = Rc::new(Cell::new(0_u32));
    let shown = Rc::clone(&count);
    let mut app = Scripted::new(
        move |ui: &mut Ui<()>| {
            ui.on_shortcut(Shortcut::ctrl('K'), |_| ());
            Text::new(format!("{}", shown.get())).show(ui);
        },
        move |_, (), commands| {
            count.set(count.get() + 1);
            commands.skip_record();
        },
    );
    let mut h = harness::<()>();
    app.frame(&mut h);
    h.key(Shortcut::ctrl('K'));
    app.frame(&mut h);
}

/// A screenshot asked for comes back as an action once it lands, a region outside the window as its
/// refusal in the same frame.
#[test]
fn a_screenshot_comes_back_as_an_action() {
    let gpu = headless_test_gpu();
    let kept = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&kept);
    let mut app = Scripted::new(
        |ui: &mut Ui<Shot>| {
            ui.on_shortcut(Shortcut::ctrl('G'), |_| Shot::Take);
            Block::new().size(40.0).show(ui);
        },
        move |_, action, commands| match action {
            Shot::Take => {
                commands.screenshot(None, Shot::Taken);
                commands.screenshot(Some(Rect::new(900.0, 0.0, 1.0, 1.0)), Shot::Taken);
            }
            Shot::Taken(shot) => {
                log.borrow_mut().push(shot.map(|shot| shot.image().size()));
            }
        },
    );
    let mut h = Harness::builder(SURFACE)
        .actions::<Shot>()
        .depth(HarnessDepth::gpu(gpu.handles()))
        .build();
    h.session(&mut app).settle().unwrap();
    h.key(Shortcut::ctrl('G'));
    app.frame(&mut h);
    assert_eq!(*kept.borrow(), [Err(ScreenshotError::EmptyRegion)]);
    h.session(&mut app).settle().unwrap();
    assert_eq!(
        *kept.borrow(),
        [Err(ScreenshotError::EmptyRegion), Ok(SURFACE)]
    );
}

enum Shot {
    Take,
    Taken(Result<Screenshot, ScreenshotError>),
}

/// Takes a screenshot of the pixel at the window's far corner and doubles its scale in one update.
#[derive(Debug, Default)]
struct Zoomed {
    scale: UserScale,
    took: Vec<Option<ScreenshotError>>,
}

impl App for Zoomed {
    type Action = Shot;

    fn update(&mut self, _: &Window, actions: vec::Drain<'_, Shot>, commands: &mut Commands<Shot>) {
        for action in actions {
            match action {
                Shot::Take => {
                    let corner = SURFACE.as_vec2() - 1.0;
                    commands.screenshot(Some(Rect::new(corner.x, corner.y, 1.0, 1.0)), Shot::Taken);
                    self.scale = UserScale::new(2.0).unwrap();
                }
                Shot::Taken(shot) => self.took.push(shot.err()),
            }
        }
    }

    fn record(&self, frame: Frame<'_, Shot>) {
        let ui = frame.begin(WindowSettings {
            user_scale: self.scale,
            ..WindowSettings::default()
        });
        ui.on_shortcut(Shortcut::ctrl('G'), |_| Shot::Take);
    }
}

/// An ask of a region in the window, which the record of its own frame leaves outside it: at twice
/// the scale the window is half as large, so the frame that paints it has no pixel of the region,
/// and the next one says so.
#[test]
fn a_screenshot_the_window_shrank_past_comes_back_refused() {
    let gpu = headless_test_gpu();
    let mut h = Harness::builder(SURFACE)
        .actions::<Shot>()
        .depth(HarnessDepth::gpu(gpu.handles()))
        .build();
    let mut app = Zoomed::default();
    h.session(&mut app).settle().unwrap();
    h.key(Shortcut::ctrl('G'));
    assert!(h.frame_app(&mut app).repaint_requested);
    assert_eq!(app.took, []);
    h.session(&mut app).settle().unwrap();
    assert_eq!(app.took, [Some(ScreenshotError::EmptyRegion)]);
}

/// The first frame runs `update` once, ahead of the warmup, with nothing in it.
#[test]
fn a_cold_window_updates_before_it_records() {
    let mut app = Scripted::new(|_: &mut Ui<()>| (), |_, (), _| ());
    let mut h = Harness::builder(SURFACE)
        .actions::<()>()
        .shaper(TextShaper::mono())
        .cold(true)
        .build();
    assert_eq!(app.frame(&mut h), (vec![0], 2), "a warmup and a record");
}

/// A widget with `autofocus` reads focused in the very frame it comes, and not again once the focus
/// left it; of two the last takes it.
#[test]
fn autofocus_takes_the_focus_as_the_widget_comes() {
    let read = |ui: &mut Ui<()>, ids: &[WidgetId]| -> Vec<bool> {
        ids.iter()
            .map(|&id| {
                let block = Block::new()
                    .id(id)
                    .size(40.0)
                    .focusable(true)
                    .autofocus(true);
                block.show(ui).focused
            })
            .collect()
    };
    let mut h = harness::<()>();
    h.frame(|_| ());
    assert_eq!(h.frame_value(|ui| read(ui, &[A])), [true]);
    assert_eq!(h.ui().focused(), Some(A));
    h.ui_mut().clear_focus();
    assert_eq!(h.frame_value(|ui| read(ui, &[A])), [false]);
    h.frame(|_| ());
    h.frame(|ui| _ = read(ui, &[A, B]));
    assert_eq!(h.ui().focused(), Some(B));
}
