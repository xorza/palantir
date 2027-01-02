//! [`RemoteEnd`]: the window side of the remote protocol, which a window of the winit host and a
//! test's loop both drive.

use crate::driver::error::PlayError;
use crate::host::window_frames::WindowFrames;
use crate::host::winit::frame_summary::FrameSummary;
use crate::host::winit::remote::log_entry::LogEntry;
use crate::host::winit::user_event::{Asked, ShotAsk};
use palantir_core::Screenshot;
use palantir_core::parts::{FrameCause, ScreenshotId, WindowCommands};

/// What one window answers its remotes with: the screenshots they asked that have not landed, one
/// at most for each remote that still waits, and the last counted event it ran, which each frame's
/// summary names in the window's entry of the log. Each screenshot answers in the frame its image
/// lands in; a window that closes drops the asks, which its remotes read as
/// [`PlayError::Disconnected`]. Refused: the shots in one type and the count and summary in each
/// player of the window, where a test's loop wrote its own copy of the window's side.
#[derive(Debug)]
pub(crate) struct RemoteEnd {
    entry: LogEntry,
    pending: Vec<PendingShot>,
    /// The number of the last counted event the window ran.
    last_sent: u64,
}

#[derive(Debug)]
struct PendingShot {
    id: ScreenshotId,
    asked: Asked<Result<Screenshot, PlayError>>,
}

impl RemoteEnd {
    pub(crate) const fn new(entry: LogEntry) -> Self {
        Self {
            entry,
            pending: Vec::new(),
            last_sent: 0,
        }
    }

    /// Ask `frames` for the screenshot `ask` names; a refused ask answers at once, and one its
    /// remote gave up on asks nothing.
    pub(crate) fn ask_shot<A: 'static>(&mut self, frames: &mut WindowFrames<A>, ask: ShotAsk) {
        let ShotAsk { region, asked } = ask;
        if asked.is_given_up() {
            return;
        }
        match frames.ask_screenshot(region) {
            Ok(id) => self.pending.push(PendingShot { id, asked }),
            Err(refusal) => asked.answer(|| Err(PlayError::from(refusal))),
        }
    }

    /// Note that the window ran the counted event `number`.
    pub(crate) const fn note_sent(&mut self, number: u64) {
        self.last_sent = number;
    }

    /// Note whether the window is hidden, which holds its frames until it shows.
    pub(crate) fn set_hidden(&self, hidden: bool) {
        self.entry.set_hidden(hidden);
    }

    /// Close the frame `frames` just ran: hand each screenshot that landed, or that the window
    /// shrank past, to the remote that asked, and log what the window owes now. A window to open that
    /// is still among the host's `commands` owes a frame too, as its answer runs the app once more.
    pub(crate) fn after_frame<A: 'static>(
        &mut self,
        frames: &WindowFrames<A>,
        commands: &WindowCommands<A>,
    ) {
        self.pending.retain(|pending| {
            if pending.asked.is_given_up() {
                return false;
            }
            let Some(landed) = frames.screenshot_taken(pending.id) else {
                return true;
            };
            let answer = landed.cloned().map_err(PlayError::from);
            pending.asked.reply.send(answer).ok();
            false
        });
        let answer = commands.awaits_answer(frames.window().token());
        self.entry.record(FrameSummary {
            record_frame_idx: frames.shown().record_frame_idx(),
            last_sent: self.last_sent,
            asked: frames.owes().max(answer.then_some(FrameCause::Driven)),
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::driver::error::PlayError;
    use crate::host::harness::Harness;
    use crate::host::harness::harness_builder::HarnessDepth;
    use crate::host::window_frames::frame_spec::{FrameSpec, TargetKey};
    use crate::host::winit::frame_log::FrameLog;
    use crate::host::winit::remote::log_entry::LogEntry;
    use crate::host::winit::remote::remote_end::RemoteEnd;
    use crate::host::winit::user_event::{Asked, ShotAsk};
    use crate::internals::recorded_app;
    use glam::UVec2;
    use palantir_core::internals::Ui;
    use palantir_core::parts::{FrameActivity, FrameCause, WindowCommands, WindowOp};
    use palantir_core::{App, Commands, Frame, Rect, Window, WindowConfig, WindowToken};
    use palantir_render::TargetFormat;
    use palantir_render::internals::headless_test_gpu;
    use std::mem;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::vec::Drain;

    const WINDOW: WindowToken = WindowToken(1);

    fn opened(log: &Arc<FrameLog>) -> RemoteEnd {
        RemoteEnd::new(LogEntry::open(Arc::clone(log), WINDOW))
    }

    /// Opens another window in its first update, and counts the answers it was told.
    #[derive(Default)]
    struct Opener {
        asked: bool,
        answers: u32,
    }

    impl App for Opener {
        type Action = bool;

        fn update(&mut self, _: &Window, actions: Drain<'_, bool>, commands: &mut Commands<bool>) {
            self.answers += actions.map(u32::from).sum::<u32>();
            if !mem::replace(&mut self.asked, true) {
                commands.open_window(WindowToken(2), WindowConfig::new("other"), |outcome| {
                    outcome.is_ok()
                });
            }
        }

        fn record(&self, _: Frame<'_, bool>) {}
    }

    /// The winit host answers a window asked for only once the frame that asked it is logged, so the
    /// log says the frame owes another until the app was told: no settle ends between the two.
    #[test]
    fn a_window_asked_for_is_owed_until_its_answer_ran() {
        let size = UVec2::new(40, 30);
        let mut h = Harness::builder(size).actions::<bool>().build();
        let target = TargetKey {
            physical: size,
            format: TargetFormat::RGBA8_SRGB,
            gives_copy: true,
        };
        let log = Arc::default();
        let mut end = opened(&log);
        let mut app = Opener::default();
        let mut pending = WindowCommands::default();
        let mut logged = Vec::new();
        for _ in 0..2 {
            let frames = h.frames_mut();
            frames.record(FrameSpec::at_rest(target), &mut app);
            frames.finish_unpainted();
            frames.drain_window_output(&mut pending);
            end.after_frame(frames, &pending);
            logged.push((log.get(WINDOW).unwrap().summary.asked, app.answers));
            for op in pending.drain() {
                let WindowOp::Open(ask) = op else {
                    panic!("{op:?}");
                };
                frames.answer((ask.map)(Ok(())));
            }
        }
        assert_eq!(logged, [(Some(FrameCause::Driven), 0), (None, 1)]);
        drop(end);
        assert_eq!(log.get(WINDOW), None, "the entry goes with the window");
    }

    /// A shot its remote gave up on asks nothing, and one given up on after it was asked leaves
    /// the window's list at the next frame, so a remote that retries leaves one ask at most.
    #[test]
    fn a_shot_given_up_on_leaves_the_pending_list() {
        let mut h = Harness::mono(UVec2::new(40, 30));
        let log = Arc::default();
        let mut end = opened(&log);
        let (reply, answer) = mpsc::sync_channel(1);
        let ask = |given_up: &Arc<AtomicBool>| ShotAsk {
            region: None,
            asked: Asked {
                reply: reply.clone(),
                given_up: Arc::clone(given_up),
            },
        };

        let abandoned = Arc::new(AtomicBool::new(true));
        end.ask_shot(h.frames_mut(), ask(&abandoned));
        assert_eq!(end.pending.len(), 0, "an ask given up on asks nothing");

        let waiting = Arc::new(AtomicBool::new(false));
        end.ask_shot(h.frames_mut(), ask(&waiting));
        h.frame(|_| {});
        end.after_frame(h.frames(), &WindowCommands::default());
        assert_eq!(end.pending.len(), 1, "a record-only frame lands no image");

        waiting.store(true, Ordering::Release);
        end.after_frame(h.frames(), &WindowCommands::default());
        assert_eq!(end.pending.len(), 0, "given up on after its ask");
        assert!(
            answer.try_recv().is_err(),
            "no answer went to a remote that left"
        );
    }

    /// A shot the window shrank past before it painted is answered with the refusal: (30, 20) + 5 × 5
    /// is inside 40 × 30 and outside 20 × 10.
    #[test]
    fn a_shot_the_window_shrank_past_is_answered() {
        let gpu = headless_test_gpu();
        let mut h = Harness::builder(UVec2::new(40, 30))
            .depth(HarnessDepth::gpu(gpu.handles()))
            .build();
        h.frame(|_| {});
        let log = Arc::default();
        let mut end = opened(&log);
        let (reply, answer) = mpsc::sync_channel(1);
        let ask = ShotAsk {
            region: Some(Rect::new(30.0, 20.0, 5.0, 5.0)),
            asked: Asked {
                reply,
                given_up: Arc::default(),
            },
        };
        end.ask_shot(h.frames_mut(), ask);
        h.resize(UVec2::new(20, 10));
        for _ in 0..2 {
            h.frame(|_| {});
            end.after_frame(h.frames(), &WindowCommands::default());
        }
        assert_eq!(answer.try_recv(), Ok(Err(PlayError::EmptyRegion)));
        assert_eq!(end.pending.len(), 0);
    }

    /// An app that asks in every frame and changes nothing runs an idle loop, but in the frame a
    /// query brought, which the app did not ask for alone.
    #[test]
    fn a_frame_a_query_brings_is_no_step_of_an_idle_loop() {
        let mut h = Harness::mono(UVec2::new(40, 30));
        let mut app = recorded_app(|ui: &mut Ui| ui.request_repaint());
        let mut steps = Vec::new();
        for queried in [false, false, true, false] {
            if queried {
                h.frames_mut().between(|_, _| {});
            }
            let recorded = h.frame_app_recorded(&mut app);
            steps.push(matches!(recorded.activity, FrameActivity::Still(Some(_))));
        }
        assert_eq!(steps, [false, true, false, true]);
    }
}
