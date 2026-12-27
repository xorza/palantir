//! Pass count and replay: what triggers a second record.

use crate::ui::commands::Commands;
use crate::ui::window::Window;
use std::convert::Infallible;
use std::vec;

use crate::theme::color_scheme::ColorScheme;
use crate::ui::frame::Frame;
use crate::ui::frame_cause::FrameCause;

use crate::driver::agent_window::AgentWindow;
use crate::gpu::gpu_paint::gpu_paint_ref::test_internals::NoopPaint;
use crate::host::harness::Harness;
use crate::internals::log_capture::captured;
use crate::internals::panic_probe;
use crate::primitives::color::RgbaF32;
use crate::primitives::geometry::rect::Rect;
use crate::primitives::identity::widget_id::WidgetId;
use crate::primitives::input::input_event::InputEvent;
use crate::primitives::input::interaction::response::Response;
use crate::primitives::input::interaction::wheel_delta::WheelDelta;
use crate::primitives::input::keyboard::key::Key;
use crate::primitives::input::pointer::PointerButton;
use crate::primitives::input::sense::Sense;
use crate::primitives::layout::sizing::Sizing;
use crate::primitives::paint::chrome::Chrome;
use crate::primitives::paint::image::Image;
use crate::shape::Shape;
use crate::shape::paint_animation::PaintAnimation;
use crate::ui::app::App;
use crate::ui::frame_report::{FrameActivity, FrameProcessing};
use crate::ui::internals::Ui;
use crate::ui::loop_policy::LoopPolicy;
use crate::ui::record_pass::RecordPass;
use crate::ui::resources::UiResources;
use crate::ui::tests::support::{self, SURFACE};
use crate::ui::window::window_clock::MAX_ANIMATION_DT;
use crate::ui::window_frames::schedule::carried_run::MAX_CARRIED_FRAMES;
use crate::widget_core::configure::Configure;
use crate::widgets::{
    block::Block, button::Button, gpu_view::GpuView, panel::Panel, scroll::Scroll,
};
use crate::window::window_token::WindowToken;
use glam::{UVec2, Vec2};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// A pass opens with no settling pass asked, so an ask counts only in the pass that made it: the
/// warmup's is withdrawn, pass A's adds pass B, and a first frame runs at most those three.
#[test]
fn a_relayout_ask_counts_in_its_own_pass() {
    for (asking, passes, processing) in [
        (&[][..], 2, FrameProcessing::SingleLayout),
        (&[0][..], 2, FrameProcessing::SingleLayout),
        (&[1][..], 3, FrameProcessing::DoubleLayout),
        (&[0, 1][..], 3, FrameProcessing::DoubleLayout),
    ] {
        let mut h = Harness::cold(SURFACE);
        let mut pass = 0;
        let report = h.frame_recorded(|ui| {
            if asking.contains(&pass) {
                ui.request_relayout();
            }
            pass += 1;
        });
        assert_eq!(pass, passes, "asking in passes {asking:?}");
        assert_eq!(report.processing, processing, "asking in passes {asking:?}");
        assert!(
            !report.repaint_requested(),
            "the last pass asked nothing, so nothing carries: asking in passes {asking:?}"
        );
    }
}

/// Cascade runs in `post_record`, not at the frame's sweep, so a `request_relayout` re-record can read
/// pass A's rect via `response_for(id).rect` (`Menu::show` clamps its anchor with it).
#[test]
fn cascade_visible_to_relayout_pass() {
    let pass = Cell::new(0u32);
    let pass_a_rect = Cell::new(None::<Rect>);
    let pass_b_rect = Cell::new(None::<Rect>);
    let id_salt = "cascade-relayout-probe";

    let mut h = Harness::mono(SURFACE);
    h.frame(|ui| {
        let probe_response: RefCell<Option<Response>> = RefCell::new(None);
        Panel::vstack().auto_id().show(ui, |ui| {
            *probe_response.borrow_mut() = Some(
                Block::new()
                    .id(WidgetId::from_hash(id_salt))
                    .size(40.0)
                    .show(ui),
            );
        });
        let response = probe_response.into_inner().unwrap();
        match pass.get() {
            0 => {
                // Pass A: no cascade yet; triggers pass B.
                pass_a_rect.set(response.rect);
                ui.request_relayout();
            }
            1 => {
                // Pass B: `response_for` returns pass A's arranged rect.
                pass_b_rect.set(response.rect);
            }
            _ => unreachable!("relayout capped at one retry per frame"),
        }
        pass.set(pass.get() + 1);
    });

    assert_eq!(pass.get(), 2, "expected exactly two record passes");
    assert!(
        pass_a_rect.get().is_none(),
        "pass A sees no cascade entry yet (widget first recorded this frame)",
    );
    let b = pass_b_rect.get().expect("pass B reads pass-A cascade");
    assert_eq!(b.size.w, 40.0);
    assert_eq!(b.size.h, 40.0);
}

/// `WindowFrames::record` re-records when the frame had routed input that could drive a state
/// mutation, else runs the closure once.
#[test]
fn frame_pass_count_matches_action_trigger() {
    use crate::primitives::input::input_event::InputEvent;
    use crate::primitives::input::keyboard::key::Key;
    use crate::primitives::input::keyboard::modifiers::Modifiers;

    use crate::primitives::layout::sizing::Sizing;
    use glam::Vec2;

    fn build_target(ui: &mut Ui) {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .size((Sizing::fixed(100.0), Sizing::fixed(100.0)))
            .sense(Sense::CLICK)
            .focusable(true)
            .show(ui, |_| {});
    }

    type Prime = fn(&mut Harness);
    let cases: &[(&str, Prime, usize)] = &[
        ("idle", |_ui| {}, 1),
        (
            "hover only",
            |h| {
                h.hover(Vec2::new(10.0, 10.0));
            },
            1,
        ),
        (
            "modifiers only",
            |h| {
                h.on_input(InputEvent::ModifiersChanged(Modifiers::NONE));
            },
            1,
        ),
        (
            "routed click",
            |h| {
                h.press(Vec2::new(10.0, 10.0), PointerButton::Left);
                h.frame(build_target);
                h.release(PointerButton::Left);
            },
            2,
        ),
        (
            "unrouted click",
            |h| {
                h.click(Vec2::new(150.0, 150.0));
            },
            1,
        ),
        (
            "unrouted keydown",
            |h| {
                h.key(Key::Enter);
            },
            1,
        ),
        (
            "routed keydown",
            |h| {
                h.ui_mut().set_focus(WidgetId::from_hash("root"));
                h.key(Key::Enter);
            },
            2,
        ),
        (
            "scroll",
            |h| {
                h.on_input(InputEvent::Scroll(WheelDelta::pixels(Vec2::new(0.0, 10.0))));
            },
            1,
        ),
    ];

    for (label, prime, expected) in cases {
        let mut h = Harness::mono(UVec2::new(100, 100));
        h.frame(build_target);
        prime(&mut h);

        let count = Cell::new(0u32);
        let render_frame_before = h.ui().render_frame_idx();
        let _ = h.frame(|ui| {
            count.set(count.get() + 1);
            build_target(ui);
        });
        assert_eq!(
            count.get() as usize,
            *expected,
            "{label}: expected {expected} build invocation(s), got {}",
            count.get(),
        );
        // The render frame id bumps once per `frame`, so pass B's anim ticks see pass A's id.
        assert_eq!(
            h.ui().render_frame_idx(),
            render_frame_before + 1,
            "{label}: render_frame_idx must bump once per frame (passes: {expected})",
        );
    }
}

/// A routed action requests pass B but its edge is visible only in pass A.
#[test]
fn action_effect_runs_once_across_record_replay() {
    let surface = UVec2::new(100, 100);
    let mut h = Harness::mono(surface);
    let build = |ui: &mut Ui| {
        Button::new()
            .id(WidgetId::from_hash("action"))
            .label("Run")
            .size((100.0, 100.0))
            .show(ui)
            .left
            .clicked()
    };

    h.frame(|ui| {
        let _ = build(ui);
    });
    h.press(Vec2::new(10.0, 10.0), PointerButton::Left);
    h.frame(|ui| {
        let _ = build(ui);
    });
    h.release(PointerButton::Left);

    let clicks = h.set_time(Duration::from_millis(16)).frame_passes(build);
    assert_eq!(clicks.len(), 2, "action input must request a replay pass");
    assert_eq!(
        (*clicks.a(), clicks.b()),
        (true, Some(&false)),
        "the action edge shows in pass A and does not replay"
    );
}

#[derive(Debug, Default)]
struct ClickProbe {
    reads: Vec<(RecordPass, bool)>,
}

impl ClickProbe {
    const BUTTON: &str = "click.button";
}

impl App for ClickProbe {
    type Action = Infallible;

    fn update(&mut self, _: &Window, _: vec::Drain<'_, Infallible>, _: &mut Commands<Infallible>) {}

    fn record(&mut self, frame: Frame<'_, Infallible>) {
        let ui = frame.keep();
        let clicked = Button::new()
            .id(WidgetId::from_hash(Self::BUTTON))
            .label("Go")
            .size((100.0, 40.0))
            .show(ui)
            .left
            .clicked();
        self.reads.push((ui.record_pass(), clicked));
    }
}

/// A click shows in the first pass alone and records again, and a frame with no edge records once.
#[test]
fn a_click_reads_in_the_first_pass_and_the_second_has_no_edge() {
    let button = WidgetId::from_hash(ClickProbe::BUTTON);
    let mut h = Harness::mono(SURFACE);
    let mut app = ClickProbe::default();
    h.frame_app(&mut app);
    h.frame_app(&mut app);
    h.press(button, PointerButton::Left);
    h.frame_app(&mut app);
    assert!(h.ui().response_for(button).left.held(), "the capture holds");
    h.release(PointerButton::Left);

    app.reads.clear();
    let report = h.frame_app_recorded(&mut app);
    assert_eq!(
        app.reads,
        [(RecordPass::First, true), (RecordPass::Second, false)],
    );
    assert_eq!(report.processing, FrameProcessing::DoubleLayout);

    app.reads.clear();
    h.ui_mut().request_repaint();
    let report = h.frame_app_recorded(&mut app);
    assert_eq!(app.reads, [(RecordPass::First, false)]);
    assert_eq!(report.processing, FrameProcessing::SingleLayout);
}

/// What a pass drew to a widget's center records again where the layout puts it elsewhere in its base:
/// a place not known yet, and a port that moved in its node. A node that moves with its port records
/// once, also far out, where its corner and the port's round apart, and so does a widget that is gone.
#[test]
fn a_center_taken_elsewhere_records_again() {
    let (node, port) = (WidgetId::from_hash("node"), WidgetId::from_hash("port"));
    let mut kept = None;
    let mut passes = |h: &mut Harness, node_x: f32, port_x: Option<f32>| {
        let mut drawn = Vec::new();
        let report = h.step(|ui| {
            let rects = ui.layout_rect(port).zip(ui.layout_rect(node));
            kept = rects.map(|(port, node)| port.center() - node.min).or(kept);
            drawn.push(kept.map(|at| at.x));
            ui.expect_center(port, node, kept);
            Panel::canvas().size(Sizing::FILL).show(ui, |ui| {
                Panel::canvas()
                    .id(node)
                    .at((node_x, 0.0))
                    .size(60.0)
                    .show(ui, |ui| {
                        if let Some(x) = port_x {
                            Block::new().id(port).at((x, 0.0)).size(10.0).show(ui);
                        }
                    });
            });
        });
        assert!(!report.repaint_requested);
        drawn
    };
    let mut h = Harness::mono(UVec2::new(200, 100));
    assert_eq!(passes(&mut h, 0.0, Some(20.0)), [None, Some(25.0)]);
    assert_eq!(passes(&mut h, 0.0, Some(20.0)), [Some(25.0)]);
    assert_eq!(passes(&mut h, 40.0, Some(20.0)), [Some(25.0)]);
    assert_eq!(passes(&mut h, 40.0, Some(30.0)), [Some(25.0), Some(35.0)]);
    assert_eq!(passes(&mut h, 40.0, None), [Some(35.0)]);
    assert_eq!(passes(&mut h, 40.0, Some(30.0)), [Some(35.0)]);
    assert_eq!(passes(&mut h, 40.0, Some(30.1)).len(), 2);
    // 50,000.3 holds in an `f32` to 1/256 px, which the center in the node is then off by.
    let far = passes(&mut h, 50_000.3, Some(30.1));
    assert_eq!(far.len(), 1);
}

/// A tracked size is the widget's in the same frame: its first and one that resizes it record twice,
/// a still one once, and none asks for another. The same size read from the response lags: it takes
/// one pass and shows the last frame's. A widget no longer recorded has none, in that frame too.
#[test]
fn a_tracked_size_is_the_one_of_its_own_frame() {
    let id = WidgetId::from_hash("tracked");
    let widths = |h: &mut Harness, tracked: bool, recorded: bool| {
        let mut read = Vec::new();
        let report = h.step(|ui| {
            let size = if tracked {
                ui.tracked_size(id)
            } else {
                ui.response_for(id).layout_rect.map(|rect| rect.size)
            };
            read.push(size.map(|size| size.w));
            if recorded {
                Block::new().id(id).size((Sizing::FILL, 10.0)).show(ui);
            }
        });
        assert!(!report.repaint_requested);
        read
    };
    let (wide, narrow) = (Some(200.0), Some(120.0));
    for (tracked, first, resized, gone) in [
        (
            true,
            vec![None, wide],
            vec![wide, narrow],
            vec![narrow, None],
        ),
        (false, vec![None], vec![wide], vec![narrow]),
    ] {
        let mut h = Harness::mono(UVec2::new(200, 100));
        assert_eq!(widths(&mut h, tracked, true), first, "tracked {tracked}");
        assert_eq!(widths(&mut h, tracked, true), [wide], "tracked {tracked}");
        h.resize(UVec2::new(120, 100));
        assert_eq!(widths(&mut h, tracked, true), resized, "tracked {tracked}");
        assert_eq!(widths(&mut h, tracked, true), [narrow], "tracked {tracked}");
        assert_eq!(widths(&mut h, tracked, false), gone, "tracked {tracked}");
        assert_eq!(widths(&mut h, tracked, false), [None], "tracked {tracked}");
    }
}

/// A relayout asked in the last pass takes the next frame, so the ask is not lost. A frame that
/// asks only in pass A owes none. Asking in the last pass of [`MAX_CARRIED_FRAMES`] in a
/// row is still allowed, and a frame that asks nothing starts the count again. One frame past it
/// is a loop: it panics, or logs one error where the policy says so and asks no more frames, until a
/// frame that asks nothing.
#[test]
fn a_relayout_in_the_last_pass_takes_the_next_frame_and_a_loop_is_an_error() {
    let mut h = Harness::mono(SURFACE);
    h.prime(2, |_| {});

    let mut passes = 0;
    let report = h.step(|ui| {
        if passes == 0 {
            ui.request_relayout();
        }
        passes += 1;
    });
    assert_eq!(passes, 2);
    assert!(!report.repaint_requested, "pass B asked nothing");

    let mut passes = 0;
    let report = h.step(|ui| {
        ui.request_relayout();
        passes += 1;
    });
    assert_eq!(passes, 2, "the last pass has no third");
    assert!(report.repaint_requested, "its ask takes the next frame");
    assert!(
        !h.step(|_| {}).repaint_requested,
        "the next frame asked none"
    );

    let asking = |ui: &mut Ui| ui.request_relayout();
    for frame in 1..=MAX_CARRIED_FRAMES {
        assert!(h.step(asking).repaint_requested, "frame {frame}");
    }
    assert!(!h.step(|_| {}).repaint_requested);
    for frame in 1..=MAX_CARRIED_FRAMES {
        assert!(h.step(asking).repaint_requested, "again, frame {frame}");
    }
    panic_probe::assert_panics_with("a relayout loop", || h.step(asking));

    let mut h = Harness::mono(SURFACE);
    h.set_loop_policy(LoopPolicy::Log);
    h.prime(2, |_| {});
    for _ in 1..=MAX_CARRIED_FRAMES {
        h.step(asking);
    }
    let ((), logged) = captured(|| {
        assert!(!h.step(asking).repaint_requested, "the loop stops");
        assert!(!h.step(asking).repaint_requested, "and stays stopped");
    });
    let errors: Vec<&str> = logged
        .iter()
        .filter(|record| record.level == log::Level::Error)
        .map(|record| record.message.as_str())
        .collect();
    assert_eq!(errors.len(), 1, "one error: {logged:?}");
    assert!(errors[0].starts_with("a relayout loop"), "{logged:?}");
    assert!(!h.step(|_| {}).repaint_requested);
    let ((), logged) = captured(|| {
        for _ in 0..3 * MAX_CARRIED_FRAMES {
            h.step(|ui| {
                ui.request_repaint();
                ui.request_relayout();
            });
        }
    });
    assert!(logged.is_empty(), "an animation runs anyway: {logged:?}");
    assert!(h.step(asking).repaint_requested, "the count starts again");
}

/// Rows of 50 px in a 100 px scroll with the pointer at (50, 25), on row 0: a wheel of 50 px puts row
/// 1 there. The frame that pans records before its layout, so it asks for one more, which reads row
/// 1 hovered and asks for none.
#[test]
fn a_hover_the_layout_moved_takes_the_next_frame() {
    let row = |idx: usize| WidgetId::from_hash(("row", idx));
    let scene = |ui: &mut Ui| -> Vec<bool> {
        let mut hovered = Vec::new();
        Scroll::vertical()
            .id_salt("rows")
            .size((100.0, 100.0))
            .show(ui, |ui| {
                for idx in 0..6 {
                    let block = Block::new().id(row(idx)).size((100.0, 50.0));
                    hovered.push(block.sense(Sense::HOVER).show(ui).hovered());
                }
            });
        hovered
    };
    let hovered_row = |h: &mut Harness| {
        let mut rows = Vec::new();
        let report = h.step(|ui| rows = scene(ui));
        let row = rows.iter().position(|&hovered| hovered);
        (row, report.repaint_requested)
    };
    let mut h = Harness::mono(SURFACE);
    h.prime(2, |ui| {
        scene(ui);
    });
    let at = Vec2::new(50.0, 25.0);
    h.hover(at);
    assert_eq!(hovered_row(&mut h), (Some(0), false));
    h.scroll_pixels(at, Vec2::new(0.0, 50.0));
    assert_eq!(hovered_row(&mut h), (Some(0), true));
    assert_eq!(hovered_row(&mut h), (Some(1), false));
}

/// A widget that hides while hovered moves the hover in each frame. With nothing else asking for
/// frames that is a loop: [`MAX_CARRIED_FRAMES`], then a panic, or one error and no more where the
/// policy says so. Beside an animation, which asks for each frame anyway, it is none.
#[test]
fn a_widget_that_hides_while_hovered_stops_asking() {
    let id = WidgetId::from_hash("shy");
    let scene = |ui: &mut Ui| {
        if !ui.is_hover_within(id) {
            let block = Block::new().id(id).size((100.0, 100.0));
            block.sense(Sense::HOVER).show(ui);
        }
    };
    let mut h = Harness::mono(SURFACE);
    h.set_loop_policy(LoopPolicy::Log);
    h.step(scene);
    h.hover(Vec2::new(50.0, 50.0));
    let ((), logged) = captured(|| {
        for _ in 0..3 * MAX_CARRIED_FRAMES {
            h.step(|ui| {
                ui.request_repaint();
                scene(ui);
            });
        }
    });
    assert!(logged.is_empty(), "{logged:?}");
    // The last ask above drives this one, so it does not count.
    h.step(scene);
    let ((), logged) = captured(|| {
        for frame in 1..=MAX_CARRIED_FRAMES {
            assert!(h.step(scene).repaint_requested, "frame {frame}");
        }
        assert!(!h.step(scene).repaint_requested, "the loop stops");
    });
    assert_eq!(logged.len(), 1, "{logged:?}");
    assert!(logged[0].message.starts_with("a hover loop"), "{logged:?}");

    let mut h = Harness::mono(SURFACE);
    h.step(scene);
    h.hover(Vec2::new(50.0, 50.0));
    panic_probe::assert_panics_with("a hover loop", || {
        for _ in 0..=MAX_CARRIED_FRAMES + 1 {
            h.step(scene);
        }
    });
}

/// A list that moves up one row a frame under a still pointer moves the hover in each, and each
/// frame has a cause from outside: a wake, or a new size. So each asks for the frame that shows its
/// hover, past [`MAX_CARRIED_FRAMES`] too, and no loop is logged.
#[test]
fn a_hover_moved_by_a_wake_or_a_resize_is_no_loop() {
    const FRAMES: u8 = 3 * MAX_CARRIED_FRAMES;
    for resized in [false, true] {
        let scene = |ui: &mut Ui, first: u8| {
            Panel::vstack().auto_id().show(ui, |ui| {
                for idx in first..first + 3 {
                    let block = Block::new().id(WidgetId::from_hash(("row", idx)));
                    block.size((100.0, 50.0)).sense(Sense::HOVER).show(ui);
                }
            });
        };
        let mut h = Harness::mono(SURFACE);
        h.prime(2, |ui| scene(ui, 0));
        h.hover(Vec2::new(50.0, 25.0));
        h.step(|ui| scene(ui, 0));
        let ((), logged) = captured(|| {
            for frame in 1..=FRAMES {
                if resized {
                    h.resize(SURFACE + UVec2::new(u32::from(frame), 0));
                } else {
                    h.ui().waker().wake();
                }
                let report = h.step(|ui| scene(ui, frame));
                assert!(report.repaint_requested, "resized {resized}: frame {frame}");
            }
        });
        assert!(logged.is_empty(), "resized {resized}: {logged:?}");
    }
}

/// Two windows of one app that ask a relayout in every pass follow each other's frames, as the
/// windowed host drives them. A follow of a frame that only carries on is no cause of its own, so
/// each window counts its loop to the end: neither owes a frame after it, and each logs one error.
#[test]
fn two_windows_in_one_loop_stop_each_other() {
    const ROUNDS: usize = 40;
    let resources = UiResources::isolated_mono();
    let mut windows: Vec<_> = (0..2)
        .map(|_| Harness::from_resources(resources.clone(), SURFACE))
        .collect();
    for window in &mut windows {
        window.set_loop_policy(LoopPolicy::Log);
    }
    let mut owed = [true; 2];
    let ((), logged) = captured(|| {
        for round in 0..ROUNDS {
            for at in 0..windows.len() {
                if !owed[at] {
                    continue;
                }
                let frame = windows[at].step_recorded(&mut |ui: &mut Ui| ui.request_relayout());
                owed[at] = frame.repaint_requested();
                if let Some(cause) = frame.leads {
                    windows[1 - at].frames_mut().request_follow(cause);
                    owed[1 - at] = true;
                }
            }
            assert!(round < ROUNDS - 1 || owed == [false; 2], "they still run");
        }
    });
    let loops = logged
        .iter()
        .filter(|record| record.message.starts_with("a relayout loop"));
    assert_eq!(loops.count(), 2, "{logged:?}");
}

/// An app that records by a closure and says whether it is busy.
struct MaybeBusy<F> {
    record: F,
    busy: bool,
}

impl<F: FnMut(&mut Ui)> App for MaybeBusy<F> {
    type Action = Infallible;

    fn update(&mut self, _: &Window, _: vec::Drain<'_, Infallible>, _: &mut Commands<Infallible>) {}

    fn record(&mut self, frame: Frame<'_, Infallible>) {
        let ui = frame.keep();
        (self.record)(ui);
    }

    fn is_busy(&self) -> bool {
        self.busy
    }
}

/// What a frame did, over 6 frames of an app that asks for the next in each. One that records what
/// it did and paints nothing is a step of an idle loop, which names the ask, by an ask at once or
/// one sooner than a refresh; the first is not, as it came of no ask, nor is one that asks for a
/// later frame or that came of a wake, a query or a motion as well. A frame that moves something, though
/// clipped out of view, shows a GPU view which repaints, refills an image, or runs with a key held
/// or a busy app changed something. One that painted a step of a paint animation alone is neither.
#[test]
fn a_frame_that_asks_and_changes_nothing_is_a_step_of_an_idle_loop() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Does {
        AsksOnly,
        AsksSoon,
        AsksLater,
        Moves,
        MovesOutOfView,
        ShowsGpuOutOfView,
        RefillsImage,
        HoldsKey,
        IsBusy,
        IsWoken,
        IsQueried,
        Animates,
        Turns,
    }
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Did {
        Changed,
        Animated,
        Still,
        IdleStep,
    }

    let steps = |does| {
        let paint = Rc::new(RefCell::new(NoopPaint));
        let mut h = Harness::mono(SURFACE);
        if does == Does::HoldsKey {
            h.key_down(Key::ArrowUp);
        }
        let image = Image::blank(UVec2::new(2, 2));
        let handle = h.assets().load_image(&image).unwrap();
        let mut asks_at = 0..0;
        let mut steps = Vec::new();
        for frame in 0..6_u16 {
            if does == Does::IsWoken {
                h.frames_mut().request_frame();
            }
            if does == Does::IsQueried {
                h.session(&mut |_: &mut Ui| {}).query(|_, _, _| ()).unwrap();
            }
            let mut record = |ui: &mut Ui| {
                let y = match does {
                    Does::MovesOutOfView | Does::ShowsGpuOutOfView => 500.0,
                    _ => 0.0,
                };
                let x = match does {
                    Does::Moves | Does::MovesOutOfView => f32::from(frame),
                    _ => 0.0,
                };
                let clip = Panel::canvas().auto_id().size((100.0, 100.0)).clip_rect();
                clip.show(ui, |ui| {
                    if does == Does::ShowsGpuOutOfView {
                        let view = GpuView::new(&paint).auto_id().size((20.0, 20.0));
                        view.at((x, y)).show(ui);
                    } else {
                        let block = Block::new().auto_id().size((20.0, 20.0));
                        let block = block.chrome(Chrome::new(RgbaF32::WHITE));
                        block.at((x, y)).show(ui);
                    }
                    if does == Does::Turns {
                        let at = Rect::new(40.0, 40.0, 8.0, 8.0);
                        if let Some(shape) = ui.add_shape(Shape::rect().at(at), RgbaF32::WHITE) {
                            shape.animate(PaintAnimation::alpha(0.0, 1.0));
                        }
                    }
                });
                if does == Does::RefillsImage {
                    handle.update(&image).unwrap();
                }
                if does == Does::Animates {
                    ui.asks.ask_next(FrameCause::Driven);
                }
                let above = line!();
                match does {
                    Does::AsksSoon => ui.request_repaint_after(Duration::from_millis(1)),
                    Does::AsksLater => ui.request_repaint_after(Duration::from_millis(100)),
                    _ => ui.request_repaint(),
                }
                asks_at = above..line!();
            };
            let recorded = h.frame_app_recorded(&mut MaybeBusy {
                record: &mut record,
                busy: does == Does::IsBusy,
            });
            steps.push(match recorded.activity {
                FrameActivity::Changed => Did::Changed,
                FrameActivity::Animated => Did::Animated,
                FrameActivity::Still(None) => Did::Still,
                FrameActivity::Still(Some(ask)) => {
                    assert_eq!(ask.file(), file!(), "{does:?}");
                    assert!(asks_at.contains(&ask.line()), "{does:?} at {ask}");
                    Did::IdleStep
                }
            });
            let wait = if does == Does::AsksLater { 100 } else { 17 };
            h.advance(Duration::from_millis(wait));
        }
        steps
    };
    for (does, later) in [
        (Does::AsksOnly, Did::IdleStep),
        (Does::AsksSoon, Did::IdleStep),
        (Does::AsksLater, Did::Still),
        (Does::Moves, Did::Changed),
        (Does::MovesOutOfView, Did::Changed),
        (Does::ShowsGpuOutOfView, Did::Changed),
        (Does::RefillsImage, Did::Changed),
        (Does::HoldsKey, Did::Changed),
        (Does::IsBusy, Did::Changed),
        (Does::IsWoken, Did::Still),
        (Does::IsQueried, Did::Still),
        (Does::Animates, Did::Still),
        (Does::Turns, Did::Animated),
    ] {
        // The first frame records what none did before.
        let want = [Did::Changed, later, later, later, later, later];
        assert_eq!(steps(does), want, "{does:?}");
    }
}

/// A click that swaps the widget under the pointer reads the new one hovered in the pass it causes.
#[test]
fn a_second_pass_hovers_what_the_first_laid_out() {
    let (before, after) = (WidgetId::from_hash("before"), WidgetId::from_hash("after"));
    let mut swapped = false;
    let mut reads = Vec::new();
    let mut scene = |ui: &mut Ui| {
        swapped |= ui.response_for(before).left.clicked();
        let id = if swapped { after } else { before };
        let block = Block::new().id(id).size((100.0, 100.0)).sense(Sense::CLICK);
        let response = block.show(ui);
        reads.push((id == after, response.hovered()));
    };
    let mut h = Harness::mono(SURFACE);
    h.prime(2, &mut scene);
    h.press(Vec2::splat(50.0), PointerButton::Left);
    h.frame(&mut scene);
    h.release(PointerButton::Left);
    let _ = h.step(&mut scene);
    let _ = h.step(&mut scene);
    let tail = reads.len() - 4..;
    assert_eq!(
        reads[tail],
        [(false, true), (true, false), (true, true), (true, true)]
    );
}

/// A relayout request forces a second record pass; `frame_value` returns pass A's value, which
/// observes one-frame edges.
#[test]
fn frame_value_records_both_relayout_passes_and_returns_the_first() {
    let mut h = Harness::mono(SURFACE);
    let mut calls = 0_u32;

    let captured = h.frame_value(|ui| {
        calls += 1;
        if calls == 1 {
            ui.request_relayout();
        }
        calls
    });

    assert_eq!(calls, 2, "relayout runs exactly two record passes");
    assert_eq!(captured, 1, "capture returns the input-observing pass");
}

/// `WindowFrames::record` plumbs `now`, `dt` (clamped to `MAX_ANIMATION_DT`) and the
/// repaint-requested flag (reset every call) end-to-end to `FrameReport`.
#[test]
fn frame_plumbs_now_dt_and_repaint_request() {
    let mut h = Harness::mono(UVec2::new(100, 100));
    h.frame(|ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |_| {});
    });

    let repaint = h
        .set_time(Duration::from_millis(16))
        .frame(|ui| {
            Panel::vstack()
                .id(WidgetId::from_hash("root"))
                .show(ui, |_| {});
        })
        .repaint_requested;
    assert!(
        !repaint,
        "no animate-not-settled flag set — must stay false"
    );
    assert_eq!(h.ui().now(), Duration::from_millis(16));
    assert_eq!(
        h.ui().clock.dt(),
        Duration::from_millis(16).as_secs_f32(),
        "WindowClock::dt should be (now - prev) in seconds",
    );

    // Frame B: an unsettled animation tick during recording must reach `FrameReport`.
    let repaint = h
        .set_time(Duration::from_millis(32))
        .frame(|ui| {
            Panel::vstack()
                .id(WidgetId::from_hash("root"))
                .show(ui, |_| {});
            ui.asks.ask_next(FrameCause::Driven);
        })
        .repaint_requested;
    assert!(
        repaint,
        "repaint_requested set during recording must surface on FrameOutput",
    );
    assert_eq!(h.ui().now(), Duration::from_millis(32));
    assert_eq!(
        h.ui().clock.dt(),
        Duration::from_millis(16).as_secs_f32(),
        "WindowClock::dt should be next-frame delta",
    );

    // Frame C: a 5s gap clamps dt to MAX_ANIMATION_DT; `time` still tracks the true clock.
    let _ = h.set_time(Duration::from_millis(5_032)).frame(|ui| {
        Panel::vstack()
            .id(WidgetId::from_hash("root"))
            .show(ui, |_| {});
    });
    assert_eq!(h.ui().now(), Duration::from_millis(5_032));
    assert_eq!(
        h.ui().clock.dt(),
        MAX_ANIMATION_DT,
        "WindowClock::dt should clamp at MAX_ANIMATION_DT",
    );

    // Frame D: the prior frame's repaint_requested must not leak.
    let repaint = h
        .set_time(Duration::from_millis(5_048))
        .frame(|ui| {
            Panel::vstack()
                .id(WidgetId::from_hash("root"))
                .show(ui, |_| {});
        })
        .repaint_requested;
    assert!(
        !repaint,
        "repaint_requested must reset at the top of frame()",
    );
}

/// A first pass reads a response ahead of any widget, so its quiescence snapshot must be this
/// frame's: a stale one from a pass with the pointer off the surface would default the interaction
/// half out.
#[test]
fn a_first_pass_sees_input_that_arrived_after_a_quiescent_pass() {
    #[derive(Debug)]
    struct Probe {
        id: WidgetId,
        seen: Vec<bool>,
    }

    impl App for Probe {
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
            let response = ui.response_for(self.id);
            self.seen
                .push(response.is_pressed() && response.pointer_over);
            Button::new().id(self.id).size(40.0).show(ui);
        }
    }

    let mut h = Harness::mono(SURFACE);
    let mut probe = Probe {
        id: WidgetId::from_hash("first-pass-reads-press"),
        seen: Vec::new(),
    };
    h.frame_app(&mut probe);
    assert_eq!(probe.seen, [false], "nothing pressed yet");

    h.press(Vec2::new(20.0, 20.0), PointerButton::Left);
    h.frame_app(&mut probe);
    assert_eq!(
        probe.seen,
        [false, true],
        "the press reaches the first pass"
    );
}

#[derive(Debug, Default)]
struct CountingApp {
    passes: Vec<RecordPass>,
    frames_begun: u64,
    relayout_on_next_record: bool,
    expected_pointer: Option<Vec2>,
}

impl App for CountingApp {
    type Action = Infallible;

    fn update(&mut self, _: &Window, _: vec::Drain<'_, Infallible>, _: &mut Commands<Infallible>) {}

    fn record(&mut self, frame: Frame<'_, Infallible>) {
        let win = frame.token();
        let ui = frame.keep();
        assert_eq!(win, WindowToken(0));
        assert_eq!(ui.display().physical, SURFACE);
        let pass = ui.record_pass();
        self.passes.push(pass);
        match pass {
            RecordPass::Warmup => assert_eq!(ui.peek_pointer_pos(), self.expected_pointer),
            RecordPass::First => {
                assert_eq!(ui.peek_pointer_pos(), self.expected_pointer);
                assert_eq!(ui.record_frame_idx(), self.frames_begun, "one id per frame");
                self.frames_begun += 1;
            }
            RecordPass::Second => {
                assert_eq!(
                    ui.record_frame_idx() + 1,
                    self.frames_begun,
                    "the first's id"
                );
            }
        }
        if self.relayout_on_next_record {
            self.relayout_on_next_record = false;
            ui.request_relayout();
        }
    }
}

/// `App::record` runs once per pass, and each pass names itself: the warmup and the first on a cold
/// frame, the first and the second on a relayout, and none on a paint-only frame.
#[test]
fn app_lifecycle_follows_frame_plan_and_each_pass_names_itself() {
    let mut h = Harness::cold(SURFACE);
    let mut app = CountingApp::default();
    let pointer = Vec2::new(24.0, 12.0);
    h.hover(pointer);
    app.expected_pointer = Some(pointer);

    let processing = h.frame_app_recorded(&mut app).processing;
    assert_eq!(processing, FrameProcessing::SingleLayout);
    assert_eq!(app.passes, [RecordPass::Warmup, RecordPass::First]);

    app.passes.clear();
    app.relayout_on_next_record = true;
    h.frames_mut().request_frame();
    let processing = h
        .set_time(Duration::from_millis(16))
        .frame_app_recorded(&mut app)
        .processing;
    assert_eq!(processing, FrameProcessing::DoubleLayout);
    assert_eq!(app.passes, [RecordPass::First, RecordPass::Second]);

    app.passes.clear();
    h.frames_mut().step_at(Duration::from_millis(32));
    let processing = h
        .set_time(Duration::from_millis(32))
        .frame_app_recorded(&mut app)
        .processing;
    assert_eq!(processing, FrameProcessing::PaintOnly);
    assert_eq!(app.passes, [], "paint-only frame skips record");
}

fn probe_button(ui: &mut Ui, id: WidgetId) {
    Button::new().id(id).size(40.0).show(ui);
}

/// Reads a click, a key and the focus at the top of each pass, ahead of the widgets.
#[derive(Debug)]
struct TopReads {
    first: WidgetId,
    second: WidgetId,
    clicks: u32,
    escapes: u32,
    last_focus: Option<WidgetId>,
}

impl App for TopReads {
    type Action = Infallible;

    fn update(&mut self, _: &Window, _: vec::Drain<'_, Infallible>, _: &mut Commands<Infallible>) {}

    fn record(&mut self, frame: Frame<'_, Infallible>) {
        let ui = frame.keep();
        self.clicks += u32::from(ui.response_for(self.first).left.clicked());
        self.escapes += u32::from(ui.key_pressed(Key::Escape));
        if ui.record_pass() == RecordPass::First {
            self.last_focus = ui.focused();
        }
        let (first, second) = (self.first, self.second);
        Panel::hstack().id_salt("stage.row").show(ui, |ui| {
            probe_button(ui, first);
            probe_button(ui, second);
        });
    }
}

/// The top of a first pass reads one click's edge and one key's, once over the frame's passes, and
/// focus already moved by this frame's Tab. Tab from `first` lands on `second`.
#[test]
fn a_first_pass_reads_a_click_a_key_and_the_moved_focus() {
    let first = WidgetId::from_hash("stage.first");
    let second = WidgetId::from_hash("stage.second");
    let mut probe = TopReads {
        first,
        second,
        clicks: 0,
        escapes: 0,
        last_focus: None,
    };
    let mut h = Harness::mono(SURFACE);
    for _ in 0..2 {
        h.frame_app(&mut probe);
    }

    h.click(Vec2::new(10.0, 10.0));
    h.frame_app(&mut probe);
    assert_eq!(probe.clicks, 1);

    h.key(Key::Escape);
    h.frame_app(&mut probe);
    assert_eq!(probe.escapes, 1);

    h.ui_mut().set_focus(first);
    h.frame_app(&mut probe);
    assert_eq!(probe.last_focus, Some(first));
    h.key(Key::Tab);
    h.frame_app(&mut probe);
    assert_eq!(probe.last_focus, Some(second));
}

/// Asks for a second pass each frame, with a key read in the first pass or none.
#[derive(Debug)]
struct WatchProbe {
    reads_key: bool,
}

impl App for WatchProbe {
    type Action = Infallible;

    fn update(&mut self, _: &Window, _: vec::Drain<'_, Infallible>, _: &mut Commands<Infallible>) {}

    fn record(&mut self, frame: Frame<'_, Infallible>) {
        let ui = frame.keep();
        if self.reads_key && ui.record_pass() == RecordPass::First {
            let _ = ui.key_pressed(Key::Escape);
        }
        ui.request_relayout();
    }
}

/// A key the first pass reads stays watched past a second pass, as an app reads its input in the
/// first alone: with nothing focused, only a watched press asks for a frame. The next frame's first
/// pass starts the watches again, so a read it leaves out no longer wakes.
#[test]
fn a_watch_from_the_first_pass_outlives_a_second_pass() {
    let asks_a_frame = |reads_key: bool, then_reads: bool| {
        let mut h = Harness::mono(SURFACE);
        let mut app = WatchProbe { reads_key };
        h.frame_app(&mut app);
        h.ui_mut().request_repaint();
        let report = h.frame_app_recorded(&mut app);
        assert_eq!(report.processing, FrameProcessing::DoubleLayout);
        app.reads_key = then_reads;
        h.ui_mut().request_repaint();
        h.frame_app(&mut app);
        h.on_input(InputEvent::key_down(Key::Escape))
            .repaint_requested
    };
    assert!(asks_a_frame(true, true));
    assert!(!asks_a_frame(true, false));
    assert!(!asks_a_frame(false, false));
}

/// Reads a button's rect and its state row at the top of each pass, and writes the row.
#[derive(Debug, Default)]
struct WarmProbe {
    reads: Vec<(RecordPass, Option<Rect>, Option<u32>)>,
}

impl App for WarmProbe {
    type Action = Infallible;

    fn update(&mut self, _: &Window, _: vec::Drain<'_, Infallible>, _: &mut Commands<Infallible>) {}

    fn record(&mut self, frame: Frame<'_, Infallible>) {
        let ui = frame.keep();
        let id = WidgetId::from_hash("warm");
        self.reads.push((
            ui.record_pass(),
            ui.response_for(id).rect,
            ui.state::<u32>(id).copied(),
        ));
        probe_button(ui, id);
        ui.set_state(id, 7_u32);
    }
}

/// The warmup runs first, with no frame on screen, so it reads no rect and no state row. The first
/// pass past it reads what the warmup left: 40 x 40 at the origin, and 7.
#[test]
fn the_first_pass_reads_what_the_warmup_left() {
    let mut h = Harness::cold(SURFACE);
    let mut app = WarmProbe::default();
    h.frame_app(&mut app);
    assert_eq!(
        app.reads,
        [
            (RecordPass::Warmup, None, None),
            (
                RecordPass::First,
                Some(Rect::new(0.0, 0.0, 40.0, 40.0)),
                Some(7),
            ),
        ],
    );
}

/// Reads focus in each record pass, over two Tab stops.
#[derive(Debug, Default)]
struct FocusProbe {
    in_record: Vec<Option<WidgetId>>,
}

impl App for FocusProbe {
    type Action = Infallible;

    fn update(&mut self, _: &Window, _: vec::Drain<'_, Infallible>, _: &mut Commands<Infallible>) {}

    fn record(&mut self, frame: Frame<'_, Infallible>) {
        let ui = frame.keep();
        self.in_record.push(ui.focused());
        for salt in ["stop-a", "stop-b"] {
            Block::new()
                .id(WidgetId::from_hash(salt))
                .size(40.0)
                .focusable(true)
                .show(ui);
        }
    }
}

/// A Tab before the window opens waits for its first frame: the warmup and that frame record as
/// nobody pressed it, and the frame after has the focus moved, from `a` to `b`, or onto the first
/// stop where nothing held it.
#[test]
fn a_tab_before_the_first_frame_moves_the_focus_in_the_one_after() {
    let (a, b) = (WidgetId::from_hash("stop-a"), WidgetId::from_hash("stop-b"));
    let mut h = Harness::cold(SURFACE);
    let mut app = FocusProbe::default();
    h.ui_mut().set_focus(a);
    h.key(Key::Tab);
    h.frame_app(&mut app);
    assert_eq!(app.in_record, [a, a, b].map(Some));

    let mut h = Harness::cold(SURFACE);
    let mut app = FocusProbe::default();
    h.key(Key::Tab);
    h.frame_app(&mut app);
    assert_eq!(app.in_record, [None, None, Some(a)]);
}

/// A paint-only frame repaints the retained tree, so a move of what that tree was built under
/// records instead: a theme set between frames (its colors are in the tree), or a font another
/// window loaded into the shared shaper (its text is), so a caret blink never repaints the old
/// colors and text.
#[test]
fn a_theme_or_font_move_records_where_an_animation_frame_would_only_paint() {
    use crate::text::font_scope::test_internals::INTER;
    use crate::ui::resources::UiResources;

    let resources = UiResources::isolated_text();
    let mut h = Harness::from_resources(resources.clone(), SURFACE);
    let mut other = Harness::from_resources(resources, SURFACE);
    let record = |ui: &mut Ui| {
        Button::new()
            .id(WidgetId::from_hash("b"))
            .label("label")
            .show(ui);
    };
    h.prime(2, record);
    other.prime(2, record);
    let mut ms = 16;
    let mut animation_frame = |h: &mut Harness| {
        ms += 16;
        let at = Duration::from_millis(ms);
        h.frames_mut().step_at(at);
        h.set_time(at).frame_recorded(record).processing
    };
    assert_eq!(
        animation_frame(&mut h),
        FrameProcessing::PaintOnly,
        "premise"
    );

    h.set_scheme_theme(ColorScheme::Dark, support::still_theme(ColorScheme::Dark))
        .unwrap();
    assert_ne!(
        animation_frame(&mut h),
        FrameProcessing::PaintOnly,
        "a set theme"
    );
    assert_eq!(
        animation_frame(&mut h),
        FrameProcessing::PaintOnly,
        "recorded once, it paints again"
    );

    other
        .assets()
        .load_font(INTER)
        .expect("the bundled Inter loads");
    assert_ne!(
        animation_frame(&mut h),
        FrameProcessing::PaintOnly,
        "a font another window loaded"
    );
    assert_eq!(animation_frame(&mut h), FrameProcessing::PaintOnly);
}
