use std::cell::Cell;
use std::convert::Infallible;
use std::num::NonZeroU32;
use std::slice;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};
use std::vec;

use glam::{UVec2, Vec2};
use half::f16;

use crate::animation::animation_request::AnimationRequest;
use crate::animation::animation_spec::AnimationSpec;
use crate::common::thread as threads;
use crate::display::system_scale::SystemScale;
use crate::driver::agent_window::AgentWindow;
use crate::driver::error::{LocateError, PlayError, StepError};
use crate::driver::locator::{Found, Locator};
use crate::driver::play_step::PlayStep;
use crate::gpu::device::gpu_wait::GpuWait;
use crate::gpu::test_gpu::test_internals::isolated_headless_test_gpu_capped;
use crate::gpu::test_gpu::{headless_test_gpu, isolated_headless_test_gpu};
use crate::host::harness::harness_builder::HarnessDepth;
use crate::host::harness::{Harness, device_answered};
use crate::input::capture::DOUBLE_CLICK_INTERVAL;
use crate::internals::panic_probe::assert_panics_with;
use crate::primitives::brush::gradient::Gradient;
use crate::primitives::color::RgbaF32;
use crate::primitives::color::srgba_u8::SrgbaU8;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::keyboard::modifiers::Modifiers;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::shortcut::{Shortcut, ShortcutMods};
use crate::primitives::layout::sizing::{SizeSpec, Sizing};
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::reduction::Reductions;
use crate::renderer::row_table::SOFT_ROWS;
use crate::shape::Shape;
use crate::ui::app::App;
use crate::ui::commands::Commands;
use crate::ui::commands::UiCommands;
use crate::ui::frame::Frame;
use crate::ui::frame_report::FramePaint;
use crate::ui::internals::Ui;
use crate::ui::record_pass::RecordPass;
use crate::ui::recorder::Recorder;
use crate::ui::window::Window;
use crate::widget_core::configure::Configure;
use crate::widgets::block::Block;
use crate::widgets::button::Button;
use crate::widgets::panel::Panel;
use crate::widgets::text_edit::TextEdit;
use crate::window::screenshot::MAX_PENDING_SCREENSHOTS;
use crate::window::window_commands::WindowCommand;
use crate::window::window_config::WindowConfig;
use crate::window::window_token::WindowToken;

fn tile(ui: &mut Ui) {
    Block::new()
        .id_salt("tile")
        .size(20.0)
        .chrome(Chrome::new(RgbaF32::WHITE))
        .show(ui);
}

/// A record frame builds no draw list; a compose frame builds the scene's, here the one tile at
/// the origin, physical as logical at scale 1. A second still frame of either plans no paint and
/// asks no repaint, so it builds nothing: the buffer, emptied, stays empty.
#[test]
fn each_depth_builds_what_it_names() {
    let tile_rect = Rect::new(0.0, 0.0, 20.0, 20.0);
    for (depth, built) in [
        (HarnessDepth::Record, vec![]),
        (HarnessDepth::Compose, vec![tile_rect]),
    ] {
        let mut h = Harness::builder(UVec2::new(64, 32))
            .mono()
            .depth(depth)
            .build();
        let quads = |h: &Harness| -> Vec<Rect> {
            h.render_buffer()
                .quads
                .instance()
                .iter()
                .map(|quad| quad.header.rect)
                .collect()
        };
        let first = h.frame(tile);
        assert_eq!(first.paint, FramePaint::Full);
        assert_eq!(quads(&h), built);

        let still = h.frame(tile);
        assert_eq!(still.paint, FramePaint::Skip);
        assert!(!still.repaint_requested);
        assert_eq!(quads(&h), built, "a still frame builds nothing new");
    }
    let mut recording = Harness::builder(UVec2::new(64, 32)).mono().build();
    recording.frame(tile);
    assert_panics_with("builds no draw list", || recording.paint_full());
}

/// A window that composes and paints nothing counts a display frame a compose, so its row table
/// evicts the ramps no frame drew in the grace rather than grow past its soft rows: 300 frames of
/// a new ramp each leave the table at its 256 soft rows and on frame 300.
#[test]
fn a_composing_window_evicts_its_idle_rows() {
    let mut h = Harness::builder(UVec2::new(64, 32))
        .mono()
        .depth(HarnessDepth::Compose)
        .build();
    for i in 0..300u32 {
        h.frame(|ui: &mut Ui| {
            let [r, g, _, _] = i.to_le_bytes();
            ui.add_shape(
                Shape::rect().at(Rect::new(0.0, 0.0, 8.0, 8.0)),
                Gradient::horizontal([SrgbaU8::rgb(r, g, 1).into(), RgbaF32::WHITE]),
            );
        });
    }
    let rows = h.paint.rows_mut();
    assert_eq!(rows.frame(), 300, "a display frame a compose");
    assert_eq!(rows.capacity(), SOFT_ROWS);
}

/// Each frame shows the windows it opened and closed, in order, and the next frame its own: an
/// open of a window an earlier frame left open shows nothing, and every close shows, as the
/// harness's own window closes, and closes again once an app launched again in it quits. That
/// window is open from the start.
#[test]
fn each_frame_shows_the_window_commands_it_filed() {
    let mut h = Harness::mono(UVec2::new(64, 32));
    let inspector = || WindowConfig::new("Inspector");
    let opened = |token| WindowCommand::Open {
        token,
        config: inspector(),
    };
    h.frame(|ui: &mut Ui| ui.open_window(Harness::WINDOW, inspector()));
    assert!(h.window_commands().is_empty(), "its own window is open");
    h.frame(|ui: &mut Ui| {
        ui.open_window(WindowToken(3), inspector());
        ui.close_window(WindowToken(5));
    });
    assert_eq!(
        h.window_commands(),
        [opened(WindowToken(3)), WindowCommand::Close(WindowToken(5)),]
    );
    h.frame(|ui: &mut Ui| ui.open_window(WindowToken(3), inspector()));
    assert!(h.window_commands().is_empty(), "already open: nothing new");
    h.frame(|_: &mut Ui| {});
    assert!(
        h.window_commands().is_empty(),
        "a quiet frame files nothing"
    );
    h.frame(|ui: &mut Ui| ui.close_window(WindowToken(3)));
    assert_eq!(h.window_commands(), [WindowCommand::Close(WindowToken(3))]);
    h.frame(|ui: &mut Ui| ui.open_window(WindowToken(3), inspector()));
    assert_eq!(
        h.window_commands(),
        [opened(WindowToken(3))],
        "closed, so it opens again"
    );
    for _ in 0..2 {
        h.frame(|ui: &mut Ui| ui.close_window(WindowToken(0)));
        assert_eq!(h.window_commands(), [WindowCommand::Close(WindowToken(0))]);
    }
    for want in [&[opened(Harness::WINDOW)][..], &[]] {
        h.frame(|ui: &mut Ui| ui.open_window(Harness::WINDOW, inspector()));
        assert_eq!(h.window_commands(), want, "opened once");
    }
}

/// An app that toggles a window by whether it is open opens it, closes it and opens it again, as on
/// the desktop: the window it opened is open to it from the next frame on, and gone from the one
/// after its close.
#[test]
fn a_window_the_app_opened_is_open_until_it_closes_it() {
    let mut h = Harness::mono(UVec2::new(64, 32));
    let window = WindowToken(3);
    let mut seen = Vec::new();
    let inspector = || WindowConfig::new("Inspector");
    let opened = || WindowCommand::Open {
        token: window,
        config: inspector(),
    };
    for want in [opened(), WindowCommand::Close(window), opened()] {
        h.frame(|ui: &mut Ui| {
            let open = ui.is_window_open(window);
            if ui.record_pass() == RecordPass::First {
                seen.push(open);
            }
            if open {
                ui.close_window(window);
            } else {
                ui.open_window(window, inspector());
            }
        });
        assert_eq!(h.window_commands(), [want]);
    }
    assert_eq!(seen, [false, true, false]);
}

/// A Quit chord asks the app's own window to close as its title bar does: a settle runs on to the
/// frame that reads the request, and the window closes unless that frame keeps it open. A request
/// for another window is filed and asks this one nothing.
#[test]
fn an_app_asks_its_window_to_close() {
    #[derive(Debug, Default)]
    struct Editor {
        unsaved: bool,
        asked: u32,
    }
    impl App for Editor {
        type Action = Infallible;

        fn update(
            &mut self,
            _: &Window,
            _: vec::Drain<'_, Infallible>,
            _: &mut Commands<Infallible>,
        ) {
        }

        fn record(&mut self, frame: Frame<'_, Infallible>) {
            let window = frame.token();
            let ui = frame.keep();
            if ui.shortcut_pressed(Shortcut::ctrl('Q')) {
                ui.request_close(window);
            }
            if ui.shortcut_pressed(Shortcut::ctrl('W')) {
                ui.request_close(WindowToken(3));
            }
            if ui.close_requested() {
                self.asked += u32::from(ui.record_pass() == RecordPass::First);
                if self.unsaved {
                    ui.keep_open();
                }
            }
        }
    }
    let own = Harness::WINDOW;
    for (chord, unsaved, asked, want) in [
        ("ctrl+q", true, 1, &[WindowCommand::RequestClose(own)][..]),
        (
            "ctrl+q",
            false,
            1,
            &[WindowCommand::RequestClose(own), WindowCommand::Close(own)],
        ),
        (
            "ctrl+w",
            false,
            0,
            &[WindowCommand::RequestClose(WindowToken(3))],
        ),
    ] {
        let mut app = Editor { unsaved, asked: 0 };
        let mut h = Harness::mono(UVec2::new(64, 32));
        h.frame_app(&mut app);
        let chord: PlayStep = PlayStep::Key(chord.parse().unwrap());
        h.session(&mut app).play(slice::from_ref(&chord)).unwrap();
        assert_eq!(app.asked, asked, "{chord:?}, unsaved {unsaved}");
        assert_eq!(h.window_commands(), want, "{chord:?}, unsaved {unsaved}");
    }
}

/// An app that asks its window to close in every record, and keeps it open, is asked once: the ask
/// made in the frame that answers a request is that request.
#[test]
fn a_close_asked_while_it_is_answered_is_not_asked_again() {
    let mut asked = 0;
    let mut app = |ui: &mut Ui| {
        ui.request_close(Harness::WINDOW);
        if ui.close_requested() {
            asked += u32::from(ui.record_pass() == RecordPass::First);
            ui.keep_open();
        }
    };
    let mut h = Harness::mono(UVec2::new(64, 32));
    for _ in 0..3 {
        h.frame_app(&mut app);
    }
    assert_eq!(asked, 1);
}

/// One call may run several frames, as a frame after a click runs the press and the release, and a
/// play a frame an edge: what any of them opened or closed stands until the next call. A close an
/// app repeats each frame shows once a call, and one the app vetoes shows nowhere.
#[test]
fn a_call_keeps_the_window_commands_of_all_its_frames() {
    let quit = |ui: &mut Ui| {
        let quit = Button::new().id(WidgetId::from_hash("quit")).label("Quit");
        if quit.show(ui).clicked() {
            ui.close_window(Harness::WINDOW);
        }
    };
    let close = [WindowCommand::Close(Harness::WINDOW)];
    let size = UVec2::new(200, 100);

    // The close is asked for the first of the two frames, the press's.
    let mut h = Harness::mono(size);
    h.prime(2, quit);
    h.click(Vec2::new(150.0, 80.0));
    h.request_close();
    h.frame(quit);
    assert_eq!(h.window_commands(), close);
    h.frame(quit);
    assert_eq!(h.window_commands(), [], "the next call files its own");
    h.request_close();
    h.prime(3, quit);
    assert_eq!(h.window_commands(), close, "a prime is one call");
    h.request_close();
    h.frame(|ui: &mut Ui| ui.keep_open());
    assert_eq!(h.window_commands(), []);
    h.advance_frames(3, Duration::from_millis(16), |ui: &mut Ui| {
        ui.close_window(Harness::WINDOW);
    });
    assert_eq!(h.window_commands(), close, "asked each frame, closed once");
    h.step(quit);
    assert_eq!(h.window_commands(), []);

    let mut app = quit;
    h.session(&mut app)
        .play(&[PlayStep::click("Quit")])
        .unwrap();
    assert_eq!(h.window_commands(), close, "the settle after it runs on");
    h.session(&mut app).settle().unwrap();
    assert_eq!(h.window_commands(), []);

    let mut app = |ui: &mut Ui| {
        Panel::hstack().auto_id().show(ui, |ui| {
            for (label, token) in [("A", WindowToken(3)), ("B", WindowToken(4))] {
                let button = Button::new().id(WidgetId::from_hash(label)).label(label);
                if button.show(ui).clicked() {
                    ui.open_window(token, WindowConfig::new(label));
                }
            }
        });
    };
    let mut h = Harness::mono(size);
    h.prime(2, app);
    let clicks = [PlayStep::click("A"), PlayStep::click("B")];
    let opened = |token, title: &str| WindowCommand::Open {
        token,
        config: WindowConfig::new(title),
    };
    h.session(&mut app).play(&clicks).unwrap();
    assert_eq!(
        h.window_commands(),
        [opened(WindowToken(3), "A"), opened(WindowToken(4), "B")]
    );
}

/// The presses of a play are spaced by the double-click interval, and what the app timed for that
/// while happens in it, as it does before a person: A's click opens a panel over B 200 ms later, so
/// a click aimed at B then lands on the panel.
#[test]
fn a_timer_fires_between_two_clicks_of_a_play() {
    #[derive(Debug, Default)]
    struct Timed {
        opens_at: Option<Duration>,
        b: u32,
        panel: u32,
    }
    impl App for Timed {
        type Action = Infallible;

        fn update(
            &mut self,
            _: &Window,
            _: vec::Drain<'_, Infallible>,
            _: &mut Commands<Infallible>,
        ) {
        }

        fn record(&mut self, frame: Frame<'_, Infallible>) {
            let ui = frame.keep();
            let now = ui.now();
            Panel::canvas()
                .auto_id()
                .size(SizeSpec::FILL)
                .show(ui, |ui| {
                    if button(ui, "a", "A", Vec2::new(10.0, 10.0)).clicked() {
                        self.opens_at = Some(now + Duration::from_millis(200));
                    }
                    let b = Vec2::new(10.0, 40.0);
                    self.b += u32::from(button(ui, "b", "B", b).clicked());
                    match self.opens_at {
                        Some(at) if at <= now => {
                            self.panel += u32::from(button(ui, "panel", "Panel", b).clicked());
                        }
                        Some(at) => ui.request_repaint_after(at - now),
                        None => {}
                    }
                });
        }
    }
    let mut app = Timed::default();
    let mut h = Harness::mono(UVec2::new(200, 100));
    h.frame_app(&mut app);
    let clicks = [PlayStep::click("A"), PlayStep::click("B")];
    h.session(&mut app).play(&clicks).unwrap();
    assert_eq!((app.b, app.panel), (0, 1));
}

/// The app a person plays: buttons 80 × 24 on a canvas, "One" at (10, 10) and two "Twin" at
/// (10, 40) and (10, 70), a text edit at (10, 100), and "Hidden" placed below a 40 × 20 clip at
/// (200, 10). It counts what each button saw and keeps what the editor committed.
#[derive(Debug, Default)]
struct Board {
    one: u32,
    twin_b: u32,
    double: u32,
    text: String,
    committed: Option<String>,
}

fn edit() -> WidgetId {
    WidgetId::from_hash("edit")
}

fn button(ui: &mut Recorder, id: &str, label: &str, pos: Vec2) -> Response {
    Button::new()
        .id(WidgetId::from_hash(id))
        .label(label)
        .size((Sizing::fixed(80.0), Sizing::fixed(24.0)))
        .at(pos)
        .show(ui)
}

/// What the person did on the [`Board`].
#[derive(Clone, Debug)]
enum Played {
    One,
    Double,
    TwinB,
    Text(String),
    Commit(String),
}

impl App for Board {
    type Action = Played;

    fn update(&mut self, _: &Window, did: vec::Drain<'_, Played>, _: &mut Commands<Played>) {
        for did in did {
            match did {
                Played::One => self.one += 1,
                Played::Double => self.double += 1,
                Played::TwinB => self.twin_b += 1,
                Played::Text(text) => self.text = text,
                Played::Commit(text) => self.committed = Some(text),
            }
        }
    }

    fn record(&mut self, frame: Frame<'_, Played>) {
        let ui = frame.keep();
        Panel::canvas()
            .auto_id()
            .size(SizeSpec::FILL)
            .show(ui, |ui| {
                button(ui, "one", "One", Vec2::new(10.0, 10.0))
                    .on_click(ui, |_| Played::One)
                    .on_double_click(ui, |_| Played::Double);
                Button::new()
                    .id(WidgetId::from_hash("off"))
                    .label("Off")
                    .size((Sizing::fixed(80.0), Sizing::fixed(24.0)))
                    .at(Vec2::new(200.0, 40.0))
                    .disabled(true)
                    .show(ui);
                button(ui, "twin-a", "Twin", Vec2::new(10.0, 40.0));
                button(ui, "twin-b", "Twin", Vec2::new(10.0, 70.0)).on_click(ui, |_| Played::TwinB);
                TextEdit::new(self.text.as_str())
                    .id(edit())
                    .size((Sizing::fixed(120.0), Sizing::fixed(24.0)))
                    .at(Vec2::new(10.0, 100.0))
                    .show(ui)
                    .on_change(ui, |text| Played::Text(text.to_owned()))
                    .on_commit(ui, |text| Played::Commit(text.to_owned()));
                Panel::canvas()
                    .auto_id()
                    .size((Sizing::fixed(40.0), Sizing::fixed(20.0)))
                    .at(Vec2::new(200.0, 10.0))
                    .clip_rect()
                    .show(ui, |ui| {
                        button(ui, "hidden", "Hidden", Vec2::new(0.0, 50.0));
                    });
            });
    }
}

/// A person plays the board on a painting window: a click by text clicks once; "Twin" names two
/// and refuses, `nth` picks the second; a clipped button is out of view; a disabled one refuses a
/// click and takes a hover; a drag 2 px long, under the 4 px threshold, refuses; two clicks are
/// two clicks and a double click one double click; typed text commits on Enter. A failed step
/// names its index.
#[test]
fn play_acts_as_a_person() {
    let gpu = headless_test_gpu();
    let mut h = Harness::builder(UVec2::new(400, 200))
        .actions()
        .depth(HarnessDepth::gpu(gpu.handles()))
        .build();
    let mut app = Board::default();
    h.session(&mut app).settle().unwrap();

    h.session(&mut app).play(&[PlayStep::click("One")]).unwrap();
    assert_eq!((app.one, app.double), (1, 0));

    let twin = Locator::from("Twin");
    let Err(StepError {
        step: 0,
        source: PlayError::Locate(LocateError::Ambiguous { matches, .. }),
    }) = h.session(&mut app).play(&[PlayStep::click(twin.clone())])
    else {
        panic!("two buttons show \"Twin\"");
    };
    assert_eq!(matches.len(), 2);
    h.session(&mut app)
        .play(&[PlayStep::click(twin.nth(1))])
        .unwrap();
    assert_eq!(app.twin_b, 1);

    assert!(matches!(
        h.session(&mut app)
            .play(&[PlayStep::Hover("One".into()), PlayStep::click("Hidden")]),
        Err(StepError {
            step: 1,
            source: PlayError::Locate(LocateError::OffScreen { .. }),
        })
    ));

    assert!(matches!(
        h.session(&mut app)
            .play(&[PlayStep::Hover("Off".into()), PlayStep::click("Off")]),
        Err(StepError {
            step: 1,
            source: PlayError::Locate(LocateError::Disabled { .. }),
        })
    ));
    // With the pointer already on "One", a click whose move is dropped would click it.
    let nowhere = Vec2::new(f32::NAN, 20.0);
    let to_nowhere = PlayStep::<Infallible>::Drag {
        from: "One".into(),
        to: Locator::point(nowhere),
        button: PointerButton::Left,
        mods: ShortcutMods::NONE,
        steps: PlayStep::DRAG_STEPS,
    };
    for step in [
        PlayStep::click(Locator::point(nowhere)),
        PlayStep::click(Locator::from("One").offset(nowhere)),
        to_nowhere,
    ] {
        assert!(
            matches!(
                h.session(&mut app)
                    .play(&[PlayStep::Hover("One".into()), step.clone()]),
                Err(StepError {
                    step: 1,
                    source: PlayError::Locate(LocateError::NotFinite { .. }),
                })
            ),
            "{step:?}"
        );
    }
    assert_eq!(
        h.session(&mut app).play(&[PlayStep::<Infallible>::Scroll {
            at: "One".into(),
            delta: WheelDelta::pixels(nowhere),
        }]),
        Err(StepError {
            step: 0,
            source: PlayError::NotFinite,
        })
    );
    assert_eq!(app.one, 1, "no refused step clicked");
    let short = PlayStep::<Infallible>::Drag {
        from: "One".into(),
        to: Locator::from("One").offset(Vec2::new(2.0, 0.0)),
        button: PointerButton::Left,
        mods: ShortcutMods::NONE,
        steps: PlayStep::DRAG_STEPS,
    };
    assert_eq!(
        h.session(&mut app).play(&[short]),
        Err(StepError {
            step: 0,
            source: PlayError::ShortDrag { travel: 2.0 },
        })
    );
    assert_eq!(app.one, 1, "the refused drag clicked nothing");

    h.session(&mut app)
        .play(&[PlayStep::click("One"), PlayStep::click("One")])
        .unwrap();
    assert_eq!((app.one, app.double), (3, 0), "two clicks, spaced apart");
    h.session(&mut app)
        .play(&[PlayStep::<Infallible>::DoubleClick("One".into())])
        .unwrap();
    assert_eq!(app.double, 1, "one double click");

    // Its two presses go in at once, so an interval shorter than one of the harness's frames, as
    // slow frames are on a live window, still finds them one run.
    h.set_double_click_interval(Duration::from_millis(1));
    h.session(&mut app)
        .play(&[PlayStep::<Infallible>::DoubleClick("One".into())])
        .unwrap();
    assert_eq!(app.double, 2, "a double click over slow frames");
    h.set_double_click_interval(DOUBLE_CLICK_INTERVAL);

    // A clock set back leaves the last press ahead of it, which a played click still waits out.
    h.advance_past_double_click();
    h.set_time(Duration::from_secs(10));
    h.click("One");
    h.frame_app(&mut app);
    h.set_time(Duration::from_secs(5));
    let before = (app.one, app.double);
    h.session(&mut app).play(&[PlayStep::click("One")]).unwrap();
    assert_eq!((app.one, app.double), (before.0 + 1, before.1));
    app.double = 1;

    // A press of the harness's own counts too: the played one waits it out.
    h.advance_past_double_click();
    let before = app.one;
    h.click("One");
    h.frame_app(&mut app);
    h.session(&mut app).play(&[PlayStep::click("One")]).unwrap();
    assert_eq!((app.one, app.double), (before + 2, 1), "two clicks again");

    // Input the harness holds plays before a shot asks for its picture: `b` waits a frame behind
    // Enter, and shows.
    h.session(&mut app)
        .play(&[PlayStep::click(edit())])
        .unwrap();
    h.type_text("a\nb");
    let shot = h.session(&mut app).shot(None).unwrap();
    assert_eq!(app.text, "ab");
    h.session(&mut app).settle().unwrap();
    assert_eq!(shot.image().pixels, h.read_back().pixels);
    app.text.clear();

    // A newline types Enter, which commits; another control character refuses the whole step,
    // typing none of it.
    assert_eq!(
        h.session(&mut app).play(&[
            PlayStep::click(edit()),
            PlayStep::Type("x\u{1b}".to_owned()),
        ]),
        Err(StepError {
            step: 1,
            source: PlayError::Untypable { found: '\u{1b}' },
        })
    );
    h.session(&mut app)
        .play(&[
            PlayStep::<Infallible>::Type("hello".to_owned()),
            PlayStep::InsertText(", world".to_owned()),
            PlayStep::Type("!\n".to_owned()),
        ])
        .unwrap();
    assert_eq!(app.committed.as_deref(), Some("hello, world!"));

    // Enter holds back all that follows it: 600 characters are 1200 events, past the 1024 that
    // wait.
    app.text.clear();
    let typed = "b".repeat(600);
    h.session(&mut app)
        .play(&[
            PlayStep::click(edit()),
            PlayStep::Type(format!("a\n{typed}\n")),
        ])
        .unwrap();
    assert_eq!(app.committed, Some(format!("a{typed}")));
}

/// Tab holds back all that follows it, and a text past what the window holds back still lands in
/// the field Tab moves to: 600 characters, 1200 events, where 1024 wait.
#[test]
fn a_long_text_after_a_tab_goes_to_the_next_field() {
    let ids = ["name", "note"].map(WidgetId::from_hash);
    let mut fields = [String::new(), String::new()];
    let mut app = |ui: &mut Ui| {
        Panel::vstack().auto_id().show(ui, |ui| {
            for (id, text) in ids.into_iter().zip(&mut fields) {
                TextEdit::live(ui, id, text).show(ui);
            }
        });
    };
    let mut h = Harness::mono(UVec2::new(200, 100));
    h.session(&mut app).settle().unwrap();
    let typed = "x".repeat(600);
    h.session(&mut app)
        .play(&[
            PlayStep::click(ids[0]),
            PlayStep::Type(format!("name\t{typed}")),
        ])
        .unwrap();
    assert_eq!(fields, ["name".to_owned(), typed]);
}

/// A step plays behind the input the harness still holds: Enter and 500 characters leave 1000 of
/// the 1024 events waiting, and the 100 typed next land after them.
#[test]
fn a_step_waits_for_the_input_held_before_it() {
    let mut text = String::new();
    let mut app = |ui: &mut Ui| {
        TextEdit::live(ui, edit(), &mut text).show(ui);
    };
    let mut h = Harness::mono(UVec2::new(200, 100));
    h.session(&mut app).settle().unwrap();
    h.session(&mut app)
        .play(&[PlayStep::click(edit())])
        .unwrap();
    h.type_text(&format!("a\n{}", "b".repeat(500)));
    h.session(&mut app)
        .play(&[PlayStep::<Infallible>::Type("c".repeat(100))])
        .unwrap();
    assert_eq!(text, format!("a{}{}", "b".repeat(500), "c".repeat(100)));
}

/// A `KeyDown` step leaves its key held across steps and lets its modifiers go; a `KeyUp` step
/// releases the key.
#[test]
fn a_key_down_step_holds_its_key_until_a_key_up_step() {
    let mut h = Harness::mono(UVec2::new(64, 32));
    let space = Key::Char(' ');
    let held = Cell::new(false);
    let mut app = |ui: &mut Ui| held.set(ui.key_held(space));
    h.session(&mut app)
        .play(&[PlayStep::<Infallible>::KeyDown(Shortcut::new(
            ShortcutMods::SHIFT,
            space,
        ))])
        .unwrap();
    assert!(held.get());
    assert_eq!(h.ui().input().modifiers_after_held_input(), Modifiers::NONE);
    h.session(&mut app)
        .play(&[PlayStep::<Infallible>::KeyUp(space.into())])
        .unwrap();
    assert!(!held.get());
}

/// Each step settles: a `Wait` runs frames of one frame's time until it passed. A step with no
/// modifiers leaves held what is held, and a click with modifiers releases them, so no modifier
/// reads as held after it.
#[test]
fn a_step_settles_and_lets_go() {
    let mut h = Harness::acting(UVec2::new(400, 200));
    let mut app = Board::default();
    h.session(&mut app).settle().unwrap();
    let before = h.time;
    h.session(&mut app)
        .play(&[PlayStep::<Infallible>::Wait(Duration::from_millis(100))])
        .unwrap();
    assert!(h.time >= before + Duration::from_millis(100));
    h.hold_modifiers(Modifiers::ALT);
    h.session(&mut app)
        .play(&[
            PlayStep::<Infallible>::Key(Shortcut::key(Key::Escape)),
            PlayStep::<Infallible>::Hover("One".into()),
        ])
        .unwrap();
    assert_eq!(h.ui().input().modifiers_after_held_input(), Modifiers::ALT);
    h.session(&mut app)
        .play(&[PlayStep::<Infallible>::Click {
            at: "One".into(),
            button: PointerButton::Left,
            mods: ShortcutMods::CTRL | ShortcutMods::SHIFT,
        }])
        .unwrap();
    assert_eq!(app.one, 1);
    assert_eq!(h.ui().input().modifiers_after_held_input(), Modifiers::NONE);
}

/// An app that asks a repaint each frame never settles: the settle stops at the builder's bound,
/// 600 frames by default, and reports the frames it recorded and the line that asked. Where an
/// animation asks beside the app, no line is to blame.
#[test]
fn an_app_that_always_repaints_is_unsettled() {
    let line = line!() + 1;
    let mut app = |ui: &mut Ui| ui.request_repaint();
    let ends = |settled: Result<u32, PlayError>| {
        let Err(PlayError::Unsettled {
            frames_recorded,
            asked_from,
        }) = settled
        else {
            panic!("{settled:?}");
        };
        (
            frames_recorded,
            asked_from.map(|from| (from.file(), from.line())),
        )
    };
    let mut h = Harness::mono(UVec2::new(64, 32));
    let settled = h.session(&mut app).settle();
    let told = settled.as_ref().unwrap_err().to_string();
    assert!(
        told.contains(&format!("{}:{line}:", file!())),
        "the error names the line: {told}"
    );
    assert_eq!(ends(settled), (600, Some((file!(), line))));
    let mut h = Harness::builder(UVec2::new(64, 32))
        .settle_frames(NonZeroU32::new(5).unwrap())
        .build();
    assert_eq!(
        ends(h.session(&mut app).settle()),
        (5, Some((file!(), line)))
    );
    let mut animated = |ui: &mut Ui| {
        let target = ui.record_frame_idx() as f32 * 100.0;
        ui.animate(
            AnimationRequest::new(WidgetId::from_hash("moving"), "x", target),
            AnimationSpec::FAST,
        );
        ui.request_repaint();
    };
    assert_eq!(ends(h.session(&mut animated).settle()), (5, None));
}

/// An app busy with work on another thread, which wakes the window and ends the work when done. It
/// tells that thread each time it is asked whether it is busy.
#[derive(Debug)]
struct Worker {
    busy: Arc<AtomicBool>,
    asked: Sender<()>,
    frames: u32,
}

impl App for Worker {
    type Action = Infallible;

    fn update(&mut self, _: &Window, _: vec::Drain<'_, Infallible>, _: &mut Commands<Infallible>) {}

    fn record(&mut self, frame: Frame<'_, Infallible>) {
        let ui = frame.keep();
        self.frames += 1;
        tile(ui);
    }

    fn is_busy(&self) -> bool {
        let busy = self.busy.load(Ordering::Acquire);
        self.asked.send(()).ok();
        busy
    }
}

/// Busy work that steps once a frame and wakes the window for the next step.
#[derive(Debug)]
struct Stepping {
    steps_left: u32,
    frames: u32,
}

impl App for Stepping {
    type Action = Infallible;

    fn update(&mut self, _: &Window, _: vec::Drain<'_, Infallible>, _: &mut Commands<Infallible>) {}

    fn record(&mut self, frame: Frame<'_, Infallible>) {
        let ui = frame.keep();
        self.frames += 1;
        tile(ui);
        if self.steps_left > 0 {
            self.steps_left -= 1;
            ui.waker().wake();
        }
    }

    fn is_busy(&self) -> bool {
        self.steps_left > 0
    }
}

/// A settle waits out a busy app: a worker ends its work and wakes the window after the settle
/// began, and the settle runs the woken frame and returns. A wake waits until a frame takes it.
/// A busy app that never wakes the window fails the settle once the builder's background wait
/// passes. Work that wakes the window as it goes holds the settle, and its woken frames count
/// against no frame bound, but the settle holds for twenty background waits at most.
#[test]
fn a_settle_waits_for_a_busy_apps_wake() {
    let mut h = Harness::builder(UVec2::new(64, 32))
        .mono()
        .background_wait(Duration::MAX)
        .build();
    let busy = Arc::new(AtomicBool::new(true));
    let (asked, polled) = mpsc::channel();
    let mut app = Worker {
        busy: Arc::clone(&busy),
        asked,
        frames: 0,
    };
    h.frame_app(&mut app);
    let waker = h.ui().waker();
    let work = threads::spawn("test-work", move || {
        polled
            .recv()
            .expect("the settle asks whether the app is busy");
        busy.store(false, Ordering::Release);
        waker.wake();
    });
    let before = app.frames;
    h.session(&mut app).settle().unwrap();
    work.join().unwrap();
    assert!(!app.is_busy());
    assert_eq!(app.frames, before + 2, "the woken frame recorded");
    assert!(!h.has_pending_wake(), "the settle's frame took the wake");
    h.ui().waker().wake();
    assert!(h.has_pending_wake());
    h.frame_app(&mut app);
    assert!(!h.has_pending_wake());

    let mut stuck = Harness::builder(UVec2::new(64, 32))
        .mono()
        .background_wait(Duration::from_millis(10))
        .build();
    let mut app = Worker {
        busy: Arc::new(AtomicBool::new(true)),
        asked: mpsc::channel().0,
        frames: 0,
    };
    assert_eq!(
        stuck.session(&mut app).settle(),
        Err(PlayError::Busy {
            waited: Duration::from_millis(10)
        })
    );

    // Each frame of the work wakes the window for the next, past the 3 frames that bound a
    // settle: frames 1 to 10 step it, the 10th wake brings frame 11, which finds it done.
    let mut progressing = Harness::builder(UVec2::new(64, 32))
        .mono()
        .settle_frames(NonZeroU32::new(3).unwrap())
        .build();
    let mut app = Stepping {
        steps_left: 10,
        frames: 0,
    };
    assert_eq!(progressing.session(&mut app).settle(), Ok(11));
    assert_eq!((app.steps_left, app.frames), (0, 11));

    // Work that never ends but wakes the window each frame holds a settle for twenty background
    // waits, 20 ms at 1 ms, then fails it.
    let mut endless = Harness::builder(UVec2::new(64, 32))
        .mono()
        .background_wait(Duration::from_millis(1))
        .build();
    let mut app = Stepping {
        steps_left: u32::MAX,
        frames: 0,
    };
    match endless.session(&mut app).settle() {
        Err(PlayError::StillBusy { waited }) => {
            assert!(waited > Duration::from_millis(20), "{waited:?}");
        }
        other => panic!("an endless busy app holds the settle to its bound: {other:?}"),
    }
}

/// An app that asks a frame each time it works, as one with a progress spinner does, settles once
/// its work ends, though the frames it asks for pass the two that bound a settle; work that never
/// ends fails the settle at twenty background waits, as work that asks for none does. The spinner
/// that turns on after the work is an animation that never ends.
#[test]
fn a_busy_app_that_asks_for_frames_settles_when_its_work_ends() {
    #[derive(Debug)]
    struct Spinner {
        ends: Option<Instant>,
        turns_on: bool,
    }

    impl App for Spinner {
        type Action = Infallible;

        fn update(
            &mut self,
            _: &Window,
            _: vec::Drain<'_, Infallible>,
            _: &mut Commands<Infallible>,
        ) {
        }

        fn record(&mut self, frame: Frame<'_, Infallible>) {
            let ui = frame.keep();
            tile(ui);
            if self.is_busy() || self.turns_on {
                ui.request_repaint();
            }
        }

        fn is_busy(&self) -> bool {
            self.ends.is_none_or(|ends| Instant::now() < ends)
        }
    }

    let settle = |work: Option<Duration>, turns_on: bool| {
        let mut h = Harness::builder(UVec2::new(64, 32))
            .mono()
            .settle_frames(NonZeroU32::new(2).unwrap())
            .background_wait(Duration::from_millis(5))
            .build();
        let mut app = Spinner {
            ends: work.map(|work| Instant::now() + work),
            turns_on,
        };
        h.session(&mut app).settle()
    };
    let work = Duration::from_millis(50);
    let settled = settle(Some(work), false);
    assert!(settled.is_ok(), "{settled:?}");
    let on = settle(Some(work), true);
    assert!(matches!(on, Err(PlayError::Unsettled { .. })), "{on:?}");
    let endless = settle(None, false);
    assert!(
        matches!(endless, Err(PlayError::StillBusy { waited }) if waited > 2 * work),
        "{endless:?}"
    );
}

/// A settle with a limit ends still busy there, whatever keeps the window from settling: work that
/// sends no wake, work that wakes it each frame, and frames that ask for more, each well inside the
/// bound a settle without one fails at. A window that settles in time answers as a settle does, one
/// frame at least, and the next settle goes on.
#[test]
fn a_settle_with_a_limit_ends_there_and_the_next_goes_on() {
    let limit = Duration::from_millis(5);
    let harness = || {
        Harness::builder(UVec2::new(64, 32))
            .mono()
            .settle_frames(NonZeroU32::MAX)
            .background_wait(Duration::MAX)
            .build()
    };
    let ended = |settled: Result<u32, PlayError>, limit: Duration, why: &str| match settled {
        Err(PlayError::StillBusy { waited }) => assert!(waited >= limit, "{why}: {waited:?}"),
        other => panic!("{why}: {other:?}"),
    };

    let mut h = harness();
    let busy = Arc::new(AtomicBool::new(true));
    let (asked, _polled) = mpsc::channel();
    let mut app = Worker {
        busy: Arc::clone(&busy),
        asked,
        frames: 0,
    };
    for limit in [limit, Duration::ZERO] {
        let settled = h.session(&mut app).settle_within(limit);
        ended(settled, limit, "a silent worker");
    }
    assert_eq!(app.frames, 2, "each ran its one frame");
    busy.store(false, Ordering::Release);
    assert_eq!(h.session(&mut app).settle_within(Duration::ZERO), Ok(1));

    let mut stepping = Stepping {
        steps_left: u32::MAX,
        frames: 0,
    };
    ended(
        harness().session(&mut stepping).settle_within(limit),
        limit,
        "endless steps",
    );

    let mut animated = |ui: &mut Ui| {
        tile(ui);
        ui.request_repaint();
    };
    ended(
        harness().session(&mut animated).settle_within(limit),
        limit,
        "an endless animation",
    );
}

/// A session loses the harness's device, which a harness below `HarnessDepth::Gpu` has none of. On
/// a lost device a shot, and a settle that waits on a screenshot, report the loss: no copy comes
/// back, where both ran out their frames and read as an animation that runs on. A new device
/// recovers the harness, whose next shot is the window at its size again.
#[test]
fn a_lost_device_fails_a_shot_and_a_settle_on_one() {
    let mut app = tile;
    let mut unpainted = Harness::builder(UVec2::new(64, 32)).build();
    assert_eq!(
        unpainted.session(&mut app).lose_device(),
        Err(PlayError::NoDevice)
    );
    assert_eq!(
        PlayError::NoDevice.to_string(),
        "the window paints with no device; build it with a GPU"
    );

    let gpu = isolated_headless_test_gpu();
    let mut h = Harness::builder(UVec2::new(64, 32))
        .depth(HarnessDepth::gpu(gpu.handles()))
        .build();
    h.session(&mut app).settle().unwrap();
    assert!(!gpu.is_lost());
    h.session(&mut app).lose_device().unwrap();
    assert!(gpu.is_lost());
    // One past the asks a window owes at most, as a shot of a lost device leaves none behind.
    for _ in 0..=MAX_PENDING_SCREENSHOTS {
        assert_eq!(h.session(&mut app).shot(None), Err(PlayError::DeviceLost));
    }
    assert_eq!(h.wait_for_gpu(), GpuWait::DeviceLost);
    h.ui_mut().request_screenshot(None).unwrap();
    assert_eq!(h.session(&mut app).settle(), Err(PlayError::DeviceLost));
    assert!(h.is_device_lost());

    let fresh = isolated_headless_test_gpu();
    h.recover(fresh.handles());
    assert!(!h.is_device_lost());
    h.session(&mut app).settle().unwrap();
    let shot = h
        .session(&mut app)
        .shot(None)
        .expect("the recovered harness paints");
    assert_eq!(shot.image().size(), UVec2::new(64, 32));
}

/// A recovery keeps the window's size, so a window wider than the new device's largest texture
/// panics: 2049 px on a device capped at 2048, the floor Palantir runs on.
#[test]
fn a_recovery_onto_a_device_too_small_for_the_window_panics() {
    let mut h = Harness::builder(UVec2::new(2049, 1))
        .depth(HarnessDepth::gpu(headless_test_gpu().handles()))
        .build();
    let small = isolated_headless_test_gpu_capped(2048);
    assert_panics_with(
        "a target's size is 1..=2048 physical pixels per side, got [2049, 1]",
        || h.recover(small.handles()),
    );
}

/// A shot at scale 1.5 of a 400 × 200 logical window is 600 × 300 texels; a shot of the logical
/// region (10, 10, 20, 10) covers its physical pixels, 15..45 × 15..30: 30 × 15. A window that
/// paints nothing has no shot, and a region outside the window holds no pixel.
#[test]
fn a_shot_is_the_painted_window() {
    let gpu = headless_test_gpu();
    let mut h = Harness::builder(UVec2::new(600, 300))
        .actions()
        .system_scale(SystemScale::new(1.5).unwrap())
        .depth(HarnessDepth::gpu(gpu.handles()))
        .build();
    let mut app = Board::default();
    h.session(&mut app).settle().unwrap();
    let whole = h.session(&mut app).shot(None).unwrap();
    assert_eq!(whole.image().size(), UVec2::new(600, 300));
    assert_eq!(whole.scale_factor(), 1.5);
    let region = h
        .session(&mut app)
        .shot(Some(Rect::new(10.0, 10.0, 20.0, 10.0)))
        .unwrap();
    assert_eq!(region.image().size(), UVec2::new(30, 15));
    assert_eq!(
        h.session(&mut app)
            .shot(Some(Rect::new(900.0, 900.0, 5.0, 5.0))),
        Err(PlayError::EmptyRegion)
    );

    let mut cpu = Harness::acting(UVec2::new(64, 32));
    assert_eq!(cpu.session(&mut app).shot(None), Err(PlayError::NoPixels));
}

/// A window that owes eight images already refuses a shot.
#[test]
fn a_shot_past_the_bound_is_refused() {
    let gpu = headless_test_gpu();
    let mut h = Harness::builder(UVec2::new(120, 80))
        .actions()
        .depth(HarnessDepth::gpu(gpu.handles()))
        .build();
    let mut app = Board::default();
    h.session(&mut app).settle().unwrap();
    for x in 0..8u8 {
        let region = Rect::new(f32::from(x), 0.0, 1.0, 1.0);
        h.ui_mut().request_screenshot(Some(region)).unwrap();
    }
    let refused = h.session(&mut app).shot(None);
    assert_eq!(refused, Err(PlayError::ScreenshotsFull));
}

/// A capture runs one frame at the parked clock and moves it no further, and its bytes are the
/// pixels a shot of the same still window reads, the next capture's too. A reduced frame rate,
/// 33 ms a frame, holds no capture back. Below the GPU it has none.
#[test]
fn a_capture_is_one_frame_at_the_parked_clock() {
    let gpu = headless_test_gpu();
    let mut h = Harness::builder(UVec2::new(120, 80))
        .actions()
        .system_scale(SystemScale::new(2.0).unwrap())
        .depth(HarnessDepth::gpu(gpu.handles()))
        .build();
    let mut app = Board::default();
    h.session(&mut app).settle().unwrap();
    let at = Duration::from_secs(7);
    h.set_time(at);
    let frames = h.ui().render_frame_idx();
    let mut pixels = Vec::new();
    h.capture(&mut app, &mut pixels).unwrap();
    assert_eq!(h.ui().render_frame_idx(), frames + 1, "one frame");
    assert_eq!(h.time, at, "the clock stays");
    assert_eq!(pixels.len(), 120 * 80 * 4);
    let shot = h.session(&mut app).shot(None).unwrap();
    assert_eq!(pixels, shot.image().pixels);
    let mut again = Vec::new();
    h.capture(&mut app, &mut again).unwrap();
    assert_eq!(
        again, pixels,
        "a second copy through the kept staging buffer"
    );

    let mut reduced = Harness::builder(UVec2::new(120, 80))
        .actions()
        .system_reductions(Reductions::ALL)
        .depth(HarnessDepth::gpu(gpu.handles()))
        .build();
    for at in [Duration::ZERO, Duration::from_millis(16)] {
        reduced.set_time(at);
        reduced.capture(&mut app, &mut pixels).unwrap();
        assert_eq!(reduced.time, at);
    }
    assert!(reduced.ui().is_frame_rate_reduced());

    let mut cpu = Harness::acting(UVec2::new(64, 32));
    assert_eq!(cpu.capture(&mut app, &mut pixels), Err(PlayError::NoPixels));
}

/// A `Rgba16Float` window captures its linear values as half floats, 8 bytes a pixel: a block
/// filled `(0.25, 0.5, 1, 1)` over a black ground reads back those values exactly, each a power
/// of two an f16 holds.
#[test]
fn a_float_window_captures_its_linear_values() {
    let gpu = headless_test_gpu();
    let mut h = Harness::builder(UVec2::new(16, 8))
        .depth(HarnessDepth::gpu_float(gpu.handles()))
        .build();
    h.ui_mut().theme_mut().window_bg = RgbaF32::BLACK;
    let mut app = |ui: &mut Ui| {
        Block::new()
            .id_salt("fill")
            .size(8.0)
            .chrome(Chrome::new(RgbaF32::new(0.25, 0.5, 1.0, 1.0)))
            .show(ui);
    };
    let mut pixels = Vec::new();
    h.capture(&mut app, &mut pixels).unwrap();
    assert_eq!(pixels.len(), 16 * 8 * 8);
    let texel = |x: usize, y: usize| {
        let at = (y * 16 + x) * 8;
        let lanes: [u8; 8] = pixels[at..at + 8].try_into().unwrap();
        bytemuck::cast::<[u8; 8], [u16; 4]>(lanes).map(|bits| f16::from_bits(bits).to_f32())
    };
    assert_eq!(texel(2, 2), [0.25, 0.5, 1.0, 1.0], "the block");
    assert_eq!(texel(12, 2), [0.0, 0.0, 0.0, 1.0], "the ground");
}

/// The input methods aim by text, by id and by point alike, and `widgets` lists what a locator
/// reads, by text, ignoring case, the clipped one left out.
#[test]
fn input_aims_by_text_id_and_point() {
    let mut h = Harness::builder(UVec2::new(400, 200)).actions().build();
    let mut app = Board::default();
    for _ in 0..2 {
        h.frame_app(&mut app);
    }
    h.click("One");
    h.frame_app(&mut app);
    h.advance_past_double_click();
    h.click(WidgetId::from_hash("one"));
    h.frame_app(&mut app);
    h.advance_past_double_click();
    h.click(Vec2::new(20.0, 20.0));
    h.frame_app(&mut app);
    assert_eq!(app.one, 3);

    let mut window = h.session(&mut app);
    let texts: Vec<String> = window
        .widgets(Some("twin"))
        .unwrap()
        .into_iter()
        .map(|widget| widget.text)
        .collect();
    assert_eq!(texts, ["Twin", "Twin"]);
    assert!(window.widgets(Some("hidden")).unwrap().is_empty());
}

/// A read hands back the app and the last frame, and runs no frame and moves no clock, as a find
/// through it does, which also says when a locator names nothing; the next caret blink only paints,
/// so `record_frame_idx` holds. A query changes the app and asks a repaint, so the frame at the same
/// blink records: `record_frame_idx` moves by exactly 1. A settle over a blink's frame alone runs
/// that frame and returns 0.
#[test]
fn a_session_reads_with_no_frame_and_queries_with_one() {
    let blink = Duration::from_secs(1);
    let mut h = Harness::builder(UVec2::new(320, 200)).actions().build();
    let mut app = Board::default();
    h.session(&mut app).settle().unwrap();
    h.session(&mut app)
        .play(&[PlayStep::click(edit())])
        .unwrap();
    let recorded = h.ui().record_frame_idx();
    let (frames, time) = (h.ui().render_frame_idx(), h.time);

    let read = h
        .session(&mut app)
        .read(|app, ui| (app.text.clone(), ui.record_frame_idx()));
    assert_eq!(read, Ok((String::new(), recorded)));
    let field = h.rect(edit()).unwrap();
    assert_eq!(
        h.session(&mut app)
            .find(&Locator::<Infallible>::from(edit())),
        Ok(Found::center_of(field))
    );
    assert!(matches!(
        h.session(&mut app)
            .find(&Locator::<Infallible>::from("Missing")),
        Err(PlayError::Locate(LocateError::NotFound { .. }))
    ));
    assert_eq!(h.ui().render_frame_idx(), frames, "a read runs no frame");
    assert_eq!(h.time, time, "a read moves no clock");
    h.advance(blink);
    h.frame_app(&mut app);
    assert_eq!(h.ui().record_frame_idx(), recorded, "the blink only paints");

    assert_eq!(
        h.session(&mut app)
            .query(|app, _, _| app.text = "typed".to_owned()),
        Ok(())
    );
    assert_eq!(app.text, "typed");
    assert_eq!(
        h.ui().render_frame_idx(),
        frames + 1,
        "a query runs no frame by itself"
    );
    h.advance(blink);
    h.frame_app(&mut app);
    assert_eq!(
        h.ui().record_frame_idx(),
        recorded + 1,
        "the frame after a query records"
    );

    // Its commands act as an update's do: the open field hands over what is typed
    // in it, ahead of the text the app put there.
    let mut session = h.session(&mut app);
    let typed: PlayStep = PlayStep::InsertText("x".to_owned());
    session.play(&[typed]).unwrap();
    let commit = |_: &mut Board, window: &Window, commands: &mut UiCommands| {
        commands.commit_edit();
        window.focused()
    };
    assert_eq!(session.query(commit), Ok(Some(edit())));
    session.settle().unwrap();
    let committed = session.read(|app, _| app.committed.clone());
    assert_eq!(committed, Ok(Some("xtyped".to_owned())));

    let rendered = h.ui().render_frame_idx();
    h.advance(blink);
    assert_eq!(
        h.session(&mut app).settle(),
        Ok(0),
        "a settle counts the frames recorded, and the blink's frame only paints"
    );
    assert_eq!(h.ui().render_frame_idx(), rendered + 1);

    // A `Wait` of 100 ms is 6 frames of 1/60 s, and its settle one more: 7 run. No blink falls in
    // them, so each records, and `play` counts all 7.
    let (recorded, rendered) = (h.ui().record_frame_idx(), h.ui().render_frame_idx());
    let played = h
        .session(&mut app)
        .play(&[PlayStep::<Infallible>::Wait(Duration::from_millis(100))]);
    assert_eq!(h.ui().render_frame_idx(), rendered + 7);
    assert_eq!(played, Ok(7));
    assert_eq!(h.ui().record_frame_idx(), recorded + 7);
}

/// A white 2 × 1 logical block at the origin over a black clear. At scale 1 on 8 × 6 it covers
/// physical x 0..2, y 0..1; moved to 4 × 4 at scale 2 it covers x 0..4, y 0..2. Each read-back is
/// the frame just drawn, at the window's size, also when the size left and came back with no frame
/// between.
#[test]
fn a_new_display_reads_back_the_new_size_and_scale() {
    let gpu = headless_test_gpu();
    let mut h = Harness::builder(UVec2::new(8, 6))
        .mono()
        .depth(HarnessDepth::gpu(gpu.handles()))
        .build();
    h.ui_mut().theme_mut().window_bg = RgbaF32::BLACK;
    let app = |ui: &mut Ui| {
        Block::new()
            .id_salt("white")
            .size((2.0, 1.0))
            .chrome(Chrome::new(RgbaF32::WHITE))
            .show(ui);
    };
    let white = |x0: u32, x1: u32, y0: u32, y1: u32| {
        move |x: u32, y: u32| (x0..x1).contains(&x) && (y0..y1).contains(&y)
    };
    for (size, scale, inside) in [
        (UVec2::new(8, 6), 1.0, white(0, 2, 0, 1)),
        (UVec2::new(4, 4), 2.0, white(0, 4, 0, 2)),
    ] {
        h.resize(size)
            .set_system_scale(SystemScale::new(scale).unwrap());
        h.frame(app);
        let image = h.read_back();
        assert_eq!(image.size(), size, "{size}");
        for (UVec2 { x, y }, pixel) in image.enumerate_texels() {
            let want = if inside(x, y) {
                SrgbaU8::rgb(255, 255, 255)
            } else {
                SrgbaU8::rgb(0, 0, 0)
            };
            assert_eq!(pixel, want, "{size} at ({x}, {y})");
        }
    }
    let shown = h.read_back();
    h.resize(UVec2::new(8, 6)).resize(UVec2::new(4, 4));
    h.frame(app);
    assert_eq!(h.read_back().pixels, shown.pixels);
}

/// Only a wait that finished lets a step go on, and each other names its own cause.
#[test]
fn a_device_wait_reads_as_its_own_case() {
    assert_eq!(device_answered(GpuWait::Done), Ok(()));
    assert_eq!(
        device_answered(GpuWait::DeviceLost),
        Err(PlayError::DeviceLost)
    );
    assert_eq!(
        device_answered(GpuWait::TimedOut),
        Err(PlayError::GpuTimedOut)
    );
}
